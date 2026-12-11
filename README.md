# 下班打卡强提醒 · Rust 重写版

把原来的 `强提醒+二维码.exe` 按原功能 1:1 重写成 Rust + 纯 Win32 程序，重点解决 Win7 / Win10 上
「缺 DLL、装不上运行库、被杀软误杀、断网就白屏」这几类问题。

**结果：31 MB 的 PyInstaller 单文件 → 0.7 MB 原生 exe，只依赖系统自带的 DLL，Win7 SP1 x64 起可直接双击运行。**

---

## 一、原版为什么会在 Win7 / Win10 上「缺依赖」

逆向原 exe 的结论（PyInstaller 解包）：

| 项目 | 原版实际情况 | 后果 |
| --- | --- | --- |
| 打包方式 | PyInstaller onefile，内嵌 `python314.dll` | 每次启动解压到 `%TEMP%\_MEIxxxx`，杀软/EDR 极易拦截 |
| Python 版本 | 3.14 | **CPython 3.9 起就不再支持 Windows 7**，Win7 上必然起动失败 |
| 运行库 | 需要 UCRT（`api-ms-win-crt-*.dll`）、VC++ 运行库 | Win7 未装 KB2999226 就直接报「缺少 api-ms-win-crt-*.dll」 |
| 第三方库 | tkinter / pystray / Pillow / numpy / chinese_calendar | 体积 31 MB，加载慢，依赖链长 |
| 二维码 | 启动时请求 `api.qrserver.com` 生成 200×200 PNG | 公司内网/断网 → 霸屏窗口只剩「网络连接超时」 |
| 节假日 | chinese_calendar 数据只到 2026 年 | 2027 年起直接抛 `NotImplementedError` |
| 设置保存 | 全在内存里，`--autorun` 用硬编码 16:59 | 改过的时间下次开机就丢，自启后提醒时间不对 |

---

## 二、重写方案（为什么这次不会再缺依赖）

* **不引 GUI 框架**：直接调 `user32` / `gdi32` / `shell32` / `advapi32` / `winmm`，全部是 Windows 2000 起就有的老 API。
* **MinGW 静态链接**（`x86_64-pc-windows-gnu` + `msvcrt.dll`）：不依赖 VC++ 运行库、不依赖 UCRT。
* **刻意避开 Win8+ API**：没有 `SetProcessDpiAwareness` / `GetDpiForWindow` / `WaitOnAddress` 之类的新符号
  （DPI 用 `GetDeviceCaps`，字体/按钮全部 GDI 手绘）。
* **工具链固定 `1.77.2`**：这是最后一版仍支持 Windows 7 的 Rust。用新版 Rust 编译会自动引入
  `api-ms-win-core-synch-l1-2-0.dll`（Win7 上不存在），这正是「缺依赖」的经典元凶。
* **二维码本地生成**（`qrcode` crate，纯 Rust）：不再联网，断网/内网也能出图，还按 DPI 放大到 380 px 更好扫。
* **程序清单内嵌**：声明 Vista~Win11 兼容 + 系统 DPI 感知，高分屏不糊、不被系统当「旧程序」做兼容性垫片。

### 实测导入表（最终产物只有这些依赖）

```
ADVAPI32.dll  GDI32.dll  KERNEL32.dll  msvcrt.dll  ntdll.dll  SHELL32.dll  USER32.dll  WINMM.dll
```

全部是 Windows 7 SP1 自带组件；**没有任何 `api-ms-win-*` / `vcruntime*` / `ucrtbase` / `.NET` / Python 依赖。**

---

## 二·补、v2.1：把「到点没动静」这条路堵死

v2.0 只有一条链路：注册表自启 → 常驻托盘 → 到点弹窗。**只要进程不在，就必然哑火。**

2026-12-11（周五）实测踩到：`HKCU\...\Run` 里的 `ClockOutReminder` 被清掉（安全软件/系统清理），
当天 10:08 开机没拉起进程，16:59 一次提醒都没有。事后只能靠翻注册表和配置文件反推。

同一天还查出真正的原因：`is_weekend()` 写成了 `weekday() >= 5`，而本项目 `weekday()` 是
「0=周日 … 6=周六」编号，于是**周五、周六被判成周末不提醒，周日反而会提醒**。
现已修为 `matches!(self.weekday(), 0 | 6)`，并把这 21 条日期写进 `--selftest` 用例。

v2.1 改成**双保险**：

| 机制 | 触发时机 | 职责 |
| --- | --- | --- |
| 注册表 `Run` 项 | 登录时 | 常驻托盘、面板倒计时、睡眠醒来补提醒 |
| 计划任务 `ClockOutReminder_Daily` | 每天 HH:MM | 拉起 `--fire`：程序没跑就自己起来并**立刻弹霸屏**；已在跑就只向已有实例发 `WM_APP_FIRE`，不会开第二个窗口 |

配套改动：

* **启动自愈**：每次启动检查注册表项与计划任务，缺失就按 `config.ini` 的期望值自动补回，并写日志。
  安全软件再删，下次启动补回来。
