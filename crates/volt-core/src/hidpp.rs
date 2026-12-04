//! Logitech HID++ 2.0 & 1.0 scanner (Lightspeed / Bolt / Unifying / Nano / Wired / Bluetooth)
//! plus Logitech G435 (`046D:0ADF` CRC-16 PA OTA) and Astro A50 Gen 5 (`046D:0B1C`).

use crate::frame::{CurveId, RawReading, crc16_ccitt_false, mv_to_percent};
use crate::hid::{HidHandle, HidInterfaceInfo};
use std::time::{Duration, Instant};
use volt_model::{ConnectionKind, DeviceKind, PowerState};
use windows::Win32::System::Threading::Sleep;

pub const LOGITECH_VID: u16 = 0x046D;

const SWIDS: [u8; 6] = [0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F];

const RECEIVER_PIDS: &[u16] = &[
    0xC548, // Bolt
    0xC52B, 0xC532, // Unifying
    0xC52F, 0xC518, 0xC51A, 0xC51B, 0xC521, 0xC525, 0xC526, // Nano
    0xC52E, 0xC531, 0xC534, 0xC535, 0xC537, 0xC539, 0xC53A, 0xC53D, 0xC53F, 0xC541, 0xC543,
    0xC545, 0xC547, 0xC54B, 0xC54D, 0xC54E, 0xC54F, 0xC550, // Lightspeed
];

const HEADSET_PIDS: &[(u16, &str)] = &[
    (0x0A66, "Logitech G533"),
    (0x0AC4, "Logitech G535"),
    (0x0A5C, "Logitech G633"),
    (0x0A89, "Logitech G635"),
    (0x0A5B, "Logitech G933"),
    (0x0A87, "Logitech G935"),
    (0x0AB5, "Logitech G733"),
    (0x0AFE, "Logitech G733"),
    (0x0B1F, "Logitech G733"),
    (0x0ADF, "Logitech G435"),
    (0x0B08, "Logitech G735"),
    (0x0AA7, "Logitech G PRO"),
    (0x0AAA, "Logitech G PRO X"),
    (0x0ABA, "Logitech G PRO X"),
    (0x0AFB, "Logitech G PRO X 2"),
    (0x0AFC, "Logitech G PRO X 2"),
    (0x0AED, "Logitech Zone Vibe"),
    (0x0AEF, "Logitech Zone Wireless"),
];

pub fn is_receiver_pid(pid: u16, product: &str) -> bool {
    if RECEIVER_PIDS.contains(&pid) {
        return true;
    }
    let low = product.to_ascii_lowercase();
    low.contains("receiver")
        || low.contains("lightspeed")
        || low.contains("unifying")
        || low.contains("bolt")
}

fn headset_name_by_pid(pid: u16) -> Option<&'static str> {
    HEADSET_PIDS
        .iter()
        .find(|&&(p, _)| p == pid)
        .map(|&(_, n)| n)
}

pub fn build_long(slot: u8, feat_idx: u8, func: u8, swid: u8, params: &[u8]) -> [u8; 20] {
    let mut out = [0u8; 20];
    out[0] = 0x11;
    out[1] = slot;
    out[2] = feat_idx;
    out[3] = ((func & 0x0F) << 4) | (swid & 0x0F);
    let n = params.len().min(16);
    out[4..4 + n].copy_from_slice(&params[..n]);
    out
}

pub fn build_short(slot: u8, sub_id: u8, reg: u8) -> [u8; 7] {
    [0x10, slot, sub_id, reg, 0, 0, 0]
}

pub fn parse_hidpp_error(frame: &[u8]) -> Option<(bool, u8)> {
    if frame.len() < 6 {
        return None;
    }
    if frame[0] == 0x11 && frame[2] == 0xFF {
        Some((false, frame[5]))
    } else if frame[0] == 0x10 && frame[2] == 0x8F {
        Some((true, frame[5]))
    } else {
        None
    }
}

