//! 系统托盘图标与右键菜单（Shell_NotifyIcon，Windows 2000+ 就有）。

use std::ffi::c_void;

use crate::util::wide;
use crate::win32::*;

pub const MENU_SHOW: i32 = 5001;
pub const MENU_TEST: i32 = 5002;
pub const MENU_AUTOSTART: i32 = 5003;
pub const MENU_EXIT: i32 = 5004;

const TRAY_ID: u32 = 1;

fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let len2 = vx * vx + vy * vy;
    let t = if len2 <= 0.0 { 0.0 } else { ((wx * vx + wy * vy) / len2).clamp(0.0, 1.0) };
    let dx = wx - vx * t;
    let dy = wy - vy * t;
    (dx * dx + dy * dy).sqrt()
}

/// 画一个「红底白色对勾」的图标（不依赖任何图标文件，避免打包资源出错）。
fn icon_pixels(size: i32) -> Vec<u32> {
    let n = size as f32;
    let c = n / 2.0;
    let r = c - n * 0.02;
    let red: u32 = 0xFF_E7_4C_3C; // A R G B
    let mut px = vec![0u32; (size * size) as usize];

    let thick = (n * 0.12).max(1.6) / 2.0;
    let pts = [(0.24 * n, 0.52 * n), (0.43 * n, 0.71 * n), (0.77 * n, 0.31 * n)];

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = fx - c;
            let dy = fy - c;
            let idx = (y * size + x) as usize;
            if dx * dx + dy * dy > r * r {
                continue;
            }
            px[idx] = red;
            let d1 = dist_to_segment(fx, fy, pts[0].0, pts[0].1, pts[1].0, pts[1].1);
            let d2 = dist_to_segment(fx, fy, pts[1].0, pts[1].1, pts[2].0, pts[2].1);
            // 稍微柔化边缘，缩小到 16px 时也不至于太硬
            let d = d1.min(d2);
            if d <= thick {
                px[idx] = 0xFFFF_FFFF;
            } else if d <= thick + 0.8 {
                px[idx] = 0xFF_E7_4C_3C;
            }
        }
    }
    px
}

pub unsafe fn make_icon(_dpi: i32) -> HICON {
    let size = 32;
    let px = icon_pixels(size);
    icon_from_pixels(&px, size)
}

fn base_data(hwnd: HWND, icon: HICON) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = TRAY_ID;
    d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    d.uCallbackMessage = crate::ui::WM_TRAY;
    d.hIcon = icon;
    d
}

fn put_tip(d: &mut NOTIFYICONDATAW, tip: &str) {
    let w: Vec<u16> = tip.encode_utf16().take(127).collect();
    for (i, c) in w.iter().enumerate() {
        d.szTip[i] = *c;
    }
    d.szTip[w.len()] = 0;
}

fn put_str(dst: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    for (i, c) in w.iter().enumerate() {
        dst[i] = *c;
    }
    dst[w.len()] = 0;
}

/// 弹一条托盘气泡（提前 N 分钟的预告）。不发声，所以带 NIIF_NOSOUND。
/// 注意：Win10/11 的「专注助手」会把气泡吞掉，所以这只是预告，
/// 真正保证不漏卡的是 16:59 的全屏霸屏。
pub unsafe fn balloon(hwnd: HWND, title: &str, text: &str) {
    let mut d = base_data(hwnd, 0);
    d.uFlags = NIF_INFO;
    d.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND;
    d.uTimeoutOrVersion = 10_000;
    put_str(&mut d.szInfoTitle, title);
    put_str(&mut d.szInfo, text);
    Shell_NotifyIconW(NIM_MODIFY, &mut d);
}

/// 把气泡收掉（弹霸屏前、以及下次弹之前都清一下，
/// 免得 Win10 通知中心里堆一串过期的「还有 5 分钟」）。
pub unsafe fn clear_balloon(hwnd: HWND) {
    let mut d = base_data(hwnd, 0);
    d.uFlags = NIF_INFO;
    d.dwInfoFlags = NIIF_NONE;
    d.szInfo[0] = 0;
    d.szInfoTitle[0] = 0;
    Shell_NotifyIconW(NIM_MODIFY, &mut d);
}

