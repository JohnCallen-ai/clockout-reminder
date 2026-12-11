//! 本地生成二维码像素（32bpp BGRA，可直接喂给 StretchDIBits）。
//!
//! 原版是去 api.qrserver.com 拉一张 200x200 的 PNG：公司网络一封、外网一断，
//! 霸屏窗口就只剩一行「网络连接超时」。这里改用纯 Rust 的 qrcode 库本地编码，
//! 离线可用、秒出图，还能按屏幕 DPI 放大到 360~500 px，手机更容易扫。

use qrcode::{Color, QrCode};

pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    /// 0xFFRRGGBB 形式的 BGRA 像素（BI_RGB 32bpp）
    pub pixels: Vec<u32>,
}

const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0xFF00_0000;

/// 把文本编码成二维码位图，边长为 `target` 像素附近（按整数模块放大，保持锐利）。
pub fn render(text: &str, target: u32) -> Option<Bitmap> {
    let code = QrCode::new(text.as_bytes()).ok()?;
    let colors = code.to_colors();
    let n = code.width() as u32;
    let quiet = 4u32;
    let modules = n + quiet * 2;
    let module_px = (target / modules).max(2);
    let size = module_px * modules;

    let mut pixels = vec![WHITE; (size * size) as usize];
    for y in 0..n {
        for x in 0..n {
            if colors[(y * n + x) as usize] == Color::Dark {
                let px0 = (x + quiet) * module_px;
                let py0 = (y + quiet) * module_px;
                for dy in 0..module_px {
                    let row = ((py0 + dy) * size + px0) as usize;
                    for dx in 0..module_px {
                        pixels[row + dx as usize] = BLACK;
                    }
                }
            }
        }
    }

    Some(Bitmap { w: size, h: size, pixels })
}
