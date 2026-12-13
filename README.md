<div align="center">
  <img src="assets/volti-icon-256.png" alt="Volti Icon" width="92" />
  <h1>Volti · 伏微</h1>
  <p>
    <strong>Windows 11 原生轻量无线外设电量监控工具</strong><br />
    纯 Rust + Direct2D 打造 · 覆盖鼠标 / 键盘 / 耳机 / 手柄 / 音箱 · 支持 2.4GHz / 蓝牙 / 星闪 / Xbox 等协议 · 全屏切出回收私有工作集低至 <b>0.10 MB</b>（常驻总工作集 <b>0.15–0.37 MB</b> / 私有提交 <b>4.84 MB</b>）、<b>0%</b> 空闲 CPU、<b>657.0 KB</b> 单文件即用
  </p>
  <p>
    <a href="https://github.com/EvanRar/Volti/releases/latest"><img alt="Release v0.2.9" src="https://img.shields.io/badge/release-v0.2.9-8CA3BE?style=flat-square" /></a>
    <a href="LICENSE"><img alt="License GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0-007EC6?style=flat-square" /></a>
    <img alt="Platform Windows 10/11 x64" src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-007EC6?style=flat-square" />
    <img alt="Binary 657.0 KB" src="https://img.shields.io/badge/size-657.0%20KB-44CC11?style=flat-square" />
    <img alt="Idle CPU ~0%" src="https://img.shields.io/badge/idle%20CPU-~0%25-44CC11?style=flat-square" />
    <img alt="Idle RAM 0.10 MB trimmed" src="https://img.shields.io/badge/idle%20RAM-0.10%20MB-6366F1?style=flat-square" />
  </p>
  <p>
    <b>简体中文</b> ·
    <a href="README_EN.md">English</a> ·
    <a href="README_TW.md">繁體中文</a> ·
    <a href="README_JA.md">日本語</a>
  </p>
  <p>
    <a href="https://github.com/EvanRar/Volti/releases/latest"><b>GitHub Releases 下载</b></a> ·
    <a href="https://gitee.com/Evanr5/Volti/releases"><b>国内镜像下载（Gitee Releases）</b></a> ·
    <a href="https://evanrar.github.io/Volti/">在线产品官网</a> ·
    <a href="docs/SUPPORTED_DEVICES.md">支持外设清单</a> ·
    <a href="CHANGELOG.md">更新日志</a>
  </p>
</div>

<br />

<p align="center">
  <img src="assets/showcase-hero-zh.png" alt="Volti 伏微 主视觉与双视图预览" width="100%" />
</p>

---

## 核心特性

- **原生融合 Win11 视觉**：面板与三级右键菜单采用 Direct2D + DirectWrite + DWM Transient Acrylic 渲染，随系统深浅色与壁纸通透融为一体，零 Chromium / Electron / WebView2 / .NET 运行时依赖。
- **覆盖 7 类常用桌面外设**：支持鼠标、键盘、头戴耳机、入耳式耳机、游戏手柄、触控笔与无线音箱，各设备可单独配置图标、命名与预警阈值。
- **即开即看的四种电量载体**：
  - **托盘图标**：默认以透明背景矢量 `V•` 标志静默常驻（悬停查看全部设备电量），也可在设置中切换「环形图标 / 渐变剪影 / 极简数字」及 `100% / 125% / 150%` 缩放，或开启多设备独立图标。
  - **任务栏内联条 & 桌面浮窗**：内建 5 套视觉居中的任务栏样式（内联 / 填充 / 环形 / 阵列 / 纯数字）与 4 套单层 Fluent 桌面悬浮卡（极简条 / 明细卡 / 焦点卡 / 四宫格）加原生亚克力右键菜单，点击直接弹出主面板；通过 `SetWinEventHook` 与无动画切换实现全屏零闪烁避让；系统设置采用 `外观 | 组件 | 常规` 三页签卡片化布局。
  - **双模式主面板**：「简约（Min）」一眼扫全设备，「专业（Pro）」展示协议路径、实时轮询策略与预估续航，顶部一键切换；支持无边框原位中文输入法重命名。
- **自适应轮询 + 智能免打扰**：根据电量区间与插线充电状态动态伸缩采样周期；`CfgMgr32` 零打开监听 USB 热插拔与息屏挂起；全屏应用时自动推迟普通低电提示，仅保留 `≤ 4%` 紧急预警。
- **多协议直连 + 自定义规则扩展**：兼容 2.4GHz HID、Logitech HID++、蓝牙 BLE / Classic、Apple AirPods 邻近广播、星闪 NearLink、Xbox One GIP / Xbox 360 XInput，同时内置 `--probe` 抓包工具与免重编译 `devices.ini` 规则。

---

## 多主题外观 · 托盘与任务栏微组件

> 支持深色 / 浅色 / 跟随系统主题，提供 **Acrylic 磨砂 / Mica 云母 / 纯色背景**，搭配 4 套透明底矢量托盘图标与 5 套任务栏内联组件样式：

