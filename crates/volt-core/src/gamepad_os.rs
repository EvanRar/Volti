//! Xbox One (GIP via `Windows.Gaming.Input.IGameControllerBatteryInfo`) and
//! Xbox 360 (XInput via cached `xinput1_4.dll` / `xinput9_1_0.dll`) battery polling.
//!
//! Covers:
//! - Xbox One / Xbox Series X|S / Elite Series 1 & 2 (Wireless Adapter, Bluetooth, USB)
//! - Licensed Xbox One GIP controllers (including GameSir G7 Pro `3537:1022` & `3537:105E`)
//! - Xbox 360 Wireless Controllers & Wireless Headsets (and third-party XInput 2.4G gamepads)
//! - Mixed setups where both Xbox One (GIP/BT) and Xbox 360 (XInput) gamepads are active.

use crate::frame::RawReading;
use crate::protocols::fmt_proto_id;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use volt_model::{ConnectionKind, DeviceKind, PowerState};
use windows::Gaming::Input::{IGameControllerBatteryInfo, RawGameController};
use windows::System::Power::BatteryStatus as WinBatteryStatus;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Threading::Sleep;
use windows::core::{Interface, s, w};

/// One-time 300ms warm-up guard because WinRT `RawGameController` populates asynchronously on first activation.
static WGI_WARMED: AtomicBool = AtomicBool::new(false);

/// Summary of an Xbox One / GIP (`Windows.Gaming.Input`) scan pass.
#[derive(Debug, Default)]
pub struct GipPollResult {
    pub readings: Vec<RawReading>,
    /// Number of active Xbox/GIP gamepads enumerated via WGI (even if skipped due to VID/PID claim).
    pub active_gip_count: usize,
    /// `true` when every active WGI controller is third-party (`vid != 0x045E`), used to suppress
    /// phantom XInput headset battery echo on GameSir / licensed pads.
    pub all_third_party: bool,
    /// Raw WGI + XInput diagnostic lines for `--probe` / `probe.txt`.
    pub debug_lines: Vec<String>,
}

fn has_any_xinput_controller() -> bool {
    let Some(api) = load_xinput_api() else {
        return false;
    };
    unsafe {
        let mut state = XInputState::default();
        (0..4u32).any(|slot| (api.get_state)(slot, &mut state) == 0)
    }
}

fn query_xinput_raw_slot(slot: u32) -> Option<XInputBatteryInformation> {
    let api = load_xinput_api()?;
    unsafe {
        let mut state = XInputState::default();
        if (api.get_state)(slot, &mut state) != 0 {
            return None;
        }
        let mut pad_bi = XInputBatteryInformation {
            battery_type: 0,
            battery_level: 0,
        };
        if (api.get_battery_info)(slot, BATTERY_DEVTYPE_GAMEPAD, &mut pad_bi) == 0 {
            Some(pad_bi)
        } else {
            None
        }
    }
}

fn win_battery_status_name(s: WinBatteryStatus) -> &'static str {
    if s == WinBatteryStatus::Charging {
        "Charging"
    } else if s == WinBatteryStatus::Discharging {
        "Discharging"
    } else if s == WinBatteryStatus::Idle {
        "Idle"
    } else if s == WinBatteryStatus::NotPresent {
        "NotPresent"
    } else {
        "Other"
    }
}

/// Returns `true` when Windows `Windows.Gaming.Input` reports a synthetic `100/1000` (10%)
/// placeholder while XInput reports `BATTERY_TYPE_DISCONNECTED` (`00:00`).
pub fn is_bogus_wgi_stub(
    vid: u16,
    pid: u16,
    rem: i32,
    full: i32,
    xinput_pad: Option<XInputBatteryInformation>,
) -> bool {
    (vid == 0x3537 || (vid == 0x045E && pid == 0x02E0))
        && rem == 100
        && full == 1000
        && xinput_pad.is_some_and(|b| b.battery_type == 0 && b.battery_level == 0)
}

