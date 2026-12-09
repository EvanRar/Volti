//! Unified Volt peripheral polling engine combining:
//! - Zero-open `HotplugTracker` diffing + cross-process `Local\VoltHidPollMutex`
//! - User custom `devices.ini` rules
//! - Logitech HID++ (Unifying / Bolt / Lightspeed / G435 `0ADF`)
//! - Unified 2-pass HID protocol table (`Octans` + `WDBM-CN` + GameSir G7 Pro + DualSense/Switch/Sony/etc.)
//! - ATK N9 Pro/Ultra virtual COM serial reader
//! - Standard HID Battery Usage fallback
//! - Windows Bluetooth PNP/GATT + Apple AirPods/Beats BLE proximity watcher
//! - Xbox One / Series / Elite / Licensed GIP (`Windows.Gaming.Input`)
//! - Xbox 360 / XInput (`xinput1_4.dll` / `xinput9_1_0.dll`)

use crate::battery::EnduranceTracker;
use crate::bluetooth::enumerate_bluetooth_batteries;
use crate::config::{AppConfig, default_rules_path};
use crate::frame::RawReading;
use crate::gamepad_os::{poll_gaming_input_batteries, poll_xinput_batteries};
use crate::hid::{
    HidHandle, HidInterfaceInfo, HotplugTracker, enumerate_hid_interfaces, infer_kind_from_group,
};
use crate::hidpp::poll_all_logitech;
use crate::passive_hid::{PassiveBatteryUpdate, PassiveProto, PassiveTarget};
use crate::protocols::{
    PROTOCOLS, ProtoVariant, broad_scan_candidates, matches_iface, query_broad_candidate,
    query_protocol_entry,
};
use crate::serial_atk::poll_atk_serial_headsets;
use crate::updater::unix_now_secs;
use crate::user_rules::{UserRule, load_user_rules_from_file};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use volt_model::{
    BatteryLevel, ConnectionKind, ConnectionState, DeviceSnapshot, Locale, PowerState,
    RefreshPolicy,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::w;

/// Graceful sleep retention for 2.4G RF dongles whose wireless device temporarily sleeps.
const STALE_AFTER_SECS: u64 = 120;
const OFFLINE_RETAIN_SECS: u64 = 300;

struct HidMutexGuard {
    handle: HANDLE,
    locked: bool,
}

impl HidMutexGuard {
    fn acquire_timeout(ms: u32) -> Self {
        unsafe {
            match CreateMutexW(None, false, w!("Local\\VoltiHidPollMutex")) {
                Ok(h) if !h.is_invalid() => {
                    let wr = WaitForSingleObject(h, ms);
                    let locked = wr == WAIT_OBJECT_0 || wr == WAIT_ABANDONED;
                    Self { handle: h, locked }
                }
                _ => Self {
                    handle: HANDLE::default(),
                    locked: false,
                },
            }
        }
    }
}

impl Drop for HidMutexGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.handle.is_invalid() {
                if self.locked {
                    let _ = ReleaseMutex(self.handle);
                }
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

#[derive(Debug, Clone)]
struct CachedDevice {
    last_raw: RawReading,
    group_key: String,
    last_seen: Instant,
    is_present_now: bool,
    last_live_pct: Option<u8>,
    was_asleep: bool,
    consecutive_rises: u8,
    inferred_charging_until: Option<Instant>,
}

fn update_charging_inference(
    prev_live_pct: Option<u8>,
    prev_was_asleep: bool,
    prev_rises: u8,
    prev_until: Option<Instant>,
    prev_elapsed_secs: Option<u64>,
    raw_power: PowerState,
    raw_asleep: bool,
    raw_pct: Option<u8>,
    now: Instant,
) -> (Option<u8>, bool, u8, Option<Instant>) {
    let mut rises = prev_rises;
    let mut until = prev_until.filter(|&u| now < u);

    if raw_power == PowerState::Charging || raw_power == PowerState::Full {
        rises = 0;
        until = None;
    } else if raw_asleep
        || prev_was_asleep
        || prev_elapsed_secs.is_none_or(|s| s > 120)
    {
        rises = 0;
        until = None;
    } else if let (Some(new_pct), Some(old_pct)) = (raw_pct, prev_live_pct) {
        if new_pct > old_pct && (new_pct - old_pct) <= 5 {
            rises = rises.saturating_add(1);
            if rises >= 2 {
                until = Some(now + Duration::from_secs(90));
            }
        } else if new_pct < old_pct {
            rises = 0;
            until = None;
        }
    }

    let next_live_pct = if !raw_asleep && raw_pct.is_some() {
        raw_pct
    } else {
        prev_live_pct
    };
    (next_live_pct, raw_asleep, rises, until)
}

#[derive(Debug)]
pub struct PollResult {
    pub devices: Vec<DeviceSnapshot>,
    pub hid_iface_count: usize,
    pub hotplug_rebuilt: bool,
    pub elapsed_ms: u64,
}

pub struct VoltEngine {
    start_instant: Instant,
    hotplug: HotplugTracker,
    cached_ifaces: Vec<HidInterfaceInfo>,
    rules_loaded_at: Option<Instant>,
    user_rules: Vec<UserRule>,
    endurance: EnduranceTracker,
    retained: HashMap<String, CachedDevice>,
    broad_negative_cache: HashSet<String>,
    passive_targets: Vec<PassiveTarget>,
}

impl Default for VoltEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl VoltEngine {
    pub fn new() -> Self {
        Self {
            start_instant: Instant::now(),
            hotplug: HotplugTracker::default(),
            cached_ifaces: Vec::new(),
            rules_loaded_at: None,
            user_rules: Vec::new(),
            endurance: EnduranceTracker::new(),
            retained: HashMap::new(),
            broad_negative_cache: HashSet::new(),
            passive_targets: Vec::new(),
        }
    }

    pub fn passive_targets(&self) -> &[PassiveTarget] {
        &self.passive_targets
    }

    fn refresh_user_rules_if_needed(&mut self, force: bool) {
        let now = Instant::now();
        let should_reload = force
            || self
                .rules_loaded_at
                .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(30));
        if should_reload {
            self.user_rules = load_user_rules_from_file(&default_rules_path());
            self.rules_loaded_at = Some(now);
        }
    }

    pub fn poll_once(&mut self, cfg: &AppConfig, force_rescan: bool) -> PollResult {
        let t0 = Instant::now();
        self.refresh_user_rules_if_needed(force_rescan);

        let hotplug_changed = self.hotplug.check_changed();
        let rebuilt = force_rescan || hotplug_changed || self.cached_ifaces.is_empty();
        if rebuilt {
            self.cached_ifaces = enumerate_hid_interfaces();
            self.broad_negative_cache.clear();
        }

        let mut readings: Vec<(RawReading, String)> = Vec::with_capacity(12);
        let mut claimed_groups = vec![false; self.cached_ifaces.len()];
        self.passive_targets.clear();

        {
            let _hid_guard = HidMutexGuard::acquire_timeout(200);

            // 1. User-defined `devices.ini` rules take top priority.
            if !self.user_rules.is_empty() {
                for rule in &self.user_rules {
                    for (idx, info) in self.cached_ifaces.iter().enumerate() {
                        if claimed_groups[idx] || !rule.matches(info) {
                            continue;
                        }
                        if let Some(mut r) = rule.query_iface(info, 90) {
                            r.vid = info.vid;
                            r.pid = info.pid;
                            r.stable_id = format!(
                                "rule:{:04x}:{:04x}:{}",
                                info.vid, info.pid, info.group_key
                            );
                            readings.push((r, info.group_key.clone()));
                            mark_group_claimed(&self.cached_ifaces, &info.group_key, &mut claimed_groups);
                            break;
                        }
                    }
                }
            }

            // 2. Logitech HID++ family (Unifying / Bolt / Lightspeed / G435).
            for r in poll_all_logitech(&self.cached_ifaces, &mut claimed_groups) {
                let gk = find_group_key_by_vid_pid(&self.cached_ifaces, r.vid, r.pid);
                readings.push((r, gk));
            }

            // 3. Built-in 2-pass protocol table: exact PIDs first (Pass 0), wildcard PIDs second (Pass 1).
            for pass in 0..2u8 {
                for entry in PROTOCOLS {
                    let is_wildcard = entry.pid == 0xFFFF;
                    if (pass == 0 && is_wildcard) || (pass == 1 && !is_wildcard) {
                        continue;
                    }
                    for (idx, info) in self.cached_ifaces.iter().enumerate() {
                        if claimed_groups[idx] || !matches_iface(entry, info) {
                            continue;
                        }
                        if let Some(r) = query_protocol_entry(entry, info, &self.cached_ifaces, 90) {
                            if entry.variant == ProtoVariant::MchoseBy20B && info.input_len >= 20 {
                                self.passive_targets.push(PassiveTarget {
                                    stable_id: normalize_merge_key(&r),
                                    path_wide: info.path_wide.clone(),
                                    input_len: info.input_len as usize,
                                    proto: PassiveProto::MchoseBy20B,
                                    initial_pct: r.battery_percent,
                                    initial_power: r.power_state,
                                });
                            }
                            readings.push((r, info.group_key.clone()));
                            mark_group_claimed(
                                &self.cached_ifaces,
                                &info.group_key,
                                &mut claimed_groups,
                            );
                            break;
                        }
                    }
                }
            }

            // 4. ATK N9 Pro / Ultra virtual COM serial headset.
            let atk_readings = poll_atk_serial_headsets();
            for r in atk_readings {
                mark_vid_pid_claimed(&self.cached_ifaces, r.vid, r.pid, &mut claimed_groups);
                let gk = find_group_key_by_vid_pid(&self.cached_ifaces, r.vid, r.pid);
                readings.push((r, gk));
            }

            // 4b. Negative-cached `broad_scan` fallback for unlisted vendor HID peripherals (`usage_page >= 0xFF00`).
            for idx in 0..self.cached_ifaces.len() {
                if claimed_groups[idx] {
                    continue;
                }
                let info = &self.cached_ifaces[idx];
                if info.vid == 0
                    || info.vid == 0x046D // Logitech covered by HID++ above
                    || info.is_system_exclusive
                    || info.usage_page < 0xFF00
                    || (info.vid == 0x045E && info.pid == 0x0111) // Microsoft VHF virtual HID
                    || info.vid == 0x04F3 // ELAN HIDI2C touchpad
                    || self.broad_negative_cache.contains(&info.group_key)
                {
                    continue;
                }
                let candidates = broad_scan_candidates(info);
                if candidates.is_empty() {
                    continue;
                }
                let mut hit = false;
                for &variant in candidates {
                    if let Some(r) = query_broad_candidate(variant, info, &self.cached_ifaces) {
                        if variant == ProtoVariant::MchoseBy20B && info.input_len >= 20 {
                            self.passive_targets.push(PassiveTarget {
                                stable_id: normalize_merge_key(&r),
                                path_wide: info.path_wide.clone(),
                                input_len: info.input_len as usize,
                                proto: PassiveProto::MchoseBy20B,
                                initial_pct: r.battery_percent,
                                initial_power: r.power_state,
                            });
                        }
                        readings.push((r, info.group_key.clone()));
                        mark_group_claimed(
                            &self.cached_ifaces,
                            &info.group_key,
                            &mut claimed_groups,
                        );
                        hit = true;
                        break;
                    }
                }
                if !hit {
                    let has_more_in_group = self.cached_ifaces[idx + 1..].iter().any(|other| {
                        other.group_key == info.group_key
                            && other.usage_page >= 0xFF00
                            && !other.is_system_exclusive
                            && !broad_scan_candidates(other).is_empty()
                    });
                    if !has_more_in_group {
                        self.broad_negative_cache.insert(info.group_key.clone());
                    }
                }
            }

            // 5. USB-IF standard HID Battery Usage fallback on remaining unclaimed interfaces.
            for idx in 0..self.cached_ifaces.len() {
                if claimed_groups[idx] {
                    continue;
                }
                let info = &self.cached_ifaces[idx];
                if info.feature_len == 0 {
                    continue;
                }
                let Some(dev) = HidHandle::open(&info.path_wide, false, false) else {
                    continue;
                };
                if let Some((pct, _sig, _up, _u)) = dev.read_std_battery() {
                    let kind = infer_kind_from_group(info, &self.cached_ifaces)
                        .unwrap_or(volt_model::DeviceKind::Mouse);
                    let conn = if info.is_bluetooth {
                        ConnectionKind::BluetoothLe
                    } else {
                        ConnectionKind::Dongle24G
                    };
                    let mut r = RawReading::new(kind, conn, "std_hid_battery");
                    r.vid = info.vid;
                    r.pid = info.pid;
                    r.name = if !info.product.trim().is_empty() {
                        info.product.trim().to_string()
                    } else {
                        format!("HID Peripheral ({:04X}:{:04X})", info.vid, info.pid)
                    };
                    r.brand = if !info.manufacturer.trim().is_empty() {
                        info.manufacturer.trim().to_string()
                    } else {
                        "HID".to_string()
                    };
                    r.stable_id = format!("hidstd:{:04x}:{:04x}:{}", info.vid, info.pid, info.group_key);
                    r.battery_percent = Some(pct);
                    r.drop_when_missing = false;
                    readings.push((r, info.group_key.clone()));
                    mark_group_claimed(&self.cached_ifaces, &info.group_key, &mut claimed_groups);
                }
            }
        }

        // 6. Bluetooth PNP/GATT + Apple AirPods/Beats BLE.
        let bt_readings = enumerate_bluetooth_batteries();
        let mut bt_xbox_count = 0usize;
        for r in bt_readings {
            if r.kind == volt_model::DeviceKind::Gamepad && is_xbox_like_name(&r.name) {
                bt_xbox_count += 1;
            }
            // Skip Bluetooth duplicate if exact same VID/PID was already read via finer HID++ / Sony USB/Dongle driver.
            let already_hid = r.vid != 0
                && r.pid != 0
                && readings.iter().any(|(x, _)| x.vid == r.vid && x.pid == r.pid);
            if !already_hid {
                readings.push((r, String::new()));
            }
        }

        // 7. Xbox One / Series / Elite / Licensed GIP (Windows.Gaming.Input).
        let claimed_vid_pids: Vec<(u16, u16)> = readings
            .iter()
            .filter(|(r, _)| r.vid != 0 && r.pid != 0)
            .map(|(r, _)| (r.vid, r.pid))
            .collect();
        let gip_res = poll_gaming_input_batteries(&claimed_vid_pids, &self.cached_ifaces);
        for r in gip_res.readings {
            readings.push((r, String::new()));
        }

        // 8. Xbox 360 / XInput (`xinput1_4.dll`), preserving mixed Xbox 360 + Xbox One pads while filtering echoes.
        let covered_xbox_one_slots = gip_res.active_gip_count + bt_xbox_count;
        for r in poll_xinput_batteries(covered_xbox_one_slots, gip_res.all_third_party) {
            readings.push((r, String::new()));
        }

        // 9. Merge current poll into retention cache (300s sleep hold for RF 2.4G dongles).
        let now = Instant::now();
        for cached in self.retained.values_mut() {
            cached.is_present_now = false;
        }
        for (mut raw, group_key) in readings {
            if raw.stable_id.is_empty() {
                continue;
            }
            let key = normalize_merge_key(&raw);
            let prev = self.retained.get(&key);
            if raw.asleep && raw.battery_percent.is_none()
                && let Some(p) = prev
            {
                raw.battery_percent = p.last_raw.battery_percent;
            }
            let prev_live_pct = prev.and_then(|p| p.last_live_pct);
            let prev_was_asleep = prev.is_some_and(|p| p.was_asleep);
            let prev_rises = prev.map_or(0, |p| p.consecutive_rises);
            let prev_until = prev.and_then(|p| p.inferred_charging_until);
            let prev_elapsed_secs = prev.map(|p| now.duration_since(p.last_seen).as_secs());
            let (last_live_pct, was_asleep, consecutive_rises, inferred_charging_until) =
                update_charging_inference(
                    prev_live_pct,
                    prev_was_asleep,
                    prev_rises,
                    prev_until,
                    prev_elapsed_secs,
                    raw.power_state,
                    raw.asleep,
                    raw.battery_percent,
                    now,
                );
            if raw.conn == ConnectionKind::UsbWired {
                raw.drop_when_missing = true;
            }
            self.retained.insert(
                key,
                CachedDevice {
                    last_raw: raw,
                    group_key,
                    last_seen: now,
                    is_present_now: true,
                    last_live_pct,
                    was_asleep,
                    consecutive_rises,
                    inferred_charging_until,
                },
            );
        }

        for cached in self.retained.values_mut() {
            if !cached.is_present_now {
                cached.inferred_charging_until = None;
                cached.consecutive_rises = 0;
                if cached.last_raw.power_state == PowerState::Charging {
                    cached.last_raw.power_state = PowerState::Discharging;
                }
            }
        }

        // Prune expired or drop_when_missing entries (unless dongle group is still plugged in within retention window).
        let active_groups: Vec<&str> = self
            .cached_ifaces
            .iter()
            .map(|i| i.group_key.as_str())
            .collect();
        self.retained.retain(|_, c| {
            if c.is_present_now {
                return true;
            }
            if c.last_raw.drop_when_missing {
                return false;
            }
            let elapsed = now.duration_since(c.last_seen).as_secs();
            let dongle_still_plugged = !c.group_key.is_empty()
                && active_groups.iter().any(|g| *g == c.group_key);
            dongle_still_plugged && elapsed <= OFFLINE_RETAIN_SECS
        });

        let snapshots = self.build_snapshots(cfg, now);

        PollResult {
            devices: snapshots,
            hid_iface_count: self.cached_ifaces.len(),
            hotplug_rebuilt: rebuilt,
            elapsed_ms: t0.elapsed().as_millis() as u64,
        }
    }

    pub fn apply_passive_updates(
        &mut self,
        updates: &[PassiveBatteryUpdate],
        cfg: &AppConfig,
    ) -> Option<PollResult> {
        if updates.is_empty() {
            return None;
        }
        let now = Instant::now();
        let mut changed = false;
        for u in updates {
            if let Some(cached) = self.retained.get_mut(&u.stable_id) {
                if let Some(pct) = u.battery_percent {
                    cached.last_raw.battery_percent = Some(pct);
                    cached.last_live_pct = Some(pct);
                }
                cached.last_raw.power_state = u.power_state;
                cached.last_raw.asleep = false;
                cached.is_present_now = true;
                cached.last_seen = now;
                cached.was_asleep = false;
                if u.power_state != PowerState::Charging {
                    cached.inferred_charging_until = None;
                    cached.consecutive_rises = 0;
                }
                changed = true;
            }
        }
        if !changed {
            return None;
        }
        let devices = self.build_snapshots(cfg, now);
        Some(PollResult {
            devices,
            hid_iface_count: self.cached_ifaces.len(),
            hotplug_rebuilt: false,
            elapsed_ms: 0,
        })
    }

    /// Rebuilds snapshots from `retained` using updated `cfg` preferences with zero HID I/O.
    pub fn rebuild_snapshots(&mut self, cfg: &AppConfig) -> PollResult {
        let now = Instant::now();
        let devices = self.build_snapshots(cfg, now);
        PollResult {
            devices,
            hid_iface_count: self.cached_ifaces.len(),
            hotplug_rebuilt: false,
            elapsed_ms: 0,
        }
    }

    fn build_snapshots(&mut self, cfg: &AppConfig, now: Instant) -> Vec<DeviceSnapshot> {
        let ts_secs = now.duration_since(self.start_instant).as_secs();
        let unix_secs = unix_now_secs();
        let mut snapshots: Vec<DeviceSnapshot> = Vec::with_capacity(self.retained.len());

        for (id, cached) in &self.retained {
            let raw = &cached.last_raw;
            let conn_state = if cached.is_present_now {
                if raw.asleep {
                    ConnectionState::Stale
                } else {
                    ConnectionState::Online
                }
            } else if now.duration_since(cached.last_seen).as_secs() >= STALE_AFTER_SECS {
                ConnectionState::Offline
            } else {
                ConnectionState::Stale
            };

            let battery = match raw.battery_percent {
                Some(p) => BatteryLevel::Known(p.min(100)),
                None => BatteryLevel::Unknown,
            };

            let prefs = cfg.devices.get(id);
            if prefs.is_some_and(|p| p.hidden) {
                continue;
            }
            if let Some(p) = prefs {
                if let Some(rate_hundredths) = p.drain_rate_hundredths {
                    self.endurance.seed_rate(id, rate_hundredths as f32 / 100.0);
                }
                if let (Some(ts), Some(pct)) = (p.endurance_anchor_ts, p.endurance_anchor_pct) {
                    self.endurance
                        .seed_anchor(id, ts, pct, p.endurance_active_secs.unwrap_or(0));
                }
            }
            let effective_power = resolve_effective_power(cached, now);

            let endurance = if conn_state == ConnectionState::Offline {
                volt_model::EnduranceEstimate::None
            } else {
                self.endurance.record(
                    id,
                    ts_secs,
                    unix_secs,
                    raw.battery_percent,
                    effective_power,
                    conn_state == ConnectionState::Online,
                )
            };

            let refresh_policy = prefs.map(|p| p.refresh_policy).unwrap_or(RefreshPolicy::Adaptive);
            let low_threshold = prefs.map(|p| p.low_threshold).unwrap_or(20);
            let critical_threshold = prefs.map(|p| p.critical_threshold).unwrap_or(10);
            let notify_on_full = prefs.map(|p| p.notify_on_full).unwrap_or(true);
            let show_in_widget = prefs.map(|p| p.show_in_widget).unwrap_or(true);
            let name = prefs
                .and_then(|p| p.custom_name.clone())
                .unwrap_or_else(|| raw.name.clone());
            let kind = prefs.and_then(|p| p.custom_kind).unwrap_or(raw.kind);
            let protocol_label = if !raw.protocol_label.is_empty() {
                raw.protocol_label.clone()
            } else {
                fallback_protocol_label(raw)
            };

            snapshots.push(DeviceSnapshot {
                id: id.clone(),
                name,
                kind,
                connection: raw.conn,
                connection_state: conn_state,
                battery,
                power_state: effective_power,
                endurance,
                low_threshold,
                critical_threshold,
                urgent_threshold: 4,
                refresh_policy,
                refresh_interval_label: format_refresh_label(refresh_policy, cfg.locale),
                protocol_label,
                notify_on_full,
                show_in_widget,
            });
        }

        // Stable hardware-identity sort so widgets, tray icons, and flyout rows never jump
        // when wireless devices briefly enter sleep (`Stale`) or battery percentages cross.
        snapshots.sort_by(|a, b| {
            (
                device_kind_sort_rank(a.kind),
                a.name.to_ascii_lowercase(),
                &a.id,
            )
                .cmp(&(
                    device_kind_sort_rank(b.kind),
                    b.name.to_ascii_lowercase(),
                    &b.id,
                ))
        });

        snapshots
    }

    pub fn learned_drain_rates(&self) -> HashMap<String, u32> {
        let mut out = HashMap::new();
        for id in self.retained.keys() {
            if let Some(rate) = self.endurance.learned_rate(id) {
                let h = (rate * 100.0).round() as u32;
                if (5..=4000).contains(&h) {
                    out.insert(id.clone(), h);
                }
            }
        }
        out
    }

    pub fn endurance_anchors(&self) -> HashMap<String, (u64, u8, u64)> {
        let mut out = HashMap::new();
        for id in self.retained.keys() {
            if let Some(snap) = self.endurance.anchor_snapshot(id) {
                out.insert(id.clone(), snap);
            }
        }
        out
    }

    pub fn generate_probe_report(&mut self, cfg: &AppConfig) -> String {
        let res = self.poll_once(cfg, true);
        let bt = enumerate_bluetooth_batteries();
        let gip = poll_gaming_input_batteries(&[], &self.cached_ifaces);
        let xinput = poll_xinput_batteries(0, false);

        let mut s = String::with_capacity(4096);
        s.push_str("=== Volti Peripheral Probe Report ===\r\n");
        s.push_str(&format!(
            "Poll time: {} ms | HID interfaces: {} | Active devices: {}\r\n\r\n",
            res.elapsed_ms,
            res.hid_iface_count,
            res.devices.len()
        ));

        s.push_str("[Matched Volti Devices]\r\n");
        if res.devices.is_empty() {
            s.push_str("  (none)\r\n");
        } else {
            for d in &res.devices {
                s.push_str(&format!(
                    "  - {} | kind={} | conn={} | proto={} | state={} | batt={} | power={} | id={}\r\n",
                    d.name,
                    crate::protocols::device_kind_name(d.kind),
                    conn_kind_name(d.connection),
                    d.protocol_label,
                    conn_state_name(d.connection_state),
                    battery_level_label(d.battery),
                    power_state_name(d.power_state),
                    d.id
                ));
            }
        }

        s.push_str("\r\n[Raw Xbox One / GIP (Windows.Gaming.Input)]\r\n");
        if gip.debug_lines.is_empty() && gip.readings.is_empty() {
            s.push_str(&format!(
                "  (no battery readings; raw active controllers: {})\r\n",
                gip.active_gip_count
            ));
        } else {
            for line in &gip.debug_lines {
                s.push_str(&format!("  * {line}\r\n"));
            }
            for r in &gip.readings {
                let bp = opt_pct_label(r.battery_percent);
                s.push_str(&format!(
                    "  - {} ({:04X}:{:04X}) batt={bp}% state={} proto={}\r\n",
                    r.name,
                    r.vid,
                    r.pid,
                    power_state_name(r.power_state),
                    r.protocol_label
                ));
            }
        }

        s.push_str("\r\n[Raw Xbox 360 / XInput]\r\n");
        if xinput.is_empty() {
            s.push_str("  (none active)\r\n");
        } else {
            for r in &xinput {
                let bp = opt_pct_label(r.battery_percent);
                s.push_str(&format!(
                    "  - {} | batt={bp}% | {}\r\n",
                    r.name, r.stable_id
                ));
            }
        }

        s.push_str("\r\n[Raw Bluetooth & AirPods BLE]\r\n");
        if bt.is_empty() {
            s.push_str("  (none)\r\n");
        } else {
            for r in &bt {
                let bp = opt_pct_label(r.battery_percent);
                s.push_str(&format!(
                    "  - {} ({:04X}:{:04X}) batt={bp}% src={}\r\n",
                    r.name, r.vid, r.pid, r.source_tag
                ));
            }
        }

        s.push_str("\r\n[GameSir FFF0 Diagnostic]\r\n");
        let mut diag_any = false;
        for iface in self
            .cached_ifaces
            .iter()
            .filter(|i| i.vid == 0x3537 && i.usage_page == 0xFFF0)
        {
            diag_any = true;
            if let Some(dev) = HidHandle::open(&iface.path_wide, true, true) {
                let rids = dev.collect_output_rids();
                let rids_hex: Vec<String> = rids.iter().map(|b| format!("{b:02X}")).collect();
                let mut p_line = format!(
                    "  * {:04X}:{:04X} UP=0x{:04X} U=0x{:04X} in={} out={} feat={} out_rids=[{}]",
                    iface.vid,
                    iface.pid,
                    iface.usage_page,
                    iface.usage,
                    iface.input_len,
                    iface.output_len,
                    iface.feature_len,
                    rids_hex.join(",")
                );
                let mut buf = [0u8; 65];
                for attempt in 0..3 {
                    if let Some(n) = dev.read_input(&mut buf, 45) {
                        let show = n.min(40);
                        let hex: Vec<String> = buf[..show].iter().map(|b| format!("{b:02X}")).collect();
                        p_line.push_str(&format!(" | passive#{attempt}({n}B)={}", hex.join(" ")));
                        break;
                    }
                }
                s.push_str(&p_line);
                s.push_str("\r\n");

                let ilen = dev.input_len.clamp(2, 65);
                for &rid in &[0x00u8, 0x01, 0x03, 0x06, 0x10, 0x12, 0x20] {
                    if dev.get_input_report(rid, &mut buf[..ilen]) {
                        let show = ilen.min(40);
                        let hex: Vec<String> = buf[..show].iter().map(|b| format!("{b:02X}")).collect();
                        s.push_str(&format!(
                            "  * {:04X}:{:04X} get_input_report(0x{rid:02X})={}\r\n",
                            iface.vid, iface.pid, hex.join(" ")
                        ));
                    }
                }

                let cmds: &[(&str, bool, &[u8])] = &[
                    ("intr:0F,00,01,01,F2", true, &[0x0F, 0x00, 0x01, 0x01, 0xF2]),
                    ("intr:0F,00,02,02,F2,00", true, &[0x0F, 0x00, 0x02, 0x02, 0xF2, 0x00]),
                    ("intr:00,0F,00,01,01,F2", true, &[0x00, 0x0F, 0x00, 0x01, 0x01, 0xF2]),
                    ("intr:0F,F2", true, &[0x0F, 0xF2]),
                    ("intr:01,F2", true, &[0x01, 0xF2]),
                    ("intr:0F,00,01,02", true, &[0x0F, 0x00, 0x01, 0x02]),
                    ("set:0F,00,01,01,F2", false, &[0x0F, 0x00, 0x01, 0x01, 0xF2]),
                    ("set:0F,F2", false, &[0x0F, 0xF2]),
                ];
                for &(label, intr, bytes) in cmds {
                    dev.drain_inputs(4);
                    let mut req = [0u8; 65];
                    req[..bytes.len()].copy_from_slice(bytes);
                    let olen = dev.output_len.clamp(bytes.len(), 65);
                    let w_ok = if intr {
                        dev.write_output_intr(&req[..olen])
                    } else {
                        dev.write_output(&req[..olen])
                    };
                    let mut resp_line = format!(
                        "  * {:04X}:{:04X} cmd={label} write_ok={w_ok}",
                        iface.vid, iface.pid
                    );
                    for attempt in 0..4 {
                        if let Some(n) = dev.read_input(&mut buf, 75) {
                            let show = n.min(40);
                            let hex: Vec<String> = buf[..show].iter().map(|b| format!("{b:02X}")).collect();
                            resp_line.push_str(&format!(" | rx#{attempt}({n}B)={}", hex.join(" ")));
                        }
                    }
                    s.push_str(&resp_line);
                    s.push_str("\r\n");
                }
            } else {
                s.push_str(&format!(
                    "  * {:04X}:{:04X} open_rw failed\r\n",
                    iface.vid, iface.pid
                ));
            }
        }
        if !diag_any {
            s.push_str("  (no 3537:FFF0 interface)\r\n");
        }

        s.push_str("\r\n[Raw F7 / 20B Diagnostic]\r\n");
        let mut f7_any = false;
        for iface in self
            .cached_ifaces
            .iter()
            .filter(|i| (i.vid == 0x3151 || i.vid == 0x3554) && i.feature_len >= 20)
        {
            f7_any = true;
            if let Some(dev) = HidHandle::open(&iface.path_wide, true, false) {
                let flen = dev.feature_len.min(65);
                if iface.vid == 0x3151 && flen >= 64 {
                    let off = usize::from(flen >= 65);
                    let mut req = [0u8; 65];
                    if off == 1 {
                        req[0] = 0x00;
                    }
                    req[off] = 0xF7;
                    req[off + 7] = 0x08;
                    let w_ok = dev.set_feature(&req[..flen]);
                    let mut r = [0u8; 65];
                    let g_ok = dev.get_feature(0x00, &mut r[..flen]);
                    let hex: Vec<String> = r[..flen.min(32)].iter().map(|b| format!("{b:02X}")).collect();
                    s.push_str(&format!(
                        "  * {:04X}:{:04X} (F7) flen={} set={w_ok} get={g_ok} data={}\r\n",
                        iface.vid,
                        iface.pid,
                        flen,
                        hex.join(" ")
                    ));
                    req.fill(0);
                    if off == 1 {
                        req[0] = 0x00;
                    }
                    req[off] = 0x82;
                    req[off + 7] = 0x7D;
                    let w82 = dev.set_feature(&req[..flen]);
                    let mut r82 = [0u8; 65];
                    let g82 = dev.get_feature(0x00, &mut r82[..flen]);
                    let hex82: Vec<String> = r82[..flen.min(16)].iter().map(|b| format!("{b:02X}")).collect();
                    s.push_str(&format!(
                        "  * {:04X}:{:04X} (82) flen={} set={w82} get={g82} data={}\r\n",
                        iface.vid,
                        iface.pid,
                        flen,
                        hex82.join(" ")
                    ));
                } else {
                    for &rid in &[0x00u8, 0x04, 0x05, 0x06, 0x08] {
                        let mut r = [0u8; 65];
                        if dev.get_feature(rid, &mut r[..flen]) {
                            let hex: Vec<String> = r[..flen.min(24)].iter().map(|b| format!("{b:02X}")).collect();
                            s.push_str(&format!(
                                "  * {:04X}:{:04X} (feat rid=0x{rid:02X}) flen={} data={}\r\n",
                                iface.vid,
                                iface.pid,
                                flen,
                                hex.join(" ")
                            ));
                        }
                    }
                }
            }
        }
        if !f7_any {
            s.push_str("  (no 3151/3554 feature interface)\r\n");
        }

        s.push_str("\r\n[HID Interfaces Summary (grouped)]\r\n");
        let mut seen_groups: Vec<String> = Vec::new();
        for iface in &self.cached_ifaces {
            if !seen_groups.contains(&iface.group_key) {
                seen_groups.push(iface.group_key.clone());
            }
        }
        for gk in &seen_groups {
            if let Some(first) = self.cached_ifaces.iter().find(|i| &i.group_key == gk) {
                s.push_str(&format!(
                    "  * {:04X}:{:04X} group={} bt={} prod=\"{}\" mfg=\"{}\"\r\n",
                    first.vid,
                    first.pid,
                    first.group_key,
                    first.is_bluetooth,
                    first.product,
                    first.manufacturer
                ));
                for iface in self.cached_ifaces.iter().filter(|i| &i.group_key == gk) {
                    s.push_str(&format!(
                        "      mi={:2} UP=0x{:04X} U=0x{:04X} in={} out={} feat={}\r\n",
                        iface.interface_num,
                        iface.usage_page,
                        iface.usage,
                        iface.input_len,
                        iface.output_len,
                        iface.feature_len
                    ));
                }
            }
        }

        s
    }
}

fn conn_kind_name(c: ConnectionKind) -> &'static str {
    match c {
        ConnectionKind::Dongle24G => "Dongle24G",
        ConnectionKind::BluetoothLe => "BluetoothLe",
        ConnectionKind::BluetoothClassic => "BluetoothClassic",
        ConnectionKind::UsbWired => "UsbWired",
        ConnectionKind::XboxGip => "XboxGip",
        ConnectionKind::XInput => "XInput",
        ConnectionKind::NearLink => "NearLink",
    }
}

