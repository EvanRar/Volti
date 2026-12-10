//! Shared data contract for Volt UI and core battery engine.
//! Zero Windows API dependencies so layout, theme, and state models stay portable and testable.

/// 2D point in DIP (device-independent pixels).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PointF {
    pub x: f32,
    pub y: f32,
}

impl PointF {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// 2D size in DIP.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SizeF {
    pub width: f32,
    pub height: f32,
}

impl SizeF {
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// Rectangle in DIP.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    pub fn center(self) -> PointF {
        PointF::new(self.x + self.width * 0.5, self.y + self.height * 0.5)
    }

    pub fn contains(self, pt: PointF) -> bool {
        pt.x >= self.x && pt.x <= self.right() && pt.y >= self.y && pt.y <= self.bottom()
    }

    pub fn inset(self, delta: f32) -> Self {
        Self::new(
            self.x + delta,
            self.y + delta,
            self.width - delta * 2.0,
            self.height - delta * 2.0,
        )
        .sanitize()
    }

    /// Guards against NaN, Inf, and negative dimensions before sending geometry to Direct2D.
    pub fn sanitize(self) -> Self {
        let x = if self.x.is_finite() { self.x } else { 0.0 };
        let y = if self.y.is_finite() { self.y } else { 0.0 };
        let width = if self.width.is_finite() && self.width > 0.0 {
            self.width
        } else {
            0.0
        };
        let height = if self.height.is_finite() && self.height > 0.0 {
            self.height
        } else {
            0.0
        };
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// Straight-alpha RGBA color in linear-ish sRGB [0.0..=1.0] component space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const TRANSPARENT: Self = Self::new(0.0, 0.0, 0.0, 0.0);

    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Parses `0xRRGGBB` with full opacity.
    pub const fn from_hex_rgb(rgb: u32) -> Self {
        let r = ((rgb >> 16) & 0xFF) as f32 / 255.0;
        let g = ((rgb >> 8) & 0xFF) as f32 / 255.0;
        let b = (rgb & 0xFF) as f32 / 255.0;
        Self { r, g, b, a: 1.0 }
    }

    /// Parses `0xRRGGBBAA`.
    pub const fn from_hex_rgba(rgba: u32) -> Self {
        let r = ((rgba >> 24) & 0xFF) as f32 / 255.0;
        let g = ((rgba >> 16) & 0xFF) as f32 / 255.0;
        let b = ((rgba >> 8) & 0xFF) as f32 / 255.0;
        let a = (rgba & 0xFF) as f32 / 255.0;
        Self { r, g, b, a }
    }

    pub const fn with_alpha(self, alpha: f32) -> Self {
        Self {
            r: self.r,
            g: self.g,
            b: self.b,
            a: alpha,
        }
    }

    pub fn lighten(self, amount: f32) -> Self {
        let t = amount.clamp(0.0, 1.0);
        Self {
            r: self.r + (1.0 - self.r) * t,
            g: self.g + (1.0 - self.g) * t,
            b: self.b + (1.0 - self.b) * t,
            a: self.a,
        }
    }

    pub fn darken(self, amount: f32) -> Self {
        let t = 1.0 - amount.clamp(0.0, 1.0);
        Self {
            r: self.r * t,
            g: self.g * t,
            b: self.b * t,
            a: self.a,
        }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let k = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * k,
            g: self.g + (other.g - self.g) * k,
            b: self.b + (other.b - self.b) * k,
            a: self.a + (other.a - self.a) * k,
        }
    }
}

/// Peripheral category used for icon selection and accessibility labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceKind {
    Mouse,
    Keyboard,
    Headset,
    Gamepad,
    Earbuds,
    Stylus,
    Speaker,
}

