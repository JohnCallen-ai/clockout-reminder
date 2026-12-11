//! 时间与日期（不引第三方 crate，纯整数算法，Win7 上行为一致）。

use crate::win32::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Date {
    pub y: i32,
    pub m: u32,
    pub d: u32,
}

impl Date {
    /// yyyymmdd，用于「今天是否已经提醒过」的标记。
    pub fn key(&self) -> i64 {
        (self.y as i64) * 10000 + (self.m as i64) * 100 + self.d as i64
    }

    /// 0 = 周日 … 6 = 周六（Howard Hinnant 的 days_from_civil）。
    pub fn weekday(&self) -> u32 {
        let y = if self.m <= 2 { self.y - 1 } else { self.y } as i64;
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let m = self.m as i64;
        let d = self.d as i64;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146097 + doe - 719468;
        (((days + 4) % 7 + 7) % 7) as u32
    }

    /// 周六 / 周日。
    ///
    /// 注意：`weekday()` 用的是「0 = 周日 … 6 = 周六」，周末是 0 和 6 两个值。
    /// v2.0 这里错写成 `>= 5`（那是 0 = 周一 的 ISO 编号），结果把**周五和周六**
    /// 当成了周末、把**周日**当成了工作日——2026-12-11（周五）没响、
    /// 周日反而会响，就是这一行造成的。改判据前请先确认编号约定。
    pub fn is_weekend(&self) -> bool {
        matches!(self.weekday(), 0 | 6)
    }

    pub fn cn_weekday(&self) -> &'static str {
        ["周日", "周一", "周二", "周三", "周四", "周五", "周六"][self.weekday() as usize]
    }
}

/// 某年某月有多少天（给日历控件排版用）。
pub fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LocalNow {
    pub date: Date,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl LocalNow {
    pub fn minutes(&self) -> i32 {
        (self.hour * 60 + self.minute) as i32
    }
}

pub fn now() -> LocalNow {
    unsafe {
        let mut st: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut st);
        LocalNow {
            date: Date { y: st.wYear as i32, m: st.wMonth as u32, d: st.wDay as u32 },
            hour: st.wHour as u32,
            minute: st.wMinute as u32,
            second: st.wSecond as u32,
        }
    }
}

/// 解析 "HH:MM" / "H:MM" / "HH：MM"（顺带兼容中文冒号，避免用户输入法没切回来）。
pub fn parse_hm(s: &str) -> Option<(u32, u32)> {
    let t = s.trim().replace('：', ":").replace('.', ":").replace('。', ":");
    let mut it = t.split(':');
    let h: u32 = it.next()?.trim().parse().ok()?;
    let m: u32 = it.next()?.trim().parse().ok()?;
    if it.next().is_some() || h > 23 || m > 59 {
        return None;
    }
    Some((h, m))
}

pub fn fmt_hm(h: u32, m: u32) -> String {
    format!("{:02}:{:02}", h, m)
}
