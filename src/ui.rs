//! 主窗口（配置面板）：布局、绘制、监控计时、托盘联动。

use std::sync::atomic::{AtomicPtr, Ordering};

use crate::autostart;
use crate::calendar;
use crate::config::Config;
use crate::fonts::FontSet;
use crate::holiday;
use crate::reminder;
use crate::timeutil;
use crate::tray;
use crate::util::*;
use crate::win32::*;

pub const CLASS_MAIN: &str = "ClockOutReminderMain";

pub const WM_TRAY: u32 = WM_APP + 1;
pub const WM_APP_SHOW: u32 = WM_APP + 2;
/// 计划任务 / 开机自启拉起的第二个进程给已有实例发的「立刻判定是否提醒」
pub const WM_APP_FIRE: u32 = WM_APP + 3;
/// 霸屏窗口里点了「我发誓我已经打卡成功了」→ 主面板刷新留痕
pub const WM_APP_CONFIRMED: u32 = WM_APP + 4;
/// 校准放假安排窗口保存后 → 主面板刷新今日说明
pub const WM_APP_CAL_SAVED: u32 = WM_APP + 5;

const ID_TITLE: i32 = 1001;
const ID_EDIT: i32 = 1002;
const ID_TODAY: i32 = 1003;
const ID_CHECK: i32 = 1004;
const ID_STATUS: i32 = 1005;
const ID_HINT: i32 = 1006;
const ID_BTN_AUTO: i32 = 1010;
const ID_BTN_START: i32 = 1011;
const ID_BTN_HIDE: i32 = 1012;
const ID_BTN_TEST: i32 = 1013;
const ID_BTN_EXIT: i32 = 1014;
const ID_BTN_CAL: i32 = 1015;

const TIMER_TICK: usize = 1;
/// 到点后多久之内仍然补提醒（防止机器睡眠/休眠错过那一分钟）
const CATCHUP_MINUTES: i32 = 90;
/// 提前几分钟弹托盘气泡
const BUBBLE_LEAD_MINUTES: i32 = 5;
/// 提前几分钟让托盘图标开始闪
const FLASH_LEAD_MINUTES: i32 = 2;

/// 颜色（与原版 Tk 界面一致）
pub const C_RED: &str = "#e74c3c";
pub const C_GREEN: &str = "#27ae60";
pub const C_GREEN_BTN: &str = "#2ecc71";
pub const C_BLUE: &str = "#3498db";
pub const C_GRAY: &str = "#bdc3c7";
pub const C_GRAY_TEXT: &str = "#7f8c8d";
pub const C_AUTO: &str = "#FFF9C4";
pub const C_TEST: &str = "#FFCDD2";
pub const C_WHITE: &str = "#ffffff";

pub struct ButtonSpec {
    pub id: i32,
    pub bg: COLORREF,
    pub fg: COLORREF,
    pub font: HFONT,
}

pub struct Layout {
    pub title: RECT,
    pub edit: RECT,
    pub today: RECT,
    pub check: RECT,
    pub status: RECT,
    pub auto_: RECT,
    pub start: RECT,
    pub hide: RECT,
    pub test: RECT,
    pub exit: RECT,
    pub cal: RECT,
    pub hint: RECT,
    pub client: (i32, i32),
}

pub fn r4(rc: &RECT) -> (i32, i32, i32, i32) {
    (rc.left, rc.top, rc.width(), rc.height())
}

fn layout(dpi: i32) -> Layout {
    let s = |v: i32| scale(v, dpi);
    Layout {
        title: RECT::new(s(24), s(16), s(396), s(40)),
        edit: RECT::new(s(110), s(46), s(310), s(94)),
        today: RECT::new(s(24), s(100), s(396), s(120)),
        check: RECT::new(s(40), s(126), s(380), s(150)),
        status: RECT::new(s(24), s(156), s(396), s(176)),
        auto_: RECT::new(s(40), s(188), s(380), s(226)),
        start: RECT::new(s(40), s(238), s(202), s(282)),
        hide: RECT::new(s(218), s(238), s(380), s(282)),
        test: RECT::new(s(40), s(292), s(202), s(336)),
        exit: RECT::new(s(218), s(292), s(380), s(336)),
        cal: RECT::new(s(16), s(342), s(404), s(372)),
        hint: RECT::new(s(16), s(376), s(404), s(406)),
        client: (s(420), s(412)),
    }
}

