use std::path::{Path, PathBuf};
use std::process::Command;

/// 只在 target 为 Windows 时编译资源脚本（清单 / 图标 / 版本信息）。
/// 失败不阻断构建：没有 windres 时退化为无资源版本，功能不受影响。
///
/// 兼容「克隆下来没有 app.ico」的情况：仓库里不放二进制图标，
/// 缺图标时自动剥掉 `ICON` 那一行再编译，清单和版本信息照样嵌进去
/// （清单是 Win7 兼容声明与 DPI 感知的关键，不能因为少个图标一起丢掉）。
fn main() {
    println!("cargo:rerun-if-env-changed=PATH");
    println!("cargo:rerun-if-changed=resources/app.rc");
    println!("cargo:rerun-if-changed=resources/app.manifest");
    println!("cargo:rerun-if-changed=resources/app.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let target = std::env::var("TARGET").unwrap_or_default();
    let prefix = if target.starts_with("x86_64") {
        "x86_64-w64-mingw32"
    } else {
        "i686-w64-mingw32"
    };
    let windres = format!("{prefix}-windres");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let obj = out_dir.join("app_res.o");

    let mut rc_path = PathBuf::from("resources/app.rc");
    if !Path::new("resources/app.ico").exists() {
        match std::fs::read_to_string("resources/app.rc") {
            Ok(src) => {
                let stripped: String = src
                    .lines()
                    .filter(|l| !l.trim_start().to_uppercase().starts_with("1 ICON"))
                    .map(|l| format!("{l}\n"))
                    .collect();
                let gen = out_dir.join("app_noicon.rc");
                if std::fs::write(&gen, stripped).is_ok() {
                    println!("cargo:warning=resources/app.ico 不存在，已跳过图标（清单与版本信息照常嵌入）");
                    rc_path = gen;
                }
            }
            Err(e) => println!("cargo:warning=读取 resources/app.rc 失败：{e}"),
        }
    }

    let status = Command::new(&windres)
        .args(["--codepage=65001", "-I", "resources", "-i"])
        .arg(&rc_path)
        .args(["-O", "coff", "-o"])
        .arg(&obj)
        .status();

    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg={}", obj.display());
        }
        other => {
            println!("cargo:warning=windres 不可用({other:?})，跳过 exe 资源(图标/清单)");
        }
    }
}