* **运行日志** `%APPDATA%\ClockOutReminder\run.log`：记录启动方式、工作日判定、触发/跳过原因、
  自启修复结果。以后「今天为什么没提醒」直接看日志即可，不用猜。
* **停监控按天生效**：手动点「停止监控」会记 `pause_date=今天`，计划任务当天也不再打扰；
  第二天自动恢复。避免「我明明关了它又弹」。
* **改时间同步任务**：面板里改 HH:MM，计划任务时间跟着改，不会兜底响在旧时间。
* **`--selftest` 自检**：把 21 个关键日期的「该不该提醒」判定和本机当前决策写进
  `%TEMP%\clockout_selftest.txt`，不弹窗、不驻留。

判定规则（与使用者口径一致）：**周一至周五正常提醒；法定节假日当天不提醒；调休补班的周六/周日提醒；
节前最后一个工作日（如 9/30）照常提醒。**

---

## 三、功能对照

| 功能 | 原版 | 重写版 |
| --- | --- | --- |
| 每日定时霸屏提醒 | ✅ 只在 `HH:MM` 整分相等时触发 | ✅ 到点触发；**睡眠/休眠错过后 90 分钟内补提醒** |
| 全屏置顶、ESC/Alt+F4 无效 | ✅ | ✅（`WM_CLOSE` 直接吞掉） |
| 扫码拉起钉钉考勤 | ✅ 联网取图 | ✅ **本地生成**，另加「在电脑上直接拉起钉钉」按钮 |
| 「我发誓我已经打卡成功了」才能关 | ✅ | ✅ 勾选后才 `EnableWindow` 关闭按钮 |
| 避开法定节假日与调休 | ✅ 数据止于 2026 | ✅ **内置 2024–2027**（2027 为国办 2026-11-05 通知），2028+ 退化为周一到周五并提示 |
| 系统托盘图标 + 右键菜单 | ✅ 仅「显示面板/退出」 | ✅ 增加「立即测试霸屏」「开启/关闭开机自启」，悬浮提示显示监控状态 |
| 开机自启 | ✅ 只能加不能删 | ✅ 可反复开关；**注册表 + 每日计划任务双保险**，被删自动补回 |
| 设置持久化 | ❌ 重启即丢 | ✅ `%APPDATA%\ClockOutReminder\config.ini` |
| 今日是否提醒的说明 | ❌ | ✅ 面板显示「今天 12月07日 周一 · 工作日，会按时提醒」 |
| 单实例 | ❌ 可开多个 | ✅ 再双击只唤出已有窗口 |
| 崩溃提示 | ❌ 静默退出 | ✅ `panic` 钩子弹窗给出错误信息 |

界面、配色、按钮布局、文案全部沿用原版（红 `#e74c3c`、绿 `#2ecc71`、蓝 `#3498db`、黄 `#FFF9C4`…），
字体按「微软雅黑 → 黑体 → 宋体 → 系统字体」逐级回退，英文版 Windows 也不会出现豆腐块。

---

## 四、目录结构

```
clockout-reminder/
├── Cargo.toml
├── rust-toolchain.toml     # 固定 1.77.2（Win7 兼容的关键）
├── build.rs                # 交叉编译时调用 windres 嵌入图标/清单/版本信息
├── build.sh                # 一键构建
├── resources/
│   ├── app.rc              # 图标 + 清单 + 版本信息
│   ├── app.manifest        # Vista~Win11 兼容声明 + DPI 感知
│   └── app.ico             # 不进仓库的二进制，用 tools/gen_icon.py 重新生成
├── tools/gen_icon.py       # 无依赖生成 ico
└── src/
    ├── main.rs             # 入口、单实例、消息循环、崩溃钩子
    ├── win32.rs            # 极简 Win32 FFI（无任何 GUI 框架）
    ├── ui.rs               # 主面板：布局、自绘按钮、监控计时
    ├── reminder.rs         # 霸屏窗口：二维码、承诺勾选、解锁逻辑
    ├── tray.rs             # 托盘图标（GDI 现画）+ 右键菜单
    ├── autostart.rs        # HKCU\...\Run + 每日计划任务（schtasks）读写与自愈
    ├── holiday.rs          # 中国节假日/调休表（2024–2027）
    ├── config.rs           # 配置读写（含自启期望态、停监控日期）
    ├── log.rs              # run.log 运行日志
    ├── qr.rs               # 二维码位图
    ├── fonts.rs            # 字体集合
    ├── timeutil.rs         # 日期换算（不依赖 chrono）
    └── util.rs             # 宽字符串、颜色、DPI、字体回退
```

代码量约 2000 行，无 `unsafe` 滥用之外的第三方运行时依赖（只用了 `qrcode` 一个纯 Rust 库）。

> `resources/app.ico` 是二进制，未入库；构建前先跑一次 `python tools/gen_icon.py` 生成。
> 没有该文件时 `build.rs` 会跳过资源嵌入，仍能编译出可用 exe，只是没有自定义图标。

