# 打卡强提醒 ClockOutReminder

工作日的下班打卡，一次都不能漏。

在设定时间（默认 16:59）弹出**全屏、置顶、无法用 ESC / Alt+F4 关闭**的提醒窗口，附本地生成的钉钉考勤二维码，勾选确认后才能关闭。带开机自启与每日计划任务双保险，自动避开法定节假日、周末与调休补班。

纯 Rust + 原生 Win32，单文件 **0.76 MB**，不需要安装任何运行库，Win7 SP1 x64 起双击即可运行。MIT 许可。

**[⬇ 下载 64 位](https://github.com/JohnCallen-ai/clockout-reminder/releases/latest/download/x64.exe)** ｜ **[⬇ 下载 32 位](https://github.com/JohnCallen-ai/clockout-reminder/releases/latest/download/x86.exe)** ｜ **[源码包](https://github.com/JohnCallen-ai/clockout-reminder/releases/latest/download/default.zip)**

## 下载

| 文件 | 适用系统 | 体积 |
| :--- | :--- | ---: |
| [x64.exe](https://github.com/JohnCallen-ai/clockout-reminder/releases/latest/download/x64.exe) | Win7 SP1 / Win10 / Win11（64 位） | 797,184 B |
| [x86.exe](https://github.com/JohnCallen-ai/clockout-reminder/releases/latest/download/x86.exe) | 32 位 Windows | 824,320 B |
| [default.zip](https://github.com/JohnCallen-ai/clockout-reminder/releases/latest/download/default.zip) | 完整源码（含 README、构建脚本） | 562,678 B |

SHA-256 校验值：

```
x64.exe      9e63fa0455ce095af492855ea2cdbce407d7db4aeb007740572cf0bd66454afe
x86.exe      66aed6418a282413b78457b763c1d68039d5a7e7377209c1228d7818045f6d36
default.zip  cbd5bccb03eb1db372ac80714c11a68a0bb6614e317c04b606bc4254f315609b
```

## 功能

### 到点一定看得见

* **强制抢前台**：弹窗前临时解除前台锁（`SPI_SETFOREGROUNDLOCKTIMEOUT`），`AttachThreadInput` 挂到当前前台线程，`SetForegroundWindow` 重申 `HWND_TOPMOST`，随后恢复原锁。全屏 WPS、Word、浏览器 F11、PPT 放映下同样能顶到最前。
* **抢不到也必须看见**：连续 12 次（约 6 秒）仍未拿到前台，则 `FlashWindowEx` 让任务栏图标持续闪烁直到点击，并写日志留痕。
* **关不掉**：全屏覆盖当前显示器、常驻置顶，`WM_CLOSE` 直接吞掉；未勾选「我发誓我已经打卡成功了」时关闭按钮不可用。

### 程序一定在运行

* **双保险**：注册表 `Run` 项负责登录自启；计划任务 `ClockOutReminder_Daily` 每天到点兜底拉起。即使进程被关掉，到点仍会弹。
* **单实例**：第二次启动只唤出已有窗口，不会开出第二个霸屏。
* **睡眠补提醒**：机器睡眠或休眠错过整分钟时，90 分钟内醒来仍会补一次。
* **路径自愈**：注册表值与当前 exe 路径不一致时自动重写；计划任务路径过期会在面板红字提示，点一次「开机自启」触发 UAC 重装。
* **日志**：`run.log` 记录每次触发、跳过原因与异常，事后可查。

### 提前预警

* 到点前 5 分钟弹一次托盘气泡「打卡倒计时」，点气泡正文即打开面板。
* 到点前 2 分钟，托盘图标在「红底感叹号 / 正常图标」之间每秒切换。

### 判定不误伤

* 周一至周五正常提醒；法定节假日不提醒；调休补班的周六、周日提醒；节前最后一个工作日（如 9/30）照常提醒。
* 面板可逐日校准：点格子在「上班 ⇄ 放假」之间切换，写入 `days.ini`，优先级高于内置表。

### 留痕

* 勾选确认时写 `last_confirm.txt`（`YYYY-MM-DD HH:MM`），面板底部显示「上次确认打卡：…」。

## 使用

1. 把 exe 放到**固定且不会被清理**的目录（如 `D:\Tools\打卡\`），不要放下载目录或 `%TEMP%`。
2. 双击运行，填时间（`16:59`，支持全角冒号），勾选「自动避开法定节假日与周末」，点「开始监控」。
3. 点「开启开机自启」写入当前用户注册表（不需要管理员权限）；若创建每日兜底任务被系统拒绝，按提示授权 UAC 一次即可。
4. 关窗口 = 隐藏到托盘继续监控。托盘右键菜单：显示面板 / 立即测试霸屏 / 关闭开机自启 / 彻底退出。
5. 之后每年校订一次放假安排（见下一节）。

命令行参数：`--autorun` 开机静默启动、`--fire` 立即判定是否该提醒、`--install-task` 提权重装计划任务、`--selftest` 输出日期判定自检。

## 节假日与调休

* 内置 **2024–2027** 年放假安排，来源为国务院办公厅每年发布的通知；2027 年依据国办发明电〔2026〕10 号（2026-11-05 发布）。
* 判定优先级：**手动校准（`days.ini`）→ 内置表 → 周一至周五兜底**。
* 表外年份（2028 起）在面板「校准放假安排」里逐日勾选即可，立即生效，不需要重新编译，也不需要联网。
* 这一条比「表要有多新」更重要：表外年份真正的风险不是多提醒，而是调休补班落在周六时被当成周末而不提醒，那才会漏卡。

## 兼容性

最终产物的导入表只有 7 项，全部是 Win7 SP1 自带组件：

```
ADVAPI32.dll  GDI32.dll  KERNEL32.dll  msvcrt.dll  ntdll.dll  SHELL32.dll  USER32.dll
```

没有任何 `api-ms-win-*`、`vcruntime*`、`ucrtbase`、`.NET` 或 Python 依赖。做法：

* 使用 `x86_64-pc-windows-gnu` / `i686-pc-windows-gnu` 目标静态链接，走 `msvcrt.dll` 而非 UCRT。
* 刻意避开 Win8+ 专有 API（`SetProcessDpiAwareness`、`GetDpiForWindow`、`WaitOnAddress` 等）；DPI 由 `GetDeviceCaps` 计算，控件与日历全部 GDI 自绘。
* 工具链固定 **Rust 1.77.2**（`rust-toolchain.toml` 已锁定）。更新的 Rust 会在 MinGW 目标引入 `api-ms-win-core-synch-l1-2-0.dll`，该 DLL 在 Win7 上不存在。
* 程序清单声明 Vista~Win11 兼容与系统 DPI 感知，并内嵌图标与版本信息（2.2.0.0）。

## 构建

### Linux 交叉编译（推荐，产物最干净）

```bash
rustup toolchain install 1.77.2 --target x86_64-pc-windows-gnu
sudo apt install gcc-mingw-w64-x86-64-posix binutils-mingw-w64-x86-64 mingw-w64-x86-64-dev

./build.sh        # 只出 64 位
./build.sh all    # 64 + 32 位
```

产物在 `dist/` 下。32 位需要额外安装 `gcc-mingw-w64-i686-posix`、`binutils-mingw-w64-i686`、`mingw-w64-i686-dev`。

### Windows 本机编译

安装 Rust 1.77.2、`x86_64-pc-windows-gnu` 目标与 MinGW-w64（推荐 MSYS2 的 `mingw-w64-x86_64-gcc`），然后：

```powershell
cargo build --release --target x86_64-pc-windows-gnu
```

**不要用 `x86_64-pc-windows-msvc`**：MSVC 目标会带 `api-ms-win-crt-*` 与 `vcruntime140.dll`，在没装运行库的 Win7 上照样起不来。

仓库不存放二进制图标。缺少 `resources/app.ico` 时，`build.rs` 会自动跳过图标那一行，清单与版本信息仍照常嵌入；需要图标可运行 `python tools/gen_icon.py` 生成。

## 目录结构

```
clockout-reminder/
├── Cargo.toml
├── LICENSE                 # MIT
├── rust-toolchain.toml     # 固定 1.77.2（Win7 兼容的关键）
├── build.rs                # 交叉编译时调用 windres 嵌入图标/清单/版本信息
├── build.sh                # 一键构建
├── resources/
│   ├── app.rc              # 图标 + 清单 + 版本信息
│   └── app.manifest        # Vista~Win11 兼容声明 + DPI 感知
├── tools/gen_icon.py       # 无依赖生成 ico
└── src/
    ├── main.rs             # 入口、单实例、消息循环、崩溃钩子、自检
    ├── win32.rs            # 极简 Win32 FFI（无 GUI 框架）
    ├── ui.rs               # 主面板：布局、自绘按钮、监控计时、气泡与图标闪动
    ├── reminder.rs         # 霸屏窗口：抢前台、二维码、承诺勾选、确认留痕
    ├── calendar.rs         # 年度安排校准日历（自绘 7×6 网格）
    ├── days.rs             # 手动校准数据层（days.ini）
    ├── tray.rs             # 托盘图标（GDI 现画）、气泡、右键菜单
    ├── autostart.rs        # 注册表 Run 项 + 计划任务读写、路径校验与自愈
    ├── holiday.rs          # 节假日/调休表（2024–2027）
    ├── config.rs           # 配置读写
    ├── log.rs              # run.log 运行日志
    ├── qr.rs               # 二维码位图（纯 Rust 本地生成）
    ├── fonts.rs            # 字体集合（多级回退）
    ├── timeutil.rs         # 日期换算（不依赖 chrono）
    └── util.rs             # 宽字符串、颜色、DPI、字体回退
```

约 4200 行，唯一第三方依赖是纯 Rust 的 `qrcode`（二维码本地生成，断网可用）。

## 已知限制

* 抢前台受系统策略约束，行为管控严格的机器可能一律拒绝，此时兜底是任务栏持续闪烁。
* 计划任务由提权创建，普通权限改不了它的执行路径；exe 换目录后需在面板点一次「开机自启」触发重装。
* 节假日内置数据为 2024–2027，2028 起依赖手动校准。
* 多显示器环境下仅在主屏全屏。
* 无提示音（按静音办公环境设计，提醒依靠置顶窗口、气泡与图标闪烁）。

## 许可

本项目采用 [MIT 许可证](LICENSE)。可以自由使用、复制、修改、合并、发布、分发、再授权乃至商用，只需在所有副本或实质性部分中保留版权声明与许可声明；软件按「原样」提供，不含任何明示或暗示的担保。

Copyright (c) 2026 JohnCallen-ai
