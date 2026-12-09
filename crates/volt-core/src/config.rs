//! Zero-dependency atomic INI persistence (`%APPDATA%\Volt\config.ini`) and Windows Run-key autostart.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use volt_model::{
    BackdropMode, DeviceKind, FlyoutMode, Locale, RefreshPolicy, ThemeMode, TrayIconStyle,
    WidgetStyle,
};
use windows::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MoveFileExW};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey,
    RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevicePrefs {
    pub refresh_policy: RefreshPolicy,
    pub low_threshold: u8,
    pub critical_threshold: u8,
    pub notify_on_full: bool,
    pub show_in_widget: bool,
    pub custom_name: Option<String>,
    pub custom_kind: Option<DeviceKind>,
    pub hidden: bool,
    pub drain_rate_hundredths: Option<u32>,
    pub endurance_anchor_ts: Option<u64>,
    pub endurance_anchor_pct: Option<u8>,
    pub endurance_active_secs: Option<u64>,
}

impl Default for DevicePrefs {
    fn default() -> Self {
        Self {
            refresh_policy: RefreshPolicy::Adaptive,
            low_threshold: 20,
            critical_threshold: 10,
            notify_on_full: true,
            show_in_widget: true,
            custom_name: None,
            custom_kind: None,
            hidden: false,
            drain_rate_hundredths: None,
            endurance_anchor_ts: None,
            endurance_anchor_pct: None,
            endurance_active_secs: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub config_version: u8,
    pub theme_mode: ThemeMode,
    pub backdrop: BackdropMode,
    pub locale: Locale,
    pub flyout_mode: FlyoutMode,
    pub tray_style: TrayIconStyle,
    pub tray_icon_scale: u8,
    pub multi_tray_icons: bool,
    pub pinned_tray_device: Option<String>,
    pub animations_enabled: bool,
    pub smart_dnd: bool,
    pub pause_on_display_off: bool,
    pub notifications_enabled: bool,
    pub auto_check_updates: bool,
    pub update_check_interval_hours: u32,
    pub last_update_check_unix: u64,
    pub skipped_update_version: Option<String>,
    pub autostart: bool,
    pub widget_enabled: bool,
    pub widget_style: WidgetStyle,
    pub widget_x: i32,
    pub widget_y: i32,
    pub taskbar_bar_enabled: bool,
    pub taskbar_bar_style: WidgetStyle,
    pub devices: HashMap<String, DevicePrefs>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            config_version: 3,
            theme_mode: ThemeMode::System,
            backdrop: BackdropMode::Acrylic,
            locale: Locale::ZhCn,
            flyout_mode: FlyoutMode::Detailed,
            tray_style: TrayIconStyle::BrandMark,
            tray_icon_scale: 125,
            multi_tray_icons: true,
            pinned_tray_device: None,
            animations_enabled: true,
            smart_dnd: true,
            pause_on_display_off: true,
            notifications_enabled: true,
            auto_check_updates: true,
            update_check_interval_hours: 24,
            last_update_check_unix: 0,
            skipped_update_version: None,
            autostart: false,
            widget_enabled: false,
            widget_style: WidgetStyle::Inline,
            widget_x: -1,
            widget_y: -1,
            taskbar_bar_enabled: true,
            taskbar_bar_style: WidgetStyle::Inline,
            devices: HashMap::new(),
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("APPDATA") {
        PathBuf::from(dir).join("Volti")
    } else if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        parent.to_path_buf()
    } else {
        PathBuf::from(".")
    }
}

fn legacy_app_data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("Volt"))
}

pub fn default_config_path() -> PathBuf {
    app_data_dir().join("config.ini")
}

