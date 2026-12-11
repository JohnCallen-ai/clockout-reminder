//! 「校准放假安排」日历窗口：离线勾选，替代联网更新和手写配置文件。
//!
//! 每格一天，点一下在「上班 / 放假」之间切换。改过的日子存进
//! `%APPDATA%\ClockOutReminder\days.ini`，优先级高于内置国务院表。
//!
//! 每年 11 月国办发文后，打开这个窗口点几下就完事，不用重新编译。

use std::sync::atomic::{AtomicPtr, Ordering};

use crate::days;
use crate::holiday;
use crate::timeutil::{self, Date};
use crate::ui::{draw_round_button, C_BLUE, C_GRAY, C_GREEN_BTN, C_WHITE};
use crate::util::*;
use crate::win32::*;

pub const CLASS_CAL: &str = "ClockOutReminderCalendar";

struct L {
    prev_y: RECT,
    prev_m: RECT,
    next_m: RECT,
    next_y: RECT,
    title: RECT,
    head: RECT,
    grid: RECT,
    save: RECT,
    reset: RECT,
    cancel: RECT,
    hint: RECT,
    cell_w: i32,
    cell_h: i32,
}

fn layout(dpi: i32) -> L {
    let s = |v: i32| scale(v, dpi);
    let gx = s(16);
    let gy = s(76);
    let gw = s(528);
    let gh = s(324);
    L {
        prev_y: RECT::new(s(16), s(12), s(76), s(44)),
        prev_m: RECT::new(s(80), s(12), s(140), s(44)),
        next_m: RECT::new(s(420), s(12), s(480), s(44)),
        next_y: RECT::new(s(484), s(12), s(544), s(44)),
        title: RECT::new(s(140), s(12), s(420), s(44)),
        head: RECT::new(gx, s(48), gx + gw, s(72)),
        grid: RECT::new(gx, gy, gx + gw, gy + gh),
        save: RECT::new(s(16), s(412), s(180), s(450)),
        reset: RECT::new(s(190), s(412), s(330), s(450)),
        cancel: RECT::new(s(340), s(412), s(444), s(450)),
        hint: RECT::new(s(16), s(458), s(544), s(510)),
        cell_w: gw / 7,
        cell_h: gh / 6,
    }
}

pub struct Cal {
    hwnd: HWND,
    owner: HWND,
    dpi: i32,
    year: i32,
    month: u32,
    f_title: HFONT,
    f_cell: HFONT,
    f_small: HFONT,
    f_btn: HFONT,
    brush_white: HBRUSH,
}

static CUR: AtomicPtr<Cal> = AtomicPtr::new(std::ptr::null_mut());

fn cur<'a>() -> &'a mut Cal {
    unsafe { &mut *CUR.load(Ordering::Relaxed) }
}

fn is_open() -> bool {
    !CUR.load(Ordering::Relaxed).is_null()
}

pub unsafe fn open(owner: HWND, dpi: i32) {
    if is_open() {
        let c = cur();
        ShowWindow(c.hwnd, SW_SHOW);
        SetForegroundWindow(c.hwnd);
        return;
    }
    if !register_class() {
        return;
    }
    let mut rc = RECT::new(0, 0, scale(560, dpi), scale(520, dpi));
    let style = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    AdjustWindowRect(&mut rc, style, 0);
    let w = rc.width();
    let h = rc.height();
    let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
    let y = (GetSystemMetrics(SM_CYSCREEN) - h) / 2 - scale(20, dpi);

    let cls = wide(CLASS_CAL);
    let title = wide("校准放假安排（离线勾选）");
    let hwnd = CreateWindowExW(
        0,
        cls.as_ptr(),
        title.as_ptr(),
        style,
        x,
        y,
        w,
        h,
        owner,
        0,
        GetModuleHandleW(std::ptr::null()),
        std::ptr::null_mut(),
    );
    if hwnd == 0 {
        return;
    }

    let now = timeutil::now().date;
    let state = Box::new(Cal {
        hwnd,
        owner,
        dpi,
        year: now.y,
        month: now.m,
        f_title: make_font(13.0, true, dpi),
        f_cell: make_font(11.0, false, dpi),
        f_small: make_font(9.0, false, dpi),
        f_btn: make_font(10.5, true, dpi),
        brush_white: CreateSolidBrush(hex(C_WHITE)),
    });
    CUR.store(Box::into_raw(state), Ordering::Relaxed);

    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    UpdateWindow(hwnd);
}

