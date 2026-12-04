<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/volti-wordmark-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="assets/volti-wordmark-light.svg">
    <img alt="Volti" src="assets/volti-wordmark-dark.svg" width="420">
  </picture>
</p>

<h3 align="center">Windows 11 原生轻量无线外设电量监控工具</h3>

<p align="center">
  纯 Rust + Direct2D 原生打造 · 2.4G / 蓝牙 / 星闪 / Xbox 手柄一处掌握 · 静默常驻 <b>0% CPU</b>、<b>~1.76 MB</b> 内存，<b>778 KB</b> 零运行库单文件
</p>

<p align="center">
  <b>简体中文</b>
  ·
  <a href="README_EN.md">English</a>
  ·
  <a href="https://github.com/EvanR/Volti/releases/latest"><b>Releases 下载</b></a>
  ·
  <a href="docs/SUPPORTED_DEVICES.md">支持外设清单</a>
  ·
  <a href="CHANGELOG.md">更新日志</a>
</p>

<p align="center">
  <a href="https://github.com/EvanR/Volti/releases/latest"><img alt="Version v0.2.0" src="https://img.shields.io/badge/version-v0.2.0-7E9FC2"></a>
  <a href="LICENSE"><img alt="License GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0--or--later-007EC6"></a>
  <img alt="Platform Windows 10/11 x64" src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-007EC6">
  <img alt="Binary 778 KB" src="https://img.shields.io/badge/size-778%20KB-44CC11">
  <img alt="Idle CPU 0%" src="https://img.shields.io/badge/idle%20CPU-0%25-44CC11">
  <img alt="Idle RAM ~1.76 MB" src="https://img.shields.io/badge/idle%20RAM-~1.76%20MB-6366F1">
</p>

---

## 核心特性

- **原生融合 Win11 视觉**：面板与三级右键菜单采用 Direct2D + DirectWrite + DWM Transient Acrylic 渲染，随系统深浅色与壁纸通透融为一体，不引入 Chromium / Electron / WebView2 / .NET 运行时。
- **即开即看的四种电量载体**：
  - **托盘独立 / 聚合图标**：支持「环形图标 / 渐变剪影 / 极简数字」三种样式与 `100% / 125% / 150%` 缩放，支持多设备各自常驻托盘，空载展示极简矢量 `V•` 徽标。
  - **任务栏内联条 & 桌面浮窗**：支持 8 套微组件样式，点击直接弹出主面板，充电中显示蓝色高亮与闪电角标，仅在全屏独占游戏/视频时自动避让。
  - **双模式主面板**：「简约（Min）」一眼扫全设备，「专业详细（Pro）」展示协议路径、实时轮询策略与设备状态，顶部一键切换；支持无边框原位输入法重命名、7 种设备图标自定义与设备隐藏。
- **自适应轮询（Adaptive Polling）+ 智能免打扰**：根据电量区间与插线充电状态动态伸缩采样周期；`CfgMgr32` 零打开监听 USB 热插拔与息屏暂停轮询；全屏应用时自动推迟普通低电提示，仅保留 ≤4% 紧急预警。
- **广泛外设即插即用**：内置统一多品牌 2.4GHz / 星闪 NearLink / 罗技 HID++ / Xbox One (GIP) & Xbox 360 (XInput) / 蓝牙 BLE 与 Apple AirPods 邻近广播解析，同时提供免重编译的 `devices.ini` 自定义规则与 `--probe` 抓包工具。

---

## 实测性能与体积（v0.2.0 Static-CRT）

以下数据均基于当前仓库源码编译的 **Static-CRT Release 产物**（`dist/volti.exe`，Windows 11 16 逻辑核心实机测试）真实采样：