pub struct App {
    pub hwnd: HWND,
    pub dpi: i32,
    pub fonts: FontSet,
    pub cfg: Config,
    pub running: bool,
    pub last_triggered: Option<i64>,
    pub last_day: Option<i64>,
    pub autostart_on: bool,
    /// 每日兜底计划任务是否真的存在（本机非提权时 schtasks 会被拒绝）
    pub task_on: bool,
    pub buttons: Vec<ButtonSpec>,
    pub h_edit: HWND,
    pub h_check: HWND,
    pub h_status: HWND,
    pub h_today: HWND,
    pub h_hint: HWND,
    pub h_btn_auto: HWND,
    pub h_btn_start: HWND,
    pub h_btn_cal: HWND,
    pub status_color: COLORREF,
    pub status_text: String,
    pub brush_white: HBRUSH,
    pub icon: HICON,
    /// 16:57 闪烁用的报警图标
    pub icon_alert: HICON,
    /// 今天已经弹过几点的气泡（用过一次就不再弹）
    pub bubble_day: Option<i64>,
    /// 托盘图标当前是不是报警态
    pub flash_on: bool,
    pub tray_added: bool,
    pub busy: bool,
}

static STATE: AtomicPtr<App> = AtomicPtr::new(std::ptr::null_mut());

fn last_confirm_text() -> Option<String> {
    let p = crate::config::config_dir().join("last_confirm.txt");
    let s = std::fs::read_to_string(p).ok()?;
    let s = s.trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

pub fn state() -> *mut App {
    STATE.load(Ordering::Relaxed)
}

pub unsafe fn app<'a>() -> &'a mut App {
    &mut *STATE.load(Ordering::Relaxed)
}

pub unsafe fn install(ptr: *mut App) {
    STATE.store(ptr, Ordering::Relaxed);
}

pub unsafe fn register_class(inst: HINSTANCE) -> bool {
    let cls = wide(CLASS_MAIN);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: inst,
        hIcon: 0,
        hCursor: LoadCursorW(0, IDC_ARROW),
        hbrBackground: 0,
        lpszMenuName: std::ptr::null(),
        lpszClassName: cls.as_ptr(),
        hIconSm: 0,
    };
    RegisterClassExW(&wc) != 0
}

pub unsafe fn create_window(inst: HINSTANCE, dpi: i32, _icon: HICON) -> HWND {
    let l = layout(dpi);
    let mut rc = RECT::new(0, 0, l.client.0, l.client.1);
    let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN | WS_CLIPSIBLINGS;
    AdjustWindowRect(&mut rc, style, 0);
    let w = rc.width();
    let h = rc.height();
    let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
    let y = (GetSystemMetrics(SM_CYSCREEN) - h) / 2 - scale(24, dpi);

    let cls = wide(CLASS_MAIN);
    let title = wide("打卡强提醒 · 自动配置中心");
    CreateWindowExW(
        0,
        cls.as_ptr(),
        title.as_ptr(),
        style,
        x,
        y,
        w,
        h,
        0,
        0,
        inst,
        std::ptr::null_mut(),
    )
}

impl App {
    pub unsafe fn new(hwnd: HWND, dpi: i32, icon: HICON) -> App {
        let cfg = Config::load();
        let auto_on = cfg.autostart;
        let mut a = App {
            hwnd,
            dpi,
            fonts: FontSet::new(dpi),
            cfg,
            running: false,
            last_triggered: None,
            last_day: None,
            autostart_on: auto_on,
            task_on: false,
            buttons: Vec::new(),
            h_edit: 0,
            h_check: 0,
            h_status: 0,
            h_today: 0,
            h_hint: 0,
            h_btn_auto: 0,
            h_btn_start: 0,
            h_btn_cal: 0,
            status_color: hex(C_RED),
            status_text: String::new(),
            brush_white: CreateSolidBrush(hex(C_WHITE)),
            icon,
            icon_alert: tray::make_icon_alert(dpi),
            bubble_day: None,
            flash_on: false,
            tray_added: false,
            busy: false,
        };
        a.build_ui();
        a
    }

