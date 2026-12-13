# Changelog

All notable changes to **Volti · 伏微** are documented in this file.
The format loosely follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.9] - 2026-12-13

### 修复与优化
- **彻底解决开启/隐藏悬浮组件与菜单后的资源及 CPU 滞留**：
  - 为桌面悬浮组件（`WidgetWindow`）加上 `WS_EX_NOACTIVATE` 与 `MA_NOACTIVATE`，点击或拖动不再触发系统前景焦点与文本输入法框架（TSF）加载；同时拆分 `WM_CONTEXTMENU` 防止右键重复弹窗，并补充 `WM_CAPTURECHANGED` 防止异常丢捕获卡拖动。
  - 主 UI 线程移除 `CoInitializeEx(COINIT_MULTITHREADED)`，仅在 `--probe`、`--smoke-test`、导出诊断短线程及后台采集线程按需使用 MTA；沙盒实测前台 30 次高频切换 CPU 从 `15.63 ms / 3s` 降至 **`0.00 ms / 3s`**。
  - 右键菜单（`FluentMenuWindow`）取消对隐藏子菜单预先开启 Acrylic，并在关闭后通过 `MCMD_MENU_CLOSED` 彻底销毁全部 3 个菜单 `HWND`（实测连续 5 次开关零句柄 / GDI / USER 泄漏）；主面板与悬停卡片隐藏时调用 `clear_window_chrome` 释放 DWM Acrylic 合成状态，并即时停掉 `TIMER_CARET`。
  - 新增 `sync_dock_timer` 与 `sync_foreground_hook`，任务栏组件关闭时停用 `TIMER_DOCK_SYNC`，两类桌面/任务栏组件均关闭时自动注销 `SetWinEventHook`；销毁桌面悬浮组件后立即回收工作集（由 `1.83 MB` 降至 `0.23 MB`）。
- **修复全屏退出后任务栏组件短暂左偏、闪烁及空闲内存不回收**：
  - 任务栏快路径缓存新增 `TrayNotifyWnd` 矩形（`last_notify_rc`）比对，仅坐标偏移时直接 `SetWindowPos` 零重绘挪位；全屏恢复引入 `200 ms` 防抖延迟（`TIMER_DOCK_SETTLE`）等待系统托盘完成重排后再显示，并在 `350 ms` 后补做一次 `TIMER_DOCK_POST_SETTLE` 兜底对齐。
  - 在任务栏组件全屏隐藏、位移与无重绘恢复分支全量补齐 `schedule_ws_trim` 工作集回收。
  - 桌面悬浮组件新增 `DWMWA_CLOAK`（`set_window_cloaked`）原子显示路径：先在 Cloak 隐身状态下完成 Acrylic 与 Direct2D 同步首帧绘制再一次性取消 Cloak，消除切出全屏后的空白闪烁，并将空闲回收由 `1200 ms` 缩至 `500 ms`。连续 3 轮全屏切入/退出实测私有工作集稳定回落至 **`0.06–0.13 MB`**。

## [0.2.8] - 2026-12-10

