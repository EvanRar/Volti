<div align="center">
  <img src="assets/volti-icon-256.png" alt="Volti Icon" width="92" />
  <h1>Volti</h1>
  <p>
    <strong>Lightweight Native Wireless Peripheral Battery Monitor for Windows 11</strong><br />
    Pure Rust + Direct2D · Mice, Keyboards, Headsets, Gamepads & Speakers · 2.4GHz, Bluetooth, NearLink & Xbox · <b>0% Idle CPU</b>, <b>~0.14 MB RAM</b>, <b>669 KB</b> EXE
  </p>
  <p>
    <a href="https://github.com/EvanRar/Volti/releases/latest"><img alt="Release v0.2.5" src="https://img.shields.io/badge/release-v0.2.5-8CA3BE?style=flat-square" /></a>
    <a href="LICENSE"><img alt="License GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0-007EC6?style=flat-square" /></a>
    <img alt="Platform Windows 10/11 x64" src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-007EC6?style=flat-square" />
    <img alt="Binary 669 KB" src="https://img.shields.io/badge/size-669%20KB-44CC11?style=flat-square" />
    <img alt="Idle CPU 0%" src="https://img.shields.io/badge/idle%20CPU-0%25-44CC11?style=flat-square" />
    <img alt="Idle RAM ~0.14 MB" src="https://img.shields.io/badge/idle%20RAM-~0.14%20MB-6366F1?style=flat-square" />
  </p>
  <p>
    <a href="README.md">简体中文</a> ·
    <b>English</b> ·
    <a href="README_TW.md">繁體中文</a> ·
    <a href="README_JA.md">日本語</a>
  </p>
  <p>
    <a href="https://github.com/EvanRar/Volti/releases/latest"><b>GitHub Releases</b></a> ·
    <a href="https://gitee.com/Evanr5/Volti/releases"><b>China Mirror (Gitee Releases)</b></a> ·
    <a href="https://evanrar.github.io/Volti/">Product Website</a> ·
    <a href="docs/SUPPORTED_DEVICES.md">Supported Devices</a> ·
    <a href="CHANGELOG.md">Changelog</a>
  </p>
</div>

<br />

<p align="center">
  <img src="assets/showcase-hero-en.png" alt="Volti Overview and Dual-Theme Showcase" width="100%" />
</p>

---

## Highlights

- **Native Windows 11 Craft**: Built with Direct2D, DirectWrite, and DWM Transient Acrylic. Zero Electron, Chromium, WebView2, or .NET runtime bloat.
- **Glanceable Everywhere**:
  - **System Tray Icons**: Defaults to a crisp transparent-background vector `V•` glyph (showing all devices on hover), or switch to Ring Glyph, Fill Silhouette, and Numeric Bar styles (`100% / 125% / 150%` scaling), plus optional per-device tray icons.
  - **Taskbar Inline Bar & Floating Widget**: 8 micro-widget styles with charging highlights and automatic fullscreen game avoidance.
  - **Dual Flyout Views**: Toggle between *Min* (compact scan) and *Pro* (protocol label, polling policy, charging & endurance telemetry) right in the header; includes borderless IME inline rename, 7 vector icon overrides, and device hiding.
- **Adaptive Polling & Smart Fullscreen DND**: Scales polling intervals dynamically by battery state, tracks USB hotplug via zero-open `CfgMgr32`, suspends on display off, and defers non-urgent battery alerts during fullscreen apps (`≤ 4%` urgent alerts still pass through).
- **Broad Hardware Coverage + Extensible Rules**: Native decoding for 2.4GHz wireless dongles, NearLink, Logitech HID++ 1.0/2.0, Xbox One GIP / Xbox 360 XInput, Bluetooth/BLE & Apple AirPods proximity frames, plus hot-reloaded `devices.ini` custom rules.

---

## Multi-Theme Surfaces, Tray Glyphs & Taskbar Bars

<p align="center">
  <img src="assets/showcase-themes-en.png" alt="Volti Multi-Theme Surfaces and Taskbar Widgets" width="100%" />
</p>

---

## Interactive Details & Engineering

<p align="center">
  <img src="assets/showcase-bento-en.png" alt="Volti Interactive Feature Bento" width="100%" />
</p>

---

## Measured Benchmarks (`v0.2.5`)

Measured directly from the Release build (`dist/volti.exe`, Windows 11 x64, 16 logical CPUs):

| Metric | Measured Result | Notes |
| --- | --- | --- |
| **Standalone EXE** | **669.50 KB** (`685,568 B`) | Static `libvcruntime` + OS-native UCRT — zero `VCRUNTIME140.dll` dependency |
| **Portable ZIP** | **351.58 KB** (`360,013 B`) | Includes `volti.exe`, `LICENSE`, and notices |
| **Inno Setup Installer** | **2.25 MB** (`2,362,615 B`) | Auto-localized EN/ZH per-user install (`%LOCALAPPDATA%\Programs\Volti`), no UAC prompt |
| **Cold / Warm Startup** | **85 ms / 30 ms** | Process launch to host & flyout window readiness |
| **Post-Boot Idle Memory** | **0.05–0.14 MB** (Private WS) | `0.21–0.30 MB` total WS (`3.44 MB` Commit); lazy WinRT & DirectWrite |
| **Post-Close Trimmed RAM** | **0.56 MB** (Private WS) | `2.16 MB` total WS; immediate DIB release & 400 ms idle working-set trim |
| **Idle CPU Usage** | **0.0000%** (`0.0 ms` CPU time) | Zero wakeups over 10s steady idle window |
| **Frame Paint Time** | **~2.87–3.40 ms** | Well within 60Hz (`16.67 ms`) and 120Hz (`8.33 ms`) budgets |
| **PE Static Imports** | **Zero CRT / Network DLLs** | `winhttp.dll` & `bcrypt.dll` loaded dynamically only during updates |

---

## Download & Install

Grab the latest release from [**GitHub Releases**](https://github.com/EvanRar/Volti/releases/latest) or [**China Mirror (Gitee Releases)**](https://gitee.com/Evanr5/Volti/releases):

1. **Installer (Recommended)**: **`Volti-Setup-v0.2.5-x64.exe`**
   - Installs per-user under `%LOCALAPPDATA%\Programs\Volti` without requiring Administrator elevation; includes a Simplified Chinese / English language dialog.
   - Gracefully closes any running instance before upgrading and preserves `%APPDATA%\Volti\config.ini`.
2. **Portable**: **`Volti-v0.2.5-x64-portable.zip`** (or standalone `volti.exe`).

> **SmartScreen & Built-in Updates**:
> - Because this community release is currently unsigned (no commercial EV certificate), Windows SmartScreen may show an unknown-publisher warning on first download. Verify the SHA-256 hash against `SHA256SUMS.txt` or build directly from source.
> - **Built-in Dual-Source Updater**: Uses dynamically loaded `winhttp.dll` and `bcrypt.dll` with automatic **Gitee / GitHub** fallback (toggleable in Settings), enforces `SHA256SUMS.txt` verification, and performs an atomic in-place executable swap.

---

## Build From Source

Prerequisites: Windows 10/11 x64, Rust 1.85+ (Edition 2024), Visual Studio C++ Build Tools (with Windows SDK `rc.exe`), and optionally Inno Setup 6.

```powershell
cargo check --workspace
cargo test --workspace
.\scripts\package-release.ps1
```

See [CHANGELOG.md](CHANGELOG.md), [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), and [docs/SUPPORTED_DEVICES.md](docs/SUPPORTED_DEVICES.md) for details.