    unsafe fn build_ui(&mut self) {
        let f_title = self.fonts.title;
        let f_time = self.fonts.time;
        let f_small = self.fonts.small;
        let f_body = self.fonts.body;
        let f_body_bold = self.fonts.body_bold;
        let f_tiny = self.fonts.tiny;
        let f_btn = self.fonts.btn;
        let hwnd = self.hwnd;
        let l = layout(self.dpi);

        let (x, y, w, h) = r4(&l.title);
        create_child(hwnd, "STATIC", "每日下班提醒时间 (HH:MM)", SS_CENTER | SS_NOPREFIX, 0, ID_TITLE, x, y, w, h, f_title);

        let (x, y, w, h) = r4(&l.edit);
        self.h_edit = create_child(
            hwnd,
            "EDIT",
            &timeutil::fmt_hm(self.cfg.hour, self.cfg.minute),
            ES_CENTER | WS_TABSTOP,
            WS_EX_CLIENTEDGE,
            ID_EDIT,
            x,
            y,
            w,
            h,
            f_time,
        );

        let (x, y, w, h) = r4(&l.today);
        self.h_today = create_child(hwnd, "STATIC", "", SS_CENTER | SS_NOPREFIX, 0, ID_TODAY, x, y, w, h, f_small);

        let (x, y, w, h) = r4(&l.check);
        self.h_check = create_child(
            hwnd,
            "BUTTON",
            " 自动避开法定节假日与周末 (支持国家调休)",
            BS_AUTOCHECKBOX | WS_TABSTOP,
            0,
            ID_CHECK,
            x,
            y,
            w,
            h,
            f_body,
        );
        if self.cfg.avoid_holidays {
            SendMessageW(self.h_check, BM_SETCHECK, BST_CHECKED as usize, 0);
        }

        let (x, y, w, h) = r4(&l.status);
        self.h_status = create_child(hwnd, "STATIC", "", SS_CENTER | SS_NOPREFIX, 0, ID_STATUS, x, y, w, h, f_body_bold);

        let (x, y, w, h) = r4(&l.auto_);
        self.h_btn_auto = self.owner_button(hwnd, ID_BTN_AUTO, "", C_AUTO, C_GRAY_TEXT, f_body, x, y, w, h);

        let (x, y, w, h) = r4(&l.start);
        self.h_btn_start = self.owner_button(hwnd, ID_BTN_START, "开始监控", C_GREEN_BTN, C_WHITE, f_btn, x, y, w, h);

        let (x, y, w, h) = r4(&l.hide);
        self.owner_button(hwnd, ID_BTN_HIDE, "隐藏到托盘", C_BLUE, C_WHITE, f_btn, x, y, w, h);

        let (x, y, w, h) = r4(&l.test);
        self.owner_button(hwnd, ID_BTN_TEST, "测试霸屏", C_TEST, C_RED, f_btn, x, y, w, h);

        let (x, y, w, h) = r4(&l.exit);
        self.owner_button(hwnd, ID_BTN_EXIT, "彻底退出程序", C_GRAY, C_GRAY_TEXT, f_btn, x, y, w, h);

        let (x, y, w, h) = r4(&l.cal);
        self.h_btn_cal = self.owner_button(
            hwnd,
            ID_BTN_CAL,
            "校准放假安排（补班日 / 单位放假点这里）",
            "#ecf0f1",
            "#2c3e50",
            f_small,
            x,
            y,
            w,
            h,
        );

        let (x, y, w, h) = r4(&l.hint);
        self.h_hint = create_child(
            hwnd,
            "STATIC",
            "",
            SS_CENTER | SS_NOPREFIX,
            0,
            ID_HINT,
            x,
            y,
            w,
            h,
            f_tiny,
        );

        self.task_on = self.autostart_on && autostart::task_exists();
        self.refresh_autostart_label();
        self.refresh_today();
        self.refresh_hint();
        self.update_status();

        if self.icon != 0 {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG, self.icon);
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL, self.icon);
        }
        self.add_tray();
        SetTimer(hwnd, TIMER_TICK, 1000, std::ptr::null());
    }

    unsafe fn owner_button(
        &mut self,
        parent: HWND,
        id: i32,
        text: &str,
        bg: &str,
        fg: &str,
        font: HFONT,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    ) -> HWND {
        let hwnd = create_child(parent, "BUTTON", text, BS_OWNERDRAW | WS_TABSTOP, 0, id, x, y, w, h, font);
        self.buttons.push(ButtonSpec { id, bg: hex(bg), fg: hex(fg), font });
        hwnd
    }

    pub unsafe fn add_tray(&mut self) {
        if self.tray_added {
            return;
        }
        let tip = self.tray_tip();
        self.tray_added = tray::add(self.hwnd, self.icon, &tip);
    }

    fn tray_tip(&self) -> String {
        if self.running {
            format!("下班打卡强提醒 · 监控中 {:02}:{:02}", self.cfg.hour, self.cfg.minute)
        } else {
            "下班打卡强提醒 · 未监控".to_string()
        }
    }

    pub unsafe fn refresh_tray_tip(&mut self) {
        if self.tray_added {
            let tip = self.tray_tip();
            tray::set_tip(self.hwnd, &tip);
        }
    }

    fn refresh_autostart_label(&self) {
        let text = if self.autostart_on && self.task_on {
            "已开启自启（注册表 + 每日任务双保险）· 点击关闭"
        } else if self.autostart_on {
            "已开启自启（仅登录启动）· 点此补建每日兜底任务"
        } else {
            "一键配置开机自启 (解决权限被拒)"
        };
        set_text(self.h_btn_auto, text);
    }

    pub fn refresh_today(&mut self) {
        let d = timeutil::now().date;
        let head = format!("今天 {:02}月{:02}日 {} · {}", d.m, d.d, d.cn_weekday(), holiday::describe(&d));
        let covered = holiday::has_data(d.y) && d.y <= holiday::last_data_year();
        let tail = if !covered {
            format!("（{} 年放假安排未内置，按周一至周五判断）", d.y)
        } else if self.cfg.avoid_holidays {
            if holiday::is_workday(&d) {
                format!("，{:02}:{:02} 会提醒", self.cfg.hour, self.cfg.minute)
            } else {
                "，不会提醒".to_string()
            }
        } else {
            "（未启用节假日过滤，每天都会提醒）".to_string()
        };
        set_text(self.h_today, &format!("{head}{tail}"));
    }

    /// 底部小字：上次确认打卡的时间 + 托盘提示。
    pub fn refresh_hint(&self) {
        let mut text = match last_confirm_text() {
            Some(t) => format!("上次确认打卡：{t} ｜ 关窗即隐藏到托盘，右键托盘图标可退出"),
            None => "提示：关窗即隐藏到右下角托盘，托盘图标右键可退出".to_string(),
        };
        if self.autostart_on && autostart::task_stale() {
            text = "⚠ 计划任务的路径已过期（换过目录？）点上面「开机自启」按钮重装".to_string();
        }
        set_text(self.h_hint, &text);
    }

    pub fn update_status(&mut self) {
        let now = timeutil::now();
        let target = (self.cfg.hour * 60 + self.cfg.minute) as i32;
        let cur = now.minutes();
        let (text, color) = if !self.running {
            let tip = if self.cfg.autostart {
                "● 当前状态：未监控（每日任务仍会兜底）"
            } else {
                "● 当前状态：未监控 · 不会提醒"
            };
            (tip.to_string(), hex(C_RED))
        } else if self.last_triggered == Some(now.date.key()) {
            (format!("● 今日已提醒（{:02}:{:02}）", self.cfg.hour, self.cfg.minute), hex(C_GREEN))
        } else if cur < target {
            let rest = target - cur;
            if rest >= 60 {
                (
                    format!(
                        "● 监控中 · 距 {:02}:{:02} 还有 {} 小时 {} 分",
                        self.cfg.hour,
                        self.cfg.minute,
                        rest / 60,
                        rest % 60
                    ),
                    hex(C_GREEN),
                )
            } else {
                (
                    format!("● 监控中 · 距 {:02}:{:02} 还有 {} 分钟", self.cfg.hour, self.cfg.minute, rest),
                    hex(C_GREEN),
                )
            }
        } else {
            (format!("● 监控中 · 已过 {:02}:{:02}，等待触发", self.cfg.hour, self.cfg.minute), hex(C_GREEN))
        };
        if text != self.status_text {
            self.status_text = text;
            set_text(self.h_status, &self.status_text);
        }
        if color != self.status_color {
            self.status_color = color;
            unsafe { InvalidateRect(self.h_status, std::ptr::null(), 1) };
        }
    }

    pub unsafe fn toggle_monitoring(&mut self) {
        if self.running {
            self.running = false;
            self.last_triggered = None;
            self.cfg.pause_date = timeutil::now().date.key();
            self.cfg.save();
            crate::log::write("用户点击「停止监控」：今天不再补提醒");
            set_text(self.h_btn_start, "开始监控");
            self.update_status();
            self.refresh_tray_tip();
            return;
        }

        let raw = get_text(self.h_edit);
        let Some((h, m)) = timeutil::parse_hm(&raw) else {
            self.busy = true;
            message_box(self.hwnd, "请输入正确的时间格式，例如 16:59", "格式错误", MB_OK | MB_ICONWARNING | MB_TOPMOST);
            self.busy = false;
            return;
        };
        self.start_with(h, m, true);
    }

    pub unsafe fn start_with(&mut self, h: u32, m: u32, update_task: bool) {
        self.cfg.hour = h;
        self.cfg.minute = m;
        self.cfg.avoid_holidays = SendMessageW(self.h_check, BM_GETCHECK, 0, 0) == BST_CHECKED;
        self.cfg.pause_date = 0;
        self.running = true;
        let today = timeutil::now().date.key();
        self.last_triggered = if self.cfg.last_reminder == today { Some(today) } else { None };
        set_text(self.h_edit, &timeutil::fmt_hm(h, m));
        set_text(self.h_btn_start, "停止监控");
        self.cfg.save();
        // 用户改了时间：计划任务要跟着改，否则兜底还响在旧时间
        if update_task && self.cfg.autostart {
            match autostart::task_create(h, m) {
                Ok(()) => crate::log::write(&format!("计划任务已更新为 {:02}:{:02}", h, m)),
                Err(e) => crate::log::write(&format!("计划任务更新失败：{e}")),
            }
        }
        self.refresh_today();
        self.update_status();
        self.refresh_tray_tip();
    }

    pub fn tick(&mut self) {
        if self.busy {
            return;
        }
        let now = timeutil::now();
        let today = now.date.key();
        if self.last_day != Some(today) {
            self.last_day = Some(today);
            self.refresh_today();
        }
        if !self.running {
            return;
        }
        let target = (self.cfg.hour * 60 + self.cfg.minute) as i32;
        let cur = now.minutes();
        unsafe { self.tick_preview(now, target, cur, today) };
        if self.last_triggered == Some(today) {
            self.update_status();
            return;
        }
        if cur < target {
            self.update_status();
            return;
        }
        if cur - target > CATCHUP_MINUTES {
            // 错过太久（比如中午就关机了），当天不再打扰
            self.last_triggered = Some(today);
            crate::log::write(&format!("监控中跳过：已过设定时间 {} 分钟，超出补提醒窗口", cur - target));
            self.update_status();
            return;
        }
        if self.cfg.avoid_holidays && !holiday::is_workday(&now.date) {
            self.last_triggered = Some(today);
            crate::log::write(&format!("监控中跳过：{} 判定为「{}」", now.date.key(), holiday::describe(&now.date)));
            self.update_status();
            return;
        }
        self.last_triggered = Some(today);
        self.cfg.last_reminder = today;
        self.cfg.save();
        crate::log::write("触发霸屏提醒（常驻监控）");
        unsafe {
            self.restore_tray_icon();
            reminder::show(self.hwnd, self.dpi);
            self.update_status();
            self.refresh_tray_tip();
        }
    }

    /// 计划任务 / 第二个实例发来的「立刻判定是否提醒」。
    /// 不看 `running`：即使程序是被计划任务临时拉起、或用户手动停过监控，
    /// 只要今天该打卡且没提醒过、也没主动喊停，就必须弹。
    pub unsafe fn fire_now(&mut self) {
        let now = timeutil::now();
        let today = now.date.key();
        if self.cfg.avoid_holidays && !holiday::is_workday(&now.date) {
            crate::log::write(&format!(
                "兜底跳过：{} 判定为「{}」，不打扰",
                now.date.key(),
                holiday::describe(&now.date)
            ));
            return;
        }
        if self.cfg.last_reminder == today {
            crate::log::write("兜底跳过：今天已经提醒过");
            return;
        }
        if self.cfg.pause_date == today {
            crate::log::write("兜底跳过：用户今天手动停止过监控");
            return;
        }
        self.last_triggered = Some(today);
        self.cfg.last_reminder = today;
        self.cfg.save();
        crate::log::write("兜底触发霸屏提醒（计划任务 / 二次拉起）");
        self.restore_tray_icon();
        reminder::show(self.hwnd, self.dpi);
        self.update_status();
        self.refresh_tray_tip();
    }

    /// 16:54 的气泡预告 + 16:57 的托盘图标闪动（都是霸屏之前的铺垫）。
    unsafe fn tick_preview(&mut self, now: timeutil::LocalNow, target: i32, cur: i32, today: i64) {
        if !self.running {
            return;
        }
        let lead = target - BUBBLE_LEAD_MINUTES;
        if cur >= lead && cur < target && self.bubble_day != Some(today) {
            self.bubble_day = Some(today);
            let rest = (target - cur).max(1);
            let title = format!("打卡倒计时 {rest} 分钟");
            let text = format!(
                "还有 {} 分钟到 {:02}:{:02}，记得打卡。点这条打开面板。",
                rest, self.cfg.hour, self.cfg.minute
            );
            tray::balloon(self.hwnd, &title, &text);
            crate::log::write(&format!("已弹出 {rest} 分钟预告气泡"));
        }

        let flash_from = target - FLASH_LEAD_MINUTES;
        if cur >= flash_from && cur < target {
            let on = now.second % 2 == 0;
            if on != self.flash_on {
                self.flash_on = on;
                tray::set_icon(self.hwnd, if on { self.icon_alert } else { self.icon });
            }
        } else if self.flash_on {
            self.flash_on = false;
            tray::set_icon(self.hwnd, self.icon);
        }
    }

    /// 弹霸屏之前：把气泡收掉、图标恢复，别让通知中心留着旧提示。
    unsafe fn restore_tray_icon(&mut self) {
        tray::clear_balloon(self.hwnd);
        if self.flash_on {
            self.flash_on = false;
            tray::set_icon(self.hwnd, self.icon);
        }
    }

    pub unsafe fn show_reminder(&mut self) {
        self.restore_tray_icon();
        reminder::show(self.hwnd, self.dpi);
    }

    pub unsafe fn restore(&mut self) {
        // 面板每次被叫起来都重算「今日判定 + 底部提示」，提权重装任务后立刻能变回正常
        self.refresh_today();
        self.refresh_hint();
        ShowWindow(self.hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(self.hwnd);
    }

    pub unsafe fn hide_to_tray(&mut self) {
        if !self.running {
            self.busy = true;
            let r = message_box(
                self.hwnd,
                "当前【未开启监控】！\n\n隐藏后不会触发打卡提醒，是否仍要隐藏？",
                "警告",
                MB_YESNO | MB_ICONWARNING | MB_TOPMOST,
            );
            self.busy = false;
            if r != IDYES {
                return;
            }
        }
        self.add_tray();
        ShowWindow(self.hwnd, SW_HIDE);
    }

    pub unsafe fn toggle_autostart(&mut self) {
        // 任务里的 exe 路径过期（换过目录 / 改过名）：直接提权重装，不折腾开关
        if self.autostart_on && autostart::task_stale() {
            let verb = wide("runas");
            let file = wide(&autostart::exe_path());
            let params = wide("--install-task");
            let rc = ShellExecuteW(
                self.hwnd,
                verb.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                1,
            );
            if rc as isize <= 32 {
                message_box(
                    self.hwnd,
                    "提权被取消，计划任务仍然指向旧路径。\n\n下次打开面板再点一次这个按钮即可。",
                    "未修复",
                    MB_OK | MB_ICONWARNING | MB_TOPMOST,
                );
            } else {
                crate::log::write("计划任务路径过期，已请求提权重装（UAC）");
                message_box(
                    self.hwnd,
                    "已弹出 UAC 授权窗口：点「是」后计划任务会重建为当前路径。",
                    "修复计划任务",
                    MB_OK | MB_ICONINFORMATION | MB_TOPMOST,
                );
            }
            return;
        }
        if self.autostart_on {
            match autostart::disable_all() {
                Ok(note) => {
                    self.autostart_on = false;
                    self.task_on = false;
                    self.cfg.autostart = false;
                    self.cfg.save();
                    crate::log::write(&format!("自启关闭：{note}"));
                    self.refresh_autostart_label();
                    InvalidateRect(self.h_btn_auto, std::ptr::null(), 1);
                    self.update_status();
                    self.busy = true;
                    message_box(
                        self.hwnd,
                        &format!("{note}\n\n关闭后不再随开机启动，{:02}:{:02} 也没有兜底提醒了。", self.cfg.hour, self.cfg.minute),
                        "成功",
                        MB_OK | MB_ICONINFORMATION | MB_TOPMOST,
                    );
                    self.busy = false;
                }
                Err(e) => self.report_autostart_error(&e),
            }
            return;
        }

        if let Err(e) = autostart::enable() {
            self.report_autostart_error(&e);
            return;
        }
        // 注册表已经写好，这一步失败也不回退：先保证「登录自启」可用
        self.autostart_on = true;
        self.cfg.autostart = true;
        self.cfg.save();
        self.busy = true;
        match autostart::task_create(self.cfg.hour, self.cfg.minute) {
            Ok(()) => {
                self.task_on = true;
                crate::log::write(&format!("每日兜底任务创建成功 {:02}:{:02}", self.cfg.hour, self.cfg.minute));
                self.refresh_autostart_label();
                InvalidateRect(self.h_btn_auto, std::ptr::null(), 1);
                self.update_status();
                message_box(
                    self.hwnd,
                    &format!(
                        "已开启开机自启，并创建每日计划任务「ClockOutReminder_Daily」。\n\n即使程序没在运行，{:02}:{:02} 也会由系统任务拉起并弹提醒。",
                        self.cfg.hour, self.cfg.minute
                    ),
                    "成功",
                    MB_OK | MB_ICONINFORMATION | MB_TOPMOST,
                );
            }
            Err(e) => {
                self.task_on = false;
                crate::log::write(&format!("每日兜底任务创建失败：{e}"));
                self.refresh_autostart_label();
                InvalidateRect(self.h_btn_auto, std::ptr::null(), 1);
                let yes = message_box(
                    self.hwnd,
                    &format!(
                        "注册表自启已开启（登录时自动运行）。\n\n但创建「每日准点兜底任务」被系统拒绝：\n{e}\n\n本机是管理员账户但未提权，任务计划程序要求管理员授权。\n\n是否现在弹出 UAC 授权创建？（点「是」后请在系统弹窗里选「是」）"
                    ),
                    "需要管理员授权",
                    MB_YESNO | MB_ICONQUESTION | MB_TOPMOST,
                );
                if yes == IDYES {
                    let verb = wide("runas");
                    let file = wide(&autostart::exe_path());
                    let params = wide("--install-task");
                    ShellExecuteW(self.hwnd, verb.as_ptr(), file.as_ptr(), params.as_ptr(), std::ptr::null(), 1);
                    crate::log::write("已请求提权创建计划任务（UAC）");
                }
            }
        }
        self.busy = false;
    }

    unsafe fn report_autostart_error(&mut self, e: &str) {
        crate::log::write(&format!("自启操作失败：{e}"));
        self.busy = true;
        message_box(self.hwnd, &format!("操作失败：\n{e}"), "失败", MB_OK | MB_ICONERROR | MB_TOPMOST);
        self.busy = false;
    }

    pub unsafe fn on_close(&mut self) {
        self.busy = true;
        let r = message_box(
            self.hwnd,
            "想让程序去后台默默守护吗？\n\n[是] 隐藏到右下角托盘继续监控\n[否] 彻底退出程序\n[取消] 返回主界面\n\n注：只要自启是开启状态，彻底退出后每天到点仍会由系统计划任务拉起提醒。",
            "关闭提示",
            MB_YESNOCANCEL | MB_ICONQUESTION | MB_TOPMOST,
        );
        self.busy = false;
        match r {
            IDYES => self.hide_to_tray(),
            IDNO => self.quit(),
            _ => {}
        }
    }

    pub unsafe fn quit(&mut self) {
        DestroyWindow(self.hwnd);
    }

    pub unsafe fn on_destroy(&mut self) {
        KillTimer(self.hwnd, TIMER_TICK);
        if self.tray_added {
            tray::remove(self.hwnd);
            self.tray_added = false;
        }
        self.cfg.avoid_holidays = SendMessageW(self.h_check, BM_GETCHECK, 0, 0) == BST_CHECKED;
        self.cfg.save();
        if self.icon != 0 {
            DeleteObject(self.icon as HGDIOBJ);
            self.icon = 0;
        }
        if self.icon_alert != 0 {
            DeleteObject(self.icon_alert as HGDIOBJ);
            self.icon_alert = 0;
        }
        if self.brush_white != 0 {
            DeleteObject(self.brush_white as HGDIOBJ);
            self.brush_white = 0;
        }
        self.fonts.destroy();
        PostQuitMessage(0);
    }
}

