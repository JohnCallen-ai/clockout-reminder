//! 字体集合：按 DPI 一次性创建，退出时释放。

use crate::util::make_font;
use crate::win32::*;

fn add(all: &mut Vec<HFONT>, pt: f32, bold: bool, dpi: i32) -> HFONT {
    let f = make_font(pt, bold, dpi);
    all.push(f);
    f
}

pub struct FontSet {
    pub dpi: i32,
    pub title: HFONT,
    pub time: HFONT,
    pub body: HFONT,
    pub body_bold: HFONT,
    pub small: HFONT,
    pub tiny: HFONT,
    pub btn: HFONT,
    // 霸屏窗口
    pub big: HFONT,
    pub sub: HFONT,
    pub promise: HFONT,
    pub btn_big: HFONT,
    all: Vec<HFONT>,
}

impl FontSet {
    pub fn new(dpi: i32) -> FontSet {
        let mut all: Vec<HFONT> = Vec::new();
        FontSet {
            dpi,
            title: add(&mut all, 12.0, false, dpi),
            time: add(&mut all, 26.0, true, dpi),
            body: add(&mut all, 10.0, false, dpi),
            body_bold: add(&mut all, 10.0, true, dpi),
            small: add(&mut all, 9.0, false, dpi),
            tiny: add(&mut all, 8.0, false, dpi),
            btn: add(&mut all, 10.5, true, dpi),
            big: add(&mut all, 46.0, true, dpi),
            sub: add(&mut all, 13.0, true, dpi),
            promise: add(&mut all, 17.0, false, dpi),
            btn_big: add(&mut all, 15.0, true, dpi),
            all,
        }
    }

    pub fn destroy(&mut self) {
        unsafe {
            for f in self.all.drain(..) {
                if f != 0 {
                    DeleteObject(f as HGDIOBJ);
                }
            }
        }
    }

}
