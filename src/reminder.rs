//! 霸屏提醒窗口：全屏置顶 + 本地生成二维码 + 必须勾选承诺才能关。

use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};

use crate::qr;
use crate::ui::{draw_round_button, C_BLUE, C_GREEN_BTN, C_RED, C_WHITE};
use crate::util::*;
use crate::win32::*;

pub const CLASS_FULL: &str = "ClockOutReminderFullscreen";

const ID_CHK: i32 = 2001;
const ID_BTN_CLOSE: i32 = 2002;
const ID_BTN_OPEN: i32 = 2003;

/// 抢前台的定时器：每 500ms 检查一次，连续 12 次（约 6 秒）。
const TIMER_FG: usize = 7;
const FG_TRIES: i32 = 12;

const DINGTALK_SCHEME: &str = "dingtalk://dingtalkclient/page/link?url=https://attend.dingtalk.com/attend/index.html";

struct Reminder {
    hwnd: HWND,
    owner: HWND,
    dpi: i32,
    /// 还剩几次抢前台的机会
    fg_left: i32,
    h_check: HWND,
    h_btn_close: HWND,
    h_btn_open: HWND,
    qr: Option<qr::Bitmap>,
    f_big: HFONT,
    f_sub: HFONT,
    f_promise: HFONT,
    f_btn: HFONT,
    brush_white: HBRUSH,
    title: RECT,
    qr_rect: RECT,
    instr: RECT,
    link: RECT,
    chk: RECT,
    btn: RECT,
}

static CUR: AtomicPtr<Reminder> = AtomicPtr::new(std::ptr::null_mut());

fn cur<'a>() -> &'a mut Reminder {
    unsafe { &mut *CUR.load(Ordering::Relaxed) }
}

fn is_open() -> bool {
    !CUR.load(Ordering::Relaxed).is_null()
}

