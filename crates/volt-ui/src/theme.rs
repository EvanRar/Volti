//! Windows 11 Fluent Design elevation/material tokens and system theme/accent detection.

use volt_model::{BatteryStatus, Color, DeviceSnapshot, ThemeMode};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::w;

#[derive(Debug, Clone, PartialEq)]
pub struct ThemeTokens {
    pub is_dark: bool,
    pub is_high_contrast: bool,
    pub background: Color,
    pub panel_tint: Color,
    pub panel_tint_mica: Color,
    pub surface: Color,
    pub surface_hover: Color,
    pub surface_pressed: Color,
    pub card_bg: Color,
    pub card_hover: Color,
    pub card_pressed: Color,
    pub control_bg: Color,
    pub control_hover: Color,
    pub control_pressed: Color,
    pub recessed_bg: Color,
    pub border: Color,
    pub stroke_subtle: Color,
    pub divider: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_tertiary: Color,
    pub text_disabled: Color,
    pub accent: Color,
    pub progress_track: Color,
    pub status_low: Color,
    pub status_critical: Color,
    pub status_charging: Color,
    pub status_offline: Color,
    pub status_unknown: Color,
}

impl ThemeTokens {
    pub fn resolve(mode: ThemeMode, accent_override: Option<Color>) -> Self {
        let effective = match mode {
            ThemeMode::System => {
                if detect_system_dark_mode() {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                }
            }
            other => other,
        };

        let sys_accent = accent_override.unwrap_or_else(detect_system_accent);

        match effective {
            ThemeMode::Dark | ThemeMode::System => Self {
                is_dark: true,
                is_high_contrast: false,
                background: Color::from_hex_rgb(0x1C1D20),
                panel_tint: Color::from_hex_rgb(0x1C1D22).with_alpha(0.52),
                panel_tint_mica: Color::from_hex_rgb(0x1C1D22).with_alpha(0.42),
                surface: Color::new(1.0, 1.0, 1.0, 0.055),
                surface_hover: Color::new(1.0, 1.0, 1.0, 0.095),
                surface_pressed: Color::new(1.0, 1.0, 1.0, 0.04),
                card_bg: Color::new(1.0, 1.0, 1.0, 0.065),
                card_hover: Color::new(1.0, 1.0, 1.0, 0.105),
                card_pressed: Color::new(1.0, 1.0, 1.0, 0.04),
                control_bg: Color::new(1.0, 1.0, 1.0, 0.075),
                control_hover: Color::new(1.0, 1.0, 1.0, 0.12),
                control_pressed: Color::new(1.0, 1.0, 1.0, 0.05),
                recessed_bg: Color::new(0.0, 0.0, 0.0, 0.28),
                border: Color::new(1.0, 1.0, 1.0, 0.10),
                stroke_subtle: Color::new(1.0, 1.0, 1.0, 0.10),
                divider: Color::new(1.0, 1.0, 1.0, 0.08),
                text_primary: Color::from_hex_rgb(0xF3F4F6),
                text_secondary: Color::from_hex_rgb(0x9A9EA8),
                text_tertiary: Color::from_hex_rgb(0x6C707A),
                text_disabled: Color::from_hex_rgb(0x5C606A),
                accent: if accent_override.is_some() {
                    sys_accent
                } else {
                    ensure_dark_accent_contrast(sys_accent)
                },
                progress_track: Color::new(1.0, 1.0, 1.0, 0.12),
                status_low: Color::from_hex_rgb(0xE5B567),
                status_critical: Color::from_hex_rgb(0xE56B6F),
                status_charging: Color::from_hex_rgb(0x6DD59C),
                status_offline: Color::from_hex_rgb(0x7D828C),
                status_unknown: Color::from_hex_rgb(0x8C9099),
            },
            ThemeMode::Light => Self {
                is_dark: false,
                is_high_contrast: false,
                background: Color::from_hex_rgb(0xF3F3F3),
                panel_tint: Color::from_hex_rgb(0xFCFCFE).with_alpha(0.66),
                panel_tint_mica: Color::from_hex_rgb(0xF6F7FA).with_alpha(0.56),
                surface: Color::new(1.0, 1.0, 1.0, 0.72),
                surface_hover: Color::new(1.0, 1.0, 1.0, 0.90),
                surface_pressed: Color::new(0.0, 0.0, 0.0, 0.03),
                card_bg: Color::new(1.0, 1.0, 1.0, 0.72),
                card_hover: Color::new(1.0, 1.0, 1.0, 0.88),
                card_pressed: Color::new(0.0, 0.0, 0.0, 0.03),
                control_bg: Color::new(1.0, 1.0, 1.0, 0.70),
                control_hover: Color::new(1.0, 1.0, 1.0, 0.94),
                control_pressed: Color::new(0.0, 0.0, 0.0, 0.04),
                recessed_bg: Color::new(0.0, 0.0, 0.0, 0.05),
                border: Color::new(0.0, 0.0, 0.0, 0.075),
                stroke_subtle: Color::new(0.0, 0.0, 0.0, 0.075),
                divider: Color::new(0.0, 0.0, 0.0, 0.06),
                text_primary: Color::from_hex_rgb(0x1B1C1F),
                text_secondary: Color::from_hex_rgb(0x5C6068),
                text_tertiary: Color::from_hex_rgb(0x8A8F99),
                text_disabled: Color::from_hex_rgb(0xA2A6AE),
                accent: if accent_override.is_some() {
                    sys_accent
                } else {
                    ensure_light_accent_contrast(sys_accent)
                },
                progress_track: Color::new(0.0, 0.0, 0.0, 0.10),
                status_low: Color::from_hex_rgb(0xB26A00),
                status_critical: Color::from_hex_rgb(0xC42B1C),
                status_charging: Color::from_hex_rgb(0x1E824C),
                status_offline: Color::from_hex_rgb(0x858991),
                status_unknown: Color::from_hex_rgb(0x787C84),
            },
            ThemeMode::HighContrast => Self {
                is_dark: true,
                is_high_contrast: true,
                background: Color::from_hex_rgb(0x000000),
                panel_tint: Color::from_hex_rgb(0x000000),
                panel_tint_mica: Color::from_hex_rgb(0x000000),
                surface: Color::from_hex_rgb(0x000000),
                surface_hover: Color::from_hex_rgb(0x1AEBFF).with_alpha(0.22),
                surface_pressed: Color::from_hex_rgb(0x1AEBFF).with_alpha(0.35),
                card_bg: Color::from_hex_rgb(0x000000),
                card_hover: Color::from_hex_rgb(0x1AEBFF).with_alpha(0.22),
                card_pressed: Color::from_hex_rgb(0x1AEBFF).with_alpha(0.35),
                control_bg: Color::from_hex_rgb(0x000000),
                control_hover: Color::from_hex_rgb(0x1AEBFF).with_alpha(0.22),
                control_pressed: Color::from_hex_rgb(0x1AEBFF).with_alpha(0.35),
                recessed_bg: Color::from_hex_rgb(0x111111),
                border: Color::from_hex_rgb(0xFFFFFF),
                stroke_subtle: Color::from_hex_rgb(0xFFFFFF),
                divider: Color::from_hex_rgb(0xFFFFFF),
                text_primary: Color::from_hex_rgb(0xFFFFFF),
                text_secondary: Color::from_hex_rgb(0x1AEBFF),
                text_tertiary: Color::from_hex_rgb(0xFFFFFF),
                text_disabled: Color::from_hex_rgb(0x808080),
                accent: Color::from_hex_rgb(0x1AEBFF),
                progress_track: Color::from_hex_rgb(0x555555),
                status_low: Color::from_hex_rgb(0xFFFF00),
                status_critical: Color::from_hex_rgb(0xFF4D4D),
                status_charging: Color::from_hex_rgb(0x3CFF6E),
                status_offline: Color::from_hex_rgb(0x9A9A9A),
                status_unknown: Color::from_hex_rgb(0xCCCCCC),
            },
        }
    }

