//! Shared raw protocol reading types, checksums, and Li-ion voltage curves.

use volt_model::{ConnectionKind, DeviceKind, PowerState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveId {
    None,
    Solaar13Pt,
    LogiG535,
    AirohaBarracuda,
    ZowieMouse,
    HyperXFlight,
}

#[derive(Debug, Clone)]
pub struct RawReading {
    pub stable_id: String,
    pub name: String,
    pub brand: String,
    pub vid: u16,
    pub pid: u16,
    pub kind: DeviceKind,
    pub conn: ConnectionKind,
    pub power_state: PowerState,
    pub battery_percent: Option<u8>,
    pub voltage_mv: Option<u16>,
    pub signal_percent: Option<u8>,
    pub asleep: bool,
    pub offline: bool,
    pub drop_when_missing: bool,
    pub is_estimated: bool,
    pub source_tag: &'static str,
    pub protocol_label: String,
}

impl RawReading {
    pub fn new(kind: DeviceKind, conn: ConnectionKind, source_tag: &'static str) -> Self {
        Self {
            stable_id: String::new(),
            name: String::new(),
            brand: String::new(),
            vid: 0,
            pid: 0,
            kind,
            conn,
            power_state: PowerState::Discharging,
            battery_percent: None,
            voltage_mv: None,
            signal_percent: None,
            asleep: false,
            offline: false,
            drop_when_missing: false,
            is_estimated: false,
            source_tag,
            protocol_label: String::new(),
        }
    }
}

const CURVE_SOLAAR: &[(u16, u8)] = &[
    (4186, 100),
    (4067, 90),
    (3989, 80),
    (3922, 70),
    (3859, 60),
    (3811, 50),
    (3778, 40),
    (3751, 30),
    (3717, 20),
    (3671, 10),
    (3646, 5),
    (3579, 2),
    (3500, 0),
];

const CURVE_G535: &[(u16, u8)] = &[
    (4175, 100),
    (3817, 50),
    (3766, 30),
    (3730, 20),
    (3664, 5),
    (3310, 0),
];

const CURVE_AIROHA: &[(u16, u8)] = &[
    (4150, 100),
    (4000, 80),
    (3880, 55),
    (3780, 35),
    (3680, 15),
    (3300, 0),
];

const CURVE_ZOWIE: &[(u16, u8)] = &[
    (4200, 100),
    (4000, 75),
    (3890, 50),
    (3760, 25),
    (3680, 10),
    (3500, 0),
];

const CURVE_HX_FLIGHT: &[(u16, u8)] = &[
    (3975, 100),
    (3940, 95),
    (3900, 85),
    (3850, 70),
    (3800, 50),
    (3750, 30),
    (3700, 15),
    (3648, 5),
    (3300, 0),
];

#[inline]
pub fn round_div(num: u32, den: u32) -> u8 {
    if den == 0 {
        return 0;
    }
    (((num + den / 2) / den).min(100)) as u8
}

pub fn mv_to_percent(mv: u16, curve: CurveId) -> Option<u8> {
    let knots = match curve {
        CurveId::None => return None,
        CurveId::Solaar13Pt => CURVE_SOLAAR,
        CurveId::LogiG535 => CURVE_G535,
        CurveId::AirohaBarracuda => CURVE_AIROHA,
        CurveId::ZowieMouse => CURVE_ZOWIE,
        CurveId::HyperXFlight => CURVE_HX_FLIGHT,
    };
    if mv >= knots[0].0 {
        return Some(knots[0].1);
    }
    for pair in knots.windows(2) {
        let (hi_mv, hi_pct) = pair[0];
        let (lo_mv, lo_pct) = pair[1];
        if mv >= lo_mv {
            let num = (mv - lo_mv) as u32 * (hi_pct - lo_pct) as u32;
            let den = (hi_mv - lo_mv) as u32;
            return Some((lo_pct + round_div(num, den)).min(100));
        }
    }
    Some(knots[knots.len() - 1].1)
}

#[inline]
pub fn crc_xor(data: &[u8], start: usize, end_inclusive: usize) -> u8 {
    if start > end_inclusive || end_inclusive >= data.len() {
        return 0;
    }
    let mut x = 0u8;
    for &b in &data[start..=end_inclusive] {
        x ^= b;
    }
    x
}

#[inline]
pub fn crc_compx(frame: &[u8]) -> u8 {
    let mut sum = 0u32;
    for &b in frame.iter().take(16) {
        sum += b as u32;
    }
    0x55u8.wrapping_sub((sum & 0xFF) as u8)
}

#[inline]
pub fn crc_sum_range(data: &[u8], start: usize, end_inclusive: usize) -> u8 {
    if start > end_inclusive || end_inclusive >= data.len() {
        return 0;
    }
    let mut s = 0u32;
    for &b in &data[start..=end_inclusive] {
        s = s.wrapping_add(b as u32);
    }
    (s & 0xFF) as u8
}

pub fn crc16_ccitt_false(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

const BEITONG_NIBBLE: [u8; 16] = [
    0x0, 0xA, 0x6, 0xF, 0x1, 0xC, 0x2, 0x9, 0xE, 0x3, 0x7, 0xD, 0x4, 0xB, 0x5, 0x8,
];

#[inline]
pub fn beitong_kp20_enc(x: u8) -> u8 {
    (BEITONG_NIBBLE[(x >> 4) as usize] << 4) | ((x & 0x0F) ^ 0x08)
}

#[inline]
pub fn beitong_kp20_dec(x: u8) -> u8 {
    let hi_enc = x >> 4;
    let mut hi = 0u8;
    for (i, &n) in BEITONG_NIBBLE.iter().enumerate() {
        if n == hi_enc {
            hi = i as u8;
            break;
        }
    }
    (hi << 4) | ((x & 0x0F) ^ 0x08)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_and_curves_match_reference() {
        let mut frame = [0u8; 17];
        frame[0] = 0x08;
        frame[1] = 0x04;
        assert_eq!(crc_compx(&frame), 0x49);

        assert_eq!(mv_to_percent(4200, CurveId::Solaar13Pt), Some(100));
        assert_eq!(mv_to_percent(3500, CurveId::Solaar13Pt), Some(0));

        for b in 0..=255u8 {
            assert_eq!(beitong_kp20_dec(beitong_kp20_enc(b)), b);
        }
    }
}
