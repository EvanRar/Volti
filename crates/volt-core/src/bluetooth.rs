//! Windows Bluetooth battery discovery (`DEVPKEY_Bluetooth_Battery`, HFP & BLE nodes,
//! WinRT / Classic live connection verification) + Apple AirPods BLE proximity decoder.

use crate::frame::RawReading;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use volt_model::{ConnectionKind, DeviceKind, PowerState};
use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
    BluetoothLEScanningMode,
};
use windows::Devices::Bluetooth::{
    BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice,
};
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::DataReader;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_ALLCLASSES, DIGCF_PRESENT, SETUP_DI_GET_CLASS_DEVS_FLAGS, SP_DEVINFO_DATA,
    SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
    SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW,
    SetupDiGetDeviceRegistryPropertyW,
};
use windows::Win32::Devices::Properties::{
    DEVPROP_TYPE_BOOLEAN, DEVPROP_TYPE_BYTE, DEVPROP_TYPE_UINT32, DEVPROPTYPE,
};
use windows::Win32::Foundation::DEVPROPKEY;
use windows::core::{GUID, PCWSTR, w};

const DEVPKEY_BT_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
    pid: 2,
};

const DEVPKEY_AEP_IS_CONNECTED: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83DA6326_97A6_4088_9453_A1923F573B29),
    pid: 15,
};

const DEVPKEY_BT_COD: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x2BD67D8B_8BEB_48D5_87E0_6CDA3428040A),
    pid: 10,
};

const GUID_DEVCLASS_BLUETOOTH: GUID = GUID::from_u128(0xE0CBF06C_CD8B_4647_BB8A_263B43F0F974);
const GUID_DEVCLASS_SYSTEM: GUID = GUID::from_u128(0x4D36E97D_E325_11CE_BFC1_08002BE10318);

/// Extracts 12-hex Bluetooth MAC from PnP instance IDs (`DEV_<MAC>`, `_<MAC>`, `&<MAC>_C00000000`),
/// rejecting the Bluetooth SIG Base UUID suffix `00805f9b34fb`.
pub fn extract_bt_mac(inst_id: &str) -> Option<String> {
    let lower = inst_id.to_ascii_lowercase();
    let bytes = lower.as_bytes();

    // 1. Direct DEV_<12hex>
    let mut i = 0;
    while i + 16 <= bytes.len() {
        if &bytes[i..i + 4] == b"dev_"
            && let Some(mac) = parse_hex12_bounded(bytes, i + 4)
            && mac != "00805f9b34fb"
        {
            return Some(mac);
        }
        i += 1;
    }

    // 2. Delimiter-bounded `_<12hex>` or `&<12hex>` followed by end/`\`/`&`/`_`
    let mut best: Option<String> = None;
    let mut j = 0;
    while j + 13 <= bytes.len() {
        if (bytes[j] == b'_' || bytes[j] == b'&')
            && let Some(mac) = parse_hex12_bounded(bytes, j + 1)
        {
            let after_ok = j + 13 == bytes.len()
                || matches!(bytes[j + 13], b'\\' | b'&' | b'_');
            if after_ok && mac != "00805f9b34fb" {
                best = Some(mac);
            }
        }
        j += 1;
    }
    best
}

fn parse_hex12_bounded(bytes: &[u8], start: usize) -> Option<String> {
    if start + 12 > bytes.len() {
        return None;
    }
    let slice = &bytes[start..start + 12];
    if !slice.iter().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if slice.iter().all(|&b| b == b'0') {
        return None;
    }
    if start + 12 < bytes.len() && bytes[start + 12].is_ascii_hexdigit() {
        return None;
    }
    Some(String::from_utf8_lossy(slice).into_owned())
}

fn clean_bt_name(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    loop {
        let mut stripped = false;
        for suffix in [" Hands-Free AG Audio", " Hands-Free", " 免提音频", " 免提"] {
            if let Some(cut) = s.len().checked_sub(suffix.len())
                && s.is_char_boundary(cut)
                && (s[cut..].eq_ignore_ascii_case(suffix) || s[cut..] == *suffix)
            {
                s.truncate(cut);
                let trimmed_len = s.trim_end().len();
                s.truncate(trimmed_len);
                stripped = true;
            }
        }
        if !stripped {
            break;
        }
    }
    s.trim().to_string()
}