pub fn parse_unified_battery(params: &[u8], soc_supported: bool, out: &mut RawReading) -> bool {
    if params.len() < 3 {
        return false;
    }
    let pct = params[0];
    let level = params[1];
    let status = params[2];

    if soc_supported && (1..=100).contains(&pct) {
        out.battery_percent = Some(pct);
        out.is_estimated = false;
    } else if !soc_supported || pct == 0 {
        let approx = if (level & 0x08) != 0 {
            Some(100)
        } else if (level & 0x04) != 0 {
            Some(60)
        } else if (level & 0x02) != 0 {
            Some(20)
        } else if (level & 0x01) != 0 {
            Some(5)
        } else {
            None
        };
        let Some(p) = approx else {
            return false;
        };
        out.battery_percent = Some(p);
        out.is_estimated = true;
    } else {
        return false;
    }

    out.power_state = if status == 3 {
        PowerState::Full
    } else if (1..=4).contains(&status) {
        PowerState::Charging
    } else {
        PowerState::Discharging
    };
    true
}

pub fn parse_battery_status(params: &[u8], out: &mut RawReading) -> bool {
    if params.len() < 3 {
        return false;
    }
    let pct = params[0];
    let status = params[2];
    if pct == 0 {
        if status == 3 {
            out.battery_percent = Some(100);
            out.power_state = PowerState::Full;
            return true;
        }
        return false;
    }
    if pct > 100 {
        return false;
    }
    out.battery_percent = Some(pct);
    out.power_state = if status == 3 {
        PowerState::Full
    } else if (1..=4).contains(&status) {
        PowerState::Charging
    } else {
        PowerState::Discharging
    };
    true
}

pub fn parse_battery_voltage(params: &[u8], out: &mut RawReading) -> bool {
    if params.len() < 3 {
        return false;
    }
    let mv = u16::from_be_bytes([params[0], params[1]]);
    if !(2000..=5000).contains(&mv) {
        return false;
    }
    let flags = params[2];
    let ext = (flags & 0x80) != 0;
    let cs = flags & 0x07;
    let charging = ext && cs == 0;
    let full = ext && cs == 1;

    out.voltage_mv = Some(mv);
    out.battery_percent = mv_to_percent(mv, CurveId::Solaar13Pt);
    out.is_estimated = true;
    out.power_state = if full {
        PowerState::Full
    } else if charging {
        PowerState::Charging
    } else {
        PowerState::Discharging
    };
    out.battery_percent.is_some()
}

pub fn parse_adc_battery(params: &[u8], out: &mut RawReading) -> Result<bool, ()> {
    if params.len() < 3 {
        return Ok(false);
    }
    let flags = params[2];
    if (flags & 0x01) == 0 {
        return Err(()); // headset off / unlinked
    }
    let mv = u16::from_be_bytes([params[0], params[1]]);
    if !(2000..=5000).contains(&mv) {
        return Ok(false);
    }
    let full = (flags & 0x04) != 0;
    let charging = (flags & 0x02) != 0;
    out.voltage_mv = Some(mv);
    out.battery_percent = mv_to_percent(mv, CurveId::Solaar13Pt);
    out.is_estimated = true;
    out.power_state = if full {
        PowerState::Full
    } else if charging {
        PowerState::Charging
    } else {
        PowerState::Discharging
    };
    Ok(out.battery_percent.is_some())
}

pub fn parse_centpp_soc(params: &[u8], out: &mut RawReading) -> bool {
    if params.len() < 2 || params[0] == 0 || params[0] > 100 {
        return false;
    }
    let pct = params[0];
    let charging = (params[1] & 0x80) != 0;
    out.battery_percent = Some(pct);
    out.power_state = if charging && pct >= 100 {
        PowerState::Full
    } else if charging {
        PowerState::Charging
    } else {
        PowerState::Discharging
    };
    true
}