impl DeviceKind {
    pub fn display_label(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Self::Mouse, Locale::ZhCn) => "鼠标",
            (Self::Mouse, Locale::EnUs) => "Mouse",
            (Self::Keyboard, Locale::ZhCn) => "键盘",
            (Self::Keyboard, Locale::EnUs) => "Keyboard",
            (Self::Headset, Locale::ZhCn) => "耳机",
            (Self::Headset, Locale::EnUs) => "Headset",
            (Self::Gamepad, Locale::ZhCn) => "手柄",
            (Self::Gamepad, Locale::EnUs) => "Gamepad",
            (Self::Earbuds, Locale::ZhCn) => "入耳式",
            (Self::Earbuds, Locale::EnUs) => "Earbuds",
            (Self::Stylus, Locale::ZhCn) => "触控笔",
            (Self::Stylus, Locale::EnUs) => "Stylus",
            (Self::Speaker, Locale::ZhCn) => "音箱",
            (Self::Speaker, Locale::EnUs) => "Speaker",
        }
    }
}

/// Physical or logical transport used by the peripheral.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConnectionKind {
    Dongle24G,
    BluetoothLe,
    BluetoothClassic,
    UsbWired,
    XboxGip,
    XInput,
    NearLink,
}

impl ConnectionKind {
    pub fn display_label(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Self::Dongle24G, _) => "2.4GHz",
            (Self::BluetoothLe | Self::BluetoothClassic, Locale::ZhCn) => "蓝牙",
            (Self::BluetoothLe | Self::BluetoothClassic, Locale::EnUs) => "Bluetooth",
            (Self::UsbWired, Locale::ZhCn) => "有线",
            (Self::UsbWired, Locale::EnUs) => "Wired",
            (Self::XboxGip, _) => "Xbox One",
            (Self::XInput, _) => "Xbox 360",
            (Self::NearLink, Locale::ZhCn) => "星闪",
            (Self::NearLink, Locale::EnUs) => "NearLink",
        }
    }
}

/// System tray icon rendering style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrayIconStyle {
    BrandMark,
    RingGlyph,
    FillSilhouette,
    NumericBar,
}

impl TrayIconStyle {
    pub const ALL: [Self; 4] = [
        Self::BrandMark,
        Self::RingGlyph,
        Self::FillSilhouette,
        Self::NumericBar,
    ];

    pub fn name(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Self::BrandMark, Locale::ZhCn) => "默认标志",
            (Self::BrandMark, Locale::EnUs) => "Brand",
            (Self::RingGlyph, Locale::ZhCn) => "环形图标",
            (Self::RingGlyph, Locale::EnUs) => "Ring Glyph",
            (Self::FillSilhouette, Locale::ZhCn) => "渐变剪影",
            (Self::FillSilhouette, Locale::EnUs) => "Silhouette",
            (Self::NumericBar, Locale::ZhCn) => "极简数字",
            (Self::NumericBar, Locale::EnUs) => "Numeric",
        }
    }
}

/// Battery reading representation distinguishing 0% from unknown/unsupported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryLevel {
    Known(u8),
    Unknown,
    Unsupported,
}

fn push_u32(out: &mut String, mut val: u32) {
    let mut buf = [0u8; 10];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (val % 10) as u8;
        val /= 10;
        if val == 0 {
            break;
        }
    }
    if let Ok(s) = core::str::from_utf8(&buf[i..]) {
        out.push_str(s);
    }
}

fn fmt_num_suffix(a: u32, mid: Option<u32>, pre: &str, suf: &str) -> String {
    let mut out = String::with_capacity(pre.len() + suf.len() + 12);
    out.push_str(pre);
    push_u32(&mut out, a);
    if let Some(b) = mid {
        out.push('–');
        push_u32(&mut out, b);
    }
    out.push_str(suf);
    out
}

impl BatteryLevel {
    pub fn percent(self) -> Option<u8> {
        match self {
            Self::Known(p) => Some(p.min(100)),
            Self::Unknown | Self::Unsupported => None,
        }
    }

