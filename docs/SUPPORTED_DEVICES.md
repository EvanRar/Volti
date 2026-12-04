# Volti 支持的外设与协议清单

**Volti** 原生内置统一外设协议表（`volt-core/src/protocols.rs`）、罗技 HID++ 1.0/2.0 扫描器（`hidpp.rs`）、Windows 蓝牙 / BLE 与 AirPods 广播解码（`bluetooth.rs`）、Xbox One GIP + Xbox 360 XInput（`gamepad_os.rs`），以及无需重编译即可扩展的自定义规则引擎（`devices.ini`）。

> 说明：无线外设硬件版本与接收器固件众多，未实际接入过的细分型号可能需要在具体设备上进一步校准。如遇到未识别或数值不准，欢迎使用面板内的 **设置 → 导出硬件诊断报告 (`probe.txt`)** 或 `volti.exe --probe`，并通过 [Device Support Request](https://github.com/EvanRar/Volti/issues/new/choose) 提交适配。

---

## 1. 游戏手柄（2.4GHz / 有线 / 蓝牙 / 系统协议）

| 品牌 / 生态 | 覆盖型号与协议说明 |
| --- | --- |
| **Xbox 生态** | Xbox One / Xbox Series X\|S / Elite 无线手柄（Windows.Gaming.Input / GIP）；Xbox 360 手柄与兼容适配器（XInput `xinput1_4.dll`），支持混合双协议并过滤虚拟回声耳机项 |
| **GameSir 盖世小鸡** | G7 Pro（USB / 2.4GHz `Report 0x10` & `ZZZ` 变体）、Cyclone 2 / 通用 `0xFFF0` 系列、Super Nova / Tarantula Pro、Nova 2 Lite / Nova Lite 2（已显式隔离 G8 Plus `3537:1014` 震动端口避免误触） |
| **Flydigi 飞智** | Vader 5 Pro、Apex 5 / Apex 6、V2 Vendor 2.4G 接口及 V1 DInput 适配 |
| **Beitong 北通** | Kunpeng KP40（2.4GHz 私有协议）、KP20（解密帧） |
| **Sony PlayStation** | DualSense / DualSense Edge（USB / 蓝牙精确电量 + 充电态）、DualShock 4 / v2 / 官方无线适配器 |
| **Nintendo / 8BitDo / 其他** | Switch Pro Controller、Joy-Con (L/R)、8BitDo 2.4G/蓝牙手柄、Valve Steam Controller (`1304`/`1305`)、NVIDIA SHIELD、Amazon Luna、SInput 手柄 |

---

## 2. 无线鼠标（2.4GHz 接收器 / 星闪 NearLink / 有线）

| 品牌 | 覆盖平台与典型支持型号 |
| --- | --- |
| **Logitech 罗技** | Lightspeed / Bolt / Unifying / Nano 全系 HID++ 2.0 & 1.0 鼠标（如 GPW / G PRO / G502 / G903 / G304 / MX 系列等，支持精准电压拟合曲线） |
| **Razer 雷蛇** | Razer 90B 协议无线鼠标全系（DeathAdder / Viper / Basilisk 等） |
| **Corsair / SteelSeries / HyperX / MSI / NZXT / Cooler Master** | Corsair Bragi / Slipstream / Legacy NXP（Dark Core Pro SE、M75 等）；SteelSeries Rival 3 (Gen 1/2)、Aerox Wireless；HyperX Pulsefire Haste 2；MSI VERSA 300 Elite / VERSA PRO；NZXT Lift Elite；Cooler Master MM712 / MM731 |
| **ASUS ROG / ZOWIE / VAXEE / Finalmouse / Ninjutso / Sprime** | ROG OMNI 双模接收器 (`0B05:1ACE`)、Harpe II Ace 与 Direct 1207 无线鼠标；ZOWIE EC-CW / U2 / DW；VAXEE 无线鼠标；Finalmouse UltralightX；Ninjutso Sora V2 / V3 / Ten；Sprime PM1 |
| **Sinowealth / CompX / 轻量化电竞鼠标** | Arbiter Studio Akitsu (全系)、Glorious Model O Wireless、WLmouse Beast X、G-Wolves 8K、LAMZU Maya X / Inca、Endgame Gear 4K / XM2we、Scyrox、Pulsar、Hitscan Hyperlight、HECATE、i-Rocks M31R、AJAZZ AJ199、Dareu A950 / A955 |
| **Rapoo / ATK / VXE / VGN / MCHOSE** | Rapoo Gen2 Report 7（VT 系列）、Gen1 `0xBA`（VT9 Pro/Air、MT760 NL 星闪）、Vision AP；VGN Dragonfly King / Falcon 3 / F1 V2；ATK / VXE 星闪 NearLink / Holtek / Nordic 54L15 / nRF52840 / `FF04` 全系；MCHOSE M7 / A7 / L7 / G3 / G7 / A5 Pro Max |
| **国内公模与热门外设** | WOBKEY Rainy S1 / Akko 荣圆 `F7`（支持休眠保留最后电量）、AULA SC580、Delux M618XSD / M800 Pro、EWEADN A5 / X23 Pro、LEOBOG/AJAZZ、Valkyrie VK、Machenike / ThundeRobot、INCOTT G23/G24、Attack Shark / Inphic、CHAOS |

---

## 3. 无线键盘（2.4GHz / 有线 / QMK）

| 品牌 / 平台 | 覆盖协议与典型支持 |
| --- | --- |
| **Logitech / Razer / Corsair / SteelSeries / ASUS ROG** | 罗技 HID++ 无线键盘、Razer 90B 无线键盘、Corsair K65 PLUS Wireless (Bragi)、SteelSeries Apex Pro TKL / Mini、ROG OMNI 键盘与 Azoth / Azoth Extreme / Scope II 96 / Falchion 系列 |
| **Keychron / WOBKEY / PMO / CHERRY / Alienware / DURGOD** | Keychron 无线键盘 (`D028`/`D048`)；WOBKEY Rainy75 V2；PMO Aurora80 / WAVE 75；CHERRY MX 3.0S Wireless；Alienware Pro Keyboard；Durgod 无线键盘 |
| **Bytech 20B / EVision / HFD / Semico / Dareu / 国内三模** | Bytech/MCHOSE 20B (`3554:FA09`、RK 2.4G 等)、ATK EVision & HFD、VGN V75X / VXE75、MCHOSE G87 / K87 V3、AJAZZ AK820 Max (Semico AA55)、Dareu A98、AULA / LANGTU / GANSS (`FEFE` / `Langtu20`)、RongYuan F7 |
| **通用开源固件** | **VIA / QMK** Raw HID 电池接口 (`UsagePage = 0xFF60`, `Usage = 0x0061`) |

---

## 4. 无线耳机与 TWS 入耳（2.4GHz / 串口 / 蓝牙）

| 品牌 / 平台 | 覆盖型号与说明 |
| --- | --- |
| **Logitech / Astro** | G435 (`046D:0ADF` CRC-16 PA OTA)、Astro A50 Gen 5 (`046D:0B1C`)、HID++ G533 / G535 / G633 / G635 / G733 / G735 / G933 / G935 / G PRO |
| **Razer / Corsair / SteelSeries / HyperX** | Razer BlackShark V2 Pro / V3、Barracuda Pro / X；Corsair Void v2 / Void Elite / Virtuoso (RGB/XT/Max) / HS80 Max；SteelSeries Arctis Nova Pro / Elite / 5 / 7 / GameBuds / 1 / 7 / 7+ / 9；HyperX Cloud II (HP & Kingston) / III / III S / Alpha (1 & 2) / Flight / Core |
| **Sony / Audeze / JBL / Poly / Alienware / Fractal** | Sony INZONE H5 / H9 II / Buds (`0EC2`)、PULSE 3D；Audeze Maxwell；JBL Quantum 810 / 910；Poly BT600；Alienware AW920H；Fractal Scape |
| **ASUS / VGN / ATK / MCHOSE / MOONDROP / iKF / Jieli** | ROG Strix Go 2.4 / TUF H3；VGN ZHOU / Siren V2；ATK N9 Pro / Ultra（虚拟串口 COM）；MCHOSE V9 / X9；MOONDROP GM01 Pro；iKF 无线耳机；杰理 RCSP 公模方案 |
| **Apple / Beats 蓝牙** | 基于 BLE 邻近广播解析 AirPods 1/2/3/4/Pro/Pro 2/Pro 3/Max 与 Beats（支持左耳 / 右耳 / 充电仓独立图标） |

---

## 5. 通用兜底机制（无需更新代码即可扩展）

1. **Broad Scan 未知公模探测**：对未在白名单的厂商自定义接口（`UsagePage >= 0xFF00`）按签名智能探测（CompX 17B、Bytech 20B、Sinowealth 65B、RongYuan F7、Jieli RCSP 等），未命中则加入负缓存避免重复打扰。
2. **USB-IF 标准 HID 电量页**：自动读取标准 Battery Strength (`0x0006:0x0020`) / Digitizer (`0x000D:0x003B`) / Power Device (`0x0085`) 报告。
3. **Windows 蓝牙 / BLE GATT & PnP**：自动读取系统已配对蓝牙音频、鼠标、键盘与触控笔的 PnP `PKEY_Device_BatteryPercentage` 或 GATT Battery Service (`0x180F`)。
4. **`devices.ini` 用户自定义规则**：在 `%APPDATA%\Volti\devices.ini`（或便携模式同目录）按 INI 规则定义 VID/PID/报文偏移与缩放曲线，保存即生效。
