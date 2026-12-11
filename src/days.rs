//! 用户手动校准的年度安排（覆盖内置国务院表）。
//!
//! 存在 `%APPDATA%\ClockOutReminder\days.ini`，一行一天：
//!
//! ```ini
//! 20280101=off    ; 这天放假，不提醒
//! 20280131=work   ; 这天补班，照常提醒
//! ```
//!
//! 判定顺序：**这里 → 内置国务院表 → 周一至周五兜底**。
//! 每年 11 月国办发文后，在界面里点几下就能改，不需要重新编译。

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use crate::config::config_dir;
use crate::timeutil::Date;

#[derive(Default, Clone)]
pub struct Overrides {
    /// (yyyymmdd, 是否上班)
    pub items: Vec<(i64, bool)>,
}

fn cache() -> &'static Mutex<Overrides> {
    static C: OnceLock<Mutex<Overrides>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Overrides::default()))
}

pub fn path() -> PathBuf {
    config_dir().join("days.ini")
}

pub fn load() -> Overrides {
    let mut o = Overrides::default();
    if let Ok(text) = fs::read_to_string(path()) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let Ok(key) = k.trim().parse::<i64>() else { continue };
            if !(19000101..=22001231).contains(&key) {
                continue;
            }
            match v.trim().to_lowercase().as_str() {
                "off" | "0" | "rest" => o.items.push((key, false)),
                "work" | "1" | "on" => o.items.push((key, true)),
                _ => {}
            }
        }
    }
    o
}

/// 启动时读一次；界面里改动会直接改内存并 save()。
pub fn init() {
    let loaded = load();
    if let Ok(mut g) = cache().lock() {
        *g = loaded;
    }
}

/// 这一天有没有被手动指定（None 表示没指定，交给内置表判断）。
pub fn override_for(d: &Date) -> Option<bool> {
    let key = d.key();
    let g = cache().lock().ok()?;
    g.items.iter().rev().find(|(k, _)| *k == key).map(|(_, w)| *w)
}

pub fn set(d: &Date, value: Option<bool>) {
    let key = d.key();
    if let Ok(mut g) = cache().lock() {
        g.items.retain(|(k, _)| *k != key);
        if let Some(v) = value {
            g.items.push((key, v));
        }
    }
}

pub fn save() {
    let items = match cache().lock() {
        Ok(g) => g.clone().items,
        Err(_) => return,
    };
    let mut items = items;
    items.sort_by_key(|(k, _)| *k);
    let mut text = String::from(
        "# 打卡强提醒 · 年度安排校准\n\
         # 在程序里点「校准放假安排」勾选生成，也可以手改这一行一天：\n\
         #   YYYYMMDD=off   放假，不提醒\n\
         #   YYYYMMDD=work  上班（补班），照常提醒\n\
         # 这里的设置优先于内置的国务院安排表。\n",
    );
    if items.is_empty() {
        text.push_str("# （当前没有任何自定义日期）\n");
    }
    for (k, w) in items {
        text.push_str(&format!("{}={}\n", k, if w { "work" } else { "off" }));
    }
    let dir = config_dir();
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(path(), text);
}

pub fn count_in_year(year: i32) -> usize {
    let lo = (year as i64) * 10000;
    let hi = lo + 9999;
    match cache().lock() {
        Ok(g) => g.items.iter().filter(|(k, _)| *k >= lo && *k <= hi).count(),
        Err(_) => 0,
    }
}

pub fn count_in_month(year: i32, month: u32) -> usize {
    let lo = (year as i64) * 10000 + (month as i64) * 100;
    let hi = lo + 99;
    match cache().lock() {
        Ok(g) => g.items.iter().filter(|(k, _)| *k >= lo && *k <= hi).count(),
        Err(_) => 0,
    }
}

pub fn clear_year(year: i32) {
    let lo = (year as i64) * 10000;
    let hi = lo + 9999;
    if let Ok(mut g) = cache().lock() {
        g.items.retain(|(k, _)| *k < lo || *k > hi);
    }
}

/// 最终判定：手动 → 内置 → 周一至周五。
pub fn effective_workday(d: &Date) -> bool {
    if let Some(v) = override_for(d) {
        return v;
    }
    crate::holiday::builtin_workday(d)
}