| 指标 | 实测数据 | 说明 |
| --- | --- | --- |
| **独立可执行文件** | **777.50 KB**（`796,160 B`） | 静态链接 CRT，零 `VCRUNTIME140.dll` 等运行库依赖 |
| **便携压缩包（ZIP）** | **416.72 KB**（`426,725 B`） | 含 `volti.exe`、`LICENSE` 与第三方声明 |
| **安装程序（Inno Setup）** | **2.35 MB**（`2,465,830 B`） | Per-User 安装，无需管理员 UAC 权限 |
| **冷 / 热启动时间** | **101 ms / 45–61 ms** | 从启动到宿主窗口与面板句柄就绪 |
| **开机静默常驻内存** | **1.75–1.76 MB**（Private WS） | 首次后台采样完成自动触发工作集修剪（总 WS 仅 `7.16 MB`） |
| **空闲 CPU 占用** | **0.0000%**（`0.0 ms` 累计 CPU） | 10 秒静态空闲窗口零轮询唤醒；后台等待完全挂起 |
| **面板唤出 / 单帧绘制** | **1 ms 唤出 / 2.61–3.99 ms 绘制** | 远低于 60Hz (`16.67 ms`) 与 120Hz (`8.33 ms`) 帧预算 |
| **PE 静态导入表** | **零网络 / 零 CRT 静态依赖** | `winhttp.dll` 与 `bcrypt.dll` 仅在更新时按需加载并立即卸载 |

---

## 下载与安装