/// Resolves accurate battery %, power state, estimation flag, and protocol label for WGI GIP,
/// correcting third-party adapters (e.g. GameSir G7 Pro `3537:6701`) that report `100/1000` (10%)
/// via WGI while XInput reports `Wired` or a finer/higher battery level.
pub fn resolve_wgi_gip_battery(
    vid: u16,
    pid: u16,
    rem: i32,
    full: i32,
    status: WinBatteryStatus,
    xinput_pad: Option<XInputBatteryInformation>,
) -> (u8, PowerState, bool, String) {
    let mut pct = (((rem as u64 * 100 + (full as u64 / 2)) / (full as u64)).min(100)) as u8;
    let mut power_state = match status {
        WinBatteryStatus::Charging => PowerState::Charging,
        WinBatteryStatus::Idle if pct >= 99 => PowerState::Full,
        _ => PowerState::Discharging,
    };
    let mut is_estimated = false;
    let mut proto = fmt_proto_id("Xbox One (GIP)", vid, pid);

    if vid != 0x045E && ((rem == 100 && full == 1000) || (pct <= 10 && status == WinBatteryStatus::Idle))
        && let Some(bi) = xinput_pad
    {
        if bi.battery_type == 0x01 {
            pct = 100;
            power_state = if status == WinBatteryStatus::Charging {
                PowerState::Charging
            } else {
                PowerState::Full
            };
            proto = fmt_proto_id("Xbox One GIP (Wired)", vid, pid);
        } else if let Some(xp) = map_xinput_battery(bi.battery_type, bi.battery_level)
            && xp > pct
        {
            pct = xp;
            is_estimated = true;
            proto = fmt_proto_id("Xbox One GIP + XInput", vid, pid);
        } else if status == WinBatteryStatus::Idle
            && rem == 100
            && full == 1000
            && bi.battery_type == 0xFF
        {
            proto = fmt_proto_id("Xbox One GIP (10% fallback)", vid, pid);
        }
    }

    (pct, power_state, is_estimated, proto)
}

/// Queries `Windows.Gaming.Input.RawGameController` (`IGameControllerBatteryInfo`).
/// Skips `(vid, pid)` pairs already claimed by a finer vendor HID protocol (e.g. GameSir FFF0 / Report `0x10`).
pub fn poll_gaming_input_batteries(
    claimed_vid_pids: &[(u16, u16)],
    hid_ifaces: &[crate::hid::HidInterfaceInfo],
) -> GipPollResult {
    let mut res = GipPollResult::default();
    let has_hid_gamepad = hid_ifaces.iter().any(|i| {
        (i.usage_page == 0x0001 && matches!(i.usage, 0x0004 | 0x0005))
            || matches!(i.vid, 0x3537 | 0x054C | 0x2DC8)
            || (i.vid == 0x045E
                && matches!(
                    i.pid,
                    0x028E
                        | 0x028F
                        | 0x02A1
                        | 0x02DD
                        | 0x02E0
                        | 0x02E3
                        | 0x02EA
                        | 0x02FD
                        | 0x02FF
                        | 0x0719
                        | 0x0B00
                        | 0x0B05
                        | 0x0B12
                        | 0x0B13
                        | 0x0B20
                        | 0x0B22
                ))
    });
    if !has_hid_gamepad && !has_any_xinput_controller() {
        return res;
    }

    let Ok(mut controllers) = RawGameController::RawGameControllers() else {
        return res;
    };
    let mut count = controllers.Size().unwrap_or(0);

    if !WGI_WARMED.swap(true, Ordering::AcqRel) && count == 0 {
        unsafe { Sleep(300) };
        if let Ok(refreshed) = RawGameController::RawGameControllers() {
            controllers = refreshed;
            count = controllers.Size().unwrap_or(0);
        }
    }

    if count == 0 {
        return res;
    }

    let mut saw_microsoft = false;
    let mut active_count = 0usize;

    for idx in 0..count {
        let Ok(ctrl) = controllers.GetAt(idx) else {
            continue;
        };
        let vid = ctrl.HardwareVendorId().unwrap_or(0);
        let pid = ctrl.HardwareProductId().unwrap_or(0);
        active_count += 1;
        if vid == 0x045E {
            saw_microsoft = true;
        }

        if claimed_vid_pids.contains(&(vid, pid)) {
            continue;
        }

        let Ok(batt_info) = ctrl.cast::<IGameControllerBatteryInfo>() else {
            continue;
        };
        let Ok(report) = batt_info.TryGetBatteryReport() else {
            continue;
        };
        let status = report.Status().unwrap_or(WinBatteryStatus::NotPresent);
        if status == WinBatteryStatus::NotPresent {
            continue;
        }

        let rem = report
            .RemainingCapacityInMilliwattHours()
            .ok()
            .and_then(|r| r.Value().ok())
            .unwrap_or(-1);
        let full = report
            .FullChargeCapacityInMilliwattHours()
            .ok()
            .and_then(|f| f.Value().ok())
            .unwrap_or(-1);
        if rem < 0 || full <= 0 {
            continue;
        }

        let xinput_pad = query_xinput_raw_slot(idx)
            .or_else(|| (count == 1 && idx != 0).then(|| query_xinput_raw_slot(0)).flatten());

        let raw_name = ctrl
            .DisplayName()
            .map(|h| h.to_string_lossy())
            .unwrap_or_default();
        let usb_product = hid_ifaces
            .iter()
            .find(|i| i.vid == vid && i.pid == pid && !is_generic_hid_name(&i.product))
            .map(|i| i.product.trim());
        let name = friendly_controller_name(vid, pid, &raw_name, usb_product);

        let is_bogus_wgi_stub = is_bogus_wgi_stub(vid, pid, rem, full, xinput_pad);

        let xi_desc = xinput_pad.map_or_else(
            || "none".to_string(),
            |b| format!("{:02X}:{:02X}", b.battery_type, b.battery_level),
        );
        let st_name = win_battery_status_name(status);

        let (pct_opt, power_state, is_estimated, proto_label) = if is_bogus_wgi_stub {
            res.debug_lines.push(format!(
                "{name} ({vid:04X}:{pid:04X}) display=\"{raw_name}\" rem={rem} full={full} status={st_name} xinput={xi_desc} -> marked unknown (bogus 100/1000 WGI stub)"
            ));
            let ps = match status {
                WinBatteryStatus::Charging => PowerState::Charging,
                _ => PowerState::Unknown,
            };
            (
                None,
                ps,
                false,
                fmt_proto_id("Xbox/HID (未上报电量)", vid, pid),
            )
        } else {
            let (pct, ps, est, lbl) =
                resolve_wgi_gip_battery(vid, pid, rem, full, status, xinput_pad);
            res.debug_lines.push(format!(
                "{name} ({vid:04X}:{pid:04X}) display=\"{raw_name}\" rem={rem} full={full} status={st_name} xinput={xi_desc} -> {pct}% ({lbl})"
            ));
            (Some(pct), ps, est, lbl)
        };

        let mut r = RawReading::new(DeviceKind::Gamepad, ConnectionKind::XboxGip, "xbox_one_gip");
        r.vid = vid;
        r.pid = pid;
        r.name = name;
        r.brand = controller_brand(vid).to_string();
        r.stable_id = format!("gip:{vid:04x}:{pid:04x}:{idx}");
        r.battery_percent = pct_opt;
        r.power_state = power_state;
        r.is_estimated = is_estimated;
        r.protocol_label = proto_label;
        r.drop_when_missing = true;
        res.readings.push(r);
    }

    res.active_gip_count = active_count;
    res.all_third_party = active_count > 0 && !saw_microsoft;
    res
}