fn conn_state_name(s: ConnectionState) -> &'static str {
    match s {
        ConnectionState::Online => "Online",
        ConnectionState::Offline => "Offline",
        ConnectionState::Stale => "Stale",
    }
}

fn power_state_name(p: PowerState) -> &'static str {
    match p {
        PowerState::Discharging => "Discharging",
        PowerState::Charging => "Charging",
        PowerState::Full => "Full",
        PowerState::Unknown => "Unknown",
    }
}

fn battery_level_label(b: BatteryLevel) -> String {
    match b {
        BatteryLevel::Known(p) => format!("{p}%"),
        BatteryLevel::Unknown => "Unknown".to_string(),
        BatteryLevel::Unsupported => "Unsupported".to_string(),
    }
}

fn opt_pct_label(v: Option<u8>) -> String {
    match v {
        Some(p) => p.to_string(),
        None => "-".to_string(),
    }
}

fn find_group_key_by_vid_pid(ifaces: &[HidInterfaceInfo], vid: u16, pid: u16) -> String {
    if vid == 0 || pid == 0 {
        return String::new();
    }
    ifaces
        .iter()
        .find(|i| i.vid == vid && i.pid == pid)
        .map(|i| i.group_key.clone())
        .unwrap_or_default()
}

fn mark_group_claimed(ifaces: &[HidInterfaceInfo], group_key: &str, claimed: &mut [bool]) {
    if group_key.is_empty() {
        return;
    }
    for (i, info) in ifaces.iter().enumerate() {
        if info.group_key == group_key {
            claimed[i] = true;
        }
    }
}