/// 打开霸屏窗口；已经开着就只把它顶到最前面。
pub unsafe fn show(parent: HWND, dpi: i32) {
    if is_open() {
        let r = cur();
        ShowWindow(r.hwnd, SW_SHOW);
        SetWindowPos(r.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
        SetForegroundWindow(r.hwnd);
        return;
    }
    if !register_class() {
        return;
    }

    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);

    let s = |v: i32| scale(v, dpi);
    let gap1 = s(8);
    let gap2 = s(10);
    let gap3 = s(4);
    let gap4 = s(10);
    let gap5 = s(12);
    let title_h = s(170);
    let instr_h = s(60);
    let link_h = s(32);
    let chk_h = s(40);
    let btn_h = s(58);
    let fixed_h = title_h + instr_h + link_h + chk_h + btn_h + gap1 + gap2 + gap3 + gap4 + gap5;
    let qr_size = (sh - s(40) - fixed_h).clamp(s(150), s(380));
    let total = fixed_h + qr_size;
    let mut y = ((sh - total) / 2).max(s(10));
    let margin = s(40).min(sw / 6);

    let title = RECT::new(0, y, sw, y + title_h);
    y += title_h + gap1;
    let qr_rect = RECT::new((sw - qr_size) / 2, y, (sw + qr_size) / 2, y + qr_size);
    y += qr_size + gap2;
    let instr = RECT::new(margin, y, sw - margin, y + instr_h);
    y += instr_h + gap3;
    let link_w = s(560);
    let link = RECT::new((sw - link_w) / 2, y, (sw + link_w) / 2, y + link_h);
    y += link_h + gap4;
    let chk_w = s(320);
    let chk = RECT::new((sw - chk_w) / 2, y, (sw + chk_w) / 2, y + chk_h);
    y += chk_h + gap5;
    let btn_w = s(380);
    let btn = RECT::new((sw - btn_w) / 2, y, (sw + btn_w) / 2, y + btn_h);

    let cls = wide(CLASS_FULL);
    let caption = wide("下班打卡强提醒");
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        cls.as_ptr(),
        caption.as_ptr(),
        WS_POPUP | WS_CLIPCHILDREN,
        0,
        0,
        sw,
        sh,
        0,
        0,
        GetModuleHandleW(std::ptr::null()),
        std::ptr::null_mut(),
    );
    if hwnd == 0 {
        return;
    }

    let f_big = make_font(46.0, true, dpi);
    let f_sub = make_font(13.0, true, dpi);
    let f_promise = make_font(17.0, false, dpi);
    let f_btn = make_font(15.0, true, dpi);
    let brush_white = CreateSolidBrush(hex(C_WHITE));

    let qr_bitmap = qr::render(DINGTALK_SCHEME, qr_size as u32);

    let state = Box::new(Reminder {
        hwnd,
        owner: parent,
        dpi,
        fg_left: FG_TRIES,
        h_check: 0,
        h_btn_close: 0,
        h_btn_open: 0,
        qr: qr_bitmap,
        f_big,
        f_sub,
        f_promise,
        f_btn,
        brush_white,
        title,
        qr_rect,
        instr,
        link,
        chk,
        btn,
    });
    let ptr = Box::into_raw(state);
    CUR.store(ptr, Ordering::Relaxed);
    let r = &mut *ptr;

    let (x, y, w, h) = crate::ui::r4(&r.chk);
    r.h_check = create_child(
        hwnd,
        "BUTTON",
        " 我发誓我已经打卡成功了",
        BS_AUTOCHECKBOX | WS_TABSTOP,
        0,
        ID_CHK,
        x,
        y,
        w,
        h,
        f_promise,
    );
    let (x, y, w, h) = crate::ui::r4(&r.btn);
    r.h_btn_close = create_child(
        hwnd,
        "BUTTON",
        "解除霸屏，下班！",
        BS_OWNERDRAW | WS_TABSTOP,
        0,
        ID_BTN_CLOSE,
        x,
        y,
        w,
        h,
        f_btn,
    );
    EnableWindow(r.h_btn_close, 0);

    let (x, y, w, h) = crate::ui::r4(&r.link);
    r.h_btn_open = create_child(
        hwnd,
        "BUTTON",
        "手机不在身边？点这里在电脑上直接拉起钉钉",
        BS_OWNERDRAW | WS_TABSTOP,
        0,
        ID_BTN_OPEN,
        x,
        y,
        w,
        h,
        f_sub,
    );

    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);
    SetFocus(hwnd);

    // 先把 16:54 那条气泡收掉，别让 Win10 通知中心里留着过期提示
    crate::tray::clear_balloon(parent);

    // 不管前台是全屏文档、F11 浏览器还是 PPT 演示，都要真的顶到最前；
    // 抢不到就隔 500ms 再抢，共 6 秒。
    force_foreground(hwnd);
    SetTimer(hwnd, TIMER_FG, 500, std::ptr::null());
}

/// 三层抢前台（全部是 Win2000 起就有的老 API）：
///   1. SPI_SETFOREGROUNDLOCKTIMEOUT 临时置 0，绕开「前台锁」；
///   2. AttachThreadInput 挂到当前前台线程上再 SetForegroundWindow；
///   3. 重新声明 HWND_TOPMOST。
/// 锁屏状态（安全桌面）盖不上去，这是系统行为。
unsafe fn force_foreground(hwnd: HWND) -> bool {
    let mut old: u32 = 0;
    SystemParametersInfoW(
        SPI_GETFOREGROUNDLOCKTIMEOUT,
        0,
        &mut old as *mut u32 as *mut std::ffi::c_void,
        0,
    );
    SystemParametersInfoW(
        SPI_SETFOREGROUNDLOCKTIMEOUT,
        0,
        old as usize as *mut std::ffi::c_void,
        0,
    );

    let fg = GetForegroundWindow();
    let mut ok = fg == hwnd;
    if fg != 0 && fg != hwnd {
        let fg_tid = GetWindowThreadProcessId(fg, std::ptr::null_mut());
        let my_tid = GetCurrentThreadId();
        let attached = fg_tid != 0 && fg_tid != my_tid && AttachThreadInput(my_tid, fg_tid, 1) != 0;
        ok = SetForegroundWindow(hwnd) != 0;
        if attached {
            AttachThreadInput(my_tid, fg_tid, 0);
        }
    }
    SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
    );
    if !ok {
        ok = SetForegroundWindow(hwnd) != 0;
    }
    SystemParametersInfoW(
        SPI_SETFOREGROUNDLOCKTIMEOUT,
        old,
        old as usize as *mut std::ffi::c_void,
        0,
    );
    ok
}