pub fn parse_v10_reg0d(params: &[u8], out: &mut RawReading) -> bool {
    if params.len() < 3 || params[0] == 0 || params[0] > 100 {
        return false;
    }
    out.battery_percent = Some(params[0]);
    out.power_state = match params[2] & 0xF0 {
        0x90 => PowerState::Full,
        0x50 => PowerState::Charging,
        _ => PowerState::Discharging,
    };
    true
}

pub fn parse_v10_reg07(params: &[u8], out: &mut RawReading) -> bool {
    if params.len() < 2 {
        return false;
    }
    let lvl = params[0];
    let chg = params[1];
    let is_legacy = matches!(lvl, 1 | 3 | 5 | 7)
        && (params.len() < 4 || (chg & 0x20) != 0 || (params[2] == 0 && params[3] == 0));
    if is_legacy {
        let pct = match lvl {
            7 => 90,
            5 => 50,
            3 => 20,
            1 => 5,
            _ => return false,
        };
        out.battery_percent = Some(pct);
        out.is_estimated = true;
        out.power_state = if (chg & 0x22) == 0x22 {
            PowerState::Full
        } else if (chg & 0x21) == 0x21 {
            PowerState::Charging
        } else {
            PowerState::Discharging
        };
        return true;
    }
    if (1..=100).contains(&lvl) {
        let st = params.get(3).copied().unwrap_or(0);
        out.battery_percent = Some(lvl);
        out.power_state = if (st & 0x02) != 0 {
            PowerState::Full
        } else if (st & 0x01) != 0 {
            PowerState::Charging
        } else {
            PowerState::Discharging
        };
        return true;
    }
    false
}

struct HidppChannel {
    long_dev: HidHandle,
    short_dev: Option<HidHandle>,
    swid_idx: usize,
    last_err: Option<(bool, u8)>,
    last_wrote: bool,
}

impl HidppChannel {
    fn xfer_once(
        &mut self,
        slot: u8,
        feat_idx: u8,
        func: u8,
        params: &[u8],
        timeout_ms: u64,
    ) -> Option<[u8; 16]> {
        self.last_err = None;
        self.last_wrote = false;
        self.swid_idx = (self.swid_idx + 1) % SWIDS.len();
        let swid = SWIDS[self.swid_idx];
        let fn_swid = ((func & 0x0F) << 4) | (swid & 0x0F);

        let req = build_long(slot, feat_idx, func, swid, params);
        self.long_dev.drain_inputs(8);
        if let Some(s) = &self.short_dev {
            s.drain_inputs(8);
        }
        if !self.long_dev.write_output(&req) {
            return None;
        }
        self.last_wrote = true;

        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        let mut resp = [0u8; 64];
        while Instant::now() < deadline {
            for reader in [Some(&self.long_dev), self.short_dev.as_ref()]
                .into_iter()
                .flatten()
            {
                if !reader.can_read {
                    continue;
                }
                let Some(n) = reader.read_input(&mut resp, 25) else {
                    continue;
                };
                if n < 4 || resp[1] != slot {
                    continue;
                }
                if let Some(err) = parse_hidpp_error(&resp[..n])
                    && resp[3] == feat_idx
                    && resp[4] == fn_swid
                {
                    self.last_err = Some(err);
                    return None;
                }
                if resp[2] == feat_idx && resp[3] == fn_swid {
                    let mut out = [0u8; 16];
                    let take = (n - 4).min(16);
                    out[..take].copy_from_slice(&resp[4..4 + take]);
                    return Some(out);
                }
            }
        }
        None
    }

    fn xfer(
        &mut self,
        slot: u8,
        feat_idx: u8,
        func: u8,
        params: &[u8],
        timeout_ms: u64,
    ) -> Option<[u8; 16]> {
        for _ in 0..3 {
            if let Some(ans) = self.xfer_once(slot, feat_idx, func, params, timeout_ms) {
                return Some(ans);
            }
            let is_busy = matches!(self.last_err, Some((false, 0x08)) | Some((true, 0x07)));
            if !is_busy {
                break;
            }
            unsafe {
                Sleep(40);
            }
        }
        None
    }