/// 只换图标（16:57 闪烁、弹完恢复）。
pub unsafe fn set_icon(hwnd: HWND, icon: HICON) {
    if icon == 0 {
        return;
    }
    let mut d = base_data(hwnd, icon);
    d.uFlags = NIF_ICON;
    Shell_NotifyIconW(NIM_MODIFY, &mut d);
}

/// 报警图标：红底 + 白色感叹号，用于 16:57 的「闪一下」。
pub unsafe fn make_icon_alert(_dpi: i32) -> HICON {
    let size = 32;
    let n = size as f32;
    let c = n / 2.0;
    let r = c - n * 0.02;
    let red: u32 = 0xFF_FF_3B_2F;
    let white: u32 = 0xFFFF_FFFF;
    let mut px = vec![0u32; (size * size) as usize];
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = fx - c;
            let dy = fy - c;
            if dx * dx + dy * dy > r * r {
                continue;
            }
            let idx = (y * size + x) as usize;
            px[idx] = red;
            // 感叹号的竖杠
            let bar = fx >= c - n * 0.055 && fx <= c + n * 0.055 && fy >= n * 0.22 && fy <= n * 0.60;
            // 下面那个点
            let ddx = fx - c;
            let ddy = fy - n * 0.73;
            let dot = ddx * ddx + ddy * ddy <= (n * 0.06) * (n * 0.06);
            if bar || dot {
                px[idx] = white;
            }
        }
    }
    icon_from_pixels(&px, size)
}

/// 把 32 位像素做成 HICON（托盘图标、报警图标共用）。
unsafe fn icon_from_pixels(px: &[u32], size: i32) -> HICON {
    let bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: (size * size * 4) as u32,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [0],
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let hbm = CreateDIBSection(0, &bi, DIB_RGB_COLORS, &mut bits, 0, 0);
    if hbm == 0 || bits.is_null() {
        return 0;
    }
    std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
    let mask = CreateBitmap(size, size, 1, 1, std::ptr::null());
    let mut ii = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: hbm };
    let icon = CreateIconIndirect(&mut ii);
    DeleteObject(hbm as HGDIOBJ);
    DeleteObject(mask as HGDIOBJ);
    icon
}

pub unsafe fn add(hwnd: HWND, icon: HICON, tip: &str) -> bool {
    let mut d = base_data(hwnd, icon);
    put_tip(&mut d, tip);
    Shell_NotifyIconW(NIM_ADD, &mut d) != 0
}

pub unsafe fn set_tip(hwnd: HWND, tip: &str) {
    let mut d = base_data(hwnd, 0);
    d.uFlags = NIF_TIP;
    put_tip(&mut d, tip);
    Shell_NotifyIconW(NIM_MODIFY, &mut d);
}

pub unsafe fn remove(hwnd: HWND) {
    let mut d = base_data(hwnd, 0);
    d.uFlags = 0;
    Shell_NotifyIconW(NIM_DELETE, &mut d);
}

pub unsafe fn show_menu(hwnd: HWND, running: bool, autostart: bool) {
    SetForegroundWindow(hwnd);
    let mut pt: POINT = std::mem::zeroed();
    GetCursorPos(&mut pt);
    let menu = CreatePopupMenu();
    if menu == 0 {
        return;
    }
    let status = if running {
        "监控中（点击打开面板）"
    } else {
        "未开启监控（点击打开面板）"
    };
    let mi = wide(status);
    AppendMenuW(menu, MF_STRING, MENU_SHOW as usize, mi.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    let m2 = wide("立即测试霸屏");
    AppendMenuW(menu, MF_STRING, MENU_TEST as usize, m2.as_ptr());
    let auto_text = if autostart { "关闭开机自启" } else { "开启开机自启" };
    let m3 = wide(auto_text);
    AppendMenuW(menu, MF_STRING, MENU_AUTOSTART as usize, m3.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    let m4 = wide("彻底退出");
    AppendMenuW(menu, MF_STRING, MENU_EXIT as usize, m4.as_ptr());

    TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
        pt.x,
        pt.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    DestroyMenu(menu);
    // 菜单消失所必需的收尾（否则点空白处菜单不关）
    PostMessageW(hwnd, WM_NULL, 0, 0);
}