fn name_is_earbuds(lower: &str) -> bool {
    [
        "airpods", "earbud", "buds", "tws", "freebuds", "enco", "wf-1000", "pods",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

pub fn infer_bt_kind(
    name: &str,
    class_of_device: u32,
    is_handsfree: bool,
    has_audio_service: bool,
) -> DeviceKind {
    let lower = name.to_lowercase();
    if class_of_device != 0 {
        let major = (class_of_device >> 8) & 0x1F;
        let minor = (class_of_device >> 2) & 0x3F;
        if major == 5 {
            let low = minor & 0x0F;
            let hi = minor >> 4;
            if low == 1 || low == 2 {
                return DeviceKind::Gamepad;
            }
            if hi == 2 {
                return DeviceKind::Mouse;
            }
            if hi == 1 || hi == 3 {
                return DeviceKind::Keyboard;
            }
        } else if major == 4 {
            if minor == 5 {
                return DeviceKind::Speaker;
            }
            if matches!(minor, 1 | 2 | 6) {
                return if name_is_earbuds(&lower) {
                    DeviceKind::Earbuds
                } else {
                    DeviceKind::Headset
                };
            }
        }
    }

    if !lower.is_empty() {
        if name_is_earbuds(&lower) {
            return DeviceKind::Earbuds;
        }
        const KEYWORDS: &[(&str, DeviceKind)] = &[
            ("xbox", DeviceKind::Gamepad),
            ("controller", DeviceKind::Gamepad),
            ("gamepad", DeviceKind::Gamepad),
            ("dualsense", DeviceKind::Gamepad),
            ("dualshock", DeviceKind::Gamepad),
            ("joy-con", DeviceKind::Gamepad),
            ("joycon", DeviceKind::Gamepad),
            ("8bitdo", DeviceKind::Gamepad),
            ("gamesir", DeviceKind::Gamepad),
            ("小鸡", DeviceKind::Gamepad),
            ("flydigi", DeviceKind::Gamepad),
            ("飞智", DeviceKind::Gamepad),
            ("beitong", DeviceKind::Gamepad),
            ("北通", DeviceKind::Gamepad),
            ("手柄", DeviceKind::Gamepad),
            ("mouse", DeviceKind::Mouse),
            ("mice", DeviceKind::Mouse),
            ("mx master", DeviceKind::Mouse),
            ("mx anywhere", DeviceKind::Mouse),
            ("mx vertical", DeviceKind::Mouse),
            ("deathadder", DeviceKind::Mouse),
            ("viper", DeviceKind::Mouse),
            ("basilisk", DeviceKind::Mouse),
            ("orochi", DeviceKind::Mouse),
            ("superlight", DeviceKind::Mouse),
            ("鼠标", DeviceKind::Mouse),
            ("keyboard", DeviceKind::Keyboard),
            ("keychron", DeviceKind::Keyboard),
            ("mx keys", DeviceKind::Keyboard),
            ("k380", DeviceKind::Keyboard),
            ("k780", DeviceKind::Keyboard),
            ("nuphy", DeviceKind::Keyboard),
            ("kzzi", DeviceKind::Keyboard),
            ("hhkb", DeviceKind::Keyboard),
            ("键盘", DeviceKind::Keyboard),
            ("speaker", DeviceKind::Speaker),
            ("soundlink", DeviceKind::Speaker),
            ("soundbar", DeviceKind::Speaker),
            ("音箱", DeviceKind::Speaker),
            ("音响", DeviceKind::Speaker),
            ("stylus", DeviceKind::Stylus),
            ("pencil", DeviceKind::Stylus),
            ("surface pen", DeviceKind::Stylus),
            ("触控笔", DeviceKind::Stylus),
            ("headset", DeviceKind::Headset),
            ("headphone", DeviceKind::Headset),
            ("ikf", DeviceKind::Headset),
            ("wh-1000", DeviceKind::Headset),
            ("qc35", DeviceKind::Headset),
            ("qc45", DeviceKind::Headset),
            ("arctis", DeviceKind::Headset),
            ("barracuda", DeviceKind::Headset),
            ("耳机", DeviceKind::Headset),
        ];
        for &(kw, k) in KEYWORDS {
            if lower.contains(kw) {
                return k;
            }
        }
    }

    if is_handsfree || has_audio_service {
        return DeviceKind::Headset;
    }
    DeviceKind::Mouse
}

fn query_winrt_bt_connected(addr: u64, is_ble: bool, cod_out: &mut u32) -> Option<bool> {
    if addr == 0 {
        return None;
    }
    if is_ble {
        let op = BluetoothLEDevice::FromBluetoothAddressAsync(addr).ok()?;
        let dev = op.join().ok()?;
        let status = dev.ConnectionStatus().ok()?;
        let _ = dev.Close();
        Some(status == BluetoothConnectionStatus::Connected)
    } else {
        let op = BluetoothDevice::FromBluetoothAddressAsync(addr).ok()?;
        let dev = op.join().ok()?;
        if *cod_out == 0
            && let Ok(cod) = dev.ClassOfDevice()
            && let Ok(raw) = cod.RawValue()
        {
            *cod_out = raw;
        }
        let status = dev.ConnectionStatus().ok()?;
        let _ = dev.Close();
        Some(status == BluetoothConnectionStatus::Connected)
    }
}

#[derive(Default)]
struct BtPnpGroup {
    mac: String,
    root_name: String,
    batt_name: String,
    batt_inst_id: String,
    has_battery: bool,
    battery_val: u8,
    has_pnp_conn: bool,
    pnp_connected: bool,
    is_ble: bool,
    is_classic_root: bool,
    is_ble_root: bool,
    is_handsfree: bool,
    has_audio_service: bool,
    class_of_device: u32,
    apple_pid: Option<u16>,
}

fn decode_wide_z(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

unsafe fn read_devnode_name(hdev: windows::Win32::Devices::DeviceAndDriverInstallation::HDEVINFO, info: &SP_DEVINFO_DATA) -> String {
    let mut buf = [0u16; 128];
    let bytes = unsafe {
        core::slice::from_raw_parts_mut(buf.as_mut_ptr() as *mut u8, buf.len() * 2)
    };
    if unsafe {
        SetupDiGetDeviceRegistryPropertyW(hdev, info, SPDRP_FRIENDLYNAME, None, Some(bytes), None)
    }
    .is_ok()
    {
        let s = decode_wide_z(&buf);
        if !s.is_empty() {
            return s;
        }
    }
    buf.fill(0);
    let bytes2 = unsafe {
        core::slice::from_raw_parts_mut(buf.as_mut_ptr() as *mut u8, buf.len() * 2)
    };
    if unsafe {
        SetupDiGetDeviceRegistryPropertyW(hdev, info, SPDRP_DEVICEDESC, None, Some(bytes2), None)
    }
    .is_ok()
    {
        return decode_wide_z(&buf);
    }
    String::new()
}

/// Decodes Apple Continuity Type `0x07` ("Proximity Pairing", company ID `0x004C`) payload:
/// returns `(model_pid, battery_percent, charging)`.
pub fn parse_airpods_ble_payload(data: &[u8]) -> Option<(u16, u8, bool)> {
    // [0]=0x07, [1]=len (>=0x08), [2]=0x01 (paired), [3..=4]=PID LE, [5]=status, [6]=buds nibbles, [7]=chg+case
    if data.len() < 8 || data[0] != 0x07 || data[2] != 0x01 {
        return None;
    }
    let model = u16::from_le_bytes([data[3], data[4]]);
    let single_battery = matches!(model, 0x200A | 0x201F | 0x2006 | 0x2009 | 0x2010 | 0x2012 | 0x2017);
    let nib_lo = data[6] & 0x0F;
    let nib_hi = (data[6] >> 4) & 0x0F;
    let chg_flags = (data[7] >> 4) & 0x0F;

    if single_battery {
        if nib_lo > 10 {
            return None;
        }
        let pct = (nib_lo * 10).min(100);
        let charging = (chg_flags & 0x01) != 0;
        Some((model, pct, charging))
    } else {
        let mut min_pct: Option<u8> = None;
        if nib_lo <= 10 {
            min_pct = Some((nib_lo * 10).min(100));
        }
        if nib_hi <= 10 {
            let p = (nib_hi * 10).min(100);
            min_pct = Some(min_pct.map_or(p, |cur| cur.min(p)));
        }
        let pct = min_pct?;
        let charging = (chg_flags & 0x03) != 0;
        Some((model, pct, charging))
    }
}

struct AirPodsState {
    watcher: Option<BluetoothLEAdvertisementWatcher>,
    readings: HashMap<u16, (u8, bool, i16, Instant)>,
}

fn airpods_cache() -> &'static Mutex<AirPodsState> {
    static STATE: OnceLock<Mutex<AirPodsState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(AirPodsState {
            watcher: None,
            readings: HashMap::new(),
        })
    })
}

