//! 下班打卡强提醒 —— Rust + 纯 Win32 重写版。
//!
//! 兼容性设计（相对原 PyInstaller 版本）：
//!   * 无 Python 运行时、无 PyInstaller 自解压、无 .NET
//!   * 使用 MinGW 静态链接，不依赖 VC++ 运行库（vcruntime140/msvcp140/ucrtbase）
//!   * 不引用任何 api-ms-win-* 转发 DLL（Win7 上最常见的「缺少 xxx.dll」元凶）
//!   * 只用 Windows 2000 起就存在的 user32/gdi32/shell32/advapi32 老 API
//!   * 程序清单声明 Vista~Win11 全兼容 + 系统 DPI 感知，高分屏不糊
//!
//! 可靠性设计（v2.1）：
//!   * 开机自启（注册表 Run）负责常驻托盘、倒计时、睡眠补提醒
//!   * 每日计划任务（schtasks）在 HH:MM 准点触发 `--fire` 兜底：
//!     程序没在跑就自己起来立刻提醒，已经在跑就只唤醒已有实例
//!   * 启动自愈：注册表/任务被安全软件删掉后自动补回
//!   * 全程写 run.log，事后能查清「今天为什么没提醒」
//!
//! v2.2：抢前台、提前气泡与图标闪动、自启路径校验、确认留痕、年度安排校准。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod calendar;
mod config;
mod days;
mod fonts;
mod holiday;
mod log;
mod qr;
mod reminder;
mod timeutil;
mod tray;
mod ui;
mod util;
mod win32;

use win32::*;

const ERROR_ALREADY_EXISTS: u32 = 183;

fn main() {
    unsafe {
        set_panic_hook();
        run();
    }
}

fn set_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let text = format!("程序遇到未处理的错误：\n{info}\n\n请把这段信息反馈给作者。");
        log::write(&format!("panic: {info}"));
        let t = util::wide(&text);
        let c = util::wide("打卡强提醒 · 崩溃");
        unsafe {
            MessageBoxW(0, t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONERROR | MB_TOPMOST);
        }
    }));
}