/* --------------------------- 绘制 --------------------------- */

unsafe fn paint_page(hwnd: HWND, brush: HBRUSH) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    FillRect(hdc, &rc, brush);
    EndPaint(hwnd, &ps);
}

/// 圆角按钮绘制（主面板与霸屏窗口共用）。
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_round_button(
    hdc: HDC,
    rc: RECT,
    text: &str,
    bg: COLORREF,
    fg: COLORREF,
    font: HFONT,
    dpi: i32,
    page: HBRUSH,
    disabled: bool,
    pressed: bool,
    flat: bool,
) {
    FillRect(hdc, &rc, page);
    let (bg, fg) = if disabled {
        (hex("#e5e8e8"), hex("#95a5a6"))
    } else if pressed {
        (shade(bg, 0.88), fg)
    } else {
        (bg, fg)
    };

    if !flat {
        let brush = CreateSolidBrush(bg);
        let old_brush = SelectObject(hdc, brush);
        let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
        let r = scale(9, dpi);
        RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, r, r);
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(brush as HGDIOBJ);
    }

    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, fg);
    let old_font = SelectObject(hdc, font);
    let wtext = wide(text);
    let mut trc = rc;
    DrawTextW(hdc, wtext.as_ptr(), -1, &mut trc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(hdc, old_font);
}