fn mark_vid_pid_claimed(ifaces: &[HidInterfaceInfo], vid: u16, pid: u16, claimed: &mut [bool]) {
    if vid == 0 || pid == 0 {
        return;
    }
    for (i, info) in ifaces.iter().enumerate() {
        if info.vid == vid && info.pid == pid {
            claimed[i] = true;
        }
    }
}

fn normalize_merge_key(raw: &RawReading) -> String {
    if !raw.stable_id.is_empty() {
        raw.stable_id.clone()
    } else {
        format!("{}:{:04x}:{:04x}", raw.source_tag, raw.vid, raw.pid)
    }
}

fn is_xbox_like_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.contains("xbox") || l.contains("gamesir") || l.contains("g7 pro")
}

pub fn format_refresh_label(policy: RefreshPolicy, locale: Locale) -> String {
    match (policy, locale) {
        (RefreshPolicy::Adaptive, Locale::ZhCn) => "自适应".to_string(),
        (RefreshPolicy::Adaptive, Locale::EnUs) => "Adaptive".to_string(),
        (RefreshPolicy::Seconds(s), Locale::ZhCn) if s >= 60 && s % 60 == 0 => {
            format!("{}分钟", s / 60)
        }
        (RefreshPolicy::Seconds(s), Locale::ZhCn) => format!("{s}秒"),
        (RefreshPolicy::Seconds(s), Locale::EnUs) if s >= 60 && s % 60 == 0 => {
            format!("{}m", s / 60)
        }
        (RefreshPolicy::Seconds(s), Locale::EnUs) => format!("{s}s"),
    }
}

