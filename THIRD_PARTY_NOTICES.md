# Third-Party Notices and Attribution

**Volti** is licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)**.

This project builds upon protocol research, hardware ID tables, and architecture insights from the following open-source projects:

1. **Octans** (`s0ng1v/Octans`)
   - License: GNU General Public License v3.0 (`GPL-3.0`)
   - Contributions referenced: Zero-open `CfgMgr32` HID hotplug diffing pattern, HID++ 1.0/2.0 battery & voltage lookup curves, and unified multi-vendor HID battery protocol tables.

2. **Wireless-Device-Battery-Monitor-CN** (`fuyue521/Wireless-Device-Battery-Monitor-CN`)
   - Upstream: `krisgfx9/Wireless-Device-Battery-Monitor`
   - License: GNU General Public License v3.0 (`GPL-3.0`)
   - Contributions referenced: Multi-vendor HID/serial/BLE drivers (including GameSir, Arbiter Studio Akitsu, BenQ ZOWIE, Sprime, Fractal Scape, Endgame Gear, Alienware, Sony INZONE, Logitech G435 `046D:0ADF`, Beitong KP20 cipher, ATK N9 Pro/Ultra COM serial, Apple AirPods/Beats BLE proximity frames, and XInput/GIP anti-phantom filtering).

3. **g7ctl / pyg7** (`questionablesyntax/g7ctl`)
   - License: GNU General Public License v3.0 (`GPL-3.0`) / Apache License 2.0 (`Apache-2.0`)
   - Contributions referenced: GameSir G7 Pro (`0x3537`) USB & 2.4GHz telemetry frame documentation (`Report 0x10`, `0xE0` marker, battery/charging byte offsets, and `0x3537:105E` ZZZ variant).