### 新增与优化
- **全新单层 Win11 Fluent 桌面悬浮组件与原生右键菜单**：彻底消除旧版双层嵌套边框，重构为 **极简条 / 明细卡 / 焦点卡 / 四宫格** 4 套高完成度卡片（同步统一至设置页「组件」分段选择器）；右键改用与托盘同源的 `FluentMenuWindow` 原生亚克力菜单，支持全屏自动隐藏与闲置 `1.2s` 后自动释放 `D2dCanvas` 并回收工作集。
- **任务栏组件视觉居中与无闪烁全屏恢复**：收紧任务栏嵌入留白并按图标与文字渲染边界精准居中；通过 `DWMWA_TRANSITIONS_FORCEDISABLED` 禁用显示过渡动画、零重绘恢复显示并向上遍历最多 64 个顶层窗口修复 Z-order，彻底消除从全屏播放/游戏切出后的闪烁与丢失现象。
- **子进程隔离自动更新（`--update-check-worker`）**：后台更新检查独立拉起短命子进程完成后立即退出，主进程终身不加载 `winhttp.dll` / `WS2_32.dll` / `schannel.DLL` 等网络与 TLS 栈；常驻私有提交内存由 `11.35 MB` 降至 `~4.5–5.0 MB`、线程数由 `21` 减至 `12`。
- **事件驱动全屏感知与空闲暂停**：改用 `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` 毫秒级响应前台切换与浏览器内全屏（窗口矩形变化检测），兜底定时器放宽至 `2000 ms` 并在用户闲置 `≥ 90s` 或息屏时自动挂起。
- **Stable Rust 深度体积瘦身**：改用 `CreateProcessW` 与 `WriteFile` 直写消除 `std::process::Command`（`BTreeMap`）与 `stdout` 缓冲依赖，精简 `to_ini` / `generate_probe_report` / 模型层 `std::fmt` 与浮点格式化，并在发布构建开启 `--remap-path-prefix`，单文件体积从 `715.0 KB` 压降至 **`654.5 KB`**（`-60.5 KB` / `-8.5%`）。

### 修复
- **修复空闲 CPU 飙升与全屏检测开销**：调优检测链路，`GetWindowRect` 先于高耗时 `DwmGetWindowAttribute` RPC，栈上零分配 UTF-16 类名比对搭配前台与托盘状态缓存，大幅降低后台轮询唤醒成本。

## [0.2.7] - 2026-12-09

### 新增与优化
- **设置页分组与留白重构**：将设置页重新规划为 **`外观 | 组件 | 常规`** 三个清晰页签，统一采用 Fluent 圆角分组卡片、细分割线与更宽裕的行间距，显著改善拥挤感与视觉层次。
- **预计续航算法全面重构**：改为按电量真实跳变沿（Edge-to-Edge）采样，并对 180 秒心跳过滤、首次启动边界截断、外设休眠暂停计时（`Stale` 不计入放电）、充电期间保留历史学习速率、已充满（`已充满`）状态以及跨重启放电锚点持久化做了完整优化，消除偏差与长期卡在“正在估算”的问题。
- **定时检查更新与交互式升级提醒**：支持 `关闭 / 每天 / 每周` 自动检查频率；发现新版本后在首页顶部弹出更新摘要与确认卡片（`立即更新 / 稍后 / 跳过此版`）以及非免打扰模式下的可点击托盘气球通知；修复自升级重启拉起时的单实例互斥锁竞态问题。

### 修复
- **修复全屏时任务栏小组件上浮遮挡**：将小组件 Z-order 严密锚定在 `Shell_TrayWnd` 正上方一位而非强占最顶层，配合 `400 ms` 全屏检测（涵盖 D3D 全屏状态、任务栏上方 64 层窗口扫描、DWM Cloaked 与穿透层过滤及任务栏自动隐藏），全屏游戏/视频/开始菜单弹出时自动隐藏不挡视野。
- **修复启明星 2 蓝牙模式误报 10% 电量**：将蓝牙模式下伪装成 `045E:02E0` 且 XInput 为空（`00:00`）的 Windows `100/1000` 假占位电量标记为未上报（`—`），不再错误触发红色低电告警，并补全经典蓝牙 HID (`{00001124}`) 识别。

## [0.2.6] - 2026-12-04

### 新增与优化
- **原生 Win11 Fluent 毛玻璃悬停卡片**：将任务栏组件悬停提示重做为与主面板、右键菜单同源的 DWM Chrome 窗口（自动适配深浅主题与 Acrylic / Mica / 纯色背景、系统圆角与阴影），直观展示每台设备图标、名称、充放电/休眠/预估续航状态与电量百分比，并在悬停期间同步被动更新。
- **悬停后工作集自动回落**：修复鼠标仅悬停任务栏组件后工作集停留在 4~6 MB 不下降的问题；每次重绘与隐藏卡片 400 ms 后自动执行 `K32EmptyWorkingSet` 释放临时渲染页面。
- **全流程中文 Release 更新日志**：GitHub Releases 与 Gitee Releases 发布页自动从 `CHANGELOG.md` 提取并展示中文更新说明。
- **构建与镜像上传加固**：Release 链接追加 `/DEBUG:NONE` 与 `/OPT:ICF=10`；Gitee Releases 同步脚本改用 `--http1.1` + `--tlsv1.2` + `Expect:` 清空并加入指数退避重试，避免跨境上传大包断流失败。
- **实测基准与使用贴士更新**：重新实测单文件/安装包体积与空载驻留内存/CPU 数据，补充多语言使用贴士与 AI 协同说明。

