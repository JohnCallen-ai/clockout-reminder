//! 通用小工具：宽字符串、颜色、DPI 缩放、字体应用。

use crate::win32::*;
use std::ffi::c_void;

/// 转成以 0 结尾的 UTF-16（Windows 上所有 W 系列 API 都用这个）。
pub fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

pub fn set_text(hwnd: HWND, s: &str) {
    let w = wide(s);
    unsafe {
        SetWindowTextW(hwnd, w.as_ptr());
    }
}

pub fn get_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

/// COLORREF 是 0x00BBGGRR，和 RGB() 宏一致。
pub const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    (r & 0xFF) | ((g & 0xFF) << 8) | ((b & 0xFF) << 16)
}

/// 解析 "#RRGGBB"（界面里所有配色都直接写网页色号，便于对照原版）。
pub fn hex(code: &str) -> COLORREF {
    let s = code.trim_start_matches('#');
    let v = u32::from_str_radix(s, 16).unwrap_or(0);
    rgb((v >> 16) & 0xFF, (v >> 8) & 0xFF, v & 0xFF)
}

/// 按比例提亮/压暗，用于按钮按下态。
pub fn shade(c: COLORREF, factor: f32) -> COLORREF {
    let r = ((c & 0xFF) as f32 * factor).min(255.0) as u32;
    let g = (((c >> 8) & 0xFF) as f32 * factor).min(255.0) as u32;
    let b = (((c >> 16) & 0xFF) as f32 * factor).min(255.0) as u32;
    rgb(r, g, b)
}

/// 屏幕 DPI。GetDeviceCaps 从 Win2000 就有，不需要 Per-Monitor DPI 新 API。
pub fn screen_dpi() -> i32 {
    unsafe {
        let dc = GetDC(0);
        if dc == 0 {
            return 96;
        }
        let dpi = GetDeviceCaps(dc, LOGPIXELSX);
        ReleaseDC(0, dc);
        if dpi <= 0 {
            96
        } else {
            dpi
        }
    }
}

/// 96 DPI 设计稿尺寸 -> 当前 DPI 实际像素。
pub fn scale(v: i32, dpi: i32) -> i32 {
    ((v as f32) * (dpi as f32) / 96.0).round() as i32
}

pub fn font_height(pt: f32, dpi: i32) -> i32 {
    -((pt * dpi as f32 / 72.0).round() as i32)
}

/// 中文字体候选：Win7/Win10 上第一个必然命中「微软雅黑」，
/// 没装中文语言包的英文系统则逐级退到宋体/黑体，避免出现「豆腐块」。
const FACE_CANDIDATES: &[&str] = &[
    "Microsoft YaHei UI",
    "Microsoft YaHei",
    "微软雅黑",
    "SimHei",
    "黑体",
    "SimSun",
    "宋体",
    "Noto Sans CJK SC",
    "WenQuanYi Zen Hei",
    "Segoe UI",
    "Tahoma",
];

fn pick_face() -> Vec<u16> {
    unsafe {
        let dc = CreateCompatibleDC(0);
        if dc == 0 {
            return wide("Microsoft YaHei");
        }
        let mut best = wide("Microsoft YaHei");
        for cand in FACE_CANDIDATES {
            let name = wide(cand);
            let f = CreateFontW(
                -12,
                0,
                0,
                0,
                FW_NORMAL,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                FF_DONTCARE,
                name.as_ptr(),
            );
            if f == 0 {
                continue;
            }
            let old = SelectObject(dc, f);
            let mut buf = [0u16; 64];
            let n = GetTextFaceW(dc, 64, buf.as_mut_ptr());
            SelectObject(dc, old);
            DeleteObject(f as HGDIOBJ);
            if n > 1 {
                let got = String::from_utf16_lossy(&buf[..(n as usize - 1)]);
                if got.eq_ignore_ascii_case(cand) {
                    best = name;
                    break;
                }
            }
        }
        DeleteDC(dc);
        best
    }
}

fn face() -> &'static [u16] {
    static FACE: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
    FACE.get_or_init(pick_face).as_slice()
}

pub fn make_font(pt: f32, bold: bool, dpi: i32) -> HFONT {
    let face = face();
    unsafe {
        CreateFontW(
            font_height(pt, dpi),
            0,
            0,
            0,
            if bold { FW_BOLD } else { FW_NORMAL },
            0,
            0,
            0,
            DEFAULT_CHARSET,
            0,
            0,
            CLEARTYPE_QUALITY,
            FF_DONTCARE,
            face.as_ptr(),
        )
    }
}

pub fn apply_font(hwnd: HWND, font: HFONT) {
    unsafe {
        SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
    }
}

/// 创建子控件：类名 + 文本 + 样式
#[allow(clippy::too_many_arguments)]
pub fn create_child(
    parent: HWND,
    class: &str,
    text: &str,
    style: u32,
    exstyle: u32,
    id: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    font: HFONT,
) -> HWND {
    let cls = wide(class);
    let txt = wide(text);
    unsafe {
        let h = CreateWindowExW(
            exstyle,
            cls.as_ptr(),
            txt.as_ptr(),
            style | WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            x,
            y,
            w,
            h,
            parent,
            id as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null_mut::<c_void>(),
        );
        if h != 0 && font != 0 {
            apply_font(h, font);
        }
        h
    }
}

pub fn message_box(owner: HWND, text: &str, caption: &str, flags: u32) -> i32 {
    let t = wide(text);
    let c = wide(caption);
    unsafe { MessageBoxW(owner, t.as_ptr(), c.as_ptr(), flags) }
}