unsafe fn register_class() -> bool {
    static REGISTERED: AtomicPtr<u8> = AtomicPtr::new(std::ptr::null_mut());
    if !REGISTERED.load(Ordering::Relaxed).is_null() {
        return true;
    }
    let cls = wide(CLASS_CAL);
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

fn cell_rect(l: &L, row: i32, col: i32) -> RECT {
    let x = l.grid.left + col * l.cell_w;
    let y = l.grid.top + row * l.cell_h;
    RECT::new(x, y, x + l.cell_w, y + l.cell_h)
}

fn first_row_offset(d: &Date) -> i32 {
    let first = Date { y: d.y, m: d.m, d: 1 };
    first.weekday() as i32
}

/// 画一个格子：底色 + 边框 + 日期数字。
unsafe fn paint_cell(hdc: HDC, cal: &Cal, rc: RECT, day: u32, date: &Date) {
    let ov = days::override_for(date);
    let work = ov.unwrap_or_else(|| holiday::builtin_workday(date));
    let today = {
        let n = timeutil::now().date;
        n.y == date.y && n.m == date.m && n.d == date.d
    };

    let bg = if ov.is_some() {
        hex("#fdf3e7")
    } else if work {
        hex("#ffffff")
    } else {
        hex("#ecf0f1")
    };
    let inner = RECT::new(rc.left + 2, rc.top + 2, rc.right - 2, rc.bottom - 2);
    let b = CreateSolidBrush(bg);
    FillRect(hdc, &inner, b);
    DeleteObject(b as HGDIOBJ);

    let border = if ov.is_some() {
        hex("#e67e22")
    } else if today {
        hex("#3498db")
    } else {
        hex("#d5dbdb")
    };
    let bb = CreateSolidBrush(border);
    FrameRect(hdc, &inner, bb);
    if ov.is_some() || today {
        let inner2 = RECT::new(inner.left + 1, inner.top + 1, inner.right - 1, inner.bottom - 1);
        FrameRect(hdc, &inner2, bb);
    }
    DeleteObject(bb as HGDIOBJ);

    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(
        hdc,
        if ov.is_some() {
            hex("#d35400")
        } else if work {
            hex("#2c3e50")
        } else {
            hex("#95a5a6")
        },
    );
    let old = SelectObject(hdc, cal.f_cell);
    let t = wide(&day.to_string());
    let mut trc = RECT::new(rc.left, rc.top + 14, rc.right, rc.bottom);
    DrawTextW(hdc, t.as_ptr(), -1, &mut trc, DT_CENTER | DT_SINGLELINE | DT_NOPREFIX);

    // 状态小字：上班 / 休
    let mark = if work { "班" } else { "休" };
    let tiny_font = cal.f_small;
    SelectObject(hdc, tiny_font);
    let t2 = wide(mark);
    let mut trc2 = RECT::new(rc.left, rc.top + 34, rc.right, rc.top + 52);
    DrawTextW(hdc, t2.as_ptr(), -1, &mut trc2, DT_CENTER | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(hdc, old);
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let cal = cur();
    let l = layout(cal.dpi);

    let mut full: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut full);
    FillRect(hdc, &full, cal.brush_white);
    SetBkMode(hdc, TRANSPARENT);

    // 标题
    let title = format!("{} 年 {} 月", cal.year, cal.month);
    SetTextColor(hdc, hex("#2c3e50"));
    let old = SelectObject(hdc, cal.f_title);
    let t = wide(&title);
    let mut trc = l.title;
    DrawTextW(hdc, t.as_ptr(), -1, &mut trc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);

    // 星期表头
    SelectObject(hdc, cal.f_small);
    SetTextColor(hdc, hex("#7f8c8d"));
    let heads = ["日", "一", "二", "三", "四", "五", "六"];
    for (i, h) in heads.iter().enumerate() {
        let x = l.grid.left + i as i32 * l.cell_w;
        let mut r = RECT::new(x, l.head.top, x + l.cell_w, l.head.bottom);
        let w = wide(h);
        DrawTextW(hdc, w.as_ptr(), -1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    }
    SelectObject(hdc, old);

    // 日期格
    let dim = timeutil::days_in_month(cal.year, cal.month);
    let first = first_row_offset(&Date { y: cal.year, m: cal.month, d: 1 });
    for idx in 0..42 {
        let day = idx - first + 1;
        if day < 1 || day > dim as i32 {
            continue;
        }
        let row = idx / 7;
        let col = idx % 7;
        let rc = cell_rect(&l, row, col);
        let date = Date { y: cal.year, m: cal.month, d: day as u32 };
        paint_cell(hdc, cal, rc, day as u32, &date);
    }

    // 按钮
    draw_round_button(hdc, l.save, "保存并关闭", hex(C_GREEN_BTN), hex(C_WHITE), cal.f_btn, cal.dpi, cal.brush_white, false, false, false);
    draw_round_button(hdc, l.reset, "恢复本年默认", hex(C_GRAY), hex("#7f8c8d"), cal.f_btn, cal.dpi, cal.brush_white, false, false, false);
    draw_round_button(hdc, l.cancel, "取消", hex(C_BLUE), hex(C_WHITE), cal.f_btn, cal.dpi, cal.brush_white, false, false, false);
    draw_round_button(hdc, l.prev_y, "« 年", hex("#ffffff"), hex("#2c3e50"), cal.f_small, cal.dpi, cal.brush_white, false, false, true);
    draw_round_button(hdc, l.prev_m, "‹ 月", hex("#ffffff"), hex("#2c3e50"), cal.f_small, cal.dpi, cal.brush_white, false, false, true);
    draw_round_button(hdc, l.next_m, "月 ›", hex("#ffffff"), hex("#2c3e50"), cal.f_small, cal.dpi, cal.brush_white, false, false, true);
    draw_round_button(hdc, l.next_y, "年 »", hex("#ffffff"), hex("#2c3e50"), cal.f_small, cal.dpi, cal.brush_white, false, false, true);

    // 说明
    SetTextColor(hdc, hex("#7f8c8d"));
    let old2 = SelectObject(hdc, cal.f_small);
    let hint = format!(
        "点某一天切换「上班 ⇄ 放假」；橙色边框 = 手动改过，蓝框 = 今天。\n本年手动改动 {} 天 · 本月 {} 天。改完点「保存并关闭」，下次判断立即生效。",
        days::count_in_year(cal.year),
        days::count_in_month(cal.year, cal.month)
    );
    let t3 = wide(&hint);
    let mut trc3 = l.hint;
    DrawTextW(hdc, t3.as_ptr(), -1, &mut trc3, DT_LEFT | DT_WORDBREAK | DT_NOPREFIX);
    SelectObject(hdc, old2);

    EndPaint(hwnd, &ps);
}

fn in_rect(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

unsafe fn toggle_at(cal: &mut Cal, l: &L, x: i32, y: i32) {
    if !in_rect(&l.grid, x, y) {
        return;
    }
    let col = (x - l.grid.left) / l.cell_w;
    let row = (y - l.grid.top) / l.cell_h;
    let dim = timeutil::days_in_month(cal.year, cal.month) as i32;
    let first = first_row_offset(&Date { y: cal.year, m: cal.month, d: 1 });
    let day = row * 7 + col - first + 1;
    if day < 1 || day > dim {
        return;
    }
    let date = Date { y: cal.year, m: cal.month, d: day as u32 };
    let default = holiday::builtin_workday(&date);
    let now = days::override_for(&date).unwrap_or(default);
    let next = !now;
    if next == default {
        days::set(&date, None);
    } else {
        days::set(&date, Some(next));
    }
    InvalidateRect(cal.hwnd, std::ptr::null(), 1);
}

unsafe fn shift_month(cal: &mut Cal, delta: i32) {
    let mut m = cal.month as i32 + delta;
    let mut y = cal.year;
    while m < 1 {
        m += 12;
        y -= 1;
    }
    while m > 12 {
        m -= 12;
        y += 1;
    }
    if !(2000..=2099).contains(&y) {
        return;
    }
    cal.month = m as u32;
    cal.year = y;
    InvalidateRect(cal.hwnd, std::ptr::null(), 1);
}

unsafe fn destroy() {
    let ptr = CUR.swap(std::ptr::null_mut(), Ordering::Relaxed);
    if ptr.is_null() {
        return;
    }
    let c = Box::from_raw(ptr);
    DeleteObject(c.f_title as HGDIOBJ);
    DeleteObject(c.f_cell as HGDIOBJ);
    DeleteObject(c.f_small as HGDIOBJ);
    DeleteObject(c.f_btn as HGDIOBJ);
    DeleteObject(c.brush_white as HGDIOBJ);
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
        WM_LBUTTONDOWN => {
            if !is_open() {
                return 0;
            }
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            let cal = cur();
            let l = layout(cal.dpi);
            if in_rect(&l.prev_y, x, y) {
                cal.year -= 1;
                if cal.year < 2000 {
                    cal.year = 2000;
                }
                InvalidateRect(hwnd, std::ptr::null(), 1);
            } else if in_rect(&l.next_y, x, y) {
                cal.year += 1;
                if cal.year > 2099 {
                    cal.year = 2099;
                }
                InvalidateRect(hwnd, std::ptr::null(), 1);
            } else if in_rect(&l.prev_m, x, y) {
                shift_month(cal, -1);
            } else if in_rect(&l.next_m, x, y) {
                shift_month(cal, 1);
            } else if in_rect(&l.save, x, y) {
                days::save();
                crate::log::write(&format!(
                    "年度安排已校准（{} 年共 {} 天手动改动）",
                    cal.year,
                    days::count_in_year(cal.year)
                ));
                PostMessageW(cal.owner, crate::ui::WM_APP_CAL_SAVED, 0, 0);
                DestroyWindow(hwnd);
            } else if in_rect(&l.reset, x, y) {
                days::clear_year(cal.year);
                days::save();
                crate::log::write(&format!("已把 {} 年的手动改动恢复成国务院表", cal.year));
                InvalidateRect(hwnd, std::ptr::null(), 1);
            } else if in_rect(&l.cancel, x, y) {
                days::init();
                DestroyWindow(hwnd);
            } else {
                toggle_at(cal, &l, x, y);
            }
            0
        }
        WM_KEYDOWN => {
            if wp == VK_ESCAPE {
                if is_open() {
                    days::init();
                }
                DestroyWindow(hwnd);
            }
            0
        }
        WM_CLOSE => {
            if is_open() {
                days::init();
            }
            DestroyWindow(hwnd);
            0
        }
        WM_NCDESTROY => {
            destroy();
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