fn ensure_airpods_watcher() {
    let mut guard = match airpods_cache().lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    if guard.watcher.is_some() {
        return;
    }
    let Ok(watcher) = BluetoothLEAdvertisementWatcher::new() else {
        return;
    };
    let _ = watcher.SetScanningMode(BluetoothLEScanningMode::Passive);
    let handler = TypedEventHandler::<
        BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementReceivedEventArgs,
    >::new(|_, args| {
        if let Some(args) = args.as_ref()
            && let Ok(rssi) = args.RawSignalStrengthInDBm()
            && rssi >= -75
            && let Ok(adv) = args.Advertisement()
            && let Ok(mdata_list) = adv.GetManufacturerDataByCompanyId(0x004C)
            && let Ok(count) = mdata_list.Size()
        {
            for i in 0..count {
                if let Ok(md) = mdata_list.GetAt(i)
                    && let Ok(buf) = md.Data()
                    && let Ok(len) = buf.Length()
                    && (8..=64).contains(&len)
                    && let Ok(reader) = DataReader::FromBuffer(&buf)
                {
                    let mut raw = [0u8; 64];
                    if reader.ReadBytes(&mut raw[..len as usize]).is_ok()
                        && let Some((model, pct, chg)) = parse_airpods_ble_payload(&raw[..len as usize])
                        && let Ok(mut st) = airpods_cache().lock()
                    {
                        let now = Instant::now();
                        let replace = match st.readings.get(&model) {
                            Some(&(_, _, prev_rssi, prev_ts)) => {
                                now.duration_since(prev_ts) > Duration::from_secs(12)
                                    || rssi >= prev_rssi - 4
                            }
                            None => true,
                        };
                        if replace {
                            st.readings.insert(model, (pct, chg, rssi, now));
                        }
                    }
                }
            }
        }
        Ok(())
    });
    if watcher.Received(&handler).is_ok() && watcher.Start().is_ok() {
        guard.watcher = Some(watcher);
    }
}