/// 记录「用户确认已打卡」的时间，面板上会显示，事后能核对。
unsafe fn write_confirm(owner: HWND) {
    let n = crate::timeutil::now();
    let text = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        n.date.y, n.date.m, n.date.d, n.hour, n.minute
    );
    let dir = crate::config::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("last_confirm.txt"), &text);
    crate::log::write(&format!("用户勾选承诺并关闭霸屏：确认打卡 {text}"));
    if owner != 0 {
        PostMessageW(owner, crate::ui::WM_APP_CONFIRMED, 0, 0);
    }
}

unsafe fn register_class() -> bool {
    static REGISTERED: AtomicPtr<u8> = AtomicPtr::new(std::ptr::null_mut());
    if !REGISTERED.load(Ordering::Relaxed).is_null() {
        return true;
    }
    let cls = wide(CLASS_FULL);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: GetModuleHandleW(std::ptr::null()),
        hIcon: 0,
        hCursor: LoadCursorW(0, IDC_ARROW),
        hbrBackground: 0,
        lpszMenuName: std::ptr::null(),
        lpszClassName: cls.as_ptr(),
        hIconSm: 0,
    };
    if RegisterClassExW(&wc) == 0 {
        return false;
    }
    REGISTERED.store(1 as *mut u8, Ordering::Relaxed);
    true
}

