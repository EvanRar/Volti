<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/volti-wordmark-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="assets/volti-wordmark-light.svg">
    <img alt="Volti" src="assets/volti-wordmark-dark.svg" width="420">
  </picture>
</p>

<h3 align="center">Lightweight Native Peripheral Battery Monitor for Windows 11</h3>

<p align="center">
  Pure Rust + Direct2D · 2.4GHz, Bluetooth, NearLink & Gamepads · <b>0% Idle CPU</b>, <b>~1.76 MB RAM</b>, <b>778 KB</b> Zero-Dependency EXE
</p>

<p align="center">
  <a href="README.md">简体中文</a>
  ·
  <b>English</b>
  ·
  <a href="https://github.com/EvanR/Volti/releases/latest"><b>Releases</b></a>
  ·
  <a href="docs/SUPPORTED_DEVICES.md">Supported Devices</a>
  ·
  <a href="CHANGELOG.md">Changelog</a>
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

## Highlights

- **Native Windows 11 Craft**: Built with Direct2D, DirectWrite, and DWM Transient Acrylic. Zero Electron, Chromium, WebView2, or .NET runtime bloat.
- **Glanceable Everywhere**:
  - **System Tray Icons**: Ring Glyph, Fill Silhouette, and Numeric Bar styles (`100% / 125% / 150%` scales), per-device tray icons, and a vector `V•` idle mark.
  - **Taskbar Inline Bar & Floating Widget**: 8 micro-widget styles with charging highlights and automatic fullscreen game avoidance.
  - **Dual Flyout Views**: Switch between *Min* (compact scan) and *Pro* (protocol tag, polling policy, charging telemetry) right in the header; includes borderless IME inline rename, 7-icon overrides, and device hiding.
- **Adaptive Polling & Smart Fullscreen DND**: Dynamically scales polling frequency by battery level and charging state, watches hotplug changes via zero-open `CfgMgr32`, pauses while display is off, and defers non-urgent battery alerts during fullscreen apps.
- **Broad Hardware Coverage + Extensible Rules**: Native tables for 2.4GHz wireless dongles, NearLink, Logitech HID++ 1.0/2.0, Xbox One GIP / Xbox 360 XInput, Bluetooth/BLE & AirPods proximity frames, plus hot-reloaded `devices.ini` custom rules.

---

## Measured Benchmarks (`v0.2.0` Static-CRT)

Measured directly from the `v0.2.0` static-CRT build (`dist/volti.exe`, Windows 11 x64, 16 logical CPUs):

| Metric | Measured Result | Notes |
| --- | --- | --- |
| **Standalone EXE** | **777.50 KB** (`796,160 B`) | Statically linked CRT — zero `VCRUNTIME140.dll` dependency |
| **Portable ZIP** | **416.72 KB** (`426,725 B`) | Includes `volti.exe`, `LICENSE`, and notices |
| **Inno Setup Installer** | **2.35 MB** (`2,465,830 B`) | Per-user install (`%LOCALAPPDATA%\Programs\Volti`), no UAC prompt |
| **Cold / Warm Startup** | **101 ms / 45–61 ms** | Process launch to host & flyout window readiness |
| **Post-Boot Idle Memory** | **1.75–1.76 MB** (Private WS) | Auto-trimmed after first background scan (`7.16 MB` total WS) |
| **Idle CPU Usage** | **0.0000%** (`0.0 ms` CPU time) | Zero wakeups over 10s steady idle window |
| **Flyout Open / Frame Paint** | **1 ms / 2.61–3.99 ms** | Well within 60Hz (`16.67 ms`) and 120Hz (`8.33 ms`) budgets |
| **PE Static Imports** | **Zero CRT / Network DLLs** | `winhttp.dll` & `bcrypt.dll` loaded dynamically only during updates |

---

## Download & Install

Grab the latest release from [GitHub Releases](https://github.com/EvanR/Volti/releases/latest) (currently in `0.x` active development):

1. **Installer (Recommended)**: **`Volti-Setup-v0.2.0-x64.exe`**
   - Installs per-user under `%LOCALAPPDATA%\Programs\Volti` without requiring Administrator elevation.
   - Gracefully closes any running instance before upgrading and preserves `%APPDATA%\Volti\config.ini`.
2. **Portable**: **`Volti-v0.2.0-x64-portable.zip`** (or standalone `volti.exe`).

> **SmartScreen & Built-in Updates**:
> - Because this community release is currently unsigned (no commercial EV certificate), Windows SmartScreen may show an unknown-publisher warning on first download. Verify the SHA-256 hash against `SHA256SUMS.txt` or inspect/build directly from source via GitHub Actions.
> - **Built-in Updater**: Uses dynamically loaded `winhttp.dll` and `bcrypt.dll` to check GitHub Releases (toggleable in Settings), enforces `SHA256SUMS.txt` verification, and performs an atomic in-place executable swap.

---

## Build From Source

Prerequisites: Windows 10/11 x64, Rust 1.85+ (Edition 2024), Visual Studio C++ Build Tools (with Windows SDK `rc.exe`), and optionally Inno Setup 6.

```powershell
cargo check --workspace
cargo test --workspace
.\scripts\package-release.ps1
```

See [CHANGELOG.md](CHANGELOG.md), [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md), and [docs/SUPPORTED_DEVICES.md](docs/SUPPORTED_DEVICES.md) for details.

Licensed under **[GPL-3.0-or-later](LICENSE)**.