    pub fn battery_accent_color(&self, dev: &DeviceSnapshot) -> Color {
        match dev.status() {
            BatteryStatus::Normal => self.accent,
            BatteryStatus::Low => self.status_low,
            BatteryStatus::Critical => self.status_critical,
            BatteryStatus::Charging | BatteryStatus::Full => self.status_charging,
            BatteryStatus::Offline => self.status_offline,
            BatteryStatus::Unknown => self.status_unknown,
        }
    }

    pub fn battery_text_color(&self, dev: &DeviceSnapshot) -> Color {
        match dev.status() {
            BatteryStatus::Normal => self.text_primary,
            BatteryStatus::Low => self.status_low,
            BatteryStatus::Critical => self.status_critical,
            BatteryStatus::Charging | BatteryStatus::Full => self.status_charging,
            BatteryStatus::Offline => self.status_offline,
            BatteryStatus::Unknown => self.text_secondary,
        }
    }

    /// Vivid semantic palette tuned for compact taskbar/tray icons and numbers
    /// (emerald green normal, sky-blue charging, warm amber low, coral-red critical).
    pub fn battery_vibrant_color(&self, dev: &DeviceSnapshot) -> Color {
        if self.is_high_contrast {
            return self.battery_accent_color(dev);
        }
        match dev.status() {
            BatteryStatus::Normal => {
                if self.is_dark {
                    Color::from_hex_rgb(0x2ECC71)
                } else {
                    Color::from_hex_rgb(0x169C54)
                }
            }
            BatteryStatus::Charging | BatteryStatus::Full => {
                if self.is_dark {
                    Color::from_hex_rgb(0x38BDF8)
                } else {
                    Color::from_hex_rgb(0x0284C7)
                }
            }
            BatteryStatus::Low => {
                if self.is_dark {
                    Color::from_hex_rgb(0xF59E0B)
                } else {
                    Color::from_hex_rgb(0xD97706)
                }
            }
            BatteryStatus::Critical => {
                if self.is_dark {
                    Color::from_hex_rgb(0xEF4444)
                } else {
                    Color::from_hex_rgb(0xDC2626)
                }
            }
            BatteryStatus::Offline => self.status_offline,
            BatteryStatus::Unknown => self.status_unknown,
        }
    }