pub fn default_rules_path() -> PathBuf {
    let app = app_data_dir().join("devices.ini");
    if app.exists() {
        return app;
    }
    if let Some(legacy) = legacy_app_data_dir() {
        let old_rules = legacy.join("devices.ini");
        if old_rules.exists() {
            return old_rules;
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        let portable = parent.join("devices.ini");
        if portable.exists() {
            return portable;
        }
    }
    app
}

impl AppConfig {
    pub fn load_default() -> Self {
        let path = default_config_path();
        let mut raw = std::fs::read_to_string(&path).ok();
        let mut migrated_legacy = false;
        if raw.is_none()
            && let Some(legacy) = legacy_app_data_dir()
            && let Ok(old_ini) = std::fs::read_to_string(legacy.join("config.ini"))
        {
            raw = Some(old_ini);
            migrated_legacy = true;
        }
        let mut cfg = raw
            .as_deref()
            .map(Self::from_ini)
            .unwrap_or_default();
        cfg.autostart = is_autostart_enabled();
        if migrated_legacy || raw.as_deref().is_some_and(|t| !t.contains("config_version=3")) {
            let _ = cfg.save_to_file(&path);
        }
        cfg
    }

    pub fn load_from_file(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(txt) => Self::from_ini(&txt),
            Err(_) => Self::default(),
        }
    }

    pub fn save_default(&self) -> std::io::Result<()> {
        self.save_to_file(&default_config_path())
    }

    pub fn save_to_file(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("ini.tmp");
        std::fs::write(&tmp, self.to_ini())?;
        let mut src_w: Vec<u16> = tmp.to_string_lossy().encode_utf16().collect();
        src_w.push(0);
        let mut dst_w: Vec<u16> = path.to_string_lossy().encode_utf16().collect();
        dst_w.push(0);
        unsafe {
            MoveFileExW(
                PCWSTR(src_w.as_ptr()),
                PCWSTR(dst_w.as_ptr()),
                MOVEFILE_REPLACE_EXISTING,
            )
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        }
        Ok(())
    }

    pub fn to_ini(&self) -> String {
        let mut out = String::with_capacity(512);
        out.push_str("[general]\r\n");
        out.push_str(&format!("config_version={}\r\n", self.config_version));
        out.push_str(&format!(
            "theme={}\r\n",
            match self.theme_mode {
                ThemeMode::System => "system",
                ThemeMode::Light => "light",
                ThemeMode::Dark => "dark",
                ThemeMode::HighContrast => "high_contrast",
            }
        ));
        out.push_str(&format!(
            "backdrop={}\r\n",
            match self.backdrop {
                BackdropMode::Mica => "mica",
                BackdropMode::Acrylic => "acrylic",
                BackdropMode::Solid | BackdropMode::AlphaGrid => "solid",
            }
        ));
        out.push_str(&format!(
            "locale={}\r\n",
            match self.locale {
                Locale::ZhCn => "zh_cn",
                Locale::EnUs => "en_us",
            }
        ));
        out.push_str(&format!(
            "flyout_mode={}\r\n",
            match self.flyout_mode {
                FlyoutMode::Compact => "compact",
                FlyoutMode::Detailed => "detailed",
            }
        ));
        out.push_str(&format!(
            "tray_style={}\r\n",
            match self.tray_style {
                TrayIconStyle::BrandMark => "brand",
                TrayIconStyle::RingGlyph => "ring",
                TrayIconStyle::FillSilhouette => "silhouette",
                TrayIconStyle::NumericBar => "numeric",
            }
        ));
        out.push_str(&format!(
            "tray_icon_scale={}\r\n",
            normalize_tray_scale(self.tray_icon_scale)
        ));
        out.push_str(&format!("multi_tray_icons={}\r\n", self.multi_tray_icons));
        if let Some(pin) = &self.pinned_tray_device {
            out.push_str(&format!("pinned_tray_device={pin}\r\n"));
        }
        out.push_str(&format!("animations={}\r\n", self.animations_enabled));
        out.push_str(&format!("smart_dnd={}\r\n", self.smart_dnd));
        out.push_str(&format!("pause_on_display_off={}\r\n", self.pause_on_display_off));
        out.push_str(&format!("notifications={}\r\n", self.notifications_enabled));
        out.push_str(&format!(
            "auto_check_updates={}\r\n",
            self.update_check_interval_hours > 0
        ));
        out.push_str(&format!(
            "update_check_interval_hours={}\r\n",
            self.update_check_interval_hours
        ));
        if self.last_update_check_unix > 0 {
            out.push_str(&format!(
                "last_update_check_unix={}\r\n",
                self.last_update_check_unix
            ));
        }
        if let Some(ref ver) = self.skipped_update_version {
            out.push_str(&format!("skipped_update_version={ver}\r\n"));
        }
        out.push_str(&format!("autostart={}\r\n", self.autostart));
        out.push_str(&format!("widget_enabled={}\r\n", self.widget_enabled));
        out.push_str(&format!("widget_style={}\r\n", widget_style_to_str(self.widget_style)));
        out.push_str(&format!("widget_x={}\r\n", self.widget_x));
        out.push_str(&format!("widget_y={}\r\n", self.widget_y));
        out.push_str(&format!("taskbar_bar_enabled={}\r\n", self.taskbar_bar_enabled));
        out.push_str(&format!(
            "taskbar_bar_style={}\r\n",
            widget_style_to_str(self.taskbar_bar_style)
        ));

        let mut keys: Vec<&String> = self.devices.keys().collect();
        keys.sort();
        for id in keys {
            if let Some(p) = self.devices.get(id) {
                out.push_str(&format!("\r\n[device:{id}]\r\n"));
                let pol = match p.refresh_policy {
                    RefreshPolicy::Adaptive => "adaptive".to_string(),
                    RefreshPolicy::Seconds(s) => format!("{s}"),
                };
                out.push_str(&format!("refresh={pol}\r\n"));
                out.push_str(&format!("low={}\r\n", p.low_threshold));
                out.push_str(&format!("critical={}\r\n", p.critical_threshold));
                out.push_str(&format!("notify_full={}\r\n", p.notify_on_full));
                out.push_str(&format!("show_in_widget={}\r\n", p.show_in_widget));
                if let Some(name) = &p.custom_name {
                    out.push_str(&format!("name={name}\r\n"));
                }
                if let Some(kind) = p.custom_kind {
                    out.push_str(&format!("kind={}\r\n", device_kind_to_str(kind)));
                }
                if p.hidden {
                    out.push_str("hidden=true\r\n");
                }
                if let Some(rate) = p.drain_rate_hundredths
                    && (5..=4000).contains(&rate)
                {
                    out.push_str(&format!("drain_rate={rate}\r\n"));
                }
                if let Some(ts) = p.endurance_anchor_ts
                    && ts > 0
                {
                    out.push_str(&format!("endurance_anchor_ts={ts}\r\n"));
                }
                if let Some(pct) = p.endurance_anchor_pct
                    && pct <= 100
                {
                    out.push_str(&format!("endurance_anchor_pct={pct}\r\n"));
                }
                if let Some(act) = p.endurance_active_secs
                    && act > 0
                {
                    out.push_str(&format!("endurance_active_secs={act}\r\n"));
                }
            }
        }
        out
    }

    pub fn from_ini(ini: &str) -> Self {
        let mut cfg = Self::default();
        let mut parsed_ver: u8 = 1;
        let mut saw_update_interval = false;
        let mut cur_device: Option<String> = None;

        for raw in ini.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                let sec = line[1..line.len() - 1].trim();
                cur_device = sec.strip_prefix("device:").map(|s| s.to_string());
                if let Some(id) = &cur_device {
                    cfg.devices.entry(id.clone()).or_default();
                }
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim();
            if let Some(id) = &cur_device {
                let entry = cfg.devices.entry(id.clone()).or_default();
                match key {
                    "refresh" => {
                        entry.refresh_policy = if val.eq_ignore_ascii_case("adaptive") {
                            RefreshPolicy::Adaptive
                        } else if let Ok(s) = val.parse::<u32>() {
                            RefreshPolicy::Seconds(s.max(5))
                        } else {
                            RefreshPolicy::Adaptive
                        };
                    }
                    "low" => {
                        if let Ok(x) = val.parse::<u8>() {
                            entry.low_threshold = x.min(60);
                        }
                    }
                    "critical" => {
                        if let Ok(x) = val.parse::<u8>() {
                            entry.critical_threshold = x.min(40);
                        }
                    }
                    "notify_full" => entry.notify_on_full = parse_bool(val, true),
                    "show_in_widget" => entry.show_in_widget = parse_bool(val, true),
                    "name" if !val.is_empty() => entry.custom_name = Some(val.to_string()),
                    "kind" => entry.custom_kind = str_to_device_kind(val),
                    "hidden" => entry.hidden = parse_bool(val, false),
                    "drain_rate" => {
                        if let Ok(r) = val.parse::<u32>()
                            && (5..=4000).contains(&r)
                        {
                            entry.drain_rate_hundredths = Some(r);
                        }
                    }
                    "endurance_anchor_ts" => {
                        if let Ok(ts) = val.parse::<u64>()
                            && ts > 0
                        {
                            entry.endurance_anchor_ts = Some(ts);
                        }
                    }
                    "endurance_anchor_pct" => {
                        if let Ok(p) = val.parse::<u8>()
                            && p <= 100
                        {
                            entry.endurance_anchor_pct = Some(p);
                        }
                    }
                    "endurance_active_secs" => {
                        if let Ok(a) = val.parse::<u64>()
                            && a > 0
                        {
                            entry.endurance_active_secs = Some(a);
                        }
                    }
                    _ => {}
                }
            } else {
                match key {
                    "config_version" => parsed_ver = val.parse().unwrap_or(1),
                    "theme" => {
                        cfg.theme_mode = match val {
                            "light" => ThemeMode::Light,
                            "dark" => ThemeMode::Dark,
                            "high_contrast" => ThemeMode::HighContrast,
                            _ => ThemeMode::System,
                        };
                    }
                    "backdrop" => {
                        cfg.backdrop = match val {
                            "mica" => BackdropMode::Mica,
                            "solid" => BackdropMode::Solid,
                            _ => BackdropMode::Acrylic,
                        };
                    }
                    "locale" => {
                        cfg.locale = if val == "en_us" {
                            Locale::EnUs
                        } else {
                            Locale::ZhCn
                        };
                    }
                    "flyout_mode" => {
                        cfg.flyout_mode = if val == "compact" {
                            FlyoutMode::Compact
                        } else {
                            FlyoutMode::Detailed
                        };
                    }
                    "tray_style" => {
                        cfg.tray_style = match val {
                            "brand" => TrayIconStyle::BrandMark,
                            "ring" => TrayIconStyle::RingGlyph,
                            "silhouette" => TrayIconStyle::FillSilhouette,
                            "numeric" => TrayIconStyle::NumericBar,
                            _ => TrayIconStyle::BrandMark,
                        };
                    }
                    "tray_icon_scale" => {
                        if let Ok(s) = val.parse::<u8>() {
                            cfg.tray_icon_scale = normalize_tray_scale(s);
                        }
                    }
                    "multi_tray_icons" => cfg.multi_tray_icons = parse_bool(val, true),
                    "pinned_tray_device" if !val.is_empty() => {
                        cfg.pinned_tray_device = Some(val.to_string());
                    }
                    "animations" => cfg.animations_enabled = parse_bool(val, true),
                    "smart_dnd" => cfg.smart_dnd = parse_bool(val, true),
                    "pause_on_display_off" => cfg.pause_on_display_off = parse_bool(val, true),
                    "notifications" => cfg.notifications_enabled = parse_bool(val, true),
                    "auto_check_updates" => {
                        cfg.auto_check_updates = parse_bool(val, true);
                        if !saw_update_interval {
                            cfg.update_check_interval_hours = if cfg.auto_check_updates { 24 } else { 0 };
                        }
                    }
                    "update_check_interval_hours" => {
                        if let Ok(h) = val.parse::<u32>() {
                            cfg.update_check_interval_hours = match h {
                                0 => 0,
                                1..=72 => 24,
                                _ => 168,
                            };
                            cfg.auto_check_updates = cfg.update_check_interval_hours > 0;
                            saw_update_interval = true;
                        }
                    }
                    "last_update_check_unix" => {
                        if let Ok(ts) = val.parse::<u64>() {
                            cfg.last_update_check_unix = ts;
                        }
                    }
                    "skipped_update_version" if !val.is_empty() => {
                        cfg.skipped_update_version = Some(val.to_string());
                    }
                    "autostart" => cfg.autostart = parse_bool(val, false),
                    "widget_enabled" => cfg.widget_enabled = parse_bool(val, false),
                    "widget_style" => cfg.widget_style = str_to_widget_style(val),
                    "widget_x" => cfg.widget_x = val.parse().unwrap_or(-1),
                    "widget_y" => cfg.widget_y = val.parse().unwrap_or(-1),
                    "taskbar_bar_enabled" => {
                        cfg.taskbar_bar_enabled = parse_bool(val, true);
                    }
                    "taskbar_bar_style" => {
                        cfg.taskbar_bar_style = str_to_widget_style(val);
                    }
                    _ => {}
                }
            }
        }
        if parsed_ver < 2 && cfg.backdrop == BackdropMode::Mica {
            cfg.backdrop = BackdropMode::Acrylic;
        }
        if parsed_ver < 3 && cfg.tray_style == TrayIconStyle::RingGlyph {
            cfg.tray_style = TrayIconStyle::BrandMark;
        }
        cfg.config_version = 3;
        cfg
    }
}

