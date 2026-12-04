//! Lightweight user-extensible `devices.ini` custom HID rules (`%APPDATA%\Volti\devices.ini`
//! or portable `devices.ini` beside `volti.exe`), enabling zero-recompile support for new peripherals.

use crate::frame::{RawReading, crc_compx, crc_sum_range, crc_xor, round_div};
use crate::hid::{HidHandle, HidInterfaceInfo};
use std::path::Path;
use volt_model::{ConnectionKind, DeviceKind, PowerState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleTxKind {
    OutputReport,
    OutputIntr,
    Feature,
    Listen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleBattMode {
    Percent,
    Step10,
    Step5,
    Scale255,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleChecksum {
    None,
    XorAll,
    Compx55,
    SumMod256,
}

#[derive(Debug, Clone)]
pub struct UserRule {
    pub name: String,
    pub brand: String,
    pub vid: u16,
    pub pid: u16,        // 0xFFFF = wildcard
    pub usage_page: u16, // 0 = any
    pub usage: u16,      // 0 = any
    pub iface_num: i8,   // -1 = any
    pub kind: DeviceKind,
    pub conn: ConnectionKind,
    pub tx: RuleTxKind,
    pub req_bytes: Vec<u8>,
    pub req_len: usize,
    pub checksum: RuleChecksum,
    pub resp_head: Vec<u8>,
    pub batt_offset: usize,
    pub batt_mode: RuleBattMode,
    pub chg_offset: Option<usize>,
    pub chg_mask: u8,
}

fn parse_hex_u16(s: &str) -> Option<u16> {
    let t = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    if t == "*" {
        return Some(0xFFFF);
    }
    u16::from_str_radix(t, 16).ok()
}

fn parse_hex_bytes(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for tok in s.split(|c: char| c.is_whitespace() || c == ',' || c == ':') {
        let t = tok.trim().trim_start_matches("0x").trim_start_matches("0X");
        if t.len() == 2
            && let Ok(b) = u8::from_str_radix(t, 16)
        {
            out.push(b);
        }
    }
    out
}

pub fn load_user_rules_from_file(path: &Path) -> Vec<UserRule> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_user_rules(&text)
}

pub fn parse_user_rules(ini_text: &str) -> Vec<UserRule> {
    let mut rules = Vec::new();
    let mut cur: Option<UserRule> = None;

    let flush = |cur: &mut Option<UserRule>, rules: &mut Vec<UserRule>| {
        if let Some(r) = cur.take()
            && r.vid != 0
        {
            rules.push(r);
        }
    };

    for raw_line in ini_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            flush(&mut cur, &mut rules);
            let sec = line[1..line.len() - 1].trim();
            cur = Some(UserRule {
                name: sec.to_string(),
                brand: "Custom".to_string(),
                vid: 0,
                pid: 0xFFFF,
                usage_page: 0,
                usage: 0,
                iface_num: -1,
                kind: DeviceKind::Mouse,
                conn: ConnectionKind::Dongle24G,
                tx: RuleTxKind::OutputIntr,
                req_bytes: Vec::new(),
                req_len: 0,
                checksum: RuleChecksum::None,
                resp_head: Vec::new(),
                batt_offset: 0,
                batt_mode: RuleBattMode::Percent,
                chg_offset: None,
                chg_mask: 0x01,
            });
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let Some(r) = cur.as_mut() else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match key.as_str() {
            "name" => r.name = val.to_string(),
            "brand" => r.brand = val.to_string(),
            "vid" => {
                if let Some(x) = parse_hex_u16(val) {
                    r.vid = x;
                }
            }
            "pid" => {
                if let Some(x) = parse_hex_u16(val) {
                    r.pid = x;
                }
            }
            "usage_page" => {
                if let Some(x) = parse_hex_u16(val) {
                    r.usage_page = x;
                }
            }
            "usage" => {
                if let Some(x) = parse_hex_u16(val) {
                    r.usage = x;
                }
            }
            "interface" | "mi" => {
                if let Ok(x) = val.parse::<i8>() {
                    r.iface_num = x;
                }
            }
            "kind" => {
                r.kind = match val.to_ascii_lowercase().as_str() {
                    "keyboard" => DeviceKind::Keyboard,
                    "headset" => DeviceKind::Headset,
                    "earbuds" => DeviceKind::Earbuds,
                    "gamepad" => DeviceKind::Gamepad,
                    "stylus" => DeviceKind::Stylus,
                    "speaker" => DeviceKind::Speaker,
                    _ => DeviceKind::Mouse,
                };
            }
            "conn" => {
                r.conn = match val.to_ascii_lowercase().as_str() {
                    "bluetooth" | "bt" => ConnectionKind::BluetoothLe,
                    "wired" | "usb" => ConnectionKind::UsbWired,
                    "nearlink" => ConnectionKind::NearLink,
                    _ => ConnectionKind::Dongle24G,
                };
            }
            "tx" => {
                r.tx = match val.to_ascii_lowercase().as_str() {
                    "output" => RuleTxKind::OutputReport,
                    "feature" => RuleTxKind::Feature,
                    "listen" => RuleTxKind::Listen,
                    _ => RuleTxKind::OutputIntr,
                };
            }
            "req" => r.req_bytes = parse_hex_bytes(val),
            "req_len" => r.req_len = val.parse().unwrap_or(0),
            "checksum" => {
                r.checksum = match val.to_ascii_lowercase().as_str() {
                    "xor" => RuleChecksum::XorAll,
                    "compx" => RuleChecksum::Compx55,
                    "sum" => RuleChecksum::SumMod256,
                    _ => RuleChecksum::None,
                };
            }
            "resp_head" => r.resp_head = parse_hex_bytes(val),
            "batt_offset" => r.batt_offset = val.parse().unwrap_or(0),
            "batt_mode" => {
                r.batt_mode = match val.to_ascii_lowercase().as_str() {
                    "step10" => RuleBattMode::Step10,
                    "step5" => RuleBattMode::Step5,
                    "scale255" => RuleBattMode::Scale255,
                    _ => RuleBattMode::Percent,
                };
            }
            "chg_offset" => r.chg_offset = val.parse().ok(),
            "chg_mask" => {
                if let Some(x) = parse_hex_u16(val) {
                    r.chg_mask = (x & 0xFF) as u8;
                }
            }
            _ => {}
        }
    }
    flush(&mut cur, &mut rules);
    rules
}

impl UserRule {
    pub fn matches(&self, info: &HidInterfaceInfo) -> bool {
        if self.vid != info.vid {
            return false;
        }
        if self.pid != 0xFFFF && self.pid != info.pid {
            return false;
        }
        if self.usage_page != 0 && self.usage_page != info.usage_page {
            return false;
        }
        if self.usage != 0 && self.usage != info.usage {
            return false;
        }
        if self.iface_num >= 0 && self.iface_num != info.interface_num {
            return false;
        }
        true
    }

    pub fn parse_reply(&self, buf: &[u8]) -> Option<RawReading> {
        if buf.len() <= self.batt_offset || buf.len() < self.resp_head.len() {
            return None;
        }
        if !self.resp_head.is_empty() && buf[..self.resp_head.len()] != self.resp_head[..] {
            return None;
        }
        let raw = buf[self.batt_offset];
        let pct = match self.batt_mode {
            RuleBattMode::Percent if (1..=100).contains(&raw) => raw,
            RuleBattMode::Step10 if raw <= 10 => (raw * 10).min(100),
            RuleBattMode::Step5 if raw <= 20 => (raw * 5).min(100),
            RuleBattMode::Scale255 if raw > 0 => round_div(raw as u32 * 100, 255),
            _ => return None,
        };
        let mut out = RawReading::new(self.kind, self.conn, "user_rule");
        out.name = self.name.clone();
        out.brand = self.brand.clone();
        out.battery_percent = Some(pct);
        if let Some(co) = self.chg_offset
            && let Some(&cb) = buf.get(co)
            && (cb & self.chg_mask) != 0
        {
            out.power_state = PowerState::Charging;
        }
        Some(out)
    }

    pub fn query_iface(&self, info: &HidInterfaceInfo, listen_ms: u32) -> Option<RawReading> {
        let want_write = matches!(self.tx, RuleTxKind::OutputReport | RuleTxKind::OutputIntr);
        let want_read = !matches!(self.tx, RuleTxKind::Feature);
        let dev = HidHandle::open(&info.path_wide, want_write, want_read)?;

        let pkt_len = if self.req_len > 0 {
            self.req_len
        } else if self.tx == RuleTxKind::Feature {
            dev.feature_len
        } else {
            dev.output_len
        }
        .clamp(self.req_bytes.len().max(1), 512);

        let mut req = vec![0u8; pkt_len];
        let copy_n = self.req_bytes.len().min(pkt_len);
        req[..copy_n].copy_from_slice(&self.req_bytes[..copy_n]);
        if pkt_len >= 2 {
            match self.checksum {
                RuleChecksum::None => {}
                RuleChecksum::XorAll => req[pkt_len - 1] = crc_xor(&req, 0, pkt_len - 2),
                RuleChecksum::Compx55 if pkt_len >= 17 => {
                    req.truncate(17);
                    req[16] = crc_compx(&req);
                }
                RuleChecksum::SumMod256 => req[pkt_len - 1] = crc_sum_range(&req, 0, pkt_len - 2),
                _ => {}
            }
        }

        let mut r = match self.tx {
            RuleTxKind::Feature => {
                if !self.req_bytes.is_empty() && !dev.set_feature(&req) {
                    return None;
                }
                let rid = self.req_bytes.first().copied().unwrap_or(0);
                let mut fbuf = vec![0u8; dev.feature_len.clamp(8, 512)];
                if !dev.get_feature(rid, &mut fbuf) {
                    return None;
                }
                self.parse_reply(&fbuf)?
            }
            RuleTxKind::Listen => {
                let mut ibuf = [0u8; 256];
                let mut found = None;
                for _ in 0..4 {
                    if let Some(n) = dev.read_input(&mut ibuf, listen_ms.min(200))
                        && n > 0
                        && let Some(parsed) = self.parse_reply(&ibuf[..n])
                    {
                        found = Some(parsed);
                        break;
                    }
                }
                found?
            }
            RuleTxKind::OutputReport | RuleTxKind::OutputIntr => {
                dev.drain_inputs(4);
                let ok = if self.tx == RuleTxKind::OutputIntr {
                    dev.write_output_intr(&req)
                } else {
                    dev.write_output(&req)
                };
                if !ok {
                    return None;
                }
                let mut ibuf = [0u8; 256];
                let mut found = None;
                for _ in 0..5 {
                    if let Some(n) = dev.read_input(&mut ibuf, 90)
                        && n > 0
                        && let Some(parsed) = self.parse_reply(&ibuf[..n])
                    {
                        found = Some(parsed);
                        break;
                    }
                }
                found?
            }
        };

        r.vid = info.vid;
        r.pid = info.pid;
        r.stable_id = format!("rule:{:04x}:{:04x}:{}", info.vid, info.pid, info.group_key);
        Some(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_ini_rule_parses_and_decodes_reply() {
        let ini = r#"
[MyCustomMouse]
brand = CustomBrand
vid = 0x3554
pid = 0xF5F4
kind = mouse
tx = intr
req = 08 04
req_len = 17
checksum = compx
resp_head = 08 04
batt_offset = 6
chg_offset = 7
chg_mask = 0x01
"#;
        let rules = parse_user_rules(ini);
        assert_eq!(rules.len(), 1);
        let resp = [0x08, 0x04, 0, 0, 0, 0, 88, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let parsed = rules[0].parse_reply(&resp).unwrap();
        assert_eq!(parsed.battery_percent, Some(88));
        assert_eq!(parsed.power_state, PowerState::Charging);
    }
}
