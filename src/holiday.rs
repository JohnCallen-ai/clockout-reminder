//! 中国法定节假日 / 调休判定。
//!
//! 原程序用的是 Python 的 chinese_calendar（数据只到 2026 年，2027 起直接抛
//! NotImplementedError）。这里把国务院办公厅已公布的安排内置成表：
//!
//! * 2024、2025、2026：沿用国务院办公厅当年通知（与原 Python 库数据一致）
//! * 2027：国办发〔2026〕关于 2027 年部分节假日安排的通知（2026-11-05 发布）
//!
//! 表里只记录「与周末规则不一致」的日子：
//!   off  = 本该上班、但放假（法定节假日落在周一~周五）
//!   work = 本该休息、但要上班（调休补班落在周六/周日）
//! 表外的年份按「周一~周五上班」兜底，程序界面会提示数据已过期。

use crate::timeutil::Date;

pub struct YearRule {
    pub year: i32,
    /// 工作日放假（MMDD）
    pub off: &'static [&'static str],
    /// 周末调休上班（MMDD）
    pub work: &'static [&'static str],
}

pub static RULES: &[YearRule] = &[
    YearRule {
        year: 2024,
        off: &[
            "0101", "0212", "0213", "0214", "0215", "0216", "0404", "0405", "0501", "0502",
            "0503", "0610", "0916", "0917", "1001", "1002", "1003", "1004", "1007",
        ],
        work: &["0204", "0218", "0407", "0428", "0511", "0914", "0929", "1012"],
    },
    YearRule {
        year: 2025,
        off: &[
            "0101", "0128", "0129", "0130", "0131", "0203", "0204", "0404", "0501", "0502",
            "0505", "0602", "1001", "1002", "1003", "1006", "1007", "1008",
        ],
        work: &["0126", "0208", "0427", "0928", "1011"],
    },
    YearRule {
        year: 2026,
        off: &[
            "0101", "0102", "0216", "0217", "0218", "0219", "0220", "0223", "0406", "0501",
            "0504", "0505", "0619", "0925", "1001", "1002", "1005", "1006", "1007",
        ],
        work: &["0104", "0214", "0228", "0509", "0920", "1010"],
    },
    YearRule {
        year: 2027,
        off: &[
            "0101", "0205", "0208", "0209", "0210", "0211", "0212", "0405", "0503", "0504",
            "0505", "0609", "0915", "1001", "1004", "1005", "1006", "1007",
        ],
        work: &["0131", "0214", "0508", "0926", "1009"],
    },
];

/// 内置数据的最后一年。
pub fn last_data_year() -> i32 {
    RULES.last().map(|r| r.year).unwrap_or(0)
}

pub fn has_data(year: i32) -> bool {
    RULES.iter().any(|r| r.year == year)
}

fn key(d: &Date) -> String {
    format!("{:02}{:02}", d.m, d.d)
}

/// 只按内置国务院表判定（不含用户手动校准）。
pub fn builtin_workday(d: &Date) -> bool {
    let k = key(d);
    if let Some(rule) = RULES.iter().find(|r| r.year == d.y) {
        if rule.off.iter().any(|x| *x == k) {
            return false;
        }
        if rule.work.iter().any(|x| *x == k) {
            return true;
        }
        return !d.is_weekend();
    }
    // 数据未覆盖的年份：退化为「周一到周五上班」
    !d.is_weekend()
}

/// 最终判定：用户在「校准放假安排」里勾过的优先，其次内置表。
pub fn is_workday(d: &Date) -> bool {
    crate::days::effective_workday(d)
}

/// 给界面用的中文说明。
pub fn describe(d: &Date) -> &'static str {
    if let Some(v) = crate::days::override_for(d) {
        return if v { "手动标记：上班" } else { "手动标记：放假" };
    }
    let k = key(d);
    if let Some(rule) = RULES.iter().find(|r| r.year == d.y) {
        if rule.off.iter().any(|x| *x == k) {
            return if d.is_weekend() { "周末 / 假期" } else { "法定节假日" };
        }
        if rule.work.iter().any(|x| *x == k) {
            return "调休补班";
        }
        return if d.is_weekend() { "周末休息" } else { "工作日" };
    }
    if d.is_weekend() {
        "周末休息"
    } else {
        "工作日"
    }
}