pub fn normalize_tray_scale(s: u8) -> u8 {
    match s {
        0..=112 => 100,
        113..=137 => 125,
        _ => 150,
    }
}

fn device_kind_to_str(k: DeviceKind) -> &'static str {
    match k {
        DeviceKind::Mouse => "mouse",
        DeviceKind::Keyboard => "keyboard",
        DeviceKind::Headset => "headset",
        DeviceKind::Gamepad => "gamepad",
        DeviceKind::Earbuds => "earbuds",
        DeviceKind::Stylus => "stylus",
        DeviceKind::Speaker => "speaker",
    }
}

fn str_to_device_kind(s: &str) -> Option<DeviceKind> {
    match s {
        "mouse" => Some(DeviceKind::Mouse),
        "keyboard" => Some(DeviceKind::Keyboard),
        "headset" => Some(DeviceKind::Headset),
        "gamepad" => Some(DeviceKind::Gamepad),
        "earbuds" => Some(DeviceKind::Earbuds),
        "stylus" => Some(DeviceKind::Stylus),
        "speaker" => Some(DeviceKind::Speaker),
        _ => None,
    }
}

fn parse_bool(s: &str, default: bool) -> bool {
    match s {
        "true" | "1" | "yes" | "on" => true,
        "false" | "0" | "no" | "off" => false,
        _ => default,
    }
}