    pub fn format_short(self, show_percent_sign: bool) -> String {
        match self {
            Self::Known(p) => {
                let p = u32::from(p.min(100));
                fmt_num_suffix(p, None, "", if show_percent_sign { "%" } else { "" })
            }
            Self::Unknown | Self::Unsupported => "—".to_string(),
        }
    }
}

/// Charging / power state reported by device or inferred reliably.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerState {
    Discharging,
    Charging,
    Full,
    Unknown,
}

/// Connectivity / freshness state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    Online,
    Offline,
    Stale,
}

/// Semantic battery visual category driving status colors and accessible cues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryStatus {
    Normal,
    Low,
    Critical,
    Charging,
    Full,
    Offline,
    Unknown,
}

/// Natural-language remaining endurance estimate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnduranceEstimate {
    ExactHours(u32),
    Days(u32),
    DayRange(u32, u32),
    Estimating,
    Charging,
    Full,
    Unavailable,
    None,
}

impl EnduranceEstimate {
    pub fn format_label(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Self::Estimating, Locale::ZhCn) => "正在估算",
            (Self::Estimating, Locale::EnUs) => "Estimating",
            (Self::Charging, Locale::ZhCn) => "充电中",
            (Self::Charging, Locale::EnUs) => "Charging",
            (Self::Full, Locale::ZhCn) => "已充满",
            (Self::Full, Locale::EnUs) => "Full",
            (Self::Unavailable, Locale::ZhCn) => "续航暂不可用",
            (Self::Unavailable, Locale::EnUs) => "Unavailable",
            (Self::None, Locale::ZhCn) => "暂无估算",
            (Self::None, Locale::EnUs) => "No estimate",
            _ => "",
        }
    }

    pub fn format_text(self, locale: Locale) -> String {
        match (self, locale) {
            (Self::ExactHours(h), Locale::ZhCn) => fmt_num_suffix(h, None, "约 ", " 小时"),
            (Self::ExactHours(h), Locale::EnUs) => fmt_num_suffix(h, None, "~", "h left"),
            (Self::Days(d), Locale::ZhCn) => fmt_num_suffix(d, None, "约 ", " 天"),
            (Self::Days(d), Locale::EnUs) => fmt_num_suffix(d, None, "~", "d left"),
            (Self::DayRange(a, b), Locale::ZhCn) => fmt_num_suffix(a, Some(b), "约 ", " 天"),
            (Self::DayRange(a, b), Locale::EnUs) => fmt_num_suffix(a, Some(b), "~", "d left"),
            _ => self.format_label(locale).to_string(),
        }
    }

    pub fn format_compact(self, locale: Locale) -> String {
        match (self, locale) {
            (Self::ExactHours(h), _) => fmt_num_suffix(h, None, "", "h"),
            (Self::Days(d), _) => fmt_num_suffix(d, None, "", "d"),
            (Self::DayRange(a, b), _) => fmt_num_suffix(a, Some(b), "", "d"),
            (Self::Charging, Locale::ZhCn) => "充电".to_string(),
            (Self::Charging, Locale::EnUs) => "Chg".to_string(),
            (Self::Full, Locale::ZhCn) => "满电".to_string(),
            (Self::Full, Locale::EnUs) => "Full".to_string(),
            _ => "—".to_string(),
        }
    }
}

/// Immutable snapshot passed from core engine (or gallery mock) to UI renderer.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceSnapshot {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub connection: ConnectionKind,
    pub connection_state: ConnectionState,
    pub battery: BatteryLevel,
    pub power_state: PowerState,
    pub endurance: EnduranceEstimate,
    pub low_threshold: u8,
    pub critical_threshold: u8,
    pub urgent_threshold: u8,
    pub refresh_policy: RefreshPolicy,
    pub refresh_interval_label: String,
    pub protocol_label: String,
    pub notify_on_full: bool,
    pub show_in_widget: bool,
}