---

## 五、自己编译

### Linux 交叉编译（推荐，产物最干净）

```bash
rustup toolchain install 1.77.2 --target x86_64-pc-windows-gnu
sudo apt install gcc-mingw-w64-x86-64-posix binutils-mingw-w64-x86-64 mingw-w64-x86-64-dev

python3 tools/gen_icon.py       # 生成 resources/app.ico
./build.sh                     # 只出 64 位
./build.sh all                 # 64 + 32 位
```

产物在 `dist/` 下。

> 32 位需要额外装 `gcc-mingw-w64-i686-posix binutils-mingw-w64-i686 mingw-w64-i686-dev`。

### Windows 本机编译

装 Rust 1.77.2 + `x86_64-pc-windows-gnu` 目标与 MinGW-w64（推荐 MSYS2 的 `mingw-w64-x86_64-gcc`），
然后 `cargo build --release --target x86_64-pc-windows-gnu`。

**不要用 `x86_64-pc-windows-msvc`**：MSVC 目标会带 `api-ms-win-crt-*` / `vcruntime140.dll` 依赖，
在没装运行库的 Win7 上照样起不来 —— 这正是要避免的问题。

---

## 六、已做的实测

在 Wine（Windows API 兼容层）+ Xvfb 里跑通并截图核对：

1. 主面板：标题、时间输入框、今日状态、复选框、状态色、四个圆角按钮、底部提示——布局与配色正常；
2. 点「开始监控」→ 状态变绿色「监控中 · 距 16:59 还有 1 小时 14 分」；
3. `--autorun` 启动 → 窗口隐藏、到点自动弹出全屏霸屏（并把 `last_reminder` 写进配置）；
4. 霸屏窗口：红色大标题、二维码、蓝色操作指引、承诺勾选 → 勾选后按钮由灰变绿并可关闭；
5. 截图里的二维码用 `zbarimg` 解码通过，内容为
   `dingtalk://dingtalkclient/page/link?url=https://attend.dingtalk.com/attend/index.html`；
6. 二次启动 → 只唤出已有窗口（单实例有效）；
7. 自启开关：写入后注册表值形如 `"Z:\tmp\app.exe" --autorun`，再点一次被正确删除；
8. 产物导入表核对（见上文），无任何 Win8+/运行库符号。

> 说明：Wine 不是真 Windows，托盘图标、系统音量提示音等在 Wine 下表现有限；这两项在真机上按标准
> `Shell_NotifyIcon` / `PlaySound` 调用，无特殊逻辑。

---

## 七、使用

1. 把 `打卡强提醒_x64.exe` 放到一个**固定且不会被清理**的目录（例如 `D:\Tools\打卡\`），
   不要放在下载目录或 `%TEMP%` —— 自启项记录的是绝对路径。
2. 双击运行 → 填时间（`16:59`，支持 `16：59` 全角冒号）→ 勾选「自动避开法定节假日与周末」→ **开始监控**。
3. 点「一键配置开机自启」写入当前用户注册表（不需要管理员权限，也不会触发 UAC）。
4. 关窗口 = 隐藏到托盘继续监控；托盘图标右键可「显示面板 / 立即测试霸屏 / 关闭开机自启 / 彻底退出」。
5. 配置文件：`%APPDATA%\ClockOutReminder\config.ini`，可直接用记事本改：

```ini
time=16:59
avoid_holidays=1
last_reminder=20261207   ; 当天是否已经弹过（自动维护）
```

6. 卸载：托盘「彻底退出」→ 删除 exe 和 `%APPDATA%\ClockOutReminder` → 注册表里
   `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 的 `ClockOutReminder` 项（用界面上的开关取消更省事）。

---

## 八、命令行参数

| 参数 | 用途 |
| --- | --- |
| （无） | 打开配置面板 |
| `--autorun` | 登录自启时用：静默启动、隐藏窗口、后台监控 |
| `--fire` | 计划任务调用：启动并**立刻**判定今天该不该提醒 |
| `--install-task` | 需 UAC：创建每日计划任务（面板上点自启时会自动请求提权调用） |
| `--selftest` | 不弹窗，把工作日判定表 + 本机状态写入 `%TEMP%\clockout_selftest.txt` |

---

## 九、已知限制

* 霸屏窗口是**真的全屏置顶且屏蔽 ESC/Alt+F4**，只能勾选「我发誓我已经打卡成功了」再点按钮关闭
  （与原版一致）。如果哪天手机/钉钉都不在手边，可以 `Ctrl+Alt+Del` 打开任务管理器结束进程。
* 节假日表是按国务院办公厅通知硬编码的，每年 11 月新一年安排公布后需要更新 `src/holiday.rs`
  （表外的年份不会误报，会退化为「周一到周五上班」并在面板上提示）。
* 只用主显示器做全屏（多屏时其余屏幕不受影响）。
* 32 位产物已编译并核对导入表，但没有 32 位实机可测；64 位版本是主推。