fn controller_brand(vid: u16) -> &'static str {
    match vid {
        0x3537 => "GameSir",
        0x045E => "Xbox",
        0x2DC8 => "8BitDo",
        0x20BC => "Beitong",
        0x37D7 | 0x04B4 => "Flydigi",
        0x054C => "Sony",
        _ => "Xbox",
    }
}

fn is_generic_hid_name(s: &str) -> bool {
    let t = s.trim();
    t.is_empty()
        || t.eq_ignore_ascii_case("USB Input Device")
        || t.eq_ignore_ascii_case("HID-compliant device")
        || t.eq_ignore_ascii_case("HID-compliant game controller")
        || t.eq_ignore_ascii_case("Xbox One Game Controller")
        || t.eq_ignore_ascii_case("Controller")
        || t.eq_ignore_ascii_case("2.4G Wireless Receiver")
}

/// Resolves accurate display names from real USB product / OS display name without falsely hardcoding GameSir G7 Pro.
pub fn friendly_controller_name(
    vid: u16,
    pid: u16,
    os_name: &str,
    usb_product: Option<&str>,
) -> String {
    if let Some(prod) = usb_product
        && !is_generic_hid_name(prod)
    {
        return prod.trim().to_string();
    }

    let trimmed = os_name.trim();
    if !is_generic_hid_name(trimmed) {
        return trimmed.to_string();
    }

    if vid == 0x045E {
        return match pid {
            0x02DD => "Xbox One Wireless Controller".to_string(),
            0x02E3 => "Xbox Elite Wireless Controller".to_string(),
            0x02EA | 0x02FD => "Xbox One S Wireless Controller".to_string(),
            0x0B00 | 0x0B05 => "Xbox Elite Series 2".to_string(),
            0x0B22 => "Xbox Elite Series 2 Core".to_string(),
            0x0B12 | 0x0B13 => "Xbox Series X|S Controller".to_string(),
            0x0B20 => "Xbox Wireless Controller".to_string(),
            0x028E | 0x028F | 0x02A1 | 0x0719 => "Xbox 360 Wireless Controller".to_string(),
            _ => "Xbox Wireless Controller".to_string(),
        };
    }

    if vid == 0x3537 {
        match pid {
            0x105E => return "GameSir G7 Pro ZZZ".to_string(),
            0x100B | 0x102A | 0x101D | 0x1053 => return "GameSir Cyclone 2".to_string(),
            0x103E | 0x100E => return "GameSir Super Nova".to_string(),
            0x1050 => return "GameSir Tarantula Pro".to_string(),
            0x1098 | 0x100F | 0x1040 => return "GameSir Nova 2 Lite".to_string(),
            _ => return format!("GameSir Controller ({vid:04X}:{pid:04X})"),
        }
    }

    format!("Wireless Gamepad ({vid:04X}:{pid:04X})")
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XInputBatteryInformation {
    pub battery_type: u8,
    pub battery_level: u8,
}

#[repr(C)]
#[derive(Default)]
struct XInputGamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    thumb_lx: i16,
    thumb_ly: i16,
    thumb_rx: i16,
    thumb_ry: i16,
}