### 修复
- **设备重命名/图标切换立即生效**：修复详情页内联重命名确认或恢复默认后主窗口用旧快照覆盖界面的问题；新增零 HID 通信的 `VoltEngine::rebuild_snapshots` 快路径，改名、换图标或恢复隐藏设备均 0 ms 同步至主面板、任务栏组件与悬停卡片且不唤醒休眠外设。

## [0.2.5] - 2026-12-04

### Added & Improved
- **Zero-TX Passive HID Charge/Unplug Listener (`PassiveHidWatcher`)**: Added a read-only overlapped HID input listener for `MchoseBy20B` wireless dongles (e.g. `3554:FA09`), decoding unsolicited `0x0A` and `0x4A` push frames so cable plug/unplug updates taskbar/tray status in under 100 ms with 0% idle CPU and zero wakeups to sleeping peripherals.
- **Multi-Channel OS Plug/Unplug Notifications**: Added `GUID_DEVINTERFACE_USB_DEVICE` and `GUID_DEVINTERFACE_BLUETOOTH_DEVICE` listeners alongside HID notifications (`WM_DESTROY`-safe cleanup).
- **Peripheral-Safe Adaptive Polling Scheduler**: Scaled `Adaptive` cadence to `20s` Charging / `30s` Urgent / `60s` Low / `120s` Normal with `300s` Stale backoff, paused active HID polls during user idle (`>= 90s` unless charging) with a `1.5s` wake-from-idle refresh, and throttled non-urgent polling to `>= 180s` during fullscreen games to protect 4K/8KHz mouse polling stability.

### Fixed
- **Stable Device Ordering in Taskbar Widget, Tray, and Flyout**: Replaced dynamic online/battery-percentage sorting with a fixed hardware-identity order (`kind` -> `name` -> `id`) and allowed primary tray selection to keep `Stale` (temporarily sleeping) peripherals in place, stopping icons from jumping back and forth whenever a wireless mouse enters sleep or battery percentages cross.
- **Instant Ghost-Charging Clearance**: Dropped missing `UsbWired` devices immediately and cleared lingering `PowerState::Charging` / rise inference whenever a peripheral disappears or enters wireless sleep.

## [0.2.4] - 2026-12-04

### Fixed
- **Crash Fix on Chinese / Multi-Byte Bluetooth Device Names**: Replaced unsafe UTF-8 byte-index slicing in `clean_bt_name` (which panicked when substring lengths landed inside multi-byte characters such as `"蓝牙耳机"`) with char-boundary-safe truncation (`checked_sub` + `is_char_boundary`), and guarded inline rename selection slicing in `flyout.rs`.
- **Eliminated False Post-Unplug "Charging" Popups**: Refined charging-rise inference so post-sleep wakeup jumps and single-poll percentage rebounds no longer falsely trigger "Charging"; requires two consecutive live rises while continuously online.
- **Automatic Background Taskbar Refresh on Cable Plug/Unplug**: Shortened default adaptive background cadence (`15–30s`, capped `Stale` backoff at `45s`) and listened to `DBT_DEVNODES_CHANGED` with dual `700 ms` + `2800 ms` follow-up rescans so taskbar widgets update automatically without opening the flyout.

## [0.2.3] - 2026-12-04

