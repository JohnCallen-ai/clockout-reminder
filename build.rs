use std::path::PathBuf;
use std::process::Command;

/// 只在 target 为 Windows 时编译资源脚本（清单 / 图标 / 版本信息）。
/// 失败不阻断构建：没有 windres 时退化为无资源版本，功能不受影响。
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

    let status = Command::new(&windres)
        .args([
            "--codepage=65001",
            "-I",
            "resources",
            "-i",
            "resources/app.rc",
            "-O",
            "coff",
            "-o",
        ])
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