unsafe fn open_dingtalk(hwnd: HWND) {
    let op = wide("open");
    let target = wide(DINGTALK_SCHEME);
    let rc = ShellExecuteW(hwnd, op.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    if rc <= 32 {
        message_box(
            hwnd,
            "没能拉起钉钉：本机可能没有安装钉钉客户端。\n\n请直接用手机相机扫描屏幕上的二维码。",
            "无法打开钉钉",
            MB_OK | MB_ICONWARNING | MB_TOPMOST,
        );
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let r = cur();

    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    FillRect(hdc, &rc, r.brush_white);

    // 标题
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, hex(C_RED));
    let old = SelectObject(hdc, r.f_big);
    let t = wide("下班啦！\n请立即打卡！");
    let mut trc = r.title;
    DrawTextW(hdc, t.as_ptr(), -1, &mut trc, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);

    // 二维码
    if let Some(bm) = &r.qr {
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: bm.w as i32,
                biHeight: -(bm.h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: bm.w * bm.h * 4,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [0],
        };
        SetStretchBltMode(hdc, COLORONCOLOR);
        StretchDIBits(
            hdc,
            r.qr_rect.left,
            r.qr_rect.top,
            r.qr_rect.width(),
            r.qr_rect.height(),
            0,
            0,
            bm.w as i32,
            bm.h as i32,
            bm.pixels.as_ptr() as *const c_void,
            &bi,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    } else {
        SetTextColor(hdc, hex(C_RED));
        let old2 = SelectObject(hdc, r.f_sub);
        let t = wide("二维码生成失败，请直接用手机打开钉钉打卡。");
        let mut trc = r.qr_rect;
        DrawTextW(hdc, t.as_ptr(), -1, &mut trc, DT_CENTER | DT_VCENTER | DT_WORDBREAK | DT_NOPREFIX);
        SelectObject(hdc, old2);
    }

    // 操作提示
    SelectObject(hdc, r.f_sub);
    SetTextColor(hdc, hex("#2980b9"));
    let t = wide("↓ 用手机系统自带的【相机】对准上方二维码 ↓\n屏幕出现「在“钉钉”中打开」时，点一下就能拉起考勤");
    let mut trc = r.instr;
    DrawTextW(hdc, t.as_ptr(), -1, &mut trc, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
    SelectObject(hdc, old);

    EndPaint(hwnd, &ps);
}

unsafe fn draw_item(d: &DRAWITEMSTRUCT) {
    let r = cur();
    let disabled = d.itemState & ODS_DISABLED != 0;
    let pressed = d.itemState & ODS_SELECTED != 0;
    let text = get_text(d.hwndItem);
    if d.CtlID == ID_BTN_CLOSE as u32 {
        draw_round_button(
            d.hDC,
            d.rcItem,
            &text,
            hex(C_GREEN_BTN),
            hex(C_WHITE),
            r.f_btn,
            r.dpi,
            r.brush_white,
            disabled,
            pressed,
            false,
        );
    } else {
        draw_round_button(
            d.hDC,
            d.rcItem,
            &text,
            hex(C_WHITE),
            hex(C_BLUE),
            r.f_sub,
            r.dpi,
            r.brush_white,
            disabled,
            pressed,
            true,
        );
    }
}

unsafe fn destroy() {
    let ptr = CUR.swap(std::ptr::null_mut(), Ordering::Relaxed);
    if ptr.is_null() {
        return;
    }
    let r = Box::from_raw(ptr);
    KillTimer(r.hwnd, TIMER_FG);
    DeleteObject(r.f_big as HGDIOBJ);
    DeleteObject(r.f_sub as HGDIOBJ);
    DeleteObject(r.f_promise as HGDIOBJ);
    DeleteObject(r.f_btn as HGDIOBJ);
    DeleteObject(r.brush_white as HGDIOBJ);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            if is_open() {
                let mut rc: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut rc);
                FillRect(wp as HDC, &rc, cur().brush_white);
            }
            1
        }
        WM_PAINT => {
            if is_open() {
                paint(hwnd);
            } else {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                BeginPaint(hwnd, &mut ps);
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_DRAWITEM => {
            if is_open() {
                draw_item(&*(lp as *const DRAWITEMSTRUCT));
            }
            1
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            if is_open() {
                SetBkMode(wp as HDC, TRANSPARENT);
                SetTextColor(wp as HDC, hex("#2c3e50"));
                return cur().brush_white;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_TIMER => {
            if wp == TIMER_FG && is_open() {
                let r = cur();
                if GetForegroundWindow() == r.hwnd {
                    KillTimer(hwnd, TIMER_FG);
                } else {
                    force_foreground(r.hwnd);
                    r.fg_left -= 1;
                    if r.fg_left <= 0 {
                        KillTimer(hwnd, TIMER_FG);
                        // 6 秒还抢不到前台（例如独占全屏的游戏），退化为闪任务栏
                        let fi = FLASHWINFO {
                            cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
                            hwnd,
                            dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG,
                            uCount: 12,
                            dwTimeout: 0,
                        };
                        FlashWindowEx(&fi);
                        crate::log::write("警告：霸屏窗口 6 秒内未能抢到前台，已改为闪烁任务栏");
                    }
                }
            }
            0
        }
        WM_COMMAND => {
            if !is_open() {
                return 0;
            }
            let id = (wp & 0xFFFF) as i32;
            let code = ((wp >> 16) & 0xFFFF) as u32;
            let r = cur();
            match id {
                ID_CHK => {
                    if code == 0 {
                        let checked = SendMessageW(r.h_check, BM_GETCHECK, 0, 0) == BST_CHECKED;
                        EnableWindow(r.h_btn_close, checked as BOOL);
                        InvalidateRect(r.h_btn_close, std::ptr::null(), 1);
                    }
                }
                ID_BTN_CLOSE => {
                    if code == 0 && SendMessageW(r.h_check, BM_GETCHECK, 0, 0) == BST_CHECKED {
                        write_confirm(r.owner);
                        DestroyWindow(hwnd);
                    }
                }
                ID_BTN_OPEN => {
                    if code == 0 {
                        open_dingtalk(hwnd);
                    }
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => 0, // 不许关（Alt+F4 无效）
        WM_KEYDOWN => {
            if wp == VK_ESCAPE {
                return 0; // ESC 也无效
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_NCDESTROY => {
            destroy();
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