fn widget_style_to_str(s: WidgetStyle) -> &'static str {
    match s {
        WidgetStyle::Numeric => "numeric",
        WidgetStyle::Inline => "inline",
        WidgetStyle::Array => "array",
        WidgetStyle::Ring => "ring",
        WidgetStyle::Fill => "fill",
        WidgetStyle::Linear => "linear",
        WidgetStyle::Endurance => "endurance",
        WidgetStyle::Compact => "compact",
    }
}

fn str_to_widget_style(s: &str) -> WidgetStyle {
    match s {
        "numeric" => WidgetStyle::Numeric,
        "array" => WidgetStyle::Array,
        "ring" => WidgetStyle::Ring,
        "fill" => WidgetStyle::Fill,
        "linear" => WidgetStyle::Linear,
        "endurance" => WidgetStyle::Endurance,
        "compact" => WidgetStyle::Compact,
        _ => WidgetStyle::Inline,
    }
}

const RUN_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("Volti");
const LEGACY_RUN_VALUE: PCWSTR = w!("Volt");

pub fn is_autostart_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, Some(0), KEY_QUERY_VALUE, &mut hkey).is_err()
        {
            return false;
        }
        let ok = RegQueryValueExW(hkey, RUN_VALUE, None, None, None, None).is_ok()
            || RegQueryValueExW(hkey, LEGACY_RUN_VALUE, None, None, None, None).is_ok();
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn set_autostart(enabled: bool) -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, Some(0), KEY_SET_VALUE, &mut hkey).is_err() {
            return false;
        }
        let _ = RegDeleteValueW(hkey, LEGACY_RUN_VALUE);
        let ok = if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\" --silent", exe.to_string_lossy());
                let mut wide: Vec<u16> = cmd.encode_utf16().collect();
                wide.push(0);
                let byte_slice = core::slice::from_raw_parts(
                    wide.as_ptr() as *const u8,
                    wide.len() * 2,
                );
                RegSetValueExW(hkey, RUN_VALUE, Some(0), REG_SZ, Some(byte_slice)).is_ok()
            } else {
                false
            }
        } else {
            let _ = RegDeleteValueW(hkey, RUN_VALUE);
            true
        };
        let _ = RegCloseKey(hkey);
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_roundtrip_preserves_general_and_per_device_prefs() {
        let mut cfg = AppConfig {
            config_version: 3,
            theme_mode: ThemeMode::Dark,
            backdrop: BackdropMode::Acrylic,
            locale: Locale::EnUs,
            flyout_mode: FlyoutMode::Compact,
            tray_style: TrayIconStyle::NumericBar,
            tray_icon_scale: 150,
            multi_tray_icons: false,
            pinned_tray_device: Some("g7pro".to_string()),
            animations_enabled: false,
            smart_dnd: true,
            pause_on_display_off: false,
            notifications_enabled: true,
            auto_check_updates: false,
            update_check_interval_hours: 0,
            last_update_check_unix: 1_700_000_000,
            skipped_update_version: Some("0.2.7".to_string()),
            autostart: false,
            widget_enabled: true,
            widget_style: WidgetStyle::Compact,
            widget_x: 120,
            widget_y: 440,
            taskbar_bar_enabled: true,
            taskbar_bar_style: WidgetStyle::Fill,
            devices: HashMap::new(),
        };
        cfg.devices.insert(
            "g7pro".to_string(),
            DevicePrefs {
                refresh_policy: RefreshPolicy::Seconds(30),
                low_threshold: 15,
                critical_threshold: 10,
                notify_on_full: false,
                show_in_widget: true,
                custom_name: Some("My G7 Pro".to_string()),
                custom_kind: Some(DeviceKind::Gamepad),
                hidden: true,
                drain_rate_hundredths: Some(250),
                endurance_anchor_ts: Some(1_700_000_123),
                endurance_anchor_pct: Some(88),
                endurance_active_secs: Some(1800),
            },
        );

        let ini = cfg.to_ini();
        let parsed = AppConfig::from_ini(&ini);
        assert_eq!(parsed.config_version, 3);
        assert_eq!(parsed.theme_mode, ThemeMode::Dark);
        assert_eq!(parsed.backdrop, BackdropMode::Acrylic);
        assert_eq!(parsed.locale, Locale::EnUs);
        assert_eq!(parsed.flyout_mode, FlyoutMode::Compact);
        assert_eq!(parsed.tray_style, TrayIconStyle::NumericBar);
        assert_eq!(parsed.tray_icon_scale, 150);
        assert!(!parsed.multi_tray_icons);
        assert_eq!(parsed.pinned_tray_device.as_deref(), Some("g7pro"));
        assert!(!parsed.animations_enabled);
        assert!(!parsed.pause_on_display_off);
        assert!(!parsed.auto_check_updates);
        assert_eq!(parsed.update_check_interval_hours, 0);
        assert_eq!(parsed.last_update_check_unix, 1_700_000_000);
        assert_eq!(parsed.skipped_update_version.as_deref(), Some("0.2.7"));
        assert!(parsed.widget_enabled);
        assert_eq!(parsed.widget_style, WidgetStyle::Compact);
        assert_eq!(parsed.widget_x, 120);
        assert_eq!(parsed.widget_y, 440);
        assert!(parsed.taskbar_bar_enabled);
        assert_eq!(parsed.taskbar_bar_style, WidgetStyle::Fill);
        assert_eq!(parsed.devices.get("g7pro"), cfg.devices.get("g7pro"));
    }

    #[test]
    fn v1_ini_with_mica_migrates_to_acrylic_v2() {
        let v1_ini = "[general]\r\ntheme=system\r\nbackdrop=mica\r\n";
        let parsed = AppConfig::from_ini(v1_ini);
        assert_eq!(parsed.config_version, 3);
        assert_eq!(parsed.backdrop, BackdropMode::Acrylic);
    }
}
