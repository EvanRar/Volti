<div align="center">
  <img src="assets/volti-icon-256.png" alt="Volti Icon" width="92" />
  <h1>Volti</h1>
  <p>
    <strong>Lightweight Native Wireless Peripheral Battery Monitor for Windows 11</strong><br />
    Pure Rust + Direct2D · Mice, Keyboards, Headsets, Gamepads & Speakers · 2.4GHz, Bluetooth, NearLink & Xbox · <b>~0% Idle CPU</b>, <b>0.25 MB</b> Trimmed Private WS (<b>0.37 MB</b> Resident WS / ~<b>5.0 MB</b> Commit), <b>654.5 KB</b> EXE
  </p>
  <p>
    <a href="https://github.com/EvanRar/Volti/releases/latest"><img alt="Release v0.2.8" src="https://img.shields.io/badge/release-v0.2.8-8CA3BE?style=flat-square" /></a>
    <a href="LICENSE"><img alt="License GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0-007EC6?style=flat-square" /></a>
    <img alt="Platform Windows 10/11 x64" src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-007EC6?style=flat-square" />
    <img alt="Binary 654.5 KB" src="https://img.shields.io/badge/size-654.5%20KB-44CC11?style=flat-square" />
    <img alt="Idle CPU ~0%" src="https://img.shields.io/badge/idle%20CPU-~0%25-44CC11?style=flat-square" />
    <img alt="Idle RAM 0.25 MB trimmed" src="https://img.shields.io/badge/idle%20RAM-0.25%20MB-6366F1?style=flat-square" />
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
  - **Taskbar Inline Bar & Floating Widget**: Optically centered 5 taskbar bar styles + 4 bespoke single-layer Fluent floating cards (`Strip / List / Focus / Grid`) with a native Fluent right-click menu and instant, flicker-free `SetWinEventHook` fullscreen hiding.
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

## Measured Benchmarks (`v0.2.8`)

Measured directly from the Release build (`target\release\volti.exe`, Windows 11 x64, 16 logical CPUs):

| Metric | Measured Result | Notes |
| --- | --- | --- |
| **Standalone EXE** | **654.50 KB** (`670,208 B`) | Static `libvcruntime` + UCRT, zero `Command`/float-fmt bloat, path prefix remapped (`/DEBUG:NONE`, `/OPT:ICF=10`) |
| **Portable ZIP** | **349.35 KB** (`357,733 B`) | Includes `volti.exe`, `LICENSE`, and notices |
| **Inno Setup Installer** | **~2.25 MB** | Auto-localized EN/ZH per-user install (`%LOCALAPPDATA%\Programs\Volti`), no UAC prompt |
| **Post-Trim Private WS** | **0.25 MB** (`--smoke-test`) | Releases `D2dCanvas` & trims working set after flyout/widget idle (`1.2s`) |
| **Resident Idle Footprint** | **0.37 MB WS / 5.05 MB Priv** | Steady `12` threads / `46` modules; auto-update runs isolated in `--update-check-worker` subprocess (zero `winhttp`/TLS DLLs in resident EXE) |
| **Idle CPU Usage** | **~0% (`15.63 ms` / 5s sample)** | `SetWinEventHook` foreground tracking; pauses timers & active HID polls when idle (`>= 90s`) or display off |
| **Frame Paint Time** | **~2.5–3.3 ms** (`2,520–3,278 µs`) | Software Direct2D rendering well within 60Hz/120Hz frame budgets |
| **PE Static Imports** | **Zero CRT / Network DLLs** | Update checks never load network/TLS stacks into the long-lived process |

---

## Download & Install

Grab the latest release from [**GitHub Releases**](https://github.com/EvanRar/Volti/releases/latest) or [**China Mirror (Gitee Releases)**](https://gitee.com/Evanr5/Volti/releases):

1. **Installer (Recommended)**: **`Volti-Setup-v0.2.8-x64.exe`**
   - Installs per-user under `%LOCALAPPDATA%\Programs\Volti` without requiring Administrator elevation; includes a Simplified Chinese / English language dialog.
   - Gracefully closes any running instance before upgrading and preserves `%APPDATA%\Volti\config.ini`.
2. **Portable**: **`Volti-v0.2.8-x64-portable.zip`** (or standalone `volti.exe`).

---

## Usage Tips

- **Taskbar Widget & Hover Card**: Hover over the taskbar bar (~0.3s) for a native Win11 Fluent Acrylic/Mica status summary card showing every device's charge state, sleep status, and estimated endurance; left-click opens the Flyout, right-click opens the 3-level Acrylic menu.
- **Inline Rename & Custom Icons**: Open any device's Detail view to rename in-place (IME-ready, instant sync & reset to hardware name), switch among 7 vector icons, tune thresholds, or hide unused devices.
- **Zero-Wakeup & 4K/8KHz Protection**: Supports zero-TX passive HID charging detection on supported 2.4GHz dongles (`MchoseBy20B`), pauses idle polls at `>= 90s` away, and throttles background scans to `>= 180s` during fullscreen games.
- **Custom Protocols**: Run `volti.exe --probe` (or export from Settings) to inspect raw HID reports and extend `devices.ini` without recompiling.
- **Co-Development Credits**: Co-developed using **Google Gemini** (`Gemini 4 Neon`, etc.) and **OpenAI GPT** (`GPT-6.2 Astra`, etc.).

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
