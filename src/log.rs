//! 运行日志（%APPDATA%\ClockOutReminder\run.log）。
//!
//! 托盘常驻类工具最怕「今天为什么没提醒」这种说不清的问题：
//! 进程没起来、被安全软件拦了、判定成休息日、错过了补提醒窗口……
//! 这里把关键决策都落一行日志，事后可以直接查证。

use std::fs::{self, OpenOptions};
use std::io::Write;

use crate::config::config_dir;
use crate::timeutil;

const MAX_BYTES: u64 = 512 * 1024;

pub fn write(msg: &str) {
    let dir = config_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("run.log");
    if let Ok(md) = fs::metadata(&path) {
        if md.len() > MAX_BYTES {
            let _ = fs::rename(&path, dir.join("run.log.old"));
        }
    }
    let n = timeutil::now();
    let line = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {msg}\n",
        n.date.y, n.date.m, n.date.d, n.hour, n.minute, n.second
    );
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = f.write_all(line.as_bytes());
    }
}
