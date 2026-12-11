#!/usr/bin/env bash
# 一键交叉编译（在 Linux 上产出 Windows 可执行文件）
#
#   ./build.sh            只构建 64 位
#   ./build.sh all        64 位 + 32 位
#
# 依赖：
#   rustup + 1.77.2 工具链（rust-toolchain.toml 已固定）
#   sudo apt install gcc-mingw-w64-x86-64-posix binutils-mingw-w64-x86-64 mingw-w64-x86-64-dev
#   sudo apt install gcc-mingw-w64-i686-posix  binutils-mingw-w64-i686  mingw-w64-i686-dev   # 仅 32 位需要
set -euo pipefail
cd "$(dirname "$0")"

cargo build --release --target x86_64-pc-windows-gnu
mkdir -p dist
cp target/x86_64-pc-windows-gnu/release/clockout-reminder.exe "dist/打卡强提醒_x64.exe"

if [[ "${1:-}" == "all" ]]; then
  cargo build --release --target i686-pc-windows-gnu
  cp target/i686-pc-windows-gnu/release/clockout-reminder.exe "dist/打卡强提醒_x86.exe"
fi

ls -lh dist