fn fallback_protocol_label(raw: &RawReading) -> String {
    let base = match raw.source_tag {
        "hidpp" => "Logitech HID++",
        "gamesir_g7_pro" => "GameSir G7 Pro HID",
        "gamesir_c2" => "GameSir HID (FFF0)",
        "std_hid_battery" => "USB-IF HID Battery",
        "atk_serial" => "ATK Serial COM",
        "bt_pnp" | "bt_gatt" => "Bluetooth PnP/GATT",
        "airpods_ble" => "Apple BLE Proximity",
        "xbox_one_gip" => "Xbox One (GIP)",
        "xbox_360_xinput" | "xbox_360_headset" => "Xbox 360 (XInput)",
        "broad_scan" => "BroadScan HID",
        _ => "Vendor HID",
    };
    if raw.vid != 0 && raw.pid != 0 {
        format!("{base} · {:04X}:{:04X}", raw.vid, raw.pid)
    } else {
        base.to_string()
    }
}

fn device_kind_sort_rank(kind: volt_model::DeviceKind) -> u8 {
    match kind {
        volt_model::DeviceKind::Mouse => 0,
        volt_model::DeviceKind::Keyboard => 1,
        volt_model::DeviceKind::Headset => 2,
        volt_model::DeviceKind::Earbuds => 3,
        volt_model::DeviceKind::Gamepad => 4,
        volt_model::DeviceKind::Speaker => 5,
        volt_model::DeviceKind::Stylus => 6,
    }
}