/// Per-device polling policy supporting adaptive cadence and manual intervals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshPolicy {
    Adaptive,
    Seconds(u32),
}

impl RefreshPolicy {
    /// Computes effective polling interval in seconds for `dev` (`None` when offline).
    pub fn effective_seconds(self, dev: &DeviceSnapshot) -> Option<u32> {
        if dev.connection_state == ConnectionState::Offline {
            return None;
        }
        match self {
            Self::Seconds(s) => Some(s.max(5)),
            Self::Adaptive => {
                if dev.power_state == PowerState::Charging {
                    return Some(20);
                }
                match dev.battery {
                    BatteryLevel::Known(p) if p <= dev.urgent_threshold.max(5) => Some(30),
                    BatteryLevel::Known(p) if p <= dev.low_threshold => Some(60),
                    _ => Some(120),
                }
            }
        }
    }
}

/// Smart Do-Not-Disturb context detected from Windows focus/fullscreen state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DndState {
    Inactive,
    FullscreenGame,
    FocusSession,
    Presentation,
}

impl DeviceSnapshot {
    /// Classifies battery status for color & icon badges without falsifying 0% as offline.
    pub fn status(&self) -> BatteryStatus {
        if self.connection_state == ConnectionState::Offline {
            return BatteryStatus::Offline;
        }
        match self.power_state {
            PowerState::Charging => return BatteryStatus::Charging,
            PowerState::Full => return BatteryStatus::Full,
            _ => {}
        }
        match self.battery {
            BatteryLevel::Unknown | BatteryLevel::Unsupported => BatteryStatus::Unknown,
            BatteryLevel::Known(pct) => {
                let pct = pct.min(100);
                if pct <= self.critical_threshold {
                    BatteryStatus::Critical
                } else if pct <= self.low_threshold {
                    BatteryStatus::Low
                } else {
                    BatteryStatus::Normal
                }
            }
        }
    }
}

/// Core 8 widget styles defined in Section 6 of the UI manual.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetStyle {
    Numeric,
    Inline,
    Array,
    Ring,
    Fill,
    Linear,
    Endurance,
    Compact,
}

impl WidgetStyle {
    pub const ALL: [Self; 8] = [
        Self::Numeric,
        Self::Inline,
        Self::Array,
        Self::Ring,
        Self::Fill,
        Self::Linear,
        Self::Endurance,
        Self::Compact,
    ];

