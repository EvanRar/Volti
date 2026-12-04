//! System tray icon (`Shell_NotifyIconW`, `NOTIFYICON_VERSION_4`), signature-cached
//! Direct2D HICON rendering, Explorer restart recovery, and notifications.

use volt_core::AppConfig;
use volt_model::{DeviceKind, DeviceSnapshot, Locale, PowerState, TrayIconStyle};
use volt_ui::D2dCanvas;
use volt_ui::theme::detect_taskbar_dark_mode;
use volt_ui::tray::{recommended_tray_icon_px, render_tray_icon};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Shell::{
    NIF_GUID, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_NONE, NIIF_NOSOUND,
    NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};
use windows::core::GUID;

pub const WM_VOLT_TRAY: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;
const MAX_TRAY_SLOTS: usize = 4;

fn tray_slot_guid(slot_idx: usize) -> GUID {
    GUID::from_u128(0x6E3B7B90_5F72_4A5C_9A41_2D98F44E8B10 + slot_idx as u128)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TrayRenderSignature {
    device_id: Option<String>,
    kind: Option<DeviceKind>,
    battery_pct: Option<u8>,
    charging: bool,
    offline: bool,
    style: TrayIconStyle,
    scale_pct: u8,
    taskbar_dark: bool,
    icon_px: i32,
}

#[derive(Default)]
struct TraySlot {
    uid: u32,
    guid: GUID,
    added: bool,
    cur_hicon: HICON,
    last_sig: Option<TrayRenderSignature>,
    last_tip: String,
}

pub struct TrayController {
    host_hwnd: HWND,
    slots: [TraySlot; MAX_TRAY_SLOTS],
}

impl TrayController {
    pub fn new(host_hwnd: HWND) -> Self {
        Self {
            host_hwnd,
            slots: [
                TraySlot { uid: 1, guid: tray_slot_guid(0), ..Default::default() },
                TraySlot { uid: 2, guid: tray_slot_guid(1), ..Default::default() },
                TraySlot { uid: 3, guid: tray_slot_guid(2), ..Default::default() },
                TraySlot { uid: 4, guid: tray_slot_guid(3), ..Default::default() },
            ],
        }
    }

    pub fn re_register_on_explorer_restart(
        &mut self,
        devices: &[DeviceSnapshot],
        cfg: &AppConfig,
        taskbar_dpi: u32,
    ) {
        for slot in &mut self.slots {
            slot.added = false;
            slot.last_sig = None;
        }
        self.sync(devices, cfg, taskbar_dpi);
    }

    pub fn pick_primary_device<'a>(
        devices: &'a [DeviceSnapshot],
        cfg: &AppConfig,
    ) -> Option<&'a DeviceSnapshot> {
        if devices.is_empty() {
            return None;
        }
        if let Some(pin_id) = &cfg.pinned_tray_device
            && let Some(found) = devices.iter().find(|d| &d.id == pin_id)
        {
            return Some(found);
        }
        if let Some(cur) = devices
            .iter()
            .find(|d| d.connection_state != volt_model::ConnectionState::Offline)
        {
            return Some(cur);
        }
        devices.first()
    }

    pub fn sync(&mut self, devices: &[DeviceSnapshot], cfg: &AppConfig, taskbar_dpi: u32) -> bool {
        let taskbar_dark = detect_taskbar_dark_mode();
        let icon_px = recommended_tray_icon_px(taskbar_dpi);
        let mut all_ok = true;

        let targets: Vec<(Option<&DeviceSnapshot>, String)> = if cfg.tray_style == TrayIconStyle::BrandMark {
            vec![(None, build_tooltip_text(devices, cfg.locale))]
        } else if cfg.multi_tray_icons && devices.len() > 1 {
            devices
                .iter()
                .take(MAX_TRAY_SLOTS)
                .map(|d| (Some(d), build_single_device_tooltip(d)))
                .collect()
        } else {
            let primary = Self::pick_primary_device(devices, cfg);
            vec![(primary, build_tooltip_text(devices, cfg.locale))]
        };

        for idx in 0..MAX_TRAY_SLOTS {
            let slot = &mut self.slots[idx];
            let Some((selected, tip)) = targets.get(idx) else {
                Self::remove_slot(slot);
                continue;
            };

            let sig = TrayRenderSignature {
                device_id: selected.map(|d| d.id.clone()),
                kind: selected.map(|d| d.kind),
                battery_pct: selected.and_then(|d| d.battery.percent()),
                charging: selected.is_some_and(|d| d.power_state == PowerState::Charging),
                offline: selected
                    .is_some_and(|d| d.connection_state == volt_model::ConnectionState::Offline),
                style: cfg.tray_style,
                scale_pct: cfg.tray_icon_scale,
                taskbar_dark,
                icon_px,
            };

            let icon_changed = slot.last_sig.as_ref() != Some(&sig);
            if icon_changed {
                let Ok(mut canvas) = D2dCanvas::new() else {
                    return false;
                };
                let Ok(new_icon) = render_tray_icon(
                    &mut canvas,
                    *selected,
                    cfg.tray_style,
                    taskbar_dark,
                    icon_px,
                    cfg.tray_icon_scale,
                ) else {
                    return false;
                };
                if !slot.cur_hicon.is_invalid() {
                    unsafe {
                        let _ = DestroyIcon(slot.cur_hicon);
                    }
                }
                slot.cur_hicon = new_icon;
                slot.last_sig = Some(sig);
            }

            let tip_changed = *tip != slot.last_tip;
            if !slot.added || icon_changed || tip_changed {
                slot.last_tip = tip.clone();
                if !Self::apply_slot_nid(self.host_hwnd, slot, icon_changed || !slot.added, tip_changed || !slot.added) {
                    all_ok = false;
                }
            }
        }
        all_ok
    }

    fn apply_slot_nid(host_hwnd: HWND, slot: &mut TraySlot, with_icon: bool, with_tip: bool) -> bool {
        let mut flags = NIF_MESSAGE | NIF_GUID | NIF_SHOWTIP;
        if with_icon && !slot.cur_hicon.is_invalid() {
            flags |= NIF_ICON;
        }
        if with_tip {
            flags |= NIF_TIP;
        }

        let mut nid = NOTIFYICONDATAW {
            cbSize: core::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: host_hwnd,
            uID: slot.uid,
            uFlags: flags,
            uCallbackMessage: WM_VOLT_TRAY,
            hIcon: slot.cur_hicon,
            guidItem: slot.guid,
            ..Default::default()
        };
        nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        if with_tip {
            copy_wide_truncated(&slot.last_tip, &mut nid.szTip);
        }

        unsafe {
            if !slot.added {
                if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                    let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
                    slot.added = true;
                    return true;
                }
                nid.uFlags &= !NIF_GUID;
                if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                    let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
                    slot.added = true;
                    return true;
                }
                false
            } else if Shell_NotifyIconW(NIM_MODIFY, &nid).as_bool() {
                true
            } else {
                nid.uFlags &= !NIF_GUID;
                Shell_NotifyIconW(NIM_MODIFY, &nid).as_bool()
            }
        }
    }

    pub fn show_balloon(&mut self, title: &str, body: &str) {
        let slot = &self.slots[0];
        if !slot.added {
            return;
        }
        let mut nid = NOTIFYICONDATAW {
            cbSize: core::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.host_hwnd,
            uID: slot.uid,
            uFlags: NIF_INFO | NIF_GUID,
            guidItem: slot.guid,
            dwInfoFlags: NIIF_NONE | NIIF_NOSOUND,
            ..Default::default()
        };
        copy_wide_truncated(title, &mut nid.szInfoTitle);
        copy_wide_truncated(body, &mut nid.szInfo);
        unsafe {
            if !Shell_NotifyIconW(NIM_MODIFY, &nid).as_bool() {
                nid.uFlags = NIF_INFO;
                let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
        }
    }

    fn remove_slot(slot: &mut TraySlot) {
        if slot.added {
            let mut nid = NOTIFYICONDATAW {
                cbSize: core::mem::size_of::<NOTIFYICONDATAW>() as u32,
                uID: slot.uid,
                uFlags: NIF_GUID,
                guidItem: slot.guid,
                ..Default::default()
            };
            unsafe {
                if !Shell_NotifyIconW(NIM_DELETE, &nid).as_bool() {
                    nid.uFlags = windows::Win32::UI::Shell::NOTIFY_ICON_DATA_FLAGS(0);
                    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                }
            }
            slot.added = false;
            slot.last_sig = None;
            slot.last_tip.clear();
        }
        if !slot.cur_hicon.is_invalid() {
            unsafe {
                let _ = DestroyIcon(slot.cur_hicon);
            }
            slot.cur_hicon = HICON::default();
        }
    }

    pub fn remove(&mut self) {
        for slot in &mut self.slots {
            if slot.added {
                let mut nid = NOTIFYICONDATAW {
                    cbSize: core::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.host_hwnd,
                    uID: slot.uid,
                    uFlags: NIF_GUID,
                    guidItem: slot.guid,
                    ..Default::default()
                };
                unsafe {
                    if !Shell_NotifyIconW(NIM_DELETE, &nid).as_bool() {
                        nid.uFlags = windows::Win32::UI::Shell::NOTIFY_ICON_DATA_FLAGS(0);
                        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                    }
                }
                slot.added = false;
            }
            if !slot.cur_hicon.is_invalid() {
                unsafe {
                    let _ = DestroyIcon(slot.cur_hicon);
                }
                slot.cur_hicon = HICON::default();
            }
        }
    }
}