<p align="center">
  <img src="assets/showcase-themes-zh.png" alt="Volti 多主题外观与桌面微组件样式展示" width="100%" />
</p>

---

## 交互设计与工程细节

<p align="center">
  <img src="assets/showcase-bento-zh.png" alt="Volti 交互设计与底层工程细节" width="100%" />
</p>

---

## 实测性能与体积（v0.2.9）

以下数据均基于 Release 产物（`target\release\volti.exe`，Windows 11 x64，16 逻辑核心实机真实采样）：

| 指标 | 实测数据 | 说明 |
| --- | --- | --- |
| **独立可执行文件** | **657.00 KB**（`672,768 B`） | 静态链接 `libvcruntime`（仅用系统内置 UCRT）、剔除 `Command`/`float fmt` 膨胀与路径前缀，开启 `/DEBUG:NONE` 与 `/OPT:ICF=10` |
| **便携压缩包（ZIP）** | **350.97 KB**（`359,391 B`） | 含 `volti.exe`、`LICENSE` 与第三方声明 |
| **安装程序（Inno Setup）** | **~2.25 MB** | 简体中文 / 英文双语自动适配，Per-User 安装无需 UAC 权限（GitHub Releases / CI 产物自带） |
| **全屏切出回收后私有工作集** | **0.06–0.13 MB**（自检 `0.34 MB`） | 连续 3 轮全屏切入/退出实测 `PrivWS` 稳定在 `0.10 MB`，隐藏/关闭菜单即释放 Acrylic 与 `D2dCanvas` 并回收工作集 |
| **静默常驻工作集 / 私有提交** | **0.15–0.37 MB WS / 4.84 MB Commit** | 主线程不跑 MTA COM、右键菜单关闭即销毁 `HWND`；更新检查完全隔离于 `--update-check-worker` 子进程 |
| **空闲及切窗 CPU 占用** | **0.00 ms / 3s（高频切换同样 0.00 ms）** | `SetWinEventHook` + `200 ms` 全屏恢复防抖与 `DWMWA_CLOAK` 原子重绘，空闲 `≥ 90s` 或息屏挂起全部定时器 |
| **单帧绘制耗时** | **~3.0 ms**（`3,038 µs`） | Direct2D 软件渲染，远低于 60Hz (`16.67 ms`) 与 120Hz (`8.33 ms`) 帧预算 |
| **PE 静态导入表** | **零 CRT / 零网络 / 零运行库依赖** | 无 `VCRUNTIME140.dll`，网络请求完全隔离在短命子进程中按需加载 |

---

## 下载与安装