前往 [GitHub Releases](https://github.com/EvanR/Volti/releases/latest) 选择以下任一方式获取（当前处于 `0.x` 积极迭代阶段）：

1. **安装版（推荐）**：下载 **`Volti-Setup-v0.2.0-x64.exe`**
   - 安装到 `%LOCALAPPDATA%\Programs\Volti`，**不弹出 UAC 权限框**；
   - 自动优雅关闭旧版本后覆盖升级，用户配置 `%APPDATA%\Volti\config.ini` 完整保留；
   - 支持从「Windows 设置 → 应用 → 已安装的应用」一键干净卸载。
2. **绿色便携版**：下载 **`Volti-v0.2.0-x64-portable.zip`** 或单个 **`volti.exe`**
   - 解压即运行；如需完全便携规则文件，将 `devices.ini` 放在 `volti.exe` 同目录即可。

> **关于 Windows SmartScreen 与自动更新**：
> - 开源个人项目暂未购买商业 EV 代码签名证书，首次运行新版本时若触发 Windows Defender SmartScreen 提示，可核对 Release 页面附带的 [`SHA256SUMS.txt`](https://github.com/EvanR/Volti/releases/latest) 校验和，或在 GitHub Actions 公开构建记录下自行从源码编译。
> - **内置轻量自更新**：Volti 内置零常驻依赖的 `WinHTTP` 更新器（可在 **设置 → 自动检查更新** 中一键关闭）。触发升级时将从 GitHub Releases 下载新版并强制使用 Windows `BCrypt` 校验 **SHA-256** 后，原子替换本地程序并无感重启。

---

## 支持的外设生态总览

Volti 结合了 [Octans](https://github.com/s0ng1v/Octans) 与 [Wireless-Device-Battery-Monitor-CN](https://github.com/fuyue521/Wireless-Device-Battery-Monitor-CN) 的协议研究成果，完整覆盖列表请参阅 [**支持的外设与协议清单**](docs/SUPPORTED_DEVICES.md)：

- **游戏手柄**：Xbox One / Series / Elite (GIP)、Xbox 360 (XInput)、GameSir（G7 Pro / Cyclone 2 / Super Nova / Nova 2 Lite）、Flydigi 飞智、Beitong 北通、Sony DualSense / DualShock 4、Switch Pro / Joy-Con、8BitDo 等。
- **无线鼠键**：Logitech HID++（Lightspeed / Bolt / Unifying）、Razer 90B / 耳机 PA、Corsair Bragi、SteelSeries、HyperX、ASUS ROG OMNI / Direct、Rapoo Gen1/Gen2/星闪、ATK / VXE / VGN、MCHOSE、ZOWIE、VAXEE、WLmouse、LAMZU、Keychron、WOBKEY、PMO、RongYuan F7（含休眠态电量保持）、VIA/QMK 键盘等。
- **无线耳机 & 蓝牙**：Apple AirPods / Beats BLE 邻近广播、Sony INZONE / PULSE 3D、Audeze Maxwell、JBL Quantum、Poly BT600、ATK N9 串口耳机，以及 Windows 蓝牙 GATT / PnP 与 USB-IF 标准 HID 电量设备。

---

## 隐私与安全声明

- **零遥测、零统计**：不收集任何设备序列号、使用习惯或系统信息；
- **只读最小联网**：仅在开启「自动检查更新」或手动点击「检查更新」时，按需加载 `winhttp.dll` 访问 GitHub Releases 公开元数据；
- **强制 SHA-256 校验**：任何自更新包在替换前必须通过 `SHA256SUMS.txt` 严格校验与 PE 合法性检查。

---

## 架构与从源码构建

```text
crates/
├── volt-model/    # 零 WinAPI 依赖的数据契约、颜色/主题枚举与自适应刷新模型
├── volt-core/     # HID/HID++/BLE/XInput/GIP 引擎、CfgMgr32 热插拔、配置、通知与 WinHTTP 自更新器
├── volt-ui/       # 原生 Direct2D / DirectWrite / DWM Acrylic 控件、纯矢量图标与托盘绘制
├── volt-app/      # volti.exe 正式主程序（不含调试画廊，静态链接 CRT + 内嵌图标与版本清单）
└── volt-gallery/  # 仅开发用 UI 控件预览沙盒（不随正式版发布）
assets/            # Volti 品牌 SVG 标识与多分辨率 volti.ico
installer/         # Inno Setup Per-User 安装脚本
scripts/           # 图标生成、静态 CRT 发布编译与一键打包脚本
```

### 本地编译与打包

需要 **Windows 10/11 x64**、**Rust 1.85+ (Edition 2024)** 与 **Visual Studio 2022+ C++ Build Tools**（含 Windows SDK `rc.exe`）；打包安装程序另需 **Inno Setup 6**：

```powershell
# 1. 运行全套编译与单元测试（37 项核心/UI/契约测试）
cargo check --workspace
cargo test --workspace

# 2. 编译静态 CRT 单文件 Release（产物位于 target\release\volti.exe）
.\scripts\build-release.ps1

# 3. 生成正式发布包（dist\volti.exe、便携 ZIP、Inno 安装包与 SHA256SUMS.txt）
.\scripts\package-release.ps1

# 4. 硬件抓包诊断与无界面自检
.\dist\volti.exe --probe
.\dist\volti.exe --smoke-test
```

---

## 版本规划路线图

- **`v0.1.0`**（已完成）：核心多协议轮询引擎、Win11 Fluent Acrylic 双视图面板、任务栏组件与多种托盘样式。
- **`v0.2.0`**（当前版本）：正式更名 **Volti** 与 `V•` 纯矢量品牌资产、Static-CRT 零运行库发布、开机 `< 2 MB` 内存修剪 + 非输入窗 IME 解绑、WinHTTP + SHA-256 热更新器、Inno Setup / 便携 ZIP 一键打包与 GitHub CI 流水线。
- **`v0.3.0`**（规划中）：扩展更多真机抓包外设与充电态识别（如更多国产三模键鼠/手柄细节校准）、支持 `--list-json` 轻量命令行查询、完善多设备规则引导。
- **`v0.4.0`**（规划中）：接入 Winget / Scoop 包管理器自动同步、长周期休眠唤醒与多屏高 DPI 专项压测。
- **`v1.0.0`**：主流品牌与常见场景回归验证完毕后的首个长期稳定版。

---

## 开源协议与致谢

本项目基于 **[GNU General Public License v3.0 or later (`GPL-3.0-or-later`)](LICENSE)** 开源。协议调研与致谢详情见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