fn build_single_device_tooltip(d: &DeviceSnapshot) -> String {
    let chg = if d.power_state == PowerState::Charging {
        " ⚡"
    } else {
        ""
    };
    format!("Volti · {} {}{}", d.name, d.battery.format_short(true), chg)
}

impl Drop for TrayController {
    fn drop(&mut self) {
        self.remove();
    }
}

/// Renders one offscreen tray icon in memory to validate smoke-test rendering cleanly.
pub fn smoke_render_tray_hicon(devices: &[DeviceSnapshot], cfg: &AppConfig) -> bool {
    let Ok(mut canvas) = D2dCanvas::new() else {
        return false;
    };
    let dev = TrayController::pick_primary_device(devices, cfg);
    match render_tray_icon(&mut canvas, dev, cfg.tray_style, true, 32, cfg.tray_icon_scale) {
        Ok(icon) => {
            unsafe {
                let _ = DestroyIcon(icon);
            }
            true
        }
        Err(_) => false,
    }
}

fn build_tooltip_text(devices: &[DeviceSnapshot], locale: Locale) -> String {
    if devices.is_empty() {
        return if locale == Locale::ZhCn {
            "Volti 外设电量 · 未检测到无线外设".to_string()
        } else {
            "Volti · No wireless peripherals".to_string()
        };
    }
    let parts: Vec<String> = devices
        .iter()
        .take(3)
        .map(|d| {
            let chg = if d.power_state == PowerState::Charging {
                "⚡"
            } else {
                ""
            };
            format!("{} {}{}", d.name, d.battery.format_short(true), chg)
        })
        .collect();
    format!("Volti · {}", parts.join(" · "))
}

fn copy_wide_truncated(src: &str, dst: &mut [u16]) {
    dst.fill(0);
    if dst.is_empty() {
        return;
    }
    let max_chars = dst.len() - 1;
    let mut i = 0usize;
    for unit in src.encode_utf16() {
        if i >= max_chars {
            break;
        }
        dst[i] = unit;
        i += 1;
    }
}

pub fn decode_tray_notify_msg(lparam: LPARAM, _wparam: WPARAM) -> u32 {
    (lparam.0 & 0xFFFF) as u32
}
