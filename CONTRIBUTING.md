# Contributing to Volti

Thank you for helping make **Volti** better!

## Reporting Bugs or Requesting New Peripherals

### 1. Requesting Support for a New Wireless Device
Because 2.4 GHz wireless dongles often use vendor-specific HID reports, the fastest way for us to add support is via Volti's built-in hardware probe:

1. Plug in your wireless receiver or turn on Bluetooth and ensure the peripheral is awake.
2. Either click **Settings → Export Hardware Probe Report (`probe.txt`)** inside Volti, or run in PowerShell:
   ```powershell
   .\volti.exe --probe
   ```
3. Open a **Device Support Request** issue using our issue template and attach `probe.txt` along with the exact brand, model name, and approximate real battery percentage.

*(Never include unrelated personal files; `probe.txt` only lists HID/Bluetooth/Gamepad descriptors and battery bytes.)*

### 2. Local Development & Verification
Prerequisites:
- Windows 10/11 (x64)
- Rust toolchain (Edition 2024, `stable-x86_64-pc-windows-msvc`)
- Visual Studio 2022+ C++ Build Tools (including Windows SDK `rc.exe`)
- Optional: Inno Setup 6 (`ISCC.exe`) for installer packaging

Useful commands:
```powershell
# Compile & run all unit tests
cargo check --workspace
cargo test --workspace

# Run UI gallery (development-only sandbox, never shipped in release EXE)
.\scripts\run-gallery.ps1

# Build static-CRT release + portable ZIP + Inno Setup installer in dist/
.\scripts\package-release.ps1
```

## Coding & Contribution Guidelines
- Keep `volt-app` free of any dependency on `volt-gallery` or third-party GUI/HTTP runtimes.
- Keep static PE dependencies minimal (network/crypto helpers in `updater.rs` must stay dynamically loaded).
- License: By contributing, you agree that your contributions are licensed under **GPL-3.0-or-later** (`LICENSE`).