pub unsafe fn draw_button(a: &App, d: &DRAWITEMSTRUCT) {
    let Some(spec) = a.buttons.iter().find(|b| b.id as u32 == d.CtlID) else {
        return;
    };
    let disabled = d.itemState & ODS_DISABLED != 0;
    let pressed = d.itemState & ODS_SELECTED != 0;
    let text = get_text(d.hwndItem);
    draw_round_button(
        d.hDC,
        d.rcItem,
        &text,
        spec.bg,
        spec.fg,
        spec.font,
        a.dpi,
        a.brush_white,
        disabled,
        pressed,
        false,
    );
}

/* --------------------------- 窗口过程 --------------------------- */

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            let p = state();
            if p.is_null() {
                return 0;
            }
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            FillRect(wp as HDC, &rc, (*p).brush_white);
            1
        }
        WM_PAINT => {
            let p = state();
            paint_page(hwnd, if p.is_null() { 0 } else { (*p).brush_white });
            0
        }
        WM_TIMER => {
            if !state().is_null() && wp == TIMER_TICK {
                app().tick();
            }
            0
        }
        WM_COMMAND => {
            if state().is_null() {
                return 0;
            }
            let a = app();
            let id = (wp & 0xFFFF) as i32;
            let code = ((wp >> 16) & 0xFFFF) as u32;
            match id {
                ID_BTN_START => a.toggle_monitoring(),
                ID_BTN_HIDE => a.hide_to_tray(),
                ID_BTN_TEST => a.show_reminder(),
                ID_BTN_EXIT | tray::MENU_EXIT => {
                    a.busy = true;
                    let r = message_box(
                        a.hwnd,
                        "确定要彻底退出吗？退出后将不再进行打卡强提醒。",
                        "确认退出",
                        MB_YESNO | MB_ICONQUESTION | MB_TOPMOST,
                    );
                    a.busy = false;
                    if r == IDYES {
                        a.quit();
                    }
                }
                ID_BTN_AUTO => a.toggle_autostart(),
                ID_BTN_CAL => calendar::open(a.hwnd, a.dpi),
                ID_CHECK => {
                    if code == 0 {
                        a.cfg.avoid_holidays = SendMessageW(a.h_check, BM_GETCHECK, 0, 0) == BST_CHECKED;
                        a.cfg.save();
                        a.refresh_today();
                    }
                }
                tray::MENU_SHOW => a.restore(),
                tray::MENU_TEST => a.show_reminder(),
                tray::MENU_AUTOSTART => a.toggle_autostart(),
                _ => {}
            }
            0
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let p = state();
            if p.is_null() {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            let a = &*p;
            let ctl = GetDlgCtrlID(lp as HWND);
            let hdc = wp as HDC;
            SetBkMode(hdc, TRANSPARENT);
            let color = if ctl == ID_STATUS {
                a.status_color
            } else if ctl == ID_TODAY {
                hex(C_GRAY_TEXT)
            } else if ctl == ID_HINT {
                hex("#95a5a6")
            } else {
                hex("#2c3e50")
            };
            SetTextColor(hdc, color);
            a.brush_white
        }
        WM_DRAWITEM => {
            let p = state();
            if p.is_null() {
                return 0;
            }
            draw_button(&*p, &*(lp as *const DRAWITEMSTRUCT));
            1
        }
        WM_CLOSE => {
            if !state().is_null() {
                app().on_close();
            }
            0
        }
        WM_TRAY => {
            if !state().is_null() {
                let a = app();
                // 点一下气泡正文 = 打开面板（气泡本身由系统自己消失）
                if lp as usize == NIN_BALLOONUSERCLICK {
                    a.restore();
                } else {
                    match lp as u32 {
                        WM_LBUTTONDBLCLK | WM_LBUTTONUP => a.restore(),
                        WM_RBUTTONUP => tray::show_menu(hwnd, a.running, a.autostart_on),
                        _ => {}
                    }
                }
            }
            0
        }
        WM_APP_CONFIRMED => {
            if !state().is_null() {
                app().refresh_hint();
            }
            0
        }
        WM_APP_CAL_SAVED => {
            if !state().is_null() {
                let a = app();
                a.refresh_today();
                a.update_status();
            }
            0
        }
        WM_APP_SHOW => {
            if !state().is_null() {
                app().restore();
            }
            0
        }
        WM_APP_FIRE => {
            if !state().is_null() {
                app().fire_now();
            }
            0
        }
        WM_DESTROY => {
            if !state().is_null() {
                app().on_destroy();
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