### Added & Improved
- **Upgraded Array Taskbar Pill Style (`WidgetStyle::Array`)**: Rebuilt the Array taskbar bar into a rounded glass pill container with a crisp mini device icon on top, bold colored battery digits below, and 1px vertical dividers between devices.
- **Crisp Redesigned Flyout & Menu Glyphs**: Replaced the header `Refresh`, `Settings` (6-tooth Fluent gear), and `Pin` icons with clean, larger (`18.5 DIP`), higher-contrast vector paths, and enlarged row chevrons for visual clarity.
- **Visible & Persistent Endurance Estimation**: Displayed live `正在估算` / `Estimating` feedback in Pro overview rows, added a dedicated **预估续航** strip to the Device Detail card, accelerated initial estimates (`≥ 1%` drop over `≥ 5 min`), and persisted learned per-device `drain_rate` across restarts in `config.ini`.
- **Rationalized Settings vs. Tray Menu Architecture**: Streamlined the tray right-click menu to 2 concise levels (Quick actions, Flyout mode, Taskbar bar styles `内联 / 填充 / 环形 / 阵列 / 纯数字`, Floating widget toggle, Settings, Updates, Exit), while organizing in-app Settings into 3 structured cards (**外观与主题** / **任务栏与托盘** / **通知与常规**) with a direct 5-option Taskbar Bar style selector.
- **RongYuan `0x82` & Charging Detection Fixes**: Added `0x82` charging status queries for RongYuan F7 (`3151:5045`) dongles/mice, universal battery-rise charging inference, immediate fresh HID polling when opening the flyout after `> 8s` idle, and Chinese regional locale detection (`GetUserDefaultLCID`) for Gitee primary update routing.
- **Installer Bilingual Selection Fix**: Switched Inno Setup to `LanguageDetectionMethod=locale`, `UsePreviousLanguage=no`, and `ShowLanguageDialog=yes` so `zh-CN` regional systems running English Windows UI still pre-select Simplified Chinese and offer the EN/ZH selector.

## [0.2.2] - 2026-12-04