    pub fn name(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Self::Numeric, Locale::ZhCn) => "Numeric 极简数字",
            (Self::Numeric, Locale::EnUs) => "Numeric",
            (Self::Inline, Locale::ZhCn) => "Inline 图标数字",
            (Self::Inline, Locale::EnUs) => "Inline",
            (Self::Array, Locale::ZhCn) => "Array 数字阵列",
            (Self::Array, Locale::EnUs) => "Array",
            (Self::Ring, Locale::ZhCn) => "Ring 环形电量",
            (Self::Ring, Locale::EnUs) => "Ring",
            (Self::Fill, Locale::ZhCn) => "Fill 图标渐变",
            (Self::Fill, Locale::EnUs) => "Fill",
            (Self::Linear, Locale::ZhCn) => "Linear 微型条",
            (Self::Linear, Locale::EnUs) => "Linear",
            (Self::Endurance, Locale::ZhCn) => "Endurance 预计续航",
            (Self::Endurance, Locale::EnUs) => "Endurance",
            (Self::Compact, Locale::ZhCn) => "Compact 双行阵列",
            (Self::Compact, Locale::EnUs) => "Compact",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
    HighContrast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropMode {
    Acrylic,
    Mica,
    Solid,
    AlphaGrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    ZhCn,
    EnUs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlyoutMode {
    Compact,
    Detailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlState {
    Normal,
    Hover,
    Pressed,
    Focused,
    Disabled,
    Selected,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_device(battery: BatteryLevel, power: PowerState, conn: ConnectionState) -> DeviceSnapshot {
        DeviceSnapshot {
            id: "gamesir-g7-pro".to_string(),
            name: "GameSir G7 Pro".to_string(),
            kind: DeviceKind::Gamepad,
            connection: ConnectionKind::Dongle24G,
            connection_state: conn,
            battery,
            power_state: power,
            endurance: EnduranceEstimate::ExactHours(18),
            low_threshold: 20,
            critical_threshold: 10,
            urgent_threshold: 4,
            refresh_policy: RefreshPolicy::Adaptive,
            refresh_interval_label: "自适应".to_string(),
            protocol_label: "2.4GHz HID".to_string(),
            notify_on_full: true,
            show_in_widget: true,
        }
    }

    #[test]
    fn rect_sanitize_guards_invalid_values() {
        let r = RectF::new(f32::NAN, 10.0, -5.0, f32::INFINITY).sanitize();
        assert_eq!(r, RectF::new(0.0, 10.0, 0.0, 0.0));
        assert!(RectF::new(0.0, 0.0, 10.0, 10.0).contains(PointF::new(5.0, 5.0)));
    }

    #[test]
    fn color_hex_parsing_works() {
        let c = Color::from_hex_rgba(0xFFFFFF14);
        assert!((c.r - 1.0).abs() < 1e-4);
        assert!((c.a - (0x14 as f32 / 255.0)).abs() < 1e-4);
    }

    #[test]
    fn battery_status_distinguishes_zero_offline_unknown_and_charging() {
        assert_eq!(
            sample_device(BatteryLevel::Known(0), PowerState::Discharging, ConnectionState::Online).status(),
            BatteryStatus::Critical
        );
        assert_eq!(
            sample_device(BatteryLevel::Known(15), PowerState::Discharging, ConnectionState::Online).status(),
            BatteryStatus::Low
        );
        assert_eq!(
            sample_device(BatteryLevel::Known(86), PowerState::Discharging, ConnectionState::Online).status(),
            BatteryStatus::Normal
        );
        assert_eq!(
            sample_device(BatteryLevel::Known(86), PowerState::Charging, ConnectionState::Online).status(),
            BatteryStatus::Charging
        );
        assert_eq!(
            sample_device(BatteryLevel::Known(100), PowerState::Full, ConnectionState::Online).status(),
            BatteryStatus::Full
        );
        assert_eq!(
            sample_device(BatteryLevel::Unknown, PowerState::Unknown, ConnectionState::Online).status(),
            BatteryStatus::Unknown
        );
        assert_eq!(
            sample_device(BatteryLevel::Known(86), PowerState::Discharging, ConnectionState::Offline).status(),
            BatteryStatus::Offline
        );
    }

    #[test]
    fn adaptive_refresh_policy_scales_by_battery_and_state() {
        let normal = sample_device(BatteryLevel::Known(86), PowerState::Discharging, ConnectionState::Online);
        assert_eq!(RefreshPolicy::Adaptive.effective_seconds(&normal), Some(120));

        let low = sample_device(BatteryLevel::Known(18), PowerState::Discharging, ConnectionState::Online);
        assert_eq!(RefreshPolicy::Adaptive.effective_seconds(&low), Some(60));

        let urgent = sample_device(BatteryLevel::Known(4), PowerState::Discharging, ConnectionState::Online);
        assert_eq!(RefreshPolicy::Adaptive.effective_seconds(&urgent), Some(30));

        let charging = sample_device(BatteryLevel::Known(60), PowerState::Charging, ConnectionState::Online);
        assert_eq!(RefreshPolicy::Adaptive.effective_seconds(&charging), Some(20));

        let offline = sample_device(BatteryLevel::Known(60), PowerState::Discharging, ConnectionState::Offline);
        assert_eq!(RefreshPolicy::Adaptive.effective_seconds(&offline), None);
    }
}