unsafe fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a.eq_ignore_ascii_case(f));
    let fire = has("--fire");
    let autorun = has("--autorun") || fire;

    // 先把手动校准过的年度安排读进内存，后面的判定全部以此为最高优先级
    days::init();

    if has("--selftest") {
        write_selftest();
        return;
    }

    // 管理员模式：只建每日计划任务（普通权限下 Task Scheduler 会拒绝）
    if has("--install-task") {
        let cfg = config::Config::load();
        match autostart::task_create(cfg.hour, cfg.minute) {
            Ok(()) => {
                log::write(&format!("[提权] 每日任务已创建 {:02}:{:02}", cfg.hour, cfg.minute));
                util::message_box(
                    0,
                    &format!("每日兜底任务已创建：每天 {:02}:{:02} 自动检查并提醒。", cfg.hour, cfg.minute),
                    "完成",
                    MB_OK | MB_ICONINFORMATION | MB_TOPMOST,
                );
            }
            Err(e) => {
                log::write(&format!("[提权] 创建任务失败：{e}"));
                util::message_box(0, &format!("创建每日任务失败：\n{e}"), "失败", MB_OK | MB_ICONERROR | MB_TOPMOST);
            }
        }
        return;
    }

    // 只允许一个实例
    let mutex_name = util::wide("Local\\ClockOutReminder_Rust_v2_SingleInstance");
    CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr());
    if GetLastError() == ERROR_ALREADY_EXISTS {
        let cls = util::wide(ui::CLASS_MAIN);
        let h = FindWindowW(cls.as_ptr(), std::ptr::null());
        if h != 0 {
            if autorun {
                // 计划任务/自启拉起时不要弹面板，只让已有实例去判断该不该提醒
                PostMessageW(h, ui::WM_APP_FIRE, 0, 0);
            } else {
                ShowWindow(h, SW_SHOWNORMAL);
                SetForegroundWindow(h);
                PostMessageW(h, ui::WM_APP_SHOW, 0, 0);
            }
        }
        return;
    }

    let inst = GetModuleHandleW(std::ptr::null());
    let dpi = util::screen_dpi();
    let icon = tray::make_icon(dpi);

    if !ui::register_class(inst) {
        util::message_box(0, "窗口类注册失败，程序无法启动。", "启动失败", MB_OK | MB_ICONERROR);
        return;
    }

    let hwnd = ui::create_window(inst, dpi, icon);
    if hwnd == 0 {
        util::message_box(0, "主窗口创建失败，程序无法启动。", "启动失败", MB_OK | MB_ICONERROR);
        return;
    }

    let app = Box::into_raw(Box::new(ui::App::new(hwnd, dpi, icon)));
    ui::install(app);

    // 启动自愈：期望开启自启时，把被删掉的注册表项和计划任务补回来
    if (*app).cfg.autostart {
        let notes = autostart::heal((*app).cfg.hour, (*app).cfg.minute);
        log::write(&format!("启动自愈 -> {}", notes.join("；")));
    }

    if autorun {
        let (h, m) = ((*app).cfg.hour, (*app).cfg.minute);
        (*app).start_with(h, m, false);
        ShowWindow(hwnd, SW_HIDE);
        log::write(&format!(
            "启动：{}，监控时间 {:02}:{:02}",
            if fire { "计划任务 --fire" } else { "开机自启 --autorun" },
            h,
            m
        ));
        if fire {
            (*app).fire_now();
        }
    } else {
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        log::write("启动：手动双击");
    }

    let mut msg: MSG = std::mem::zeroed();
    loop {
        let r = GetMessageW(&mut msg, 0, 0, 0);
        if r <= 0 {
            break;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    // 走到这里说明窗口已销毁；仅回收内存，句柄已在 WM_DESTROY 里释放
    drop(Box::from_raw(app));
}

/// 自检：把工作日判定表和本机当前决策写进 %TEMP%\clockout_selftest.txt。
/// 不弹窗、不占托盘，用于核对「哪天该提醒、哪天不该提醒」。
fn write_selftest() {
    use timeutil::Date;

    let mut out = String::new();
    out.push_str("打卡强提醒 规则自检\n==================\n\n");

    let cases: &[(i32, u32, u32, bool, &str)] = &[
        (2026, 9, 30, true, "国庆前一天，必须打卡"),
        (2026, 10, 1, false, "国庆假期"),
        (2026, 10, 2, false, "国庆假期"),
        (2026, 10, 7, false, "国庆假期最后一天"),
        (2026, 10, 9, true, "国庆后上班"),
        (2026, 10, 10, true, "周六调休上班"),
        (2026, 10, 11, false, "周日休息"),
        (2026, 12, 11, true, "普通周五，必须打卡"),
        (2026, 12, 12, false, "周六"),
        (2026, 12, 13, false, "周日"),
        (2026, 2, 14, true, "春节前调休上班（周六）"),
        (2026, 2, 16, false, "春节假期"),
        (2026, 2, 28, true, "春节后调休上班（周六）"),
        (2026, 5, 1, false, "劳动节"),
        (2026, 5, 9, true, "劳动节后调休上班（周六）"),
        (2027, 1, 1, false, "2027 元旦"),
        (2027, 1, 31, true, "2027 春节前调休上班（周日）"),
        (2027, 2, 5, false, "2027 春节"),
        (2027, 2, 14, true, "2027 春节后调休上班（周日）"),
        (2027, 10, 1, false, "2027 国庆"),
        (2027, 10, 9, true, "2027 国庆后调休上班（周六）"),
    ];

    out.push_str("[规则表] 期望值 / 实测值\n");
    let mut bad = 0;
    for (y, m, d, expect, why) in cases {
        let date = Date { y: *y, m: *m, d: *d };
        let got = holiday::is_workday(&date);
        let ok = got == *expect;
        if !ok {
            bad += 1;
        }
        out.push_str(&format!(
            "{:04}-{:02}-{:02} {} {:<8} 期望{} 实测{} {}  {}\n",
            y,
            m,
            d,
            date.cn_weekday(),
            holiday::describe(&date),
            if *expect { "提醒" } else { "不提醒" },
            if got { "提醒" } else { "不提醒" },
            if ok { "OK" } else { "!!不一致" },
            why
        ));
    }
    out.push_str(&format!(
        "\n规则表结论：{}（共 {} 条）\n",
        if bad == 0 { "全部通过" } else { "存在不一致" },
        cases.len()
    ));

    let cfg = config::Config::load();
    let now = timeutil::now();
    let today = now.date.key();
    let workday = holiday::is_workday(&now.date);
    out.push_str("\n[本机当前状态]\n");
    out.push_str(&format!(
        "现在 {:04}-{:02}-{:02} {} {:02}:{:02}:{:02}（{}）\n",
        now.date.y,
        now.date.m,
        now.date.d,
        now.date.cn_weekday(),
        now.hour,
        now.minute,
        now.second,
        holiday::describe(&now.date)
    ));
    out.push_str(&format!(
        "设定时间 {:02}:{:02}，跳过节假日={}，last_reminder={}，pause_date={}，autostart={}\n",
        cfg.hour, cfg.minute, cfg.avoid_holidays, cfg.last_reminder, cfg.pause_date, cfg.autostart
    ));
    out.push_str(&format!("今天是否工作日：{}\n", if workday { "是" } else { "否" }));
    out.push_str(&format!(
        "如果此刻由计划任务触发，会不会提醒：{}\n",
        if !workday && cfg.avoid_holidays {
            "不提醒（今天不是工作日）"
        } else if cfg.last_reminder == today {
            "不提醒（今天已经提醒过）"
        } else if cfg.pause_date == today {
            "不提醒（今天手动停止过监控）"
        } else {
            "会提醒"
        }
    ));
    out.push_str(&format!(
        "注册表自启项：{}\n",
        match autostart::current_command() {
            Some(_v) if autostart::is_enabled() => "有效（路径一致）".to_string(),
            Some(v) => format!("指向旧路径，启动时会自动重写：{v}"),
            None => "不存在".to_string(),
        }
    ));
    out.push_str(&format!(
        "每日计划任务：{}\n",
        if !autostart::task_exists() {
            "不存在"
        } else if autostart::task_stale() {
            "存在，但路径已过期（面板点「开机自启」提权重装）"
        } else {
            "存在，路径一致"
        }
    ));
    out.push_str(&format!(
        "手动校准的天数：今年 {} 天，合计 {} 天\n",
        days::count_in_year(now.date.y),
        days::count_in_year(now.date.y) + days::count_in_year(now.date.y + 1)
    ));
    out.push_str(&format!("程序路径：{}\n", autostart::exe_path()));

    let path = std::env::temp_dir().join("clockout_selftest.txt");
    let _ = std::fs::write(&path, out);
}