    fn probe_feature(&mut self, slot: u8, feature_id: u16) -> Option<u8> {
        let p = feature_id.to_be_bytes();
        let ans = self.xfer(slot, 0x00, 0x00, &p, 550)?;
        (ans[0] != 0).then_some(ans[0])
    }

    fn read_v10_slot(&self, slot: u8, out: &mut RawReading) -> bool {
        let Some(short_dev) = &self.short_dev else {
            return false;
        };
        for &reg in &[0x0Du8, 0x07u8] {
            let req = build_short(slot, 0x81, reg);
            short_dev.drain_inputs(8);
            if !short_dev.write_output(&req) {
                continue;
            }
            let deadline = Instant::now() + Duration::from_millis(420);
            let mut resp = [0u8; 32];
            while Instant::now() < deadline {
                let Some(n) = short_dev.read_input(&mut resp, 30) else {
                    break;
                };
                if n >= 7 && resp[0] == 0x10 && resp[1] == slot && resp[2] == 0x81 && resp[3] == reg
                {
                    if reg == 0x0D && parse_v10_reg0d(&resp[4..n], out) {
                        out.source_tag = "hidpp10_0d";
                        return true;
                    }
                    if reg == 0x07 && parse_v10_reg07(&resp[4..n], out) {
                        out.source_tag = "hidpp10_07";
                        return true;
                    }
                }
            }
        }
        false
    }

    fn read_identity(&mut self, slot: u8, out: &mut RawReading) -> Result<(), ()> {
        let mut no_battery = false;

        if let Some(name_idx) = self.probe_feature(slot, 0x0005) {
            if let Some(ans) = self.xfer(slot, name_idx, 0, &[], 450)
                && ans[0] > 0
            {
                let total = (ans[0] as usize).min(60);
                let mut raw_utf8 = Vec::with_capacity(total);
                while raw_utf8.len() < total {
                    let off = raw_utf8.len() as u8;
                    let Some(chunk) = self.xfer(slot, name_idx, 1, &[off], 380) else {
                        break;
                    };
                    let take = (total - raw_utf8.len()).min(16);
                    raw_utf8.extend_from_slice(&chunk[..take]);
                }
                if let Some(nul) = raw_utf8.iter().position(|&b| b == 0) {
                    raw_utf8.truncate(nul);
                }
                let s = String::from_utf8_lossy(&raw_utf8).trim().to_string();
                if !s.is_empty() {
                    out.name = s;
                }
            }
            if let Some(ans) = self.xfer(slot, name_idx, 2, &[], 380) {
                match ans[0] {
                    0 | 2 => out.kind = DeviceKind::Keyboard,
                    3 | 4 | 5 => out.kind = DeviceKind::Mouse,
                    8 => out.kind = DeviceKind::Headset,
                    10 | 11 | 12 => no_battery = true,
                    _ => {}
                }
            }
        }

        if let Some(info_idx) = self.probe_feature(slot, 0x0003)
            && let Some(ans) = self.xfer(slot, info_idx, 0, &[], 450)
        {
            if (ans[1] | ans[2] | ans[3] | ans[4]) != 0 {
                out.stable_id = format!(
                    "hidpp:{:02x}{:02x}{:02x}{:02x}",
                    ans[1], ans[2], ans[3], ans[4]
                );
            }
            let model_str = String::from_utf8_lossy(&ans[6..12]).to_ascii_uppercase();
            if model_str.starts_with("GAMEPAD") || model_str.starts_with("WHEEL") {
                no_battery = true;
            } else if model_str.starts_with("KEYBOARD") {
                out.kind = DeviceKind::Keyboard;
            } else if model_str.starts_with("HEADSET") {
                out.kind = DeviceKind::Headset;
            } else if model_str.starts_with("MOUSE") {
                out.kind = DeviceKind::Mouse;
            }
            let model_pid = u16::from_be_bytes([ans[7], ans[8]]);
            let ext_pid = u16::from_be_bytes([ans[9], ans[10]]);
            if model_pid == 0x4093 || ext_pid == 0xC094 {
                out.name = "Logitech PRO X SUPERLIGHT".to_string();
                out.kind = DeviceKind::Mouse;
            }
        }

        if no_battery { Err(()) } else { Ok(()) }
    }
}

