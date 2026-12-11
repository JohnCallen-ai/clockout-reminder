//! 配置持久化（%APPDATA%\ClockOutReminder\config.ini）。
//!
//! 原版是纯内存状态：开机自启后启动的那一份永远用硬编码的 16:59，
//! 用户改过的时间全部丢失。这里把设置落盘，自启时按上次的配置走。

use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Config {
    pub hour: u32,
    pub minute: u32,
    pub avoid_holidays: bool,
    /// 最近一次真正弹出提醒的日期（yyyymmdd），用于重启后不重复弹
    pub last_reminder: i64,
    /// 期望的开机自启状态（注册表 + 每日计划任务）。被安全软件删掉后启动时自愈。
    pub autostart: bool,
    /// 用户手动「停止监控」的日期（yyyymmdd）：当天不再由计划任务兜底打扰
    pub pause_date: i64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            hour: 16,
            minute: 59,
            avoid_holidays: true,
            last_reminder: 0,
            autostart: true,
            pause_date: 0,
        }
    }
}

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok().and_then(|p| p.parent().map(|x| x.to_path_buf())))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("ClockOutReminder")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.ini")
}

impl Config {
    pub fn load() -> Config {
        let mut cfg = Config::default();
        let path = config_path();
        if let Ok(text) = fs::read_to_string(&path) {
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                    continue;
                }
                let Some((k, v)) = line.split_once('=') else { continue };
                let (k, v) = (k.trim().to_lowercase(), v.trim());
                match k.as_str() {
                    "time" => {
                        if let Some((h, m)) = crate::timeutil::parse_hm(v) {
                            cfg.hour = h;
                            cfg.minute = m;
                        }
                    }
                    "avoid_holidays" => cfg.avoid_holidays = v == "1" || v.eq_ignore_ascii_case("true"),
                    "last_reminder" => cfg.last_reminder = v.parse().unwrap_or(0),
                    "autostart" => cfg.autostart = v == "1" || v.eq_ignore_ascii_case("true"),
                    "pause_date" => cfg.pause_date = v.parse().unwrap_or(0),
                    _ => {}
                }
            }
        }
        cfg
    }

    pub fn save(&self) {
        let dir = config_dir();
        let _ = fs::create_dir_all(&dir);
        let text = format!(
            "# 下班打卡强提醒 配置文件（可直接编辑）\n\
             # time 为 24 小时制 HH:MM；avoid_holidays=1 表示自动跳过法定节假日与周末\n\
             # autostart=1 表示开机自启 + 每日计划任务双保险（被安全软件删掉会自动补回）\n\
             # pause_date 为用户当天手动停止监控的日期，非 0 时当天不再兜底提醒\n\
             time={:02}:{:02}\navoid_holidays={}\nlast_reminder={}\nautostart={}\npause_date={}\n",
            self.hour,
            self.minute,
            if self.avoid_holidays { 1 } else { 0 },
            self.last_reminder,
            if self.autostart { 1 } else { 0 },
            self.pause_date
        );
        let _ = fs::write(config_path(), text);
    }
}