fn parse_apple_pid_from_inst(lower: &str) -> Option<u16> {
    if !lower.contains("vid&0002004c_pid&") && !lower.contains("vid_004c&pid_") {
        return None;
    }
    let needle = if lower.contains("vid&0002004c_pid&") {
        "vid&0002004c_pid&"
    } else {
        "vid_004c&pid_"
    };
    let pos = lower.find(needle)?;
    let hex4 = lower.get(pos + needle.len()..pos + needle.len() + 4)?;
    u16::from_str_radix(hex4, 16).ok()
}

pub fn enumerate_bluetooth_batteries() -> Vec<RawReading> {
    let mut groups: Vec<BtPnpGroup> = Vec::with_capacity(16);

    let passes: [(Option<*const GUID>, PCWSTR, SETUP_DI_GET_CLASS_DEVS_FLAGS); 4] = [
        (None, PCWSTR::null(), DIGCF_ALLCLASSES | DIGCF_PRESENT),
        (None, w!("BTHENUM"), DIGCF_PRESENT),
        (Some(&GUID_DEVCLASS_SYSTEM), PCWSTR::null(), DIGCF_PRESENT),
        (Some(&GUID_DEVCLASS_BLUETOOTH), PCWSTR::null(), DIGCF_PRESENT),
    ];

    unsafe {
        for (guid, enumerator, flags) in passes {
            let Ok(hdev) = SetupDiGetClassDevsW(guid, enumerator, None, flags) else {
                continue;
            };
            if hdev.is_invalid() {
                continue;
            }

            let mut idx = 0u32;
            loop {
                let mut info = SP_DEVINFO_DATA {
                    cbSize: core::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                    ..Default::default()
                };
                if SetupDiEnumDeviceInfo(hdev, idx, &mut info).is_err() {
                    break;
                }
                idx += 1;

                let mut inst_buf = [0u16; 256];
                if SetupDiGetDeviceInstanceIdW(hdev, &info, Some(&mut inst_buf), None).is_err() {
                    continue;
                }
                let inst_id = decode_wide_z(&inst_buf);
                let lower = inst_id.to_ascii_lowercase();
                if !lower.contains("bth") {
                    continue;
                }

                let mac = extract_bt_mac(&inst_id).unwrap_or_default();
                let mut ptype = DEVPROPTYPE::default();
                let mut bat_val = [0u8; 1];
                let got_bat = SetupDiGetDevicePropertyW(
                    hdev,
                    &info,
                    &DEVPKEY_BT_BATTERY,
                    &mut ptype,
                    Some(&mut bat_val),
                    None,
                    0,
                )
                .is_ok()
                    && ptype == DEVPROP_TYPE_BYTE;

                let apple_pid = parse_apple_pid_from_inst(&lower);
                if mac.is_empty() && !got_bat && apple_pid.is_none() {
                    continue;
                }

                let g_idx = groups.iter().position(|g| {
                    (!mac.is_empty() && g.mac == mac)
                        || (mac.is_empty() && g.batt_inst_id.eq_ignore_ascii_case(&inst_id))
                });
                let g = if let Some(k) = g_idx {
                    &mut groups[k]
                } else {
                    if groups.len() >= 64 {
                        continue;
                    }
                    groups.push(BtPnpGroup {
                        mac: mac.clone(),
                        ..Default::default()
                    });
                    groups.last_mut().unwrap()
                };

                if let Some(apid) = apple_pid {
                    g.apple_pid = Some(apid);
                }
                let is_ble_root = lower.starts_with("bthle\\dev_");
                let is_classic_root = lower.starts_with("bthenum\\dev_");
                if lower.starts_with("bthle") {
                    g.is_ble = true;
                }
                if is_ble_root {
                    g.is_ble_root = true;
                }
                if is_classic_root {
                    g.is_classic_root = true;
                }
                if lower.contains("0000110b-")
                    || lower.contains("0000111e-")
                    || lower.contains("00001108-")
                    || lower.contains("00001131-")
                {
                    g.has_audio_service = true;
                }

                let mut ctype = DEVPROPTYPE::default();
                let mut cval = [0u8; 1];
                if SetupDiGetDevicePropertyW(
                    hdev,
                    &info,
                    &DEVPKEY_AEP_IS_CONNECTED,
                    &mut ctype,
                    Some(&mut cval),
                    None,
                    0,
                )
                .is_ok()
                    && ctype == DEVPROP_TYPE_BOOLEAN
                {
                    g.has_pnp_conn = true;
                    if cval[0] != 0 {
                        g.pnp_connected = true;
                    }
                }

                if g.class_of_device == 0 {
                    let mut cod_type = DEVPROPTYPE::default();
                    let mut cod_bytes = [0u8; 4];
                    if SetupDiGetDevicePropertyW(
                        hdev,
                        &info,
                        &DEVPKEY_BT_COD,
                        &mut cod_type,
                        Some(&mut cod_bytes),
                        None,
                        0,
                    )
                    .is_ok()
                        && cod_type == DEVPROP_TYPE_UINT32
                    {
                        let cod = u32::from_le_bytes(cod_bytes);
                        if cod != 0 {
                            g.class_of_device = cod;
                        }
                    }
                }

                if (is_ble_root || is_classic_root) && g.root_name.is_empty() {
                    let rn = clean_bt_name(&read_devnode_name(hdev, &info));
                    if !rn.is_empty() {
                        g.root_name = rn;
                    }
                }

                if got_bat {
                    let raw_name = read_devnode_name(hdev, &info);
                    let raw_low = raw_name.to_ascii_lowercase();
                    if raw_low.contains("hands-free")
                        || raw_low.contains("handsfree")
                        || raw_name.contains("免提")
                    {
                        g.is_handsfree = true;
                    }
                    if !g.has_battery || (bat_val[0] > 0 && g.battery_val == 0) {
                        g.has_battery = true;
                        g.battery_val = bat_val[0].min(100);
                        g.batt_inst_id = inst_id;
                        let cleaned = clean_bt_name(&raw_name);
                        if !cleaned.is_empty() {
                            g.batt_name = cleaned;
                        }
                    }
                }
            }
            let _ = SetupDiDestroyDeviceInfoList(hdev);
        }
    }

    // Start passive BLE watcher only if an Apple audio device is currently connected or its PnP status is unknown.
    if groups
        .iter()
        .any(|g| g.apple_pid.is_some() && (!g.has_pnp_conn || g.pnp_connected))
    {
        ensure_airpods_watcher();
    }

    let mut out = Vec::new();
    for mut g in groups {
        // Fill in AirPods BLE proximity battery when Windows has no DEVPKEY_Bluetooth_Battery for it.
        let mut charging_override = false;
        if (!g.has_battery || g.battery_val == 0)
            && let Some(apid) = g.apple_pid
            && let Ok(st) = airpods_cache().lock()
            && let Some(&(pct, chg, _, ts)) = st.readings.get(&apid)
            && ts.elapsed() < Duration::from_secs(60)
        {
            g.has_battery = true;
            g.battery_val = pct;
            charging_override = chg;
        }

        if !g.has_battery || g.battery_val == 0 {
            continue;
        }

        let addr = u64::from_str_radix(&g.mac, 16).unwrap_or(0);
        let winrt_conn = if addr != 0 && !(g.has_pnp_conn && !g.pnp_connected) {
            if g.is_ble_root || (g.is_ble && !g.is_classic_root) {
                let le = query_winrt_bt_connected(addr, true, &mut g.class_of_device);
                if le == Some(false) && g.is_classic_root {
                    query_winrt_bt_connected(addr, false, &mut g.class_of_device).or(le)
                } else {
                    le
                }
            } else {
                query_winrt_bt_connected(addr, false, &mut g.class_of_device).or_else(|| {
                    if g.is_ble {
                        query_winrt_bt_connected(addr, true, &mut g.class_of_device)
                    } else {
                        None
                    }
                })
            }
        } else {
            None
        };

        let live_connected = match winrt_conn {
            Some(c) => c,
            None => {
                if g.has_pnp_conn {
                    g.pnp_connected
                } else {
                    true
                }
            }
        };
        if !live_connected {
            continue;
        }

        let display_name = if !g.root_name.is_empty() {
            g.root_name
        } else if !g.batt_name.is_empty() {
            g.batt_name
        } else {
            "Bluetooth Device".to_string()
        };

        if out.iter().any(|r: &RawReading| {
            (!g.mac.is_empty() && r.stable_id.ends_with(&g.mac))
                || r.name.eq_ignore_ascii_case(&display_name)
        }) {
            continue;
        }

        let kind = infer_bt_kind(
            &display_name,
            g.class_of_device,
            g.is_handsfree,
            g.has_audio_service,
        );
        let conn = if g.is_ble {
            ConnectionKind::BluetoothLe
        } else {
            ConnectionKind::BluetoothClassic
        };
        let mut r = RawReading::new(kind, conn, "win_bt_prop");
        r.stable_id = if !g.mac.is_empty() {
            format!("bt:{}", g.mac)
        } else {
            format!("bt:{}", display_name.to_ascii_lowercase())
        };
        r.name = display_name;
        r.battery_percent = Some(g.battery_val.min(100));
        r.power_state = if charging_override {
            PowerState::Charging
        } else {
            PowerState::Discharging
        };
        r.drop_when_missing = true;
        out.push(r);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bt_mac_extraction_handles_ble_classic_and_hfp() {
        assert_eq!(
            extract_bt_mac(r"BTHLE\DEV_A1B2C3D4E5F6\8&1234"),
            Some("a1b2c3d4e5f6".to_string())
        );
        assert_eq!(
            extract_bt_mac(r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_LOCALMFG&0002\7&1A2B&0&D8373B112233_C00000000"),
            Some("d8373b112233".to_string())
        );
    }

    #[test]
    fn airpods_proximity_decoder_parses_dual_and_max() {
        // AirPods Pro 2 (0x2014): left 80% (8), right 60% (6), charging left (bit 0 of high nibble)
        let pkt = [0x07, 0x19, 0x01, 0x14, 0x20, 0x20, 0x68, 0x19];
        assert_eq!(parse_airpods_ble_payload(&pkt), Some((0x2014, 60, true)));
    }

    #[test]
    fn clean_bt_name_handles_multibyte_chinese_without_panic() {
        assert_eq!(clean_bt_name("蓝牙耳机"), "蓝牙耳机");
        assert_eq!(clean_bt_name("蓝牙"), "蓝牙");
        assert_eq!(clean_bt_name("小度蓝牙耳机 Hands-Free"), "小度蓝牙耳机");
        assert_eq!(clean_bt_name("华为 FreeBuds Pro 免提音频"), "华为 FreeBuds Pro");
        assert_eq!(clean_bt_name("漫步者耳机 hands-free ag audio"), "漫步者耳机");
        assert_eq!(clean_bt_name("中"), "中");
        assert_eq!(clean_bt_name(""), "");
    }
}