fn query_hidpp_slot(
    ch: &mut HidppChannel,
    info: &HidInterfaceInfo,
    slot: u8,
    is_receiver: bool,
    is_headset_hint: bool,
) -> Option<RawReading> {
    let conn = if info.is_bluetooth {
        ConnectionKind::BluetoothLe
    } else if is_receiver || is_headset_hint {
        ConnectionKind::Dongle24G
    } else {
        ConnectionKind::UsbWired
    };
    let mut out = RawReading::new(
        if is_headset_hint {
            DeviceKind::Headset
        } else {
            DeviceKind::Mouse
        },
        conn,
        "hidpp20",
    );
    out.vid = info.vid;
    out.pid = info.pid;
    out.brand = "Logitech".to_string();
    out.name = if !info.product.is_empty() {
        info.product.clone()
    } else {
        "Logitech Wireless".to_string()
    };

    let mut ping = ch.xfer(slot, 0x00, 0x01, &[], if is_receiver { 900 } else { 550 });
    if ping.is_none() && ch.last_err == Some((false, 0x0B)) {
        unsafe {
            Sleep(70);
        }
        ping = ch.xfer(slot, 0x00, 0x01, &[], 750);
    }
    if ping.is_none() && ch.last_err.is_none() && ch.last_wrote {
        unsafe {
            Sleep(50);
        }
        ping = ch.xfer(slot, 0x00, 0x01, &[], 1000);
    }

    if ping.is_none() {
        match ch.last_err {
            Some((true, 0x08)) | Some((false, 0x0C)) | Some((true, 0x09))
            | Some((false, 0x0B)) | Some((false, 0x04)) => return None,
            _ => {
                if ch.read_v10_slot(slot, &mut out) {
                    out.stable_id =
                        format!("hidpp10:{:04x}:{:04x}:slot{slot}", info.vid, info.pid);
                    return Some(out);
                }
                return None;
            }
        }
    }

    if ch.read_identity(slot, &mut out).is_err() {
        return None;
    }

    let prefer_hs = is_headset_hint || out.kind == DeviceKind::Headset;
    let chain: &[(u16, u8, &'static str)] = if prefer_hs {
        &[
            (0x1F20, 0, "hidpp_1f20"),
            (0x1004, 1, "hidpp_1004"),
            (0x0104, 0, "hidpp_0104"),
            (0x1000, 0, "hidpp_1000"),
            (0x1001, 0, "hidpp_1001"),
        ]
    } else {
        &[
            (0x1004, 1, "hidpp_1004"),
            (0x1000, 0, "hidpp_1000"),
            (0x1001, 0, "hidpp_1001"),
            (0x1F20, 0, "hidpp_1f20"),
            (0x0104, 0, "hidpp_0104"),
        ]
    };

    let mut got_batt = false;
    for &(feat, func, tag) in chain {
        let Some(fidx) = ch.probe_feature(slot, feat) else {
            continue;
        };
        let mut soc_supported = true;
        if feat == 0x1004
            && let Some(caps) = ch.xfer(slot, fidx, 0, &[], 450)
        {
            soc_supported = (caps[1] & 0x02) != 0;
        }
        let Some(ans) = ch.xfer(slot, fidx, func, &[], 550) else {
            if feat == 0x1F20 && ch.last_err == Some((false, 0x05)) {
                return None; // headset powered off
            }
            continue;
        };
        let ok = match feat {
            0x1004 => parse_unified_battery(&ans, soc_supported, &mut out),
            0x1000 => parse_battery_status(&ans, &mut out),
            0x1001 => parse_battery_voltage(&ans, &mut out),
            0x1F20 => match parse_adc_battery(&ans, &mut out) {
                Ok(v) => v,
                Err(()) => return None,
            },
            _ => parse_centpp_soc(&ans, &mut out),
        };
        if ok {
            out.source_tag = tag;
            got_batt = true;
            break;
        }
    }

    if !got_batt && !ch.read_v10_slot(slot, &mut out) {
        return None;
    }

    if out.stable_id.is_empty() {
        out.stable_id = format!("hidpp:{:04x}:{:04x}:slot{slot}", info.vid, info.pid);
    }
    if !is_receiver && !is_headset_hint && !info.is_bluetooth && out.power_state == PowerState::Discharging {
        out.conn = ConnectionKind::UsbWired;
    }
    Some(out)
}

/// Polls Logitech G435 (`046D:0ADF`) non-HID++ CRC-16 PA OTA battery protocol (from WDBM-CN).
fn poll_logitech_g435_0adf(info: &HidInterfaceInfo) -> Option<RawReading> {
    if info.vid != LOGITECH_VID
        || info.pid != 0x0ADF
        || info.usage_page != 0xFF00
        || info.usage != 0x0001
        || info.input_len < 64
        || info.output_len < 64
    {
        return None;
    }
    let dev = HidHandle::open(&info.path_wide, true, true)?;
    if !dev.can_write || !dev.can_read {
        return None;
    }

    fn build_g435_frame(cmd: u8, body: &[u8]) -> [u8; 65] {
        let mut out = [0u8; 65];
        out[0] = 0x00; // report id 0
        let f = &mut out[1..];
        f[0] = cmd;
        f[1] = body.len() as u8;
        let n = body.len().min(60);
        f[2..2 + n].copy_from_slice(&body[..n]);
        let crc = crc16_ccitt_false(&f[..2 + n]);
        f[2 + n] = (crc >> 8) as u8;
        f[3 + n] = (crc & 0xFF) as u8;
        out
    }

    fn build_pa(cat: u8, seq: u8, len: u8, payload: &[u8]) -> Vec<u8> {
        let mut v = vec![0x50, 0x41, cat, seq, len, 0x00];
        v.extend_from_slice(payload);
        v
    }

    fn parse_g435_mv(r: &[u8]) -> Option<u16> {
        let f = if r.len() >= 65 && r[0] == 0x00 { &r[1..] } else { r };
        for i in 0..f.len().saturating_sub(9) {
            if f[i] == 0x50 && f[i + 1] == 0x41 && f[i + 2] == 0x06 && f[i + 6] == 0x31 {
                let mv = u16::from_le_bytes([f[i + 8], f[i + 9]]);
                if (3000..=4500).contains(&mv) {
                    return Some(mv);
                }
            }
        }
        None
    }

    fn xact(dev: &HidHandle, cmd: u8, body: &[u8], wait_ms: u64, want_mv: bool) -> Option<u16> {
        let frame = build_g435_frame(cmd, body);
        dev.flush();
        if !dev.write_output(&frame[..dev.output_len.min(65)]) {
            return None;
        }
        let deadline = Instant::now() + Duration::from_millis(wait_ms);
        let mut buf = [0u8; 68];
        while Instant::now() < deadline {
            let left = deadline.saturating_duration_since(Instant::now()).as_millis() as u32;
            if let Some(n) = dev.read_input(&mut buf, left.max(10))
                && n > 0
                && want_mv
                && let Some(mv) = parse_g435_mv(&buf[..n])
            {
                return Some(mv);
            }
        }
        None
    }

    let _ = xact(&dev, 0x84, &[0x01], 45, false);
    let _ = xact(&dev, 0x85, &[0x01], 45, false);
    let init = [
        0x50, 0x41, 0x06, 0x01, 0x0D, 0x00, 0x25, 0x34, 0x12, 0x5A, 0x5A, 0x01, 0x00, 0x00, 0x00,
        0xF0, 0x00, 0x00, 0x00,
    ];
    let _ = xact(&dev, 0x80, &init, 350, false);
    let _ = xact(&dev, 0x80, &build_pa(0x0E, 2, 1, &[0xE0]), 100, false);
    let _ = xact(&dev, 0x80, &build_pa(0x0E, 3, 2, &[0xE1, 0x01]), 100, false);
    let _ = xact(&dev, 0x80, &build_pa(0x0E, 4, 1, &[0xE0]), 100, false);
    let mv = xact(&dev, 0x80, &build_pa(0x06, 5, 1, &[0x00, 0x31]), 220, true);
    let _ = xact(&dev, 0x85, &[0x02], 40, false);

    let mv = mv?;
    let pct = mv_to_percent(mv, CurveId::Solaar13Pt)?;
    let mut r = RawReading::new(DeviceKind::Headset, ConnectionKind::Dongle24G, "logi_g435_0adf");
    r.vid = info.vid;
    r.pid = info.pid;
    r.brand = "Logitech".to_string();
    r.name = "Logitech G435".to_string();
    r.stable_id = "logi:g435:0adf".to_string();
    r.voltage_mv = Some(mv);
    r.battery_percent = Some(pct);
    r.is_estimated = true;
    Some(r)
}

pub fn poll_all_logitech(ifaces: &[HidInterfaceInfo], claimed_groups: &mut [bool]) -> Vec<RawReading> {
    let mut out = Vec::new();

    for i in 0..ifaces.len() {
        if ifaces[i].vid != LOGITECH_VID || claimed_groups[i] {
            continue;
        }
        // Astro A50 Gen 5 (046D:0B1C) is handled in protocols.rs (`FF32:0074`).
        if ifaces[i].pid == 0x0B1C {
            continue;
        }
        if ifaces[i].pid == 0x0ADF {
            if let Some(r) = poll_logitech_g435_0adf(&ifaces[i]) {
                out.push(r);
            }
            for j in i..ifaces.len() {
                if ifaces[j].group_key == ifaces[i].group_key {
                    claimed_groups[j] = true;
                }
            }
            continue;
        }

        let mut long_if: Option<&HidInterfaceInfo> = None;
        let mut short_if: Option<&HidInterfaceInfo> = None;
        for j in i..ifaces.len() {
            if ifaces[j].vid != LOGITECH_VID || ifaces[j].group_key != ifaces[i].group_key {
                continue;
            }
            claimed_groups[j] = true;
            let cur = &ifaces[j];
            if cur.usage_page == 0xFF00 && cur.usage == 0x0002 && cur.output_len >= 20 {
                long_if = Some(cur);
            } else if cur.usage_page == 0xFF00 && cur.usage == 0x0001 && cur.output_len >= 7 {
                short_if = Some(cur);
            } else if cur.usage_page == 0xFF43 && cur.usage == 0x0202 && cur.output_len >= 20 {
                long_if = Some(cur);
            } else if cur.pid == 0x0AC4 && cur.usage_page == 0x000C && cur.output_len >= 20 {
                long_if = Some(cur);
            }
        }

        let Some(long_info) = long_if else {
            continue;
        };
        let Some(long_dev) = HidHandle::open(&long_info.path_wide, true, true) else {
            continue;
        };
        if !long_dev.can_write {
            continue;
        }
        let short_dev = short_if.and_then(|s| HidHandle::open(&s.path_wide, true, true));

        let mut ch = HidppChannel {
            long_dev,
            short_dev,
            swid_idx: 0,
            last_err: None,
            last_wrote: false,
        };

        let hs_name = headset_name_by_pid(long_info.pid);
        let is_hs = hs_name.is_some();
        let is_rx = !is_hs
            && !long_info.is_bluetooth
            && is_receiver_pid(long_info.pid, &long_info.product);
        let mut added = 0usize;

        if is_rx {
            for slot in 1..=6u8 {
                if let Some(r) = query_hidpp_slot(&mut ch, long_info, slot, true, false) {
                    out.push(r);
                    added += 1;
                }
            }
            let _ = added;
        } else if long_info.is_bluetooth {
            if let Some(r) = query_hidpp_slot(&mut ch, long_info, 0x00, false, is_hs)
                .or_else(|| query_hidpp_slot(&mut ch, long_info, 0xFF, false, is_hs))
            {
                out.push(r);
            }
        } else {
            if is_hs && matches!(long_info.pid, 0x0AC4 | 0x0A66) {
                let mut req = [0u8; 20];
                req[0] = 0x11;
                req[1] = 0xFF;
                req[2] = 0x05;
                req[3] = 0x0D;
                ch.long_dev.drain_inputs(8);
                if ch.long_dev.write_output(&req) {
                    let mut resp = [0u8; 64];
                    if let Some(n) = ch.long_dev.read_input(&mut resp, 380)
                        && n >= 7
                        && resp[0] == 0x10
                        && resp[2] == 0x05
                        && resp[3] == 0x0D
                    {
                        let mv = u16::from_be_bytes([resp[4], resp[5]]);
                        if let Some(pct) = mv_to_percent(mv, CurveId::LogiG535) {
                            let mut r = RawReading::new(
                                DeviceKind::Headset,
                                ConnectionKind::Dongle24G,
                                "hidpp_g535",
                            );
                            r.vid = long_info.vid;
                            r.pid = long_info.pid;
                            r.brand = "Logitech".to_string();
                            r.name = hs_name.unwrap_or("Logitech Headset").to_string();
                            r.stable_id = format!("hidpp:{:04x}:{:04x}", long_info.vid, long_info.pid);
                            r.voltage_mv = Some(mv);
                            r.battery_percent = Some(pct);
                            r.is_estimated = true;
                            r.power_state = if resp[6] == 0x03 {
                                PowerState::Charging
                            } else {
                                PowerState::Discharging
                            };
                            out.push(r);
                            added += 1;
                        }
                    }
                }
            }
            if added == 0
                && let Some(mut r) = query_hidpp_slot(&mut ch, long_info, 0xFF, false, is_hs)
            {
                if let Some(hname) = hs_name {
                    r.kind = DeviceKind::Headset;
                    r.conn = ConnectionKind::Dongle24G;
                    r.name = hname.to_string();
                }
                out.push(r);
                added += 1;
            }
            if added == 0 && !is_hs {
                for slot in 1..=6u8 {
                    if let Some(r) = query_hidpp_slot(&mut ch, long_info, slot, true, false) {
                        out.push(r);
                    }
                }
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidpp_unified_and_voltage_parsers_work() {
        let mut r = RawReading::new(DeviceKind::Mouse, ConnectionKind::Dongle24G, "test");
        assert!(parse_unified_battery(&[86, 4, 0], true, &mut r));
        assert_eq!(r.battery_percent, Some(86));
        assert_eq!(r.power_state, PowerState::Discharging);

        // 0x1001 guard: flags 0x83 (cs=3 undefined) must NOT mark charging/full
        let mut rv = RawReading::new(DeviceKind::Mouse, ConnectionKind::Dongle24G, "test");
        assert!(parse_battery_voltage(&[0x0F, 0xA0, 0x83], &mut rv)); // 4000mV
        assert_eq!(rv.power_state, PowerState::Discharging);
    }
}