fn resolve_effective_power(cached: &CachedDevice, now: Instant) -> PowerState {
    let raw = &cached.last_raw;
    if !cached.is_present_now || raw.asleep {
        return if raw.power_state == PowerState::Charging {
            PowerState::Discharging
        } else {
            raw.power_state
        };
    }
    if cached.inferred_charging_until.is_some_and(|u| now < u)
        && raw.power_state != PowerState::Full
    {
        PowerState::Charging
    } else if raw.power_state == PowerState::Unknown && raw.battery_percent == Some(100) {
        PowerState::Discharging
    } else {
        raw.power_state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charging_inference_ignores_unplug_wakeup_jump_and_requires_consecutive_rises() {
        let t0 = Instant::now();
        // Wakeup from sleep (prev_was_asleep = true) with higher % (89 -> 94) must NOT infer charging.
        let (pct, asleep, rises, until) = update_charging_inference(
            Some(89),
            true,
            0,
            None,
            Some(20),
            PowerState::Discharging,
            false,
            Some(94),
            t0,
        );
        assert_eq!(pct, Some(94));
        assert!(!asleep);
        assert_eq!(rises, 0);
        assert!(until.is_none());

        // Continuously awake: 1st rise (+2%) arms counter=1 without falsely triggering charging.
        let (pct, asleep, rises, until) = update_charging_inference(
            pct,
            asleep,
            rises,
            until,
            Some(15),
            PowerState::Discharging,
            false,
            Some(96),
            t0 + Duration::from_secs(15),
        );
        assert_eq!(rises, 1);
        assert!(until.is_none());

        // 2nd consecutive live rise (+2%) infers charging for 90s.
        let (pct, asleep, rises, until) = update_charging_inference(
            pct,
            asleep,
            rises,
            until,
            Some(15),
            PowerState::Discharging,
            false,
            Some(98),
            t0 + Duration::from_secs(30),
        );
        assert_eq!(rises, 2);
        assert!(until.is_some());

        // Drop in battery clears charging inference immediately.
        let (_, _, rises, until) = update_charging_inference(
            pct,
            asleep,
            rises,
            until,
            Some(15),
            PowerState::Discharging,
            false,
            Some(97),
            t0 + Duration::from_secs(45),
        );
        assert_eq!(rises, 0);
        assert!(until.is_none());
    }

    #[test]
    fn stale_or_missing_device_clears_ghost_charging_state() {
        let t0 = Instant::now();
        let make_cached = |is_present_now: bool, asleep: bool, raw_power: PowerState| {
            let mut raw = RawReading::new(
                volt_model::DeviceKind::Mouse,
                ConnectionKind::Dongle24G,
                "test",
            );
            raw.stable_id = "test:dev".to_string();
            raw.name = "Test Mouse".to_string();
            raw.battery_percent = Some(88);
            raw.power_state = raw_power;
            raw.asleep = asleep;
            CachedDevice {
                last_raw: raw,
                group_key: String::new(),
                last_seen: t0,
                is_present_now,
                last_live_pct: Some(88),
                was_asleep: asleep,
                consecutive_rises: 2,
                inferred_charging_until: Some(t0 + Duration::from_secs(90)),
            }
        };

        // Present & awake with active inference -> Charging
        assert_eq!(
            resolve_effective_power(&make_cached(true, false, PowerState::Charging), t0),
            PowerState::Charging
        );
        // Missing (unplugged / vanished) -> clears ghost Charging immediately
        assert_eq!(
            resolve_effective_power(&make_cached(false, false, PowerState::Charging), t0),
            PowerState::Discharging
        );
        // Sleeping wireless device -> clears ghost Charging immediately
        assert_eq!(
            resolve_effective_power(&make_cached(true, true, PowerState::Charging), t0),
            PowerState::Discharging
        );
    }

    #[test]
    fn apply_passive_updates_flips_charging_state_without_active_poll() {
        let mut engine = VoltEngine::new();
        let cfg = AppConfig::default();
        let mut raw = RawReading::new(
            volt_model::DeviceKind::Keyboard,
            ConnectionKind::Dongle24G,
            "vendor_hid",
        );
        raw.stable_id = "hid:3554:fa09:vid_3554&pid_fa09".to_string();
        raw.name = "2.4G Wireless Receiver".to_string();
        raw.battery_percent = Some(92);
        raw.power_state = PowerState::Discharging;
        engine.retained.insert(
            raw.stable_id.clone(),
            CachedDevice {
                last_raw: raw,
                group_key: "vid_3554&pid_fa09".to_string(),
                last_seen: Instant::now(),
                is_present_now: true,
                last_live_pct: Some(92),
                was_asleep: false,
                consecutive_rises: 0,
                inferred_charging_until: None,
            },
        );

        let res = engine
            .apply_passive_updates(
                &[PassiveBatteryUpdate {
                    stable_id: "hid:3554:fa09:vid_3554&pid_fa09".to_string(),
                    battery_percent: Some(93),
                    power_state: PowerState::Charging,
                }],
                &cfg,
            )
            .expect("retained device should emit instant passive snapshot");
        assert_eq!(res.elapsed_ms, 0);
        assert_eq!(res.devices.len(), 1);
        assert_eq!(res.devices[0].battery, BatteryLevel::Known(93));
        assert_eq!(res.devices[0].power_state, PowerState::Charging);

        let res2 = engine
            .apply_passive_updates(
                &[PassiveBatteryUpdate {
                    stable_id: "hid:3554:fa09:vid_3554&pid_fa09".to_string(),
                    battery_percent: Some(93),
                    power_state: PowerState::Discharging,
                }],
                &cfg,
            )
            .expect("unplug update should flip back to Discharging immediately");
        assert_eq!(res2.devices[0].power_state, PowerState::Discharging);
    }

    #[test]
    fn device_snapshot_order_stays_stable_across_sleep_and_battery_changes() {
        let mut engine = VoltEngine::new();
        let cfg = AppConfig::default();

        let mut mouse = RawReading::new(
            volt_model::DeviceKind::Mouse,
            ConnectionKind::Dongle24G,
            "vendor_hid",
        );
        mouse.stable_id = "hid:3151:5045:vid_3151&pid_5045".to_string();
        mouse.name = "2.4G Wireless Mouse".to_string();
        mouse.battery_percent = Some(96);

        let mut kb = RawReading::new(
            volt_model::DeviceKind::Keyboard,
            ConnectionKind::Dongle24G,
            "vendor_hid",
        );
        kb.stable_id = "hid:3554:fa09:vid_3554&pid_fa09".to_string();
        kb.name = "2.4G Wireless Receiver".to_string();
        kb.battery_percent = Some(100);

        engine.retained.insert(
            mouse.stable_id.clone(),
            CachedDevice {
                last_raw: mouse.clone(),
                group_key: "vid_3151&pid_5045".to_string(),
                last_seen: Instant::now(),
                is_present_now: true,
                last_live_pct: Some(96),
                was_asleep: false,
                consecutive_rises: 0,
                inferred_charging_until: None,
            },
        );
        engine.retained.insert(
            kb.stable_id.clone(),
            CachedDevice {
                last_raw: kb.clone(),
                group_key: "vid_3554&pid_fa09".to_string(),
                last_seen: Instant::now(),
                is_present_now: true,
                last_live_pct: Some(100),
                was_asleep: false,
                consecutive_rises: 0,
                inferred_charging_until: None,
            },
        );

        let snap1 = engine.build_snapshots(&cfg, Instant::now());
        assert_eq!(snap1[0].kind, volt_model::DeviceKind::Mouse);
        assert_eq!(snap1[1].kind, volt_model::DeviceKind::Keyboard);

        // Mouse enters wireless sleep (Stale) while keyboard stays Online & battery drops below mouse
        if let Some(m) = engine.retained.get_mut("hid:3151:5045:vid_3151&pid_5045") {
            m.last_raw.asleep = true;
            m.last_raw.battery_percent = Some(98);
        }
        if let Some(k) = engine.retained.get_mut("hid:3554:fa09:vid_3554&pid_fa09") {
            k.last_raw.battery_percent = Some(80);
        }

        let snap2 = engine.build_snapshots(&cfg, Instant::now());
        assert_eq!(snap2[0].kind, volt_model::DeviceKind::Mouse);
        assert_eq!(snap2[0].connection_state, ConnectionState::Stale);
        assert_eq!(snap2[1].kind, volt_model::DeviceKind::Keyboard);
        assert_eq!(snap2[1].connection_state, ConnectionState::Online);
    }

    #[test]
    fn rebuild_snapshots_applies_custom_name_and_reset_without_polling() {
        let mut engine = VoltEngine::new();
        let mut cfg = AppConfig::default();

        let mut raw = RawReading::new(
            volt_model::DeviceKind::Mouse,
            ConnectionKind::Dongle24G,
            "vendor_hid",
        );
        raw.stable_id = "hid:3151:5045:vid_3151&pid_5045".to_string();
        raw.name = "2.4G Wireless Mouse".to_string();
        raw.battery_percent = Some(88);

        engine.retained.insert(
            raw.stable_id.clone(),
            CachedDevice {
                last_raw: raw,
                group_key: "vid_3151&pid_5045".to_string(),
                last_seen: Instant::now(),
                is_present_now: true,
                last_live_pct: Some(88),
                was_asleep: false,
                consecutive_rises: 0,
                inferred_charging_until: None,
            },
        );

        let prefs = cfg
            .devices
            .entry("hid:3151:5045:vid_3151&pid_5045".to_string())
            .or_default();
        prefs.custom_name = Some("我的主力鼠标".to_string());

        let renamed = engine.rebuild_snapshots(&cfg);
        assert_eq!(renamed.elapsed_ms, 0);
        assert_eq!(renamed.devices[0].name, "我的主力鼠标");

        if let Some(p) = cfg.devices.get_mut("hid:3151:5045:vid_3151&pid_5045") {
            p.custom_name = None;
        }
        let reset = engine.rebuild_snapshots(&cfg);
        assert_eq!(reset.devices[0].name, "2.4G Wireless Mouse");
    }
}