前往 [**GitHub Releases**](https://github.com/EvanRar/Volti/releases/latest) 或 [**国内镜像下载（Gitee Releases）**](https://gitee.com/Evanr5/Volti/releases) 选择以下任一方式获取：

1. **安装版（推荐）**：下载 **`Volti-Setup-v0.2.9-x64.exe`**
   - 安装到 `%LOCALAPPDATA%\Programs\Volti`，**不弹出 UAC 权限框**；内置「简体中文 / English」语言选择框（按区域设置自动预选中文）；
   - 自动优雅关闭旧版本后覆盖升级，用户配置 `%APPDATA%\Volti\config.ini` 完整保留；
   - 支持从「Windows 设置 → 应用 → 已安装的应用」一键干净卸载。
2. **绿色便携版**：下载 **`Volti-v0.2.9-x64-portable.zip`** 或单个 **`volti.exe`**
   - 解压即运行；如需完全便携规则文件，将 `devices.ini` 放在 `volti.exe` 同目录即可。

---

## 使用小贴士

- **任务栏常驻与悬停卡片**：鼠标悬停在任务栏小组件上约 0.3 秒即可唤起原生 Fluent 毛玻璃状态卡片（实时查看所有设备电量、充电/休眠/预估续航）；左键展开主面板，右键唤起三级设置菜单。如果托盘图标被系统收进了右下角 `^` 箭头区，直接拖拽到任务栏即可常驻。
- **原位中文重命名与自定义图标**：在主面板点击任意设备进入详情页，即可直接输入中文设备名（回车保存 / 随时恢复默认）、切换 7 类外设矢量图标、调节低电阈值或隐藏闲置设备，改动毫秒级同步到任务栏与悬停卡片。
- **零打扰低功耗策略**：支持 `MchoseBy20B` 接收器零发包被动 HID 充电监听（插拔充电线秒变状态、不唤醒其他休眠外设）；键鼠空闲 ≥ 90 秒自动暂停非充电轮询，全屏游戏时放缓常规探测以守护 4K/8KHz 高回报率无线鼠标。
- **小众外设自主适配**：命令行运行 `volti.exe --probe` 或在设置页一键导出诊断报告，对照格式即可在 `devices.ini` 中零重编译新增协议规则。

> **关于 Windows SmartScreen 与内置更新**：
> - 开源个人项目暂未购买商业 EV 代码签名证书，首次运行新版本时若触发 Windows Defender SmartScreen 提示，可核对 Release 页面附带的 `SHA256SUMS.txt` 校验和，或自行从源码编译。
> - **内置双源轻量自更新**：Volti 内置零常驻依赖的 `WinHTTP` 更新器（可在 **设置 → 自动检查更新** 中一键关闭），支持 **Gitee / GitHub 双源自动切换**（简体中文系统优先走国内 Gitee 镜像并在异常时自动回退 GitHub），并强制使用 Windows `BCrypt` 校验 **SHA-256** 后原子替换本地程序、无感重启。

---

## 支持的外设生态总览

完整覆盖清单与自定义规则指南请参阅 [**支持的外设与协议清单**](docs/SUPPORTED_DEVICES.md)：

- **游戏手柄**：Xbox One / Series / Elite (GIP)、Xbox 360 (XInput)、GameSir（G7 Pro / Cyclone 2 / Super Nova / Nova 2 Lite）、Flydigi 飞智、Beitong 北通、Sony DualSense / DualShock 4、Switch Pro / Joy-Con、8BitDo 等。
- **无线鼠键**：Logitech HID++（Lightspeed / Bolt / Unifying）、Razer 90B / 耳机 PA、Corsair Bragi、SteelSeries、HyperX、ASUS ROG OMNI / Direct、Rapoo Gen1/Gen2/星闪、ATK / VXE / VGN、MCHOSE、ZOWIE、VAXEE、WLmouse、LAMZU、Keychron、WOBKEY、PMO、RongYuan F7（含休眠态电量保持）、VIA/QMK 键盘等。
- **无线耳机 & 蓝牙**：Apple AirPods / Beats BLE 邻近广播、Sony INZONE / PULSE 3D、Audeze Maxwell、JBL Quantum、Poly BT600、ATK N9 串口耳机，以及 Windows 蓝牙 GATT / PnP 与 USB-IF 标准 HID 电量设备。

---

## 隐私与安全声明

- **零遥测、零统计**：不收集任何设备序列号、使用习惯或系统信息；
- **只读最小联网**：仅在开启「自动检查更新」或手动点击「检查更新」时，按需加载 `winhttp.dll` 访问 Gitee Releases / GitHub Releases 公开元数据；
- **强制 SHA-256 校验**：任何自更新包在替换前必须通过 `SHA256SUMS.txt` 严格校验与 PE 合法性检查。

---

## 架构与从源码构建

```text
crates/
├── volt-model/    # 零 WinAPI 依赖的数据契约、颜色/主题枚举与自适应刷新模型
├── volt-core/     # HID/HID++/BLE/XInput/GIP 引擎、CfgMgr32 热插拔、配置、通知与 WinHTTP 自更新器
├── volt-ui/       # 原生 Direct2D / DirectWrite / DWM Acrylic 控件、纯矢量图标与托盘绘制
├── volt-app/      # volti.exe 正式主程序（内嵌图标、Manifest 与版本信息）
└── volt-gallery/  # 仅开发用 UI 控件预览沙盒（不随正式版发布）
assets/            # Volti 品牌标识、多分辨率 volti.ico 与多主题介绍图
site/            # 交互式双语产品官网源码（已发布至 https://evanrar.github.io/Volti/）
installer/         # Inno Setup Per-User 安装脚本
scripts/           # 图标生成、介绍图渲染、发布编译与一键打包脚本
```

### 本地编译与打包

需要 **Windows 10/11 x64**、**Rust 1.85+ (Edition 2024)** 与 **Visual Studio 2022+ C++ Build Tools**（含 Windows SDK `rc.exe`）；打包安装程序另需 **Inno Setup 6**：

```powershell
# 1. 运行全套编译与单元测试（54 项核心/UI/契约测试）
cargo check --workspace
cargo test --workspace

# 2. 编译单文件 Release（产物位于 target\release\volti.exe）
.\scripts\build-release.ps1

# 3. 生成正式发布包（dist\volti.exe、便携 ZIP、Inno 安装包与 SHA256SUMS.txt）
.\scripts\package-release.ps1

# 4. 硬件抓包诊断与无界面自检
.\dist\volti.exe --probe
.\dist\volti.exe --smoke-test
```

---

## 开源协议与协同致谢

- 本项目以 **[GNU General Public License v3.0 or later (GPL-3.0-or-later)](LICENSE)** 协议开源；
- 本项目由作者联合 **Google Gemini（Gemini 4 Neon 等）** 与 **OpenAI GPT（GPT-6.2 Astra 等）** 协同完成架构设计、底层 HID/WinRT 调试、Direct2D 界面打磨及跨仓自动化发布流编写；
- 第三方引用与协议声明请参阅 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)，安全漏洞反馈请参阅 [SECURITY.md](SECURITY.md)。