### Added
- **Dual-Source Self-Updater (`Gitee / GitHub` Auto-Fallback)**: Upgraded `volt-core::updater` to automatically switch between Gitee Releases (`Evanr5/Volti`) and GitHub Releases (`EvanRar/Volti`) — preferring Gitee first on Simplified Chinese Windows locales and falling back transparently across mirrors for both metadata and binary downloads, while always enforcing `BCrypt` SHA-256 verification against `SHA256SUMS.txt`.
- **Automated Gitee Releases Mirroring**: Added `scripts/sync-gitee-release.ps1` and wired it into `.github/workflows/release.yml` so every tagged release mirrors source/tags and publishes all 4 Windows artifacts directly to [Gitee Releases](https://gitee.com/Evanr5/Volti/releases).
- **Live Product Website & Mirror Download Links**: Enabled GitHub Pages at `https://evanrar.github.io/Volti/` and added direct China Mirror (Gitee Releases) download links across all READMEs and `site/`.

### Fixed
- **Asset JSON Key-Ordering Compatibility**: Replaced offset-window asset matching in `extract_asset_url` with a brace-depth JSON object scanner that resolves asset URLs regardless of field order (fixing Gitee API v5 responses where `browser_download_url` precedes `name`) and ignores nested `uploader` objects.
- **Broken Static Doc Links**: Replaced repository-relative `site/index.html` links in READMEs with the live hosted product website URL.

## [0.2.1] - 2026-12-04

### Added
- **Chinese Display Name (`Volti · 伏微`) & Showcase Suite**: Introduced **伏微** as the Chinese showcase/documentation brand name (keeping pure **Volti** inside the binary UI), multi-theme showcase graphics, multi-language docs (`README.md`, `README_EN.md`, `README_TW.md`, `README_JA.md`), and the interactive `site/` product showcase.

### Improved
- **Deep Idle Memory & Binary Size Trim**:
  - Added zero-cost HID/XInput pre-checks to avoid activating `Windows.Gaming.Input` WinRT/threadpools when no gamepad is attached (and excluded virtual `045E:0111` HID VHF drivers), and skipped WinRT Bluetooth queries for PnP-confirmed offline devices.
  - Switched DirectWrite (`DWriteCreateFactory`, 17 `IDWriteTextFormat` styles unified onto `Segoe UI Variable Text`, `ID2D1Layer`) to lazy on-demand creation, detached top-level IME on `VoltiQuickFlyoutWindow`, added a taskbar-bar FNV-1a render cache, released hidden flyout DIB buffers immediately, shortened idle trim timer to `400 ms`, and delayed background auto-update checks to 5 minutes post-launch.
  - Deduplicated protocol ID formatters, stripped runtime `Debug` formatting tables, and tightened `/OPT:ICF=4` linker flags, reducing release binary size to `669 KB` and idle Private Working Set to `0.05–0.14 MB` (`0.56 MB` post-close).

## [0.2.0] - 2026-12-04

### Added
- **Global Rebrand & Pure Vector Visual Identity (`V•`)**: Renamed the application to **Volti** (`volti.exe`) with pure-vector glass squircle application icon (`assets/volti.ico` across `16..256` px), vector `V•` default tray glyph, and light/dark README SVG wordmarks.
- **Zero-Static-Import Self-Updater**: Added dynamic `winhttp.dll` + `bcrypt.dll` release checker (`EvanRar/Volti`) in `volt-core::updater` with strict SHA-256 checksum verification (`SHA256SUMS.txt`), atomic `.exe.old` / `.exe.new` in-place replacement, Settings UI integration, tray menu shortcut, and non-intrusive auto-check toggle.
- **Formal Windows Packaging & Resources**: Added Windows version/manifest/icon resources (`volti.rc` + `volti.manifest`), static CRT release compilation (`+crt-static`, zero `VCRUNTIME140.dll` runtime dependency), Per-User Inno Setup installer (`installer/volti.iss`), portable ZIP packager (`scripts/package-release.ps1`), and `SHA256SUMS.txt` generation.
- **Open-Source Repository & CI/Release Automation**: Added bilingual documentation (`README.md`, `README_EN.md`, `docs/SUPPORTED_DEVICES.md`, `CONTRIBUTING.md`, `SECURITY.md`), issue templates (including `--probe` hardware request), and GitHub Actions CI & tag-release workflows.

### Improved & Fixed
- **Post-Boot Idle Memory Optimization**: Added one-shot `K32EmptyWorkingSet` trim after the initial background poll when the flyout stays closed, and detached IME (`ImmAssociateContext`) from non-input host/bar/menu/widget windows.
- **Legacy Config & Autostart Migration**: Seamless automatic migration from `%APPDATA%\Volt\config.ini` / `devices.ini` to `%APPDATA%\Volti\` while cleaning legacy `Volt` registry Run entries.
- **RongYuan F7 Sleep Retention**: Preserved battery level and `Stale` connection state when a RongYuan 2.4 GHz dongle (`3151:5045` etc.) reports peripheral sleep (`d[4] != 0` / `d[3] != 0`) instead of dropping the device.
- **HID Read Timeout Handling**: Fixed `HidHandle::read_input` returning `Some(0)` instead of `None` on overlapped timeout cancellation.

## [0.1.0] - 2026-12-03

### Added
- Initial Rust multi-crate architecture (`volt-model`, `volt-core`, `volt-ui`, `volt-app`, `volt-gallery`).
- Multi-vendor peripheral engine covering 2.4 GHz HID dongles, Logitech HID++ 1.0/2.0, Bluetooth/BLE & Apple AirPods proximity frames, Xbox One GIP (`Windows.Gaming.Input`), Xbox 360 (`XInput`), and `devices.ini` custom rules.
- Windows 11 Direct2D + Transient Acrylic quick flyout (`Compact` / 简约 & `Pro` / 专业 views, inline IME rename, 7-icon override), Fluent 3-level context menu, layered taskbar inline bar, desktop mini widget, Adaptive Polling scheduler, and Smart Fullscreen DND.