#[repr(C)]
#[derive(Default)]
struct XInputState {
    packet_number: u32,
    gamepad: XInputGamepad,
}

type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;
type XInputGetBatteryInformationFn =
    unsafe extern "system" fn(u32, u8, *mut XInputBatteryInformation) -> u32;

const BATTERY_TYPE_ALKALINE: u8 = 0x02;
const BATTERY_TYPE_NIMH: u8 = 0x03;
const BATTERY_DEVTYPE_GAMEPAD: u8 = 0x00;
const BATTERY_DEVTYPE_HEADSET: u8 = 0x01;

struct XInputApi {
    get_state: XInputGetStateFn,
    get_battery_info: XInputGetBatteryInformationFn,
}

static XINPUT_API: OnceLock<Option<XInputApi>> = OnceLock::new();

fn load_xinput_api() -> Option<&'static XInputApi> {
    XINPUT_API
        .get_or_init(|| unsafe {
            let hmod = LoadLibraryExW(w!("xinput1_4.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                .or_else(|_| {
                    LoadLibraryExW(w!("xinput9_1_0.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                })
                .ok()?;
            let get_state_proc = GetProcAddress(hmod, s!("XInputGetState"))?;
            let get_batt_proc = GetProcAddress(hmod, s!("XInputGetBatteryInformation"))?;
            Some(XInputApi {
                get_state: core::mem::transmute(get_state_proc),
                get_battery_info: core::mem::transmute(get_batt_proc),
            })
        })
        .as_ref()
}

/// Maps XInput battery type & discrete level to approximate percentage.
/// Skips `Disconnected` (0x00), `Wired` (0x01), and `Unknown` (0xFF).
pub fn map_xinput_battery(battery_type: u8, battery_level: u8) -> Option<u8> {
    if battery_type != BATTERY_TYPE_ALKALINE && battery_type != BATTERY_TYPE_NIMH {
        return None;
    }
    match battery_level {
        0x00 => Some(5),
        0x01 => Some(25),
        0x02 => Some(60),
        0x03 => Some(100),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy)]
struct SlotBatterySample {
    slot: u32,
    pad_bi: Option<XInputBatteryInformation>,
    hs_bi: Option<XInputBatteryInformation>,
}

fn filter_xinput_slots(
    slots: &[SlotBatterySample],
    covered_xbox_one_slots: usize,
    all_wgi_third_party: bool,
) -> Vec<RawReading> {
    let mut out = Vec::new();
    let mut skip_remaining = covered_xbox_one_slots;

    for sample in slots {
        let pad_pct = sample
            .pad_bi
            .and_then(|bi| map_xinput_battery(bi.battery_type, bi.battery_level));

        if let Some(pct) = pad_pct {
            if skip_remaining > 0 {
                // This XInput slot corresponds to a controller already covered by exact WGI GIP or BT Xbox telemetry.
                skip_remaining -= 1;
            } else {
                let mut r = RawReading::new(
                    DeviceKind::Gamepad,
                    ConnectionKind::XInput,
                    "xbox_360_xinput",
                );
                r.stable_id = format!("xinput:slot{}", sample.slot);
                r.name = if sample.slot == 0 {
                    "Xbox 360 / XInput 手柄".to_string()
                } else {
                    format!("Xbox 360 / XInput 手柄 #{}", sample.slot + 1)
                };
                r.brand = "Xbox 360".to_string();
                r.battery_percent = Some(pct);
                r.is_estimated = true;
                r.protocol_label = "Xbox 360 (XInput)".to_string();
                r.drop_when_missing = true;
                out.push(r);
            }
        }

        if let Some(hs_bi) = sample.hs_bi
            && let Some(hs_pct) = map_xinput_battery(hs_bi.battery_type, hs_bi.battery_level)
        {
            let echoed_from_pad = pad_pct.is_some()
                && sample
                    .pad_bi
                    .is_some_and(|p| p == hs_bi);
            if !all_wgi_third_party && !echoed_from_pad {
                let mut r = RawReading::new(
                    DeviceKind::Headset,
                    ConnectionKind::XInput,
                    "xbox_360_headset",
                );
                r.stable_id = format!("xinput:headset:{}", sample.slot);
                r.name = if sample.slot == 0 {
                    "Xbox 360 无线耳机".to_string()
                } else {
                    format!("Xbox 360 无线耳机 #{}", sample.slot + 1)
                };
                r.brand = "Xbox 360".to_string();
                r.battery_percent = Some(hs_pct);
                r.is_estimated = true;
                r.protocol_label = "Xbox 360 Headset (XInput)".to_string();
                r.drop_when_missing = true;
                out.push(r);
            }
        }
    }

    out
}

/// Probes XInput slots `0..4` via cached `xinput1_4.dll` / `xinput9_1_0.dll`.
/// Uses `XInputGetState` as a live connection gate and suppresses Xbox One / GameSir echo slots
/// while keeping genuine Xbox 360 controllers & headsets when used alongside Xbox One pads.
pub fn poll_xinput_batteries(
    covered_xbox_one_slots: usize,
    all_wgi_third_party: bool,
) -> Vec<RawReading> {
    let Some(api) = load_xinput_api() else {
        return Vec::new();
    };

    let mut samples = Vec::new();
    unsafe {
        for slot in 0..4u32 {
            let mut state = XInputState::default();
            if (api.get_state)(slot, &mut state) != 0 {
                continue;
            }

            let mut pad_bi = XInputBatteryInformation {
                battery_type: 0,
                battery_level: 0,
            };
            let pad_ok = (api.get_battery_info)(slot, BATTERY_DEVTYPE_GAMEPAD, &mut pad_bi) == 0;

            let mut hs_bi = XInputBatteryInformation {
                battery_type: 0,
                battery_level: 0,
            };
            let hs_ok = (api.get_battery_info)(slot, BATTERY_DEVTYPE_HEADSET, &mut hs_bi) == 0;

            samples.push(SlotBatterySample {
                slot,
                pad_bi: pad_ok.then_some(pad_bi),
                hs_bi: hs_ok.then_some(hs_bi),
            });
        }
    }

    filter_xinput_slots(&samples, covered_xbox_one_slots, all_wgi_third_party)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xinput_mapping_skips_wired_disconnected_unknown_and_maps_levels() {
        assert_eq!(map_xinput_battery(0x00, 0x03), None);
        assert_eq!(map_xinput_battery(0x01, 0x03), None);
        assert_eq!(map_xinput_battery(0xFF, 0x03), None);
        assert_eq!(map_xinput_battery(0x03, 0x00), Some(5));
        assert_eq!(map_xinput_battery(0x03, 0x01), Some(25));
        assert_eq!(map_xinput_battery(0x02, 0x02), Some(60));
        assert_eq!(map_xinput_battery(0x03, 0x03), Some(100));
    }

    #[test]
    fn friendly_controller_names_prefer_usb_product_and_avoid_hardcoded_default() {
        assert_eq!(
            friendly_controller_name(0x3537, 0x6701, "HID-compliant game controller", Some("GameSir-G7 Pro")),
            "GameSir-G7 Pro"
        );
        assert_eq!(
            friendly_controller_name(0x3537, 0x1022, "Xbox One Game Controller", None),
            "GameSir Controller (3537:1022)"
        );
        assert_eq!(
            friendly_controller_name(0x3537, 0x105E, "Xbox One Game Controller", None),
            "GameSir G7 Pro ZZZ"
        );
        assert_eq!(
            friendly_controller_name(0x045E, 0x02EA, "Xbox One Game Controller", None),
            "Xbox One S Wireless Controller"
        );
        assert_eq!(
            friendly_controller_name(0x045E, 0x0B00, "Controller", None),
            "Xbox Elite Series 2"
        );
        assert_eq!(
            friendly_controller_name(0x045E, 0x0B12, "", None),
            "Xbox Series X|S Controller"
        );
        assert_eq!(
            friendly_controller_name(0x045E, 0x028E, "", None),
            "Xbox 360 Wireless Controller"
        );
    }

    #[test]
    fn mixed_xbox_one_and_360_preserves_360_and_suppresses_echoed_headset() {
        let samples = vec![
            // Slot 0: Xbox One pad (already covered by WGI) with echoed headset full
            SlotBatterySample {
                slot: 0,
                pad_bi: Some(XInputBatteryInformation {
                    battery_type: BATTERY_TYPE_NIMH,
                    battery_level: 0x03,
                }),
                hs_bi: Some(XInputBatteryInformation {
                    battery_type: BATTERY_TYPE_NIMH,
                    battery_level: 0x03,
                }),
            },
            // Slot 1: Real Xbox 360 wireless pad + separate Xbox 360 wireless headset
            SlotBatterySample {
                slot: 1,
                pad_bi: Some(XInputBatteryInformation {
                    battery_type: BATTERY_TYPE_ALKALINE,
                    battery_level: 0x02,
                }),
                hs_bi: Some(XInputBatteryInformation {
                    battery_type: BATTERY_TYPE_NIMH,
                    battery_level: 0x01,
                }),
            },
        ];

        let out = filter_xinput_slots(&samples, 1, false);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].stable_id, "xinput:slot1");
        assert_eq!(out[0].conn, ConnectionKind::XInput);
        assert_eq!(out[0].battery_percent, Some(60));
        assert_eq!(out[1].stable_id, "xinput:headset:1");
        assert_eq!(out[1].kind, DeviceKind::Headset);
        assert_eq!(out[1].battery_percent, Some(25));
    }

    #[test]
    fn third_party_wgi_suppresses_phantom_xinput_headset() {
        let samples = vec![SlotBatterySample {
            slot: 0,
            pad_bi: Some(XInputBatteryInformation {
                battery_type: BATTERY_TYPE_NIMH,
                battery_level: 0x02,
            }),
            hs_bi: Some(XInputBatteryInformation {
                battery_type: BATTERY_TYPE_NIMH,
                battery_level: 0x03,
            }),
        }];

        let out = filter_xinput_slots(&samples, 1, true);
        assert!(out.is_empty());
    }

    #[test]
    fn gamesir_g7_pro_6701_100_over_1000_wgi_uses_xinput_full_and_wired_fallback() {
        let (pct_x, st_x, est_x, _) = resolve_wgi_gip_battery(
            0x3537,
            0x6701,
            100,
            1000,
            WinBatteryStatus::Discharging,
            Some(XInputBatteryInformation {
                battery_type: BATTERY_TYPE_NIMH,
                battery_level: 0x03,
            }),
        );
        assert_eq!(pct_x, 100);
        assert!(est_x);
        assert_eq!(st_x, PowerState::Discharging);

        let (pct_w, st_w, est_w, _) = resolve_wgi_gip_battery(
            0x3537,
            0x6701,
            100,
            1000,
            WinBatteryStatus::Idle,
            Some(XInputBatteryInformation {
                battery_type: 0x01,
                battery_level: 0x03,
            }),
        );
        assert_eq!(pct_w, 100);
        assert!(!est_w);
        assert_eq!(st_w, PowerState::Full);
    }

    #[test]
    fn nova_2_lite_bt_spoofed_045e_02e0_100_over_1000_marks_bogus_only_when_xinput_empty() {
        let empty_xi = Some(XInputBatteryInformation {
            battery_type: 0,
            battery_level: 0,
        });
        assert!(is_bogus_wgi_stub(0x045E, 0x02E0, 100, 1000, empty_xi));

        let real_alkaline_xi = Some(XInputBatteryInformation {
            battery_type: BATTERY_TYPE_ALKALINE,
            battery_level: 0x01,
        });
        assert!(!is_bogus_wgi_stub(0x045E, 0x02E0, 100, 1000, real_alkaline_xi));
    }
}