    /// Readable foreground color on top of `accent` fills (e.g. ToggleSwitch thumb / Selected button).
    pub fn on_accent_color(&self) -> Color {
        let luma = 0.2126 * self.accent.r + 0.7152 * self.accent.g + 0.0722 * self.accent.b;
        if luma > 0.52 {
            Color::from_hex_rgb(0x141414)
        } else {
            Color::from_hex_rgb(0xFFFFFF)
        }
    }
}

fn ensure_dark_accent_contrast(c: Color) -> Color {
    let luma = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    if luma < 0.35 {
        c.lighten(0.42)
    } else {
        c
    }
}

fn ensure_light_accent_contrast(c: Color) -> Color {
    let luma = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    if luma > 0.65 {
        c.darken(0.28)
    } else {
        c
    }
}

/// Reads Windows 11 `AppsUseLightTheme` registry key; defaults to `true` (dark) if unavailable.
pub fn detect_system_dark_mode() -> bool {
    let mut val: u32 = 0;
    let mut size: u32 = core::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    if status.is_ok() {
        val == 0
    } else {
        true
    }
}

/// Reads Windows 11 taskbar theme (`SystemUsesLightTheme` == 0 means dark taskbar).
pub fn detect_taskbar_dark_mode() -> bool {
    let mut val: u32 = 0;
    let mut size: u32 = core::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    if status.is_ok() {
        val == 0
    } else {
        detect_system_dark_mode()
    }
}

/// Reads Windows DWM `AccentColor` (stored as ABGR DWORD), falling back to Fluent Blue.
pub fn detect_system_accent() -> Color {
    let mut abgr: u32 = 0;
    let mut size: u32 = core::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\DWM"),
            w!("AccentColor"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut abgr as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    if status.is_ok() && abgr != 0 {
        let r = (abgr & 0xFF) as f32 / 255.0;
        let g = ((abgr >> 8) & 0xFF) as f32 / 255.0;
        let b = ((abgr >> 16) & 0xFF) as f32 / 255.0;
        Color::new(r, g, b, 1.0)
    } else {
        Color::from_hex_rgb(0x0067C0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_tokens_match_manual_palette() {
        let dark = ThemeTokens::resolve(ThemeMode::Dark, Some(Color::from_hex_rgb(0x60CDFF)));
        assert!(dark.is_dark);
        assert_eq!(dark.background, Color::from_hex_rgb(0x1C1D20));
        assert_eq!(dark.status_low, Color::from_hex_rgb(0xE5B567));

        let light = ThemeTokens::resolve(ThemeMode::Light, Some(Color::from_hex_rgb(0x0067C0)));
        assert!(!light.is_dark);
        assert_eq!(light.background, Color::from_hex_rgb(0xF3F3F3));
        assert_eq!(light.status_critical, Color::from_hex_rgb(0xC42B1C));
    }
}
