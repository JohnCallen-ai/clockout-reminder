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

/// 读回自启项里真正写的命令（形如 `"D:\Tools\打卡\x64.exe" --autorun`）。
pub fn current_command() -> Option<String> {
    let key = open_key(KEY_QUERY_VALUE)?;
    let name = wide(VALUE_NAME);
    let mut len: u32 = 0;
    let rc = unsafe {
        RegQueryValueExW(key, name.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), &mut len)
    };
    if rc != ERROR_SUCCESS || len == 0 {
        unsafe { RegCloseKey(key) };
        return None;
    }
    let mut buf = vec![0u8; len as usize + 2];
    let mut kind: u32 = 0;
    let rc = unsafe {
        RegQueryValueExW(key, name.as_ptr(), std::ptr::null_mut(), &mut kind, buf.as_mut_ptr(), &mut len)
    };
    unsafe { RegCloseKey(key) };
    if rc != ERROR_SUCCESS || len == 0 {
        return None;
    }
    let units: Vec<u16> = buf[..len as usize]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect();
    if units.is_empty() {
        None
    } else {
        Some(String::from_utf16_lossy(&units))
    }
}

/// 注册表里有没有这一项（不管它指向哪个 exe）。
#[allow(dead_code)]
pub fn is_registered() -> bool {
    current_command().is_some()
}

/// 自启项是否真的有效：必须存在，**而且指向当前这个 exe**。
///
/// v2.1 只看「有没有这一项」，exe 一改名或换个目录，注册表里还留着旧路径，
/// 程序仍然报告「自启正常」，开机根本拉不起来 —— 这里改成比路径。
pub fn is_enabled() -> bool {
    matches!(current_command(), Some(v) if v.eq_ignore_ascii_case(&command_line()))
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

/// 任务路径标记：记录上次写进计划任务的 exe 路径。
///
/// 计划任务是提权创建的，普通权限下改不了（ACL 归管理员组），所以没法
/// 像注册表那样悄悄自我重写。这里记一个标记文件，启动时一比就知道
/// 任务里的路径是不是旧的，需要时提示用户点一下按钮提权重装。
fn task_marker_path() -> std::path::PathBuf {
    crate::config::config_dir().join("task_path.txt")
}

fn task_marker() -> Option<String> {
    let s = std::fs::read_to_string(task_marker_path()).ok()?;
    let s = s.trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn mark_task_path() {
    let dir = crate::config::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(task_marker_path(), exe_path());
}

/// 计划任务里的路径是不是已经过期（exe 被改名 / 换了目录）。
pub fn task_stale() -> bool {
    let cur = exe_path();
    match task_marker() {
        Some(p) => !p.eq_ignore_ascii_case(&cur),
        None => {
            // 旧版本没有标记文件：任务就是按当前路径建的，补一个即可
            mark_task_path();
            false
        }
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
        Some(0) => {
            mark_task_path();
            Ok(())
        }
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

/// 启动时自愈：期望开启但被删、或被指向旧路径的部分重新补上。
/// 返回需要写进日志的说明。
pub fn heal(hour: u32, minute: u32) -> Vec<String> {
    let mut notes = Vec::new();
    let want = command_line();
    let old = current_command();
    let reg_ok = matches!(&old, Some(v) if v.eq_ignore_ascii_case(&want));
    // 有自启项但指向别处 = exe 被改名/挪了目录，任务里的路径必然也是旧的
    let moved = old.is_some() && !reg_ok;

    if reg_ok {
        notes.push("注册表自启：正常".to_string());
    } else {
        match enable() {
            Ok(()) => {
                if moved {
                    notes.push(format!(
                        "注册表自启：路径已变更，旧值 {} 已改写为新路径",
                        old.unwrap_or_default()
                    ));
                } else {
                    notes.push("注册表自启：缺失，已自动补写".to_string());
                }
            }
            Err(e) => notes.push(format!("注册表自启：无效，补写失败（{e}）")),
        }
    }

    if !task_exists() {
        match task_create(hour, minute) {
            Ok(()) => notes.push(format!("每日任务：缺失，已自动补建（{:02}:{:02}）", hour, minute)),
            Err(e) => notes.push(format!("每日任务：缺失，补建失败（{e}）")),
        }
    } else if moved || task_stale() {
        // 任务由提权创建，普通权限改不了它；先原样重写一次试试，不行就提示提权重装
        match task_create(hour, minute) {
            Ok(()) => notes.push("每日任务：路径已随自启项一起更新".to_string()),
            Err(_) => notes.push(
                "每日任务：仍指向旧路径，需提权重装（面板点「开机自启」按钮即可）".to_string(),
            ),
        }
    } else {
        notes.push("每日任务：存在".to_string());
    }
    notes
}
