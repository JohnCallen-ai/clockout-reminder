//! 开机自启：写 HKCU\Software\Microsoft\Windows\CurrentVersion\Run
//!
//! 只动当前用户，不需要管理员权限（原版提示语的「解决权限被拒」就是这个意思）。
//! 与原版不同的是：这里可以反复开关，也能读回真实状态并显示在界面上。

use crate::util::wide;
use crate::win32::*;
use std::ffi::c_void;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "ClockOutReminder";

pub fn exe_path() -> String {
    let mut buf = vec![0u16; 1024];
    unsafe {
        let n = GetModuleFileNameW(0, buf.as_mut_ptr(), buf.len() as u32);
        String::from_utf16_lossy(&buf[..n as usize])
    }
}

pub fn command_line() -> String {
    format!("\"{}\" --autorun", exe_path())
}

fn open_key(sam: u32) -> Option<isize> {
    let sub = wide(RUN_KEY);
    let mut key: isize = 0;
    let mut disp: u32 = 0;
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            0,
            std::ptr::null(),
            0,
            sam,
            std::ptr::null::<c_void>(),
            &mut key,
            &mut disp,
        )
    };
    if rc == ERROR_SUCCESS {
        Some(key)
    } else {
        None
    }
}

/// 注册表里是否已经有自启项。
pub fn is_enabled() -> bool {
    let Some(key) = open_key(KEY_QUERY_VALUE) else { return false };
    let name = wide(VALUE_NAME);
    let mut len: u32 = 0;
    let rc = unsafe {
        RegQueryValueExW(key, name.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), &mut len)
    };
    unsafe { RegCloseKey(key) };
    rc == ERROR_SUCCESS && len > 0
}

pub fn enable() -> Result<(), String> {
    let Some(key) = open_key(KEY_ALL_ACCESS) else {
        return Err("无法打开注册表 HKCU\\...\\Run（可能被杀毒软件拦截）".into());
    };
    let name = wide(VALUE_NAME);
    let mut data = wide(&command_line());
    let bytes = (data.len() * 2) as u32;
    let rc = unsafe {
        RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, data.as_mut_ptr() as *const u8, bytes)
    };
    unsafe { RegCloseKey(key) };
    if rc == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("写入注册表失败，错误码 {rc}（常见原因：安全软件拦截）"))
    }
}

pub fn disable() -> Result<(), String> {
    let Some(key) = open_key(KEY_ALL_ACCESS) else {
        return Err("无法打开注册表 HKCU\\...\\Run".into());
    };
    let name = wide(VALUE_NAME);
    let rc = unsafe { RegDeleteValueW(key, name.as_ptr()) };
    unsafe { RegCloseKey(key) };
    if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(format!("删除自启项失败，错误码 {rc}"))
    }
}

/* ------------------------- 每日计划任务（兜底闹钟） ------------------------- */

/// 计划任务名。和注册表自启项分工：
///   * 注册表 Run 键：登录时把程序拉起来常驻托盘，负责倒计时、睡眠补提醒；
///   * 计划任务：每天 HH:MM 准点触发一次 `--fire`。程序没在跑就自己起来并立刻提醒，
///     已经在跑就只给已有实例发消息，不会开第二个窗口。
/// 两者同时存在才是「双保险」——只靠常驻进程，一旦被杀/没启动就彻底哑火。
pub const TASK_NAME: &str = "ClockOutReminder_Daily";

fn schtasks_exe() -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    format!("{root}\\System32\\schtasks.exe")
}

/// 隐藏窗口跑一条命令，返回退出码（20 秒超时）。
fn run_hidden(cmdline: &str) -> Option<u32> {
    unsafe {
        let exe = wide(&schtasks_exe());
        let mut cmd: Vec<u16> = cmdline.encode_utf16().collect();
        cmd.push(0);
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let ok = CreateProcessW(
            exe.as_ptr(),
            cmd.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NO_WINDOW,
            std::ptr::null(),
            std::ptr::null(),
            &mut si,
            &mut pi,
        );
        if ok == 0 {
            return None;
        }
        WaitForSingleObject(pi.hProcess, 20_000);
        let mut code: u32 = 1;
        GetExitCodeProcess(pi.hProcess, &mut code);
        CloseHandle(pi.hProcess);
        CloseHandle(pi.hThread);
        Some(code)
    }
}

pub fn task_exists() -> bool {
    let line = format!("\"{}\" /Query /TN \"{}\"", schtasks_exe(), TASK_NAME);
    run_hidden(&line) == Some(0)
}

pub fn task_create(hour: u32, minute: u32) -> Result<(), String> {
    let line = format!(
        "\"{}\" /Create /F /TN \"{}\" /TR \"\\\"{}\\\" --fire\" /SC DAILY /ST {:02}:{:02}",
        schtasks_exe(),
        TASK_NAME,
        exe_path(),
        hour,
        minute
    );
    match run_hidden(&line) {
        Some(0) => Ok(()),
        Some(c) => Err(format!("schtasks /Create 退出码 {c}（可能被杀毒软件拦截）")),
        None => Err("无法启动 schtasks.exe".into()),
    }
}

pub fn task_delete() -> Result<(), String> {
    let line = format!("\"{}\" /Delete /F /TN \"{}\"", schtasks_exe(), TASK_NAME);
    match run_hidden(&line) {
        Some(0) => Ok(()),
        Some(c) if c == 1 => Ok(()), // 任务本来就不存在
        Some(c) => Err(format!("schtasks /Delete 退出码 {c}")),
        None => Err("无法启动 schtasks.exe".into()),
    }
}

pub fn disable_all() -> Result<String, String> {
    disable()?;
    task_delete()?;
    Ok("已删除注册表自启项与每日计划任务。".to_string())
}

/// 启动时自愈：期望开启但被人/安全软件删掉的部分重新补上。
/// 返回需要写进日志的说明。
pub fn heal(hour: u32, minute: u32) -> Vec<String> {
    let mut notes = Vec::new();
    if is_enabled() {
        notes.push("注册表自启：正常".to_string());
    } else {
        match enable() {
            Ok(()) => notes.push("注册表自启：缺失，已自动补写".to_string()),
            Err(e) => notes.push(format!("注册表自启：缺失，补写失败（{e}）")),
        }
    }
    if task_exists() {
        notes.push("每日任务：存在".to_string());
    } else {
        match task_create(hour, minute) {
            Ok(()) => notes.push(format!("每日任务：缺失，已自动补建（{:02}:{:02}）", hour, minute)),
            Err(e) => notes.push(format!("每日任务：缺失，补建失败（{e}）")),
        }
    }
    notes
}
