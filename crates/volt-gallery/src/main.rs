//! Volt Control Gallery — standalone UI testing & fine-tuning program (development-only).
//! Exercises every Volt UI primitive, geometric icon, widget style, DPI scale, theme, and backdrop
//! without linking `volt-core` hardware drivers or shipping in `volt-app`.

use std::time::Instant;
use volt_model::{
    BackdropMode, BatteryLevel, Color, ConnectionKind, ConnectionState, ControlState, DeviceKind,
    DeviceSnapshot, DndState, EnduranceEstimate, FlyoutMode, Locale, PointF, PowerState, RectF,
    RefreshPolicy, ThemeMode, WidgetStyle,
};
use volt_ui::anim::{Tween, detect_system_animations_enabled};
use volt_ui::controls::{
    draw_battery_ring, draw_battery_ring_animated, draw_button, draw_device_outline_icon,
    draw_device_row, draw_filled_device_icon, draw_icon_button, draw_progress_bar_animated,
    draw_segmented_control, draw_segmented_control_animated, draw_toggle_switch,
    draw_toggle_switch_animated,
};
use volt_ui::dwm::apply_window_chrome;
use volt_ui::icons::{GlyphKind, draw_glyph};
use volt_ui::layout::{HitId, InteractionState, NodeKind};
use volt_ui::pixel::dpi_scale;
use volt_ui::typography::{HAlign, TextStyle, VAlign};
use volt_ui::widgets::{
    draw_capsule_widget, draw_classic_battery_widget, draw_color_swatch, draw_mini_bar_card_widget,
    draw_quad_grid_widget, draw_soft_tile_widget, draw_widget_style,
};
use volt_ui::{D2dCanvas, ThemeTokens};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetDpiForWindow,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VK_ESCAPE, VK_RETURN, VK_SHIFT, VK_SPACE, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DispatchMessageW,
    GetClientRect, GetMessageW, IDC_ARROW, KillTimer, LoadCursorW, MSG, PostQuitMessage,
    RegisterClassExW, SPI_GETWORKAREA, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetTimer, SetWindowPos, ShowWindow, SystemParametersInfoW,
    TranslateMessage, WINDOW_EX_STYLE, WM_CREATE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETTINGCHANGE, WM_SIZE,
    WM_TIMER, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};
use windows::core::w;

const WM_MOUSELEAVE: u32 = 0x02A3;
const ANIM_TIMER_ID: usize = 1;

// Hit ID ranges
const ID_THEME_BASE: u32 = 100;
const ID_BACKDROP_BASE: u32 = 120;
const ID_ACCENT_BASE: u32 = 140;
const ID_LOCALE_BASE: u32 = 160;
const ID_BATTERY_PRESET_BASE: u32 = 200;
const ID_TOGGLE_FLICKER: u32 = 300;
const ID_TOGGLE_DISABLED: u32 = 301;
const ID_TOGGLE_CHARGING: u32 = 302;
const ID_TOGGLE_ANIMATIONS: u32 = 303;
const ID_TOGGLE_DND: u32 = 304;
const ID_TAB_BASE: u32 = 400;

// Interactive controls inside Tabs 1 & 5
const ID_DEMO_TOGGLE_1: u32 = 500;
const ID_DEMO_TOGGLE_2: u32 = 501;
const ID_DEMO_BTN_PRIMARY: u32 = 502;
const ID_DEMO_ICON_BTN: u32 = 503;
const ID_DEMO_SEG_BASE: u32 = 520;
const ID_DEMO_ROW_BASE: u32 = 540;

const ID_FLYOUT_REFRESH: u32 = 600;
const ID_FLYOUT_SETTINGS: u32 = 601;
const ID_FLYOUT_PIN: u32 = 602;
const ID_FLYOUT_MODE_BASE: u32 = 605;
const ID_FLYOUT_ROW_BASE: u32 = 610;
const ID_DEV_REFRESH_SEG: u32 = 640;
const ID_DEV_THRESHOLD_SEG: u32 = 650;
const ID_DEV_NOTIFY_FULL: u32 = 660;
const ID_DEV_SHOW_WIDGET: u32 = 661;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GalleryTab {
    Controls = 0,
    Rings = 1,
    IconsAndFill = 2,
    WidgetStyles = 3,
    FlyoutPreview = 4,
}

impl GalleryTab {
    const ALL: [Self; 5] = [
        Self::Controls,
        Self::Rings,
        Self::IconsAndFill,
        Self::WidgetStyles,
        Self::FlyoutPreview,
    ];

    fn label(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Self::Controls, Locale::ZhCn) => "1 基础控件",
            (Self::Controls, Locale::EnUs) => "1 Controls",
            (Self::Rings, Locale::ZhCn) => "2 电量圆环",
            (Self::Rings, Locale::EnUs) => "2 Rings",
            (Self::IconsAndFill, Locale::ZhCn) => "3 图标与填充",
            (Self::IconsAndFill, Locale::EnUs) => "3 Icons & Fill",
            (Self::WidgetStyles, Locale::ZhCn) => "4 组件样式库",
            (Self::WidgetStyles, Locale::EnUs) => "4 Widgets",
            (Self::FlyoutPreview, Locale::ZhCn) => "5 面板预览",
            (Self::FlyoutPreview, Locale::EnUs) => "5 Flyout",
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum BatteryPreset {
    Pct(u8),
    Unknown,
    Charging,
    Full,
    Offline,
}

const BATTERY_PRESETS: &[(&str, BatteryPreset)] = &[
    ("0%", BatteryPreset::Pct(0)),
    ("1%", BatteryPreset::Pct(1)),
    ("4%", BatteryPreset::Pct(4)),
    ("10%", BatteryPreset::Pct(10)),
    ("15%", BatteryPreset::Pct(15)),
    ("20%", BatteryPreset::Pct(20)),
    ("50%", BatteryPreset::Pct(50)),
    ("75%", BatteryPreset::Pct(75)),
    ("86%", BatteryPreset::Pct(86)),
    ("99%", BatteryPreset::Pct(99)),
    ("100%", BatteryPreset::Pct(100)),
    ("未知", BatteryPreset::Unknown),
    ("充电", BatteryPreset::Charging),
    ("已满", BatteryPreset::Full),
    ("离线", BatteryPreset::Offline),
];

const ACCENT_PRESETS: &[(&str, Option<u32>)] = &[
    ("系统", None),
    ("晴蓝", Some(0x78B7F0)),
    ("鼠尾草", Some(0x7CC8A3)),
    ("冷灰", Some(0x94A3B8)),
    ("暖砂", Some(0xDFB474)),
];

const REFRESH_SEG_OPTIONS: &[&str] = &["自适应", "30秒", "2分钟", "5分钟"];
const REFRESH_SEG_POLICIES: &[RefreshPolicy] = &[
    RefreshPolicy::Adaptive,
    RefreshPolicy::Seconds(30),
    RefreshPolicy::Seconds(120),
    RefreshPolicy::Seconds(300),
];
const THRESHOLD_SEG_VALUES: &[u8] = &[0, 15, 20, 30];
const THRESHOLD_SEG_LABELS: &[&str] = &["关闭", "15%", "20%", "30%"];

struct GalleryApp {
    canvas: D2dCanvas,
    interaction: InteractionState,
    tracking_mouse: bool,
    width_px: i32,
    height_px: i32,
    dpi: f32,
    theme_mode: ThemeMode,
    backdrop: BackdropMode,
    accent_idx: usize,
    locale: Locale,
    active_tab: GalleryTab,
    preset_idx: usize,
    flicker_toggle: bool,
    preview_disabled: bool,
    force_charging_badge: bool,
    animations_enabled: bool,
    dnd_state: DndState,
    demo_toggle_1: bool,
    demo_toggle_2: bool,
    demo_seg_idx: usize,
    demo_btn_clicks: u32,
    flyout_pinned: bool,
    flyout_mode: FlyoutMode,
    flyout_expanded_device: Option<usize>,
    devices: Vec<DeviceSnapshot>,
    last_paint_us: u128,
    timer_running: bool,
    tab_anim: Tween,
    theme_anim: Tween,
    backdrop_anim: Tween,
    flyout_mode_anim: Tween,
    demo_t1_anim: Tween,
    demo_t2_anim: Tween,
    demo_seg_anim: Tween,
    inspect_pct_anim: Tween,
    accordion_anim: Tween,
}

impl GalleryApp {
    fn new(dpi: f32) -> windows::core::Result<Self> {
        let canvas = D2dCanvas::new()?;
        let devices = default_mock_devices();
        let animations_enabled = detect_system_animations_enabled();
        Ok(Self {
            canvas,
            interaction: InteractionState::default(),
            tracking_mouse: false,
            width_px: 1240,
            height_px: 820,
            dpi,
            theme_mode: ThemeMode::System,
            backdrop: BackdropMode::Mica,
            accent_idx: 0,
            locale: Locale::ZhCn,
            active_tab: GalleryTab::Controls,
            preset_idx: 8, // 86%
            flicker_toggle: false,
            preview_disabled: false,
            force_charging_badge: false,
            animations_enabled,
            dnd_state: DndState::Inactive,
            demo_toggle_1: true,
            demo_toggle_2: false,
            demo_seg_idx: 1,
            demo_btn_clicks: 0,
            flyout_pinned: false,
            flyout_mode: FlyoutMode::Detailed,
            flyout_expanded_device: Some(2),
            devices,
            last_paint_us: 0,
            timer_running: false,
            tab_anim: Tween::new(0.0),
            theme_anim: Tween::new(0.0),
            backdrop_anim: Tween::new(0.0),
            flyout_mode_anim: Tween::new(1.0),
            demo_t1_anim: Tween::new(1.0),
            demo_t2_anim: Tween::new(0.0),
            demo_seg_anim: Tween::new(1.0),
            inspect_pct_anim: Tween::new(86.0),
            accordion_anim: Tween::new(1.0),
        })
    }

    fn any_anim_active(&self) -> bool {
        self.tab_anim.is_active()
            || self.theme_anim.is_active()
            || self.backdrop_anim.is_active()
            || self.flyout_mode_anim.is_active()
            || self.demo_t1_anim.is_active()
            || self.demo_t2_anim.is_active()
            || self.demo_seg_anim.is_active()
            || self.inspect_pct_anim.is_active()
            || self.accordion_anim.is_active()
    }

    fn step_animations(&mut self) -> bool {
        let now = Instant::now();
        let mut active = false;
        active |= self.tab_anim.step(now);
        active |= self.theme_anim.step(now);
        active |= self.backdrop_anim.step(now);
        active |= self.flyout_mode_anim.step(now);
        active |= self.demo_t1_anim.step(now);
        active |= self.demo_t2_anim.step(now);
        active |= self.demo_seg_anim.step(now);
        active |= self.inspect_pct_anim.step(now);
        active |= self.accordion_anim.step(now);
        active
    }

    fn sync_anim_timer(&mut self, hwnd: HWND) {
        if hwnd.0.is_null() {
            return;
        }
        let need = self.any_anim_active();
        if need && !self.timer_running {
            unsafe {
                let _ = SetTimer(Some(hwnd), ANIM_TIMER_ID, 16, None);
            }
            self.timer_running = true;
        } else if !need && self.timer_running {
            unsafe {
                let _ = KillTimer(Some(hwnd), ANIM_TIMER_ID);
            }
            self.timer_running = false;
        }
    }

    fn theme(&self) -> ThemeTokens {
        let accent = ACCENT_PRESETS[self.accent_idx].1.map(Color::from_hex_rgb);
        ThemeTokens::resolve(self.theme_mode, accent)
    }

    fn inspect_device(&self) -> DeviceSnapshot {
        let mut dev = self.devices[0].clone();
        if self.flicker_toggle {
            dev.battery = BatteryLevel::Known(100);
            dev.power_state = PowerState::Discharging;
            dev.connection_state = ConnectionState::Online;
            return dev;
        }
        match BATTERY_PRESETS[self.preset_idx].1 {
            BatteryPreset::Pct(p) => {
                dev.battery = BatteryLevel::Known(p);
                dev.power_state = if self.force_charging_badge {
                    PowerState::Charging
                } else {
                    PowerState::Discharging
                };
                dev.connection_state = ConnectionState::Online;
            }
            BatteryPreset::Unknown => {
                dev.battery = BatteryLevel::Unknown;
                dev.power_state = PowerState::Unknown;
                dev.connection_state = ConnectionState::Online;
                dev.endurance = EnduranceEstimate::None;
            }
            BatteryPreset::Charging => {
                dev.battery = BatteryLevel::Known(68);
                dev.power_state = PowerState::Charging;
                dev.connection_state = ConnectionState::Online;
                dev.endurance = EnduranceEstimate::Charging;
            }
            BatteryPreset::Full => {
                dev.battery = BatteryLevel::Known(100);
                dev.power_state = PowerState::Full;
                dev.connection_state = ConnectionState::Online;
                dev.endurance = EnduranceEstimate::Charging;
            }
            BatteryPreset::Offline => {
                dev.battery = BatteryLevel::Known(45);
                dev.power_state = PowerState::Unknown;
                dev.connection_state = ConnectionState::Offline;
                dev.endurance = EnduranceEstimate::Unavailable;
            }
        }
        dev
    }

    fn widget_devices(&self) -> Vec<DeviceSnapshot> {
        let mut list = self.devices.clone();
        list[0] = self.inspect_device();
        list
    }

    fn paint_to_hdc(&mut self, hdc: Option<windows::Win32::Graphics::Gdi::HDC>) -> windows::core::Result<()> {
        let t0 = Instant::now();
        let theme = self.theme();
        let scale = dpi_scale(self.dpi);
        let width_dip = (self.width_px as f32 / scale).max(320.0);
        let height_dip = (self.height_px as f32 / scale).max(320.0);
        let dpi = self.dpi;
        let backdrop = self.backdrop;

        let inspect = self.inspect_device();
        let widget_devs = self.widget_devices();
        let pws_mb = read_private_working_set_mb();

        let theme_mode = self.theme_mode;
        let accent_idx = self.accent_idx;
        let locale = self.locale;
        let active_tab = self.active_tab;
        let preset_idx = self.preset_idx;
        let flicker_toggle = self.flicker_toggle;
        let preview_disabled = self.preview_disabled;
        let force_charging_badge = self.force_charging_badge;
        let animations_enabled = self.animations_enabled;
        let dnd_state = self.dnd_state;
        let timer_running = self.timer_running;
        let tab_pos = self.tab_anim.current;
        let theme_pos = self.theme_anim.current;
        let backdrop_pos = self.backdrop_anim.current;
        let flyout_mode_pos = self.flyout_mode_anim.current;
        let demo_t1_pos = self.demo_t1_anim.current;
        let demo_t2_pos = self.demo_t2_anim.current;
        let demo_seg_pos = self.demo_seg_anim.current;
        let inspect_pct_pos = self.inspect_pct_anim.current;
        let accordion_pos = self.accordion_anim.current;
        let demo_toggle_1 = self.demo_toggle_1;
        let demo_toggle_2 = self.demo_toggle_2;
        let demo_seg_idx = self.demo_seg_idx;
        let demo_btn_clicks = self.demo_btn_clicks;
        let flyout_pinned = self.flyout_pinned;
        let flyout_mode = self.flyout_mode;
        let flyout_expanded_device = self.flyout_expanded_device;
        let devices = self.devices.clone();
        let last_paint_us = self.last_paint_us;

        self.interaction.begin_layout();
        let interaction = &mut self.interaction;

        let res = self.canvas.render_frame(
            hdc,
            self.width_px,
            self.height_px,
            dpi,
            backdrop,
            &theme,
            |canvas| {
                let sidebar_w = 256.0;
                let sidebar_rect = RectF::new(0.0, 0.0, sidebar_w, height_dip);
                canvas.fill_rect(sidebar_rect, theme.surface.with_alpha(if theme.is_dark { 0.03 } else { 0.45 }));
                canvas.draw_line_snapped(
                    PointF::new(sidebar_w, 0.0),
                    PointF::new(sidebar_w, height_dip),
                    1.0,
                    dpi,
                    theme.divider,
                );

                draw_sidebar(
                    canvas,
                    interaction,
                    &theme,
                    dpi,
                    sidebar_rect,
                    theme_mode,
                    theme_pos,
                    backdrop,
                    backdrop_pos,
                    accent_idx,
                    locale,
                    preset_idx,
                    flicker_toggle,
                    preview_disabled,
                    force_charging_badge,
                    animations_enabled,
                    dnd_state,
                    timer_running,
                    pws_mb,
                    last_paint_us,
                );

                let content_x = sidebar_w + 20.0;
                let content_w = (width_dip - content_x - 20.0).max(320.0);
                let tab_bar = RectF::new(content_x, 16.0, content_w, 32.0);
                draw_tab_bar(canvas, interaction, &theme, dpi, tab_bar, active_tab, tab_pos, locale);

                let stage = RectF::new(
                    content_x,
                    tab_bar.bottom() + 16.0,
                    content_w,
                    (height_dip - tab_bar.bottom() - 30.0).max(200.0),
                );

                match active_tab {
                    GalleryTab::Controls => draw_tab_controls(
                        canvas,
                        interaction,
                        &theme,
                        dpi,
                        stage,
                        &inspect,
                        &widget_devs,
                        locale,
                        demo_toggle_1,
                        demo_t1_pos,
                        demo_toggle_2,
                        demo_t2_pos,
                        demo_seg_idx,
                        demo_seg_pos,
                        demo_btn_clicks,
                        preview_disabled,
                        inspect_pct_pos,
                    ),
                    GalleryTab::Rings => {
                        draw_tab_rings(canvas, &theme, dpi, stage, &inspect, inspect_pct_pos, locale)
                    }
                    GalleryTab::IconsAndFill => {
                        draw_tab_icons_and_fill(canvas, &theme, dpi, stage, &inspect, locale)
                    }
                    GalleryTab::WidgetStyles => {
                        draw_tab_widget_styles(canvas, &theme, dpi, stage, &inspect, &widget_devs, locale)
                    }
                    GalleryTab::FlyoutPreview => draw_tab_flyout_preview(
                        canvas,
                        interaction,
                        &theme,
                        dpi,
                        stage,
                        &devices,
                        locale,
                        flyout_pinned,
                        flyout_mode,
                        flyout_mode_pos,
                        flyout_expanded_device,
                        accordion_pos,
                        dnd_state,
                    ),
                }
            },
        );

        self.last_paint_us = t0.elapsed().as_micros();
        res
    }

    fn activate_node(&mut self, hwnd: HWND, id: HitId) -> bool {
        let mut chrome_dirty = false;
        let anim = self.animations_enabled;
        match id.0 {
            x if (ID_THEME_BASE..ID_THEME_BASE + 4).contains(&x) => {
                let idx = x - ID_THEME_BASE;
                self.theme_mode = match idx {
                    0 => ThemeMode::System,
                    1 => ThemeMode::Dark,
                    2 => ThemeMode::Light,
                    _ => ThemeMode::HighContrast,
                };
                self.theme_anim.set_target(idx as f32, 140, anim);
                chrome_dirty = true;
            }
            x if (ID_BACKDROP_BASE..ID_BACKDROP_BASE + 4).contains(&x) => {
                let idx = x - ID_BACKDROP_BASE;
                self.backdrop = match idx {
                    0 => BackdropMode::Mica,
                    1 => BackdropMode::Acrylic,
                    2 => BackdropMode::Solid,
                    _ => BackdropMode::AlphaGrid,
                };
                self.backdrop_anim.set_target(idx as f32, 140, anim);
                chrome_dirty = true;
            }
            x if (ID_ACCENT_BASE..ID_ACCENT_BASE + ACCENT_PRESETS.len() as u32).contains(&x) => {
                self.accent_idx = (x - ID_ACCENT_BASE) as usize;
            }
            x if (ID_LOCALE_BASE..ID_LOCALE_BASE + 2).contains(&x) => {
                self.locale = if x == ID_LOCALE_BASE {
                    Locale::ZhCn
                } else {
                    Locale::EnUs
                };
            }
            x if (ID_BATTERY_PRESET_BASE..ID_BATTERY_PRESET_BASE + BATTERY_PRESETS.len() as u32)
                .contains(&x) =>
            {
                self.preset_idx = (x - ID_BATTERY_PRESET_BASE) as usize;
                self.flicker_toggle = false;
                let target_pct = self.inspect_device().battery.percent().unwrap_or(0) as f32;
                self.inspect_pct_anim.set_target(target_pct, 220, anim);
            }
            ID_TOGGLE_FLICKER => {
                self.flicker_toggle = !self.flicker_toggle;
                if !self.flicker_toggle {
                    self.preset_idx = 9; // 99%
                }
                let target_pct = self.inspect_device().battery.percent().unwrap_or(0) as f32;
                self.inspect_pct_anim.set_target(target_pct, 180, anim);
            }
            ID_TOGGLE_DISABLED => self.preview_disabled = !self.preview_disabled,
            ID_TOGGLE_CHARGING => self.force_charging_badge = !self.force_charging_badge,
            ID_TOGGLE_ANIMATIONS => {
                self.animations_enabled = !self.animations_enabled;
                if !self.animations_enabled {
                    // Snap all active tweens immediately when user disables animations
                    let t_tab = self.tab_anim.target();
                    self.tab_anim.set_target(t_tab, 0, false);
                    let t_th = self.theme_anim.target();
                    self.theme_anim.set_target(t_th, 0, false);
                    let t_bd = self.backdrop_anim.target();
                    self.backdrop_anim.set_target(t_bd, 0, false);
                    let t_fm = self.flyout_mode_anim.target();
                    self.flyout_mode_anim.set_target(t_fm, 0, false);
                    let t_1 = self.demo_t1_anim.target();
                    self.demo_t1_anim.set_target(t_1, 0, false);
                    let t_2 = self.demo_t2_anim.target();
                    self.demo_t2_anim.set_target(t_2, 0, false);
                    let t_seg = self.demo_seg_anim.target();
                    self.demo_seg_anim.set_target(t_seg, 0, false);
                    let t_pct = self.inspect_pct_anim.target();
                    self.inspect_pct_anim.set_target(t_pct, 0, false);
                    let t_acc = self.accordion_anim.target();
                    self.accordion_anim.set_target(t_acc, 0, false);
                }
            }
            ID_TOGGLE_DND => {
                self.dnd_state = if self.dnd_state == DndState::Inactive {
                    DndState::FullscreenGame
                } else {
                    DndState::Inactive
                };
            }
            x if (ID_TAB_BASE..ID_TAB_BASE + 5).contains(&x) => {
                let idx = (x - ID_TAB_BASE) as usize;
                self.active_tab = GalleryTab::ALL[idx];
                self.tab_anim.set_target(idx as f32, 150, anim);
            }
            ID_DEMO_TOGGLE_1 => {
                self.demo_toggle_1 = !self.demo_toggle_1;
                self.demo_t1_anim
                    .set_target(if self.demo_toggle_1 { 1.0 } else { 0.0 }, 140, anim);
            }
            ID_DEMO_TOGGLE_2 => {
                self.demo_toggle_2 = !self.demo_toggle_2;
                self.demo_t2_anim
                    .set_target(if self.demo_toggle_2 { 1.0 } else { 0.0 }, 140, anim);
            }
            x if (ID_DEMO_SEG_BASE..ID_DEMO_SEG_BASE + 4).contains(&x) => {
                let idx = (x - ID_DEMO_SEG_BASE) as usize;
                self.demo_seg_idx = idx;
                self.demo_seg_anim.set_target(idx as f32, 150, anim);
            }
            ID_DEMO_BTN_PRIMARY | ID_DEMO_ICON_BTN => {
                self.demo_btn_clicks = self.demo_btn_clicks.wrapping_add(1);
            }
            ID_FLYOUT_PIN => self.flyout_pinned = !self.flyout_pinned,
            ID_FLYOUT_REFRESH | ID_FLYOUT_SETTINGS => {
                self.demo_btn_clicks = self.demo_btn_clicks.wrapping_add(1);
            }
            x if (ID_FLYOUT_MODE_BASE..ID_FLYOUT_MODE_BASE + 2).contains(&x) => {
                let idx = x - ID_FLYOUT_MODE_BASE;
                self.flyout_mode = if idx == 0 {
                    FlyoutMode::Compact
                } else {
                    FlyoutMode::Detailed
                };
                self.flyout_mode_anim.set_target(idx as f32, 150, anim);
            }
            x if (ID_FLYOUT_ROW_BASE..ID_FLYOUT_ROW_BASE + 8).contains(&x) => {
                let idx = (x - ID_FLYOUT_ROW_BASE) as usize;
                if idx < self.devices.len() {
                    if self.flyout_expanded_device == Some(idx) {
                        self.flyout_expanded_device = None;
                        self.accordion_anim.set_target(0.0, 170, anim);
                    } else {
                        self.flyout_expanded_device = Some(idx);
                        self.accordion_anim = Tween::new(0.0);
                        self.accordion_anim.set_target(1.0, 170, anim);
                    }
                }
            }
            x if (ID_DEV_REFRESH_SEG..ID_DEV_REFRESH_SEG + 4).contains(&x) => {
                if let Some(idx) = self.flyout_expanded_device {
                    if let Some(dev) = self.devices.get_mut(idx) {
                        let s_idx = (x - ID_DEV_REFRESH_SEG) as usize;
                        dev.refresh_interval_label = REFRESH_SEG_OPTIONS[s_idx].to_string();
                        dev.refresh_policy = REFRESH_SEG_POLICIES[s_idx];
                    }
                }
            }
            x if (ID_DEV_THRESHOLD_SEG..ID_DEV_THRESHOLD_SEG + 4).contains(&x) => {
                if let Some(idx) = self.flyout_expanded_device {
                    if let Some(dev) = self.devices.get_mut(idx) {
                        dev.low_threshold = THRESHOLD_SEG_VALUES[(x - ID_DEV_THRESHOLD_SEG) as usize];
                    }
                }
            }
            ID_DEV_NOTIFY_FULL => {
                if let Some(idx) = self.flyout_expanded_device {
                    if let Some(dev) = self.devices.get_mut(idx) {
                        dev.notify_on_full = !dev.notify_on_full;
                    }
                }
            }
            ID_DEV_SHOW_WIDGET => {
                if let Some(idx) = self.flyout_expanded_device {
                    if let Some(dev) = self.devices.get_mut(idx) {
                        dev.show_in_widget = !dev.show_in_widget;
                    }
                }
            }
            _ => return false,
        }

        if chrome_dirty && !hwnd.0.is_null() {
            let theme = self.theme();
            apply_window_chrome(hwnd, theme.is_dark, self.backdrop);
        }
        self.sync_anim_timer(hwnd);
        true
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_sidebar(
    canvas: &D2dCanvas,
    interaction: &mut InteractionState,
    theme: &ThemeTokens,
    dpi: f32,
    area: RectF,
    theme_mode: ThemeMode,
    theme_pos: f32,
    backdrop: BackdropMode,
    backdrop_pos: f32,
    accent_idx: usize,
    locale: Locale,
    preset_idx: usize,
    flicker_toggle: bool,
    preview_disabled: bool,
    force_charging_badge: bool,
    animations_enabled: bool,
    dnd_state: DndState,
    timer_running: bool,
    pws_mb: f64,
    last_paint_us: u128,
) {
    let pad = 16.0;
    let x = area.x + pad;
    let w = area.width - pad * 2.0;
    let mut y = area.y + 16.0;

    // Clean header
    draw_glyph(
        canvas,
        RectF::new(x, y + 2.0, 20.0, 20.0),
        GlyphKind::BatteryMini,
        theme.accent,
        1.4,
    );
    canvas.draw_text(
        "Volt Gallery",
        RectF::new(x + 26.0, y, w - 70.0, 24.0),
        TextStyle::PanelTitle,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    let badge_r = RectF::new(x + w - 48.0, y + 3.0, 48.0, 18.0);
    canvas.fill_rounded_rect(badge_r, 9.0, theme.recessed_bg);
    canvas.draw_text(
        "DEV",
        badge_r,
        TextStyle::TaskbarSub,
        theme.text_secondary,
        HAlign::Center,
        VAlign::Center,
        false,
        false,
    );
    y += 34.0;

    // Theme segmented control
    canvas.draw_text(
        if locale == Locale::ZhCn { "主题" } else { "Theme" },
        RectF::new(x, y, w, 16.0),
        TextStyle::Caption,
        theme.text_secondary,
        HAlign::Left,
        VAlign::Center,
        false,
        false,
    );
    y += 18.0;
    let theme_labels = if locale == Locale::ZhCn {
        ["系统", "深色", "浅色", "高对比"]
    } else {
        ["Sys", "Dark", "Light", "HiCon"]
    };
    let theme_idx = match theme_mode {
        ThemeMode::System => 0,
        ThemeMode::Dark => 1,
        ThemeMode::Light => 2,
        ThemeMode::HighContrast => 3,
    };
    draw_segmented_control_animated(
        canvas,
        interaction,
        theme,
        dpi,
        RectF::new(x, y, w, 28.0),
        &theme_labels,
        theme_idx,
        theme_pos,
        ID_THEME_BASE,
        true,
        false,
    );
    y += 38.0;

    // Backdrop segmented control
    canvas.draw_text(
        if locale == Locale::ZhCn { "系统材质" } else { "Backdrop" },
        RectF::new(x, y, w, 16.0),
        TextStyle::Caption,
        theme.text_secondary,
        HAlign::Left,
        VAlign::Center,
        false,
        false,
    );
    y += 18.0;
    let bd_labels = ["Mica", "Acrylic", "纯色", "透明格"];
    let bd_idx = match backdrop {
        BackdropMode::Mica => 0,
        BackdropMode::Acrylic => 1,
        BackdropMode::Solid => 2,
        BackdropMode::AlphaGrid => 3,
    };
    draw_segmented_control_animated(
        canvas,
        interaction,
        theme,
        dpi,
        RectF::new(x, y, w, 28.0),
        &bd_labels,
        bd_idx,
        backdrop_pos,
        ID_BACKDROP_BASE,
        true,
        false,
    );
    y += 40.0;

    // Accent swatches + Locale toggle
    canvas.draw_text(
        if locale == Locale::ZhCn { "强调色 & 语言" } else { "Accent & Locale" },
        RectF::new(x, y, w, 16.0),
        TextStyle::Caption,
        theme.text_secondary,
        HAlign::Left,
        VAlign::Center,
        false,
        false,
    );
    y += 20.0;

    let swatch_colors = [
        volt_ui::theme::detect_system_accent(),
        Color::from_hex_rgb(0x78B7F0),
        Color::from_hex_rgb(0x7CC8A3),
        Color::from_hex_rgb(0x94A3B8),
        Color::from_hex_rgb(0xDFB474),
    ];
    for (i, &c) in swatch_colors.iter().enumerate() {
        let r = RectF::new(x + i as f32 * 24.0, y + 2.0, 20.0, 20.0);
        let id = HitId(ID_ACCENT_BASE + i as u32);
        interaction.push(id, NodeKind::Pill, r, true, true);
        draw_color_swatch(canvas, theme, r, c, accent_idx == i);
    }

    draw_segmented_control(
        canvas,
        interaction,
        theme,
        dpi,
        RectF::new(x + w - 92.0, y, 92.0, 24.0),
        &["中文", "EN"],
        if locale == Locale::ZhCn { 0 } else { 1 },
        ID_LOCALE_BASE,
        true,
        false,
    );
    y += 36.0;

    // Battery test presets
    canvas.draw_text(
        if locale == Locale::ZhCn {
            "边界电量测试值"
        } else {
            "Battery Edge Presets"
        },
        RectF::new(x, y, w, 16.0),
        TextStyle::Caption,
        theme.text_secondary,
        HAlign::Left,
        VAlign::Center,
        false,
        false,
    );
    y += 20.0;

    let cols = 5;
    let bw = (w - 16.0) / cols as f32;
    for (i, (label, _)) in BATTERY_PRESETS.iter().enumerate() {
        let col = i % cols;
        let row = i / cols;
        let r = RectF::new(
            x + col as f32 * (bw + 4.0),
            y + row as f32 * 28.0,
            bw,
            24.0,
        );
        let id = HitId(ID_BATTERY_PRESET_BASE + i as u32);
        interaction.push(id, NodeKind::Pill, r, true, true);
        let st = interaction.state_for(id, true, preset_idx == i && !flicker_toggle);
        draw_button(canvas, theme, dpi, r, label, st);
    }
    let preset_rows = (BATTERY_PRESETS.len() + cols - 1) / cols;
    y += preset_rows as f32 * 26.0 + 10.0;

    // Quick debug & feature switches
    let toggles = [
        (
            ID_TOGGLE_FLICKER,
            if locale == Locale::ZhCn { "99% ↔ 100% 防抖" } else { "99↔100 Tabular" },
            flicker_toggle,
        ),
        (
            ID_TOGGLE_DISABLED,
            if locale == Locale::ZhCn { "预览禁用态" } else { "Disabled State" },
            preview_disabled,
        ),
        (
            ID_TOGGLE_CHARGING,
            if locale == Locale::ZhCn { "叠加充电徽标" } else { "Charging Badge" },
            force_charging_badge,
        ),
        (
            ID_TOGGLE_ANIMATIONS,
            if locale == Locale::ZhCn { "启用微动效 (可关闭)" } else { "Micro-Animations" },
            animations_enabled,
        ),
        (
            ID_TOGGLE_DND,
            if locale == Locale::ZhCn { "模拟全屏免打扰" } else { "Simulate Smart DND" },
            dnd_state != DndState::Inactive,
        ),
    ];

    for (raw_id, label, checked) in toggles {
        let row_r = RectF::new(x, y, w, 24.0);
        canvas.draw_text(
            label,
            RectF::new(row_r.x, row_r.y, row_r.width - 46.0, row_r.height),
            TextStyle::Caption,
            theme.text_primary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        let sw_r = RectF::new(row_r.right() - 40.0, row_r.y + 2.0, 40.0, 20.0);
        let id = HitId(raw_id);
        interaction.push(id, NodeKind::Toggle, sw_r, true, true);
        let st = interaction.state_for(id, true, false);
        draw_toggle_switch(canvas, theme, dpi, sw_r, checked, st);
        y += 27.0;
    }

    // Quiet bottom telemetry
    let foot_y = (area.bottom() - 52.0).max(y + 8.0);
    canvas.draw_line_snapped(
        PointF::new(x, foot_y),
        PointF::new(x + w, foot_y),
        1.0,
        dpi,
        theme.divider,
    );
    let scale_pct = (dpi / 96.0 * 100.0).round() as u32;
    let timer_lbl = if timer_running { "Anim" } else { "0 Timer" };
    canvas.draw_text(
        &format!("DPI {dpi:.0} ({scale_pct}%) · {last_paint_us} µs · {pws_mb:.1} MB · {timer_lbl}"),
        RectF::new(x, foot_y + 8.0, w, 16.0),
        TextStyle::Caption,
        theme.text_secondary,
        HAlign::Left,
        VAlign::Center,
        true,
        true,
    );
    canvas.draw_text(
        if locale == Locale::ZhCn {
            "1-5 切页 · Tab 焦点 · Space 触发"
        } else {
            "1-5 Tabs · Tab Focus · Space Act"
        },
        RectF::new(x, foot_y + 26.0, w, 16.0),
        TextStyle::Caption,
        theme.text_tertiary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
}

fn draw_tab_bar(
    canvas: &D2dCanvas,
    interaction: &mut InteractionState,
    theme: &ThemeTokens,
    dpi: f32,
    area: RectF,
    active_tab: GalleryTab,
    tab_pos: f32,
    locale: Locale,
) {
    let labels: Vec<&str> = GalleryTab::ALL.iter().map(|t| t.label(locale)).collect();
    draw_segmented_control_animated(
        canvas,
        interaction,
        theme,
        dpi,
        area,
        &labels,
        active_tab as usize,
        tab_pos,
        ID_TAB_BASE,
        true,
        false,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_tab_controls(
    canvas: &D2dCanvas,
    interaction: &mut InteractionState,
    theme: &ThemeTokens,
    dpi: f32,
    stage: RectF,
    inspect: &DeviceSnapshot,
    devices: &[DeviceSnapshot],
    locale: Locale,
    _demo_toggle_1: bool,
    demo_t1_pos: f32,
    _demo_toggle_2: bool,
    demo_t2_pos: f32,
    demo_seg_idx: usize,
    demo_seg_pos: f32,
    demo_btn_clicks: u32,
    preview_disabled: bool,
    inspect_pct_pos: f32,
) {
    let x = stage.x;
    let mut y = stage.y;
    let col_w = ((stage.width - 28.0) * 0.48).max(280.0);

    // A. Typography & Pixel Snap
    canvas.draw_text(
        if locale == Locale::ZhCn {
            "排版层级 & 像素对齐"
        } else {
            "Typography & Pixel Snapping"
        },
        RectF::new(x, y, col_w, 22.0),
        TextStyle::SectionTitle,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    y += 28.0;

    let typ_card = RectF::new(x, y, col_w, 160.0);
    canvas.fill_rounded_rect(typ_card, 8.0, theme.card_bg);
    canvas.stroke_rounded_rect(typ_card, 8.0, 1.0, dpi, theme.stroke_subtle);

    let val_num = inspect.battery.format_short(false);
    let val_unit = if matches!(inspect.battery, BatteryLevel::Known(_)) { "%" } else { "" };
    canvas.draw_value_with_unit(
        &val_num,
        val_unit,
        RectF::new(typ_card.x + 16.0, typ_card.y + 10.0, 110.0, 40.0),
        TextStyle::DisplayLarge,
        TextStyle::UnitSmall,
        theme.text_primary,
        theme.text_secondary,
        HAlign::Left,
    );
    canvas.draw_text(
        "Segoe UI Variable Display 26  +  Unit 12",
        RectF::new(typ_card.x + 120.0, typ_card.y + 16.0, typ_card.width - 134.0, 26.0),
        TextStyle::Caption,
        theme.text_secondary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );

    canvas.draw_line_snapped(
        PointF::new(typ_card.x + 16.0, typ_card.y + 58.0),
        PointF::new(typ_card.right() - 16.0, typ_card.y + 58.0),
        1.0,
        dpi,
        theme.divider,
    );

    let rows = [
        ("PanelTitle 15", TextStyle::PanelTitle, "外设电量 · Device Battery"),
        ("DeviceName 13.5", TextStyle::DeviceName, "GameSir G7 Pro 手柄"),
        ("TaskbarDigit 12.5 tnum", TextStyle::TaskbarDigit, "86%   99%   100%"),
        ("Endurance 11.5", TextStyle::Endurance, "2.4GHz · 约 42 小时"),
    ];
    let mut ty = typ_card.y + 66.0;
    for (tag, st, sample) in rows {
        canvas.draw_text(
            tag,
            RectF::new(typ_card.x + 16.0, ty, 140.0, 20.0),
            TextStyle::Caption,
            theme.text_tertiary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        canvas.draw_text(
            sample,
            RectF::new(typ_card.x + 158.0, ty, typ_card.width - 174.0, 22.0),
            st,
            theme.text_primary,
            HAlign::Left,
            VAlign::Center,
            true,
            true,
        );
        ty += 22.0;
    }

    // B. Interactive Controls
    y = typ_card.bottom() + 20.0;
    canvas.draw_text(
        if locale == Locale::ZhCn {
            "Fluent 开关、分段选择器与按钮"
        } else {
            "Fluent Switches, Segmented & Buttons"
        },
        RectF::new(x, y, col_w, 22.0),
        TextStyle::SectionTitle,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    y += 28.0;

    let cw = col_w - 32.0;
    let ctrl_card_h = if cw < 350.0 { 224.0 } else { 196.0 };
    let ctrl_card = RectF::new(x, y, col_w, ctrl_card_h);
    canvas.fill_rounded_rect(ctrl_card, 8.0, theme.card_bg);
    canvas.stroke_rounded_rect(ctrl_card, 8.0, 1.0, dpi, theme.stroke_subtle);

    let enabled = !preview_disabled;
    let cx = ctrl_card.x + 16.0;
    let mut cy = ctrl_card.y + 14.0;

    // Segmented control (glides smoothly when animations are enabled)
    draw_segmented_control_animated(
        canvas,
        interaction,
        theme,
        dpi,
        RectF::new(cx, cy, cw, 30.0),
        &["自适应", "30秒", "2分钟", "5分钟"],
        demo_seg_idx,
        demo_seg_pos,
        ID_DEMO_SEG_BASE,
        enabled,
        true,
    );
    cy += 42.0;

    // Two toggle switches (stack cleanly if column is narrow to prevent label overlap)
    let sw1_r = RectF::new(cx, cy, 40.0, 20.0);
    interaction.push(HitId(ID_DEMO_TOGGLE_1), NodeKind::Toggle, sw1_r, enabled, true);
    draw_toggle_switch_animated(
        canvas,
        theme,
        dpi,
        sw1_r,
        demo_t1_pos,
        interaction.state_for(HitId(ID_DEMO_TOGGLE_1), enabled, false),
    );
    canvas.draw_text(
        if demo_t1_pos > 0.5 { "充满时通知: 开" } else { "充满时通知: 关" },
        RectF::new(sw1_r.right() + 10.0, cy, 130.0, 20.0),
        TextStyle::SettingLabel,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );

    if cw < 350.0 {
        cy += 28.0;
        let sw2_r = RectF::new(cx, cy, 40.0, 20.0);
        interaction.push(HitId(ID_DEMO_TOGGLE_2), NodeKind::Toggle, sw2_r, enabled, true);
        draw_toggle_switch_animated(
            canvas,
            theme,
            dpi,
            sw2_r,
            demo_t2_pos,
            interaction.state_for(HitId(ID_DEMO_TOGGLE_2), enabled, false),
        );
        canvas.draw_text(
            if demo_t2_pos > 0.5 { "休眠暂停轮询: 开" } else { "休眠暂停轮询: 关" },
            RectF::new(sw2_r.right() + 10.0, cy, 140.0, 20.0),
            TextStyle::SettingLabel,
            theme.text_primary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );
    } else {
        let sw2_r = RectF::new(cx + cw * 0.5, cy, 40.0, 20.0);
        interaction.push(HitId(ID_DEMO_TOGGLE_2), NodeKind::Toggle, sw2_r, enabled, true);
        draw_toggle_switch_animated(
            canvas,
            theme,
            dpi,
            sw2_r,
            demo_t2_pos,
            interaction.state_for(HitId(ID_DEMO_TOGGLE_2), enabled, false),
        );
        canvas.draw_text(
            if demo_t2_pos > 0.5 { "休眠暂停轮询: 开" } else { "休眠暂停轮询: 关" },
            RectF::new(sw2_r.right() + 10.0, cy, 130.0, 20.0),
            TextStyle::SettingLabel,
            theme.text_primary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );
    }
    cy += 34.0;

    // Action buttons + icon buttons
    let btn_r = RectF::new(cx, cy, 136.0, 30.0);
    interaction.push(HitId(ID_DEMO_BTN_PRIMARY), NodeKind::Button, btn_r, enabled, true);
    draw_button(
        canvas,
        theme,
        dpi,
        btn_r,
        &format!("测试点击 ({demo_btn_clicks})"),
        interaction.state_for(HitId(ID_DEMO_BTN_PRIMARY), enabled, false),
    );

    let icon_btn_r = RectF::new(btn_r.right() + 10.0, cy, 30.0, 30.0);
    interaction.push(HitId(ID_DEMO_ICON_BTN), NodeKind::IconButton, icon_btn_r, enabled, true);
    draw_icon_button(
        canvas,
        theme,
        dpi,
        icon_btn_r,
        GlyphKind::Refresh,
        interaction.state_for(HitId(ID_DEMO_ICON_BTN), enabled, false),
        false,
    );
    draw_icon_button(
        canvas,
        theme,
        dpi,
        RectF::new(icon_btn_r.right() + 6.0, cy, 30.0, 30.0),
        GlyphKind::Settings,
        ControlState::Normal,
        false,
    );
    draw_icon_button(
        canvas,
        theme,
        dpi,
        RectF::new(icon_btn_r.right() + 42.0, cy, 30.0, 30.0),
        GlyphKind::Pin,
        ControlState::Normal,
        true,
    );
    cy += 42.0;

    // 6-state button preview
    let states = [
        ("Normal", ControlState::Normal),
        ("Hover", ControlState::Hover),
        ("Press", ControlState::Pressed),
        ("Focus", ControlState::Focused),
        ("Dis", ControlState::Disabled),
        ("Sel", ControlState::Selected),
    ];
    let sbw = ((cw - 25.0) / 6.0).max(38.0);
    for (i, (lbl, st)) in states.iter().enumerate() {
        draw_button(
            canvas,
            theme,
            dpi,
            RectF::new(cx + i as f32 * (sbw + 5.0), cy, sbw, 26.0),
            lbl,
            *st,
        );
    }

    // Live animated progress bar below controls card synced to inspect_pct_pos
    let bar_y = ctrl_card.bottom() + 14.0;
    canvas.draw_text(
        if locale == Locale::ZhCn { "电量条动效预览 (随左侧边界预设平滑过渡)" } else { "Animated ProgressBar" },
        RectF::new(x, bar_y, col_w - 60.0, 18.0),
        TextStyle::Caption,
        theme.text_secondary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    canvas.draw_text(
        &inspect.battery.format_short(true),
        RectF::new(x + col_w - 50.0, bar_y, 50.0, 18.0),
        TextStyle::Caption,
        theme.battery_text_color(inspect),
        HAlign::Right,
        VAlign::Center,
        true,
        false,
    );
    draw_progress_bar_animated(
        canvas,
        theme,
        dpi,
        RectF::new(x, bar_y + 22.0, col_w, 4.5),
        inspect,
        Some(inspect_pct_pos),
    );

    // Right column: DeviceRow & Mini Bar
    let rx = x + col_w + 24.0;
    let rw = (stage.right() - rx).max(280.0);
    let mut ry = stage.y;

    canvas.draw_text(
        if locale == Locale::ZhCn {
            "设备行卡片 (DeviceRow · 悬停/聚焦)"
        } else {
            "DeviceRow Cards"
        },
        RectF::new(rx, ry, rw, 22.0),
        TextStyle::SectionTitle,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    ry += 28.0;

    for (i, dev) in devices.iter().take(3).enumerate() {
        let row_r = RectF::new(rx, ry, rw, 62.0);
        let id = HitId(ID_DEMO_ROW_BASE + i as u32);
        interaction.push(id, NodeKind::DeviceRow, row_r, enabled, true);
        let st = interaction.state_for(id, enabled, false);
        draw_device_row(canvas, theme, dpi, row_r, dev, locale, st, FlyoutMode::Detailed, None);
        ry += 70.0;
    }

    ry += 12.0;
    canvas.draw_text(
        if locale == Locale::ZhCn {
            "迷你条 (Mini Bar)"
        } else {
            "Mini Bar"
        },
        RectF::new(rx, ry, rw, 22.0),
        TextStyle::SectionTitle,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    ry += 28.0;
    draw_mini_bar_card_widget(
        canvas,
        theme,
        dpi,
        RectF::new(rx, ry, rw, 114.0),
        devices,
    );
}

fn draw_tab_rings(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    stage: RectF,
    inspect: &DeviceSnapshot,
    inspect_pct_pos: f32,
    locale: Locale,
) {
    let x = stage.x;
    let mut y = stage.y;
    let w = stage.width;

    canvas.draw_text(
        if locale == Locale::ZhCn {
            "BatteryRing 环形电量 (动态预览 + 100% 居中适配 + 0% 无点接缝校验)"
        } else {
            "BatteryRing (Live Animated Preview + 100% Fit + 0%/100% Edge Matrix)"
        },
        RectF::new(x, y, w, 22.0),
        TextStyle::SectionTitle,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    y += 30.0;

    // Live animated ring banner synced to sidebar presets
    let live_bar = RectF::new(x, y, w, 78.0);
    canvas.fill_rounded_rect(live_bar, 8.0, theme.card_bg);
    canvas.stroke_rounded_rect(live_bar, 8.0, 1.0, dpi, theme.stroke_subtle);
    draw_battery_ring_animated(
        canvas,
        theme,
        dpi,
        RectF::new(live_bar.x + 16.0, live_bar.y + 8.0, 62.0, 62.0),
        inspect,
        2.8,
        false,
        Some(inspect_pct_pos),
    );
    draw_battery_ring_animated(
        canvas,
        theme,
        dpi,
        RectF::new(live_bar.x + 92.0, live_bar.y + 15.0, 48.0, 48.0),
        inspect,
        2.4,
        false,
        Some(inspect_pct_pos),
    );
    draw_battery_ring_animated(
        canvas,
        theme,
        dpi,
        RectF::new(live_bar.x + 154.0, live_bar.y + 25.0, 28.0, 28.0),
        inspect,
        1.9,
        true,
        Some(inspect_pct_pos),
    );
    canvas.draw_text(
        if locale == Locale::ZhCn {
            "点击左侧边界电量按钮（如 0% / 15% / 100%）观察圆弧平滑过渡与 100% 环内留白"
        } else {
            "Click sidebar battery presets (0% / 15% / 100%) to inspect arc transition & 100% padding"
        },
        RectF::new(live_bar.x + 200.0, live_bar.y, (live_bar.width - 216.0).max(120.0), live_bar.height),
        TextStyle::Caption,
        theme.text_secondary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    y += 90.0;

    let cases: &[(&str, BatteryLevel, PowerState, ConnectionState)] = &[
        ("0%", BatteryLevel::Known(0), PowerState::Discharging, ConnectionState::Online),
        ("1%", BatteryLevel::Known(1), PowerState::Discharging, ConnectionState::Online),
        ("4%", BatteryLevel::Known(4), PowerState::Discharging, ConnectionState::Online),
        ("10%", BatteryLevel::Known(10), PowerState::Discharging, ConnectionState::Online),
        ("15%", BatteryLevel::Known(15), PowerState::Discharging, ConnectionState::Online),
        ("20%", BatteryLevel::Known(20), PowerState::Discharging, ConnectionState::Online),
        ("49%", BatteryLevel::Known(49), PowerState::Discharging, ConnectionState::Online),
        ("50%", BatteryLevel::Known(50), PowerState::Discharging, ConnectionState::Online),
        ("51%", BatteryLevel::Known(51), PowerState::Discharging, ConnectionState::Online),
        ("86%", BatteryLevel::Known(86), PowerState::Discharging, ConnectionState::Online),
        ("99%", BatteryLevel::Known(99), PowerState::Discharging, ConnectionState::Online),
        ("100%", BatteryLevel::Known(100), PowerState::Discharging, ConnectionState::Online),
        ("充电", BatteryLevel::Known(72), PowerState::Charging, ConnectionState::Online),
        ("未知", BatteryLevel::Unknown, PowerState::Unknown, ConnectionState::Online),
        ("离线", BatteryLevel::Known(60), PowerState::Unknown, ConnectionState::Offline),
    ];

    let cols = if w >= 780.0 {
        5
    } else if w >= 560.0 {
        4
    } else {
        3
    };
    let gap = 12.0;
    let cw = ((w - gap * (cols as f32 - 1.0)) / cols as f32).max(110.0);
    let ch = 124.0;

    for (idx, (lbl, bat, pwr, conn)) in cases.iter().enumerate() {
        let mut dev = inspect.clone();
        dev.battery = *bat;
        dev.power_state = *pwr;
        dev.connection_state = *conn;

        let cx = x + (idx % cols) as f32 * (cw + gap);
        let cy = y + (idx / cols) as f32 * (ch + gap);
        let card = RectF::new(cx, cy, cw, ch);
        canvas.fill_rounded_rect(card, 8.0, theme.card_bg);
        canvas.stroke_rounded_rect(card, 8.0, 1.0, dpi, theme.stroke_subtle);

        let show_small = cw >= 136.0;
        let total_ring_w = if show_small { 48.0 + 10.0 + 26.0 + 10.0 + 18.0 } else { 48.0 + 12.0 + 26.0 };
        let rx0 = card.x + (card.width - total_ring_w) * 0.5;
        draw_battery_ring(
            canvas,
            theme,
            dpi,
            RectF::new(rx0, card.y + 18.0, 48.0, 48.0),
            &dev,
            2.6,
            false,
        );
        draw_battery_ring(
            canvas,
            theme,
            dpi,
            RectF::new(rx0 + 58.0, card.y + 29.0, 26.0, 26.0),
            &dev,
            1.9,
            true,
        );
        if show_small {
            draw_battery_ring(
                canvas,
                theme,
                dpi,
                RectF::new(rx0 + 94.0, card.y + 33.0, 18.0, 18.0),
                &dev,
                1.5,
                true,
            );
        }

        canvas.draw_text(
            lbl,
            RectF::new(card.x + 8.0, card.bottom() - 28.0, card.width - 16.0, 20.0),
            TextStyle::Caption,
            theme.text_secondary,
            HAlign::Center,
            VAlign::Center,
            true,
            false,
        );
    }
}

fn draw_tab_icons_and_fill(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    stage: RectF,
    inspect: &DeviceSnapshot,
    locale: Locale,
) {
    let x = stage.x;
    let mut y = stage.y;
    let w = stage.width;

    canvas.draw_text(
        if locale == Locale::ZhCn {
            "几何 Fluent 线性图标 (16 / 20 / 24 / 32 DIP) & 轮廓渐变填充矩阵"
        } else {
            "Geometric Fluent Outline Icons & Silhouette Gradient Fill"
        },
        RectF::new(x, y, w, 22.0),
        TextStyle::SectionTitle,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    y += 30.0;

    let kinds = [
        DeviceKind::Mouse,
        DeviceKind::Keyboard,
        DeviceKind::Headset,
        DeviceKind::Gamepad,
        DeviceKind::Earbuds,
        DeviceKind::Stylus,
        DeviceKind::Speaker,
    ];
    let pcts = [0u8, 15, 50, 86, 100];

    let row_h = 56.0;
    let label_w = 64.0;
    let outline_start_x = x + 14.0 + label_w;
    let outline_sizes: &[(f32, f32)] = &[(16.0, 1.05), (20.0, 1.15), (24.0, 1.20), (30.0, 1.32)];
    let outline_gap = 12.0;
    let outline_total_w: f32 = outline_sizes.iter().map(|(sz, _)| *sz).sum::<f32>()
        + outline_gap * (outline_sizes.len() as f32 - 1.0);
    let divider_x = outline_start_x + outline_total_w + 14.0;
    let fill_start_x = divider_x + 14.0;
    let slot_count = 6.0;
    let slot_w = ((x + w - 12.0 - fill_start_x) / slot_count).max(40.0);

    for (r_idx, kind) in kinds.iter().enumerate() {
        let ry = y + r_idx as f32 * (row_h + 6.0);
        let row_box = RectF::new(x, ry, w, row_h);
        canvas.fill_rounded_rect(row_box, 8.0, theme.card_bg);
        canvas.stroke_rounded_rect(row_box, 8.0, 1.0, dpi, theme.stroke_subtle);

        canvas.draw_text(
            kind.display_label(locale),
            RectF::new(x + 12.0, ry, label_w, row_h),
            TextStyle::DeviceName,
            theme.text_primary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );

        let mut ox = outline_start_x;
        for &(sz, sw) in outline_sizes {
            draw_device_outline_icon(
                canvas,
                RectF::new(ox, ry + (row_h - sz) * 0.5, sz, sz),
                *kind,
                theme.text_primary,
                sw,
            );
            ox += sz + outline_gap;
        }

        canvas.draw_line_snapped(
            PointF::new(divider_x, ry + 10.0),
            PointF::new(divider_x, ry + row_h - 10.0),
            1.0,
            dpi,
            theme.divider,
        );

        for (s_idx, &p) in pcts.iter().enumerate() {
            let sx = fill_start_x + s_idx as f32 * slot_w;
            let mut dev = inspect.clone();
            dev.kind = *kind;
            dev.battery = BatteryLevel::Known(p);
            dev.power_state = PowerState::Discharging;
            dev.connection_state = ConnectionState::Online;
            draw_filled_device_icon(
                canvas,
                theme,
                dpi,
                RectF::new(sx + (slot_w - 26.0) * 0.5, ry + 6.0, 26.0, 26.0),
                &dev,
            );
            canvas.draw_text(
                &format!("{p}%"),
                RectF::new(sx, ry + 34.0, slot_w, 16.0),
                TextStyle::Caption,
                theme.text_secondary,
                HAlign::Center,
                VAlign::Center,
                true,
                false,
            );
        }

        let live_x = fill_start_x + 5.0 * slot_w;
        let mut live = inspect.clone();
        live.kind = *kind;
        draw_filled_device_icon(
            canvas,
            theme,
            dpi,
            RectF::new(live_x + (slot_w - 26.0) * 0.5, ry + 6.0, 26.0, 26.0),
            &live,
        );
        canvas.draw_text(
            &live.battery.format_short(true),
            RectF::new(live_x, ry + 34.0, slot_w, 16.0),
            TextStyle::Caption,
            theme.accent,
            HAlign::Center,
            VAlign::Center,
            true,
            false,
        );
    }

    // Bottom UI glyph bar (responsively spaced)
    let gy = y + kinds.len() as f32 * (row_h + 6.0) + 12.0;
    let g_box = RectF::new(x, gy, w, 52.0);
    canvas.fill_rounded_rect(g_box, 8.0, theme.card_bg);
    canvas.stroke_rounded_rect(g_box, 8.0, 1.0, dpi, theme.stroke_subtle);
    canvas.draw_text(
        "UI Glyphs",
        RectF::new(g_box.x + 14.0, g_box.y, 76.0, g_box.height),
        TextStyle::Caption,
        theme.text_secondary,
        HAlign::Left,
        VAlign::Center,
        false,
        false,
    );
    let glyphs = [
        GlyphKind::BatteryMini,
        GlyphKind::Refresh,
        GlyphKind::Settings,
        GlyphKind::Pin,
        GlyphKind::Edit,
        GlyphKind::ChevronRight,
        GlyphKind::ChevronDown,
        GlyphKind::ChevronUp,
        GlyphKind::BackArrow,
        GlyphKind::Check,
        GlyphKind::ChargingBolt,
        GlyphKind::Moon,
    ];
    let g_start = g_box.x + 96.0;
    let g_step = ((g_box.right() - 14.0 - g_start) / glyphs.len() as f32).max(24.0);
    for (i, g) in glyphs.iter().enumerate() {
        let gr = RectF::new(
            g_start + i as f32 * g_step + (g_step - 18.0) * 0.5,
            g_box.y + 17.0,
            18.0,
            18.0,
        );
        draw_glyph(canvas, gr, *g, theme.text_primary, 1.15);
    }
}

fn draw_tab_widget_styles(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    stage: RectF,
    inspect: &DeviceSnapshot,
    devices: &[DeviceSnapshot],
    locale: Locale,
) {
    let x = stage.x;
    let mut y = stage.y;
    let w = stage.width;

    // Top: Desktop Widgets showcase
    canvas.draw_text(
        if locale == Locale::ZhCn {
            "桌面悬浮小组件样式 (四宫格 · 迷你条 · 柔角方块 · 横向胶囊 · 经典电池 · 环形)"
        } else {
            "Desktop Floating Widget Styles"
        },
        RectF::new(x, y, w, 22.0),
        TextStyle::SectionTitle,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    y += 28.0;

    // Row 1 of Desktop Widgets: Quad Grid + Mini Bar + Ring Card (strictly non-overlapping)
    let quad_w = 176.0;
    let ring_w = 128.0;
    let gap = 14.0;
    let mini_w = (w - quad_w - ring_w - gap * 2.0).clamp(180.0, 320.0);
    draw_quad_grid_widget(canvas, theme, dpi, RectF::new(x, y, quad_w, 154.0), devices);
    draw_mini_bar_card_widget(
        canvas,
        theme,
        dpi,
        RectF::new(x + quad_w + gap, y, mini_w, 154.0),
        devices,
    );

    let ring_card = RectF::new(x + quad_w + gap + mini_w + gap, y, ring_w, 154.0);
    canvas.fill_rounded_rect(ring_card, 12.0, theme.card_bg);
    canvas.stroke_rounded_rect(ring_card, 12.0, 1.0, dpi, theme.stroke_subtle);
    draw_battery_ring(
        canvas,
        theme,
        dpi,
        RectF::new(ring_card.x + (ring_w - 64.0) * 0.5, ring_card.y + 24.0, 64.0, 64.0),
        inspect,
        3.0,
        false,
    );
    canvas.draw_text(
        &inspect.name,
        RectF::new(ring_card.x + 8.0, ring_card.bottom() - 32.0, ring_w - 16.0, 20.0),
        TextStyle::Caption,
        theme.text_secondary,
        HAlign::Center,
        VAlign::Center,
        false,
        true,
    );

    // Row 2 of Desktop Widgets: Soft Tile + Capsule + Classic Battery (placed cleanly below Row 1)
    let row2_y = y + 168.0;
    draw_soft_tile_widget(canvas, theme, dpi, RectF::new(x, row2_y, 82.0, 82.0), inspect);
    draw_capsule_widget(canvas, theme, dpi, RectF::new(x + 98.0, row2_y + 20.0, 108.0, 42.0), inspect);
    draw_classic_battery_widget(
        canvas,
        theme,
        dpi,
        RectF::new(x + 222.0, row2_y + 14.0, 114.0, 54.0),
        inspect,
    );

    // Bottom: All 8 Core Taskbar Styles
    y = row2_y + 102.0;
    canvas.draw_text(
        if locale == Locale::ZhCn {
            "任务栏 8 种核心样式 (Numeric / Inline / Array / Ring / Fill / Linear / Endurance / Compact)"
        } else {
            "Taskbar 8 Core Styles"
        },
        RectF::new(x, y, w, 22.0),
        TextStyle::SectionTitle,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    y += 28.0;

    let cols = 2;
    let cw = (w - 16.0) / cols as f32;
    let ch = 72.0;

    for (idx, style) in WidgetStyle::ALL.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let card = RectF::new(
            x + col as f32 * (cw + 16.0),
            y + row as f32 * (ch + 10.0),
            cw,
            ch,
        );
        canvas.fill_rounded_rect(card, 8.0, theme.card_bg);
        canvas.stroke_rounded_rect(card, 8.0, 1.0, dpi, theme.stroke_subtle);

        canvas.draw_text(
            style.name(locale),
            RectF::new(card.x + 12.0, card.y + 6.0, card.width - 24.0, 16.0),
            TextStyle::Caption,
            theme.text_secondary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );

        let bar_h = 40.0;
        let bar = RectF::new(card.x + 12.0, card.y + 26.0, card.width - 24.0, bar_h);
        let taskbar_bg = if theme.is_dark {
            Color::from_hex_rgb(0x141518).with_alpha(0.75)
        } else {
            Color::from_hex_rgb(0xE8EAEF).with_alpha(0.85)
        };
        canvas.fill_rounded_rect(bar, 6.0, taskbar_bg);
        canvas.stroke_rounded_rect(bar, 6.0, 1.0, dpi, theme.divider);

        let inner = RectF::new(bar.x + 10.0, bar.y + 3.0, bar.width - 20.0, bar_h - 6.0);
        draw_widget_style(canvas, theme, dpi, inner, devices, *style, locale, true);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_tab_flyout_preview(
    canvas: &D2dCanvas,
    interaction: &mut InteractionState,
    theme: &ThemeTokens,
    dpi: f32,
    stage: RectF,
    devices: &[DeviceSnapshot],
    locale: Locale,
    flyout_pinned: bool,
    flyout_mode: FlyoutMode,
    flyout_mode_pos: f32,
    expanded_device: Option<usize>,
    accordion_pos: f32,
    dnd_state: DndState,
) {
    let x = stage.x;
    let y = stage.y;
    canvas.draw_text(
        if locale == Locale::ZhCn {
            "托盘快捷面板 (简约 / 专业详细 · 自适应轮询 · 智能免打扰)"
        } else {
            "Tray Flyout (Compact vs Detailed · Adaptive Polling · Smart DND)"
        },
        RectF::new(x, y, stage.width - 190.0, 26.0),
        TextStyle::SectionTitle,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );

    let mode_labels = if locale == Locale::ZhCn {
        ["简约模式", "专业详细"]
    } else {
        ["Compact", "Detailed"]
    };
    draw_segmented_control_animated(
        canvas,
        interaction,
        theme,
        dpi,
        RectF::new(stage.right() - 180.0, y - 1.0, 180.0, 28.0),
        &mode_labels,
        if flyout_mode == FlyoutMode::Compact { 0 } else { 1 },
        flyout_mode_pos,
        ID_FLYOUT_MODE_BASE,
        true,
        true,
    );

    let flyout_w = 376.0;
    let header_h = 50.0;
    let dnd_banner_h = if dnd_state != DndState::Inactive { 28.0 } else { 0.0 };
    let row_h = if flyout_mode == FlyoutMode::Compact { 44.0 } else { 62.0 };
    let row_gap = 8.0;
    let full_exp_h = if flyout_mode == FlyoutMode::Compact { 108.0 } else { 170.0 };
    let shown_count = devices.len().min(4);
    let has_expanded = expanded_device.filter(|&i| i < shown_count).is_some();
    let cur_exp_h = if has_expanded {
        (full_exp_h * accordion_pos.clamp(0.0, 1.0)).max(0.0)
    } else {
        0.0
    };
    let flyout_h = header_h
        + dnd_banner_h
        + (shown_count as f32) * (row_h + row_gap)
        + if cur_exp_h > 1.0 { cur_exp_h + 6.0 } else { 0.0 }
        + 10.0;

    let fx = stage.x + (stage.width - flyout_w) * 0.5;
    let fy = y + 40.0;
    let flyout = RectF::new(fx, fy, flyout_w, flyout_h);

    let flyout_bg = if theme.is_dark {
        Color::from_hex_rgb(0x1F2024).with_alpha(0.92)
    } else {
        Color::from_hex_rgb(0xF8F9FA).with_alpha(0.94)
    };
    canvas.fill_rounded_rect(flyout, 10.0, flyout_bg);
    canvas.stroke_rounded_rect(flyout, 10.0, 1.0, dpi, theme.stroke_subtle);

    let pad = 16.0;
    let ix = flyout.x + pad;
    let iw = flyout.width - pad * 2.0;

    // Header: [BatteryMini] 外设电量     [Refresh] [Settings] [Pin]
    draw_glyph(
        canvas,
        RectF::new(ix, flyout.y + 17.0, 18.0, 18.0),
        GlyphKind::BatteryMini,
        theme.accent,
        1.2,
    );
    canvas.draw_text(
        if locale == Locale::ZhCn { "外设电量" } else { "Peripheral Battery" },
        RectF::new(ix + 26.0, flyout.y + 13.0, 160.0, 26.0),
        TextStyle::PanelTitle,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );

    let header_btns = [
        (ID_FLYOUT_REFRESH, GlyphKind::Refresh, false),
        (ID_FLYOUT_SETTINGS, GlyphKind::Settings, false),
        (ID_FLYOUT_PIN, GlyphKind::Pin, flyout_pinned),
    ];
    for (i, (raw_id, glyph, active)) in header_btns.iter().enumerate() {
        let bx = flyout.right() - pad - (3 - i) as f32 * 30.0 + 2.0;
        let br = RectF::new(bx, flyout.y + 12.0, 28.0, 28.0);
        let id = HitId(*raw_id);
        interaction.push(id, NodeKind::IconButton, br, true, true);
        draw_icon_button(
            canvas,
            theme,
            dpi,
            br,
            *glyph,
            interaction.state_for(id, true, false),
            *active,
        );
    }

    let mut ry = flyout.y + header_h;

    if dnd_state != DndState::Inactive {
        let dnd_r = RectF::new(ix, ry - 4.0, iw, 24.0);
        canvas.fill_rounded_rect(dnd_r, 6.0, theme.recessed_bg);
        draw_glyph(
            canvas,
            RectF::new(dnd_r.x + 8.0, dnd_r.y + 6.0, 12.0, 12.0),
            GlyphKind::Moon,
            theme.accent,
            1.1,
        );
        canvas.draw_text(
            if locale == Locale::ZhCn {
                "全屏智能免打扰已激活 · 仅 ≤5% 紧急电量提醒"
            } else {
                "Smart DND active · Only ≤5% urgent alerts"
            },
            RectF::new(dnd_r.x + 25.0, dnd_r.y, dnd_r.width - 32.0, dnd_r.height),
            TextStyle::Caption,
            theme.text_secondary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        ry += dnd_banner_h;
    }

    for (i, dev) in devices.iter().take(shown_count).enumerate() {
        let is_exp = expanded_device == Some(i);
        let row_r = RectF::new(ix, ry, iw, row_h);
        let id = HitId(ID_FLYOUT_ROW_BASE + i as u32);
        interaction.push(id, NodeKind::DeviceRow, row_r, true, true);
        let st = interaction.state_for(id, true, is_exp);
        draw_device_row(canvas, theme, dpi, row_r, dev, locale, st, flyout_mode, Some(is_exp));
        ry += row_h + row_gap;

        if is_exp && cur_exp_h > 4.0 {
            let panel_r = RectF::new(ix, ry - 2.0, iw, cur_exp_h);
            canvas.fill_rounded_rect(panel_r, 8.0, theme.card_bg);
            canvas.stroke_rounded_rect(panel_r, 8.0, 1.0, dpi, theme.stroke_subtle);

            if accordion_pos >= 0.75 {
                let sx = panel_r.x + 12.0;
                let sw = panel_r.width - 24.0;
                let mut sy = panel_r.y + 10.0;

                // Row 1: Adaptive + manual refresh frequency segmented control
                canvas.draw_text(
                    if locale == Locale::ZhCn { "刷新策略" } else { "Polling" },
                    RectF::new(sx, sy, 76.0, 26.0),
                    TextStyle::SettingLabel,
                    theme.text_primary,
                    HAlign::Left,
                    VAlign::Center,
                    false,
                    true,
                );
                let cur_ref = REFRESH_SEG_POLICIES
                    .iter()
                    .position(|&p| p == dev.refresh_policy)
                    .unwrap_or(0);
                draw_segmented_control(
                    canvas,
                    interaction,
                    theme,
                    dpi,
                    RectF::new(sx + sw - 210.0, sy, 210.0, 26.0),
                    REFRESH_SEG_OPTIONS,
                    cur_ref,
                    ID_DEV_REFRESH_SEG,
                    true,
                    true,
                );
                sy += 34.0;

                // Row 2: Low battery threshold segmented control
                canvas.draw_text(
                    if locale == Locale::ZhCn { "低电提醒" } else { "Low Alert" },
                    RectF::new(sx, sy, 90.0, 26.0),
                    TextStyle::SettingLabel,
                    theme.text_primary,
                    HAlign::Left,
                    VAlign::Center,
                    false,
                    true,
                );
                let cur_th = THRESHOLD_SEG_VALUES
                    .iter()
                    .position(|&v| v == dev.low_threshold)
                    .unwrap_or(2);
                draw_segmented_control(
                    canvas,
                    interaction,
                    theme,
                    dpi,
                    RectF::new(sx + sw - 210.0, sy, 210.0, 26.0),
                    THRESHOLD_SEG_LABELS,
                    cur_th,
                    ID_DEV_THRESHOLD_SEG,
                    true,
                    false,
                );
                sy += 34.0;

                // Row 3: Notify when full toggle
                canvas.draw_text(
                    if locale == Locale::ZhCn { "充满时通知" } else { "Notify When Full" },
                    RectF::new(sx, sy, 160.0, 24.0),
                    TextStyle::SettingLabel,
                    theme.text_primary,
                    HAlign::Left,
                    VAlign::Center,
                    false,
                    true,
                );
                let sw1 = RectF::new(sx + sw - 40.0, sy + 2.0, 40.0, 20.0);
                interaction.push(HitId(ID_DEV_NOTIFY_FULL), NodeKind::Toggle, sw1, true, true);
                draw_toggle_switch(
                    canvas,
                    theme,
                    dpi,
                    sw1,
                    dev.notify_on_full,
                    interaction.state_for(HitId(ID_DEV_NOTIFY_FULL), true, false),
                );
                sy += 30.0;

                if flyout_mode == FlyoutMode::Detailed {
                    canvas.draw_text(
                        if locale == Locale::ZhCn { "显示在组件中" } else { "Show in Widget" },
                        RectF::new(sx, sy, 160.0, 24.0),
                        TextStyle::SettingLabel,
                        theme.text_primary,
                        HAlign::Left,
                        VAlign::Center,
                        false,
                        true,
                    );
                    let sw2 = RectF::new(sx + sw - 40.0, sy + 2.0, 40.0, 20.0);
                    interaction.push(HitId(ID_DEV_SHOW_WIDGET), NodeKind::Toggle, sw2, true, true);
                    draw_toggle_switch(
                        canvas,
                        theme,
                        dpi,
                        sw2,
                        dev.show_in_widget,
                        interaction.state_for(HitId(ID_DEV_SHOW_WIDGET), true, false),
                    );
                    sy += 30.0;

                    canvas.draw_line_snapped(
                        PointF::new(sx, sy),
                        PointF::new(sx + sw, sy),
                        1.0,
                        dpi,
                        theme.divider,
                    );
                    let eff = dev
                        .refresh_policy
                        .effective_seconds(dev)
                        .map(|s| format!("{s}s"))
                        .unwrap_or_else(|| "Paused".to_string());
                    let proto_line = if locale == Locale::ZhCn {
                        match dev.refresh_policy {
                            RefreshPolicy::Adaptive => {
                                format!("自适应策略: 正常90s / 低电30s / 极低15s (当前 {eff}) · EWMA")
                            }
                            RefreshPolicy::Seconds(_) => {
                                format!("固定间隔: {eff} · 模型: EWMA · 阈值: {}% / {}%", dev.low_threshold, dev.critical_threshold)
                            }
                        }
                    } else {
                        format!("Adaptive: {eff} · Model: EWMA · Alerts: {}% / {}%", dev.low_threshold, dev.critical_threshold)
                    };
                    canvas.draw_text(
                        &proto_line,
                        RectF::new(sx, sy + 6.0, sw, 18.0),
                        TextStyle::Caption,
                        theme.text_tertiary,
                        HAlign::Left,
                        VAlign::Center,
                        true,
                        true,
                    );
                }
            }

            ry += cur_exp_h + 6.0;
        }
    }
}

fn default_mock_devices() -> Vec<DeviceSnapshot> {
    vec![
        DeviceSnapshot {
            id: "gamesir-g7-pro".to_string(),
            name: "GameSir G7 Pro".to_string(),
            kind: DeviceKind::Gamepad,
            connection: ConnectionKind::Dongle24G,
            connection_state: ConnectionState::Online,
            battery: BatteryLevel::Known(86),
            power_state: PowerState::Discharging,
            endurance: EnduranceEstimate::ExactHours(42),
            low_threshold: 20,
            critical_threshold: 10,
            urgent_threshold: 4,
            refresh_policy: RefreshPolicy::Adaptive,
            refresh_interval_label: "自适应".to_string(),
            protocol_label: "GameSir G7 Pro HID · 3537:109C".to_string(),
            notify_on_full: true,
            show_in_widget: true,
        },
        DeviceSnapshot {
            id: "atk-a9-air".to_string(),
            name: "ATK A9 Air+".to_string(),
            kind: DeviceKind::Mouse,
            connection: ConnectionKind::Dongle24G,
            connection_state: ConnectionState::Online,
            battery: BatteryLevel::Known(62),
            power_state: PowerState::Discharging,
            endurance: EnduranceEstimate::Days(6),
            low_threshold: 20,
            critical_threshold: 10,
            urgent_threshold: 4,
            refresh_policy: RefreshPolicy::Seconds(120),
            refresh_interval_label: "2分钟".to_string(),
            protocol_label: "ATK 54L15 · 3710:5406".to_string(),
            notify_on_full: true,
            show_in_widget: true,
        },
        DeviceSnapshot {
            id: "hyperx-cloud-3".to_string(),
            name: "飓风 3 无线版".to_string(),
            kind: DeviceKind::Headset,
            connection: ConnectionKind::BluetoothLe,
            connection_state: ConnectionState::Online,
            battery: BatteryLevel::Known(15),
            power_state: PowerState::Discharging,
            endurance: EnduranceEstimate::ExactHours(3),
            low_threshold: 20,
            critical_threshold: 10,
            urgent_threshold: 4,
            refresh_policy: RefreshPolicy::Adaptive,
            refresh_interval_label: "自适应".to_string(),
            protocol_label: "Bluetooth BLE".to_string(),
            notify_on_full: true,
            show_in_widget: true,
        },
        DeviceSnapshot {
            id: "keychron-k3-pro".to_string(),
            name: "Keychron K3 Pro".to_string(),
            kind: DeviceKind::Keyboard,
            connection: ConnectionKind::Dongle24G,
            connection_state: ConnectionState::Online,
            battery: BatteryLevel::Known(93),
            power_state: PowerState::Charging,
            endurance: EnduranceEstimate::Charging,
            low_threshold: 20,
            critical_threshold: 10,
            urgent_threshold: 4,
            refresh_policy: RefreshPolicy::Seconds(300),
            refresh_interval_label: "5分钟".to_string(),
            protocol_label: "Keychron 2.4G".to_string(),
            notify_on_full: true,
            show_in_widget: true,
        },
    ]
}

fn read_private_working_set_mb() -> f64 {
    unsafe {
        let proc_handle = GetCurrentProcess();
        let mut ex2 = PROCESS_MEMORY_COUNTERS_EX2 {
            cb: core::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
            ..Default::default()
        };
        if K32GetProcessMemoryInfo(
            proc_handle,
            &mut ex2 as *mut PROCESS_MEMORY_COUNTERS_EX2 as *mut PROCESS_MEMORY_COUNTERS,
            ex2.cb,
        )
        .as_bool()
        {
            return ex2.PrivateWorkingSetSize as f64 / (1024.0 * 1024.0);
        }
        let mut basic = PROCESS_MEMORY_COUNTERS {
            cb: core::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        if K32GetProcessMemoryInfo(proc_handle, &mut basic, basic.cb).as_bool() {
            return basic.WorkingSetSize as f64 / (1024.0 * 1024.0);
        }
        0.0
    }
}

fn lparam_to_dip(lparam: LPARAM, dpi: f32) -> PointF {
    let raw = lparam.0 as u32;
    let x_px = (raw & 0xFFFF) as i16 as f32;
    let y_px = ((raw >> 16) & 0xFFFF) as i16 as f32;
    let scale = dpi_scale(dpi);
    PointF::new(x_px / scale, y_px / scale)
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
        ) as *mut GalleryApp
    };

    match msg {
        WM_CREATE => {
            let cs = unsafe {
                &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW)
            };
            let app_ptr = cs.lpCreateParams as *mut GalleryApp;
            unsafe {
                windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                    hwnd,
                    windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                    app_ptr as isize,
                );
            }
            if let Some(app) = unsafe { app_ptr.as_mut() } {
                let dpi = unsafe { GetDpiForWindow(hwnd) } as f32;
                if dpi > 0.0 {
                    app.dpi = dpi;
                }
                let theme = app.theme();
                apply_window_chrome(hwnd, theme.is_dark, app.backdrop);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            if let Some(app) = unsafe { ptr.as_mut() } {
                let raw = lparam.0 as u32;
                app.width_px = (raw & 0xFFFF) as i32;
                app.height_px = ((raw >> 16) & 0xFFFF) as i32;
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if let Some(app) = unsafe { ptr.as_mut() } {
                app.dpi = (wparam.0 & 0xFFFF) as f32;
                let suggested = unsafe { &*(lparam.0 as *const RECT) };
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        suggested.left,
                        suggested.top,
                        suggested.right - suggested.left,
                        suggested.bottom - suggested.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            if let Some(app) = unsafe { ptr.as_mut() } {
                let theme = app.theme();
                apply_window_chrome(hwnd, theme.is_dark, app.backdrop);
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(app) = unsafe { ptr.as_mut() } {
                if !app.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = unsafe { TrackMouseEvent(&mut tme) };
                    app.tracking_mouse = true;
                }
                let pt = lparam_to_dip(lparam, app.dpi);
                let new_hover = app.interaction.hit_test(pt);
                if new_hover != app.interaction.hovered {
                    app.interaction.hovered = new_hover;
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(app) = unsafe { ptr.as_mut() } {
                app.tracking_mouse = false;
                if app.interaction.hovered.is_some() {
                    app.interaction.hovered = None;
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(app) = unsafe { ptr.as_mut() } {
                let pt = lparam_to_dip(lparam, app.dpi);
                let hit = app.interaction.hit_test(pt);
                app.interaction.hovered = hit;
                app.interaction.pressed = hit;
                if hit.is_some() {
                    app.interaction.focused = hit;
                    unsafe { SetCapture(hwnd) };
                }
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Some(app) = unsafe { ptr.as_mut() } {
                let pt = lparam_to_dip(lparam, app.dpi);
                let release_hit = app.interaction.hit_test(pt);
                let pressed = app.interaction.pressed.take();
                let _ = unsafe { ReleaseCapture() };
                if let (Some(p), Some(r)) = (pressed, release_hit) {
                    if p == r {
                        app.activate_node(hwnd, r);
                    }
                }
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if let Some(app) = unsafe { ptr.as_mut() } {
                let vk = wparam.0 as u16;
                let mut changed = false;
                match vk {
                    x if x == VK_TAB.0 => {
                        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
                        changed = app.interaction.focus_next(shift);
                    }
                    x if x == VK_SPACE.0 || x == VK_RETURN.0 => {
                        if let Some(fid) = app.interaction.focused {
                            changed = app.activate_node(hwnd, fid);
                        }
                    }
                    x if x == VK_ESCAPE.0 => {
                        if app.flyout_expanded_device.is_some() {
                            app.flyout_expanded_device = None;
                            app.accordion_anim.set_target(0.0, 170, app.animations_enabled);
                            app.sync_anim_timer(hwnd);
                            changed = true;
                        } else if app.interaction.focused.is_some() {
                            app.interaction.focused = None;
                            changed = true;
                        }
                    }
                    0x31..=0x35 => {
                        let idx = (vk - 0x31) as usize;
                        app.active_tab = GalleryTab::ALL[idx];
                        app.tab_anim.set_target(idx as f32, 150, app.animations_enabled);
                        app.sync_anim_timer(hwnd);
                        changed = true;
                    }
                    _ => {}
                }
                if changed {
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == ANIM_TIMER_ID {
                if let Some(app) = unsafe { ptr.as_mut() } {
                    app.step_animations();
                    app.sync_anim_timer(hwnd);
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            if let Some(app) = unsafe { ptr.as_mut() } {
                let mut ps = PAINTSTRUCT::default();
                let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
                let mut rc = RECT::default();
                let _ = unsafe { GetClientRect(hwnd, &mut rc) };
                app.width_px = (rc.right - rc.left).max(1);
                app.height_px = (rc.bottom - rc.top).max(1);
                let _ = app.paint_to_hdc(Some(hdc));
                let _ = unsafe { EndPaint(hwnd, &ps) };
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn run_smoke_test() -> windows::core::Result<()> {
    let mut app = GalleryApp::new(144.0)?;
    app.width_px = 1860;
    app.height_px = 1200;

    for anim_on in [false, true] {
        app.animations_enabled = anim_on;
        for theme_mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::HighContrast] {
            app.theme_mode = theme_mode;
            for backdrop in [BackdropMode::Mica, BackdropMode::Acrylic, BackdropMode::Solid] {
                app.backdrop = backdrop;
                for tab in GalleryTab::ALL {
                    app.active_tab = tab;
                    if tab == GalleryTab::FlyoutPreview {
                        for dnd in [DndState::Inactive, DndState::FullscreenGame] {
                            app.dnd_state = dnd;
                            for mode in [FlyoutMode::Compact, FlyoutMode::Detailed] {
                                app.flyout_mode = mode;
                                app.flyout_expanded_device = Some(2);
                                app.paint_to_hdc(None)?;
                                app.flyout_expanded_device = None;
                                app.paint_to_hdc(None)?;
                            }
                        }
                    } else {
                        app.paint_to_hdc(None)?;
                    }
                }
            }
        }
    }

    let mem_mb = read_private_working_set_mb();
    println!(
        "SMOKE_TEST_OK tabs=5 themes=3 backdrops=3 flyout_modes=2 dnd=2 anim_modes=2 dpi=144 last_paint_us={} private_ws_mb={:.2}",
        app.last_paint_us, mem_mb
    );
    Ok(())
}

fn compute_initial_window_px(dpi: f32) -> (i32, i32) {
    let scale = dpi_scale(dpi);
    let mut target_w = (1240.0 * scale).round() as i32;
    let mut target_h = (820.0 * scale).round() as i32;

    let mut wa = RECT::default();
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut wa as *mut RECT as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    if ok {
        let max_w = (wa.right - wa.left - 32).max(640);
        let max_h = (wa.bottom - wa.top - 32).max(480);
        target_w = target_w.min(max_w);
        target_h = target_h.min(max_h);
    }
    (target_w, target_h)
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    if std::env::args().any(|a| a == "--smoke-test") {
        let res = run_smoke_test();
        unsafe { CoUninitialize() };
        if let Err(err) = res {
            eprintln!("SMOKE_TEST_FAILED: {err:?}");
            std::process::exit(1);
        }
        return;
    }

    let sys_dpi = unsafe { GetDpiForSystem() } as f32;
    let init_dpi = if sys_dpi > 0.0 { sys_dpi } else { 96.0 };
    let (init_w, init_h) = compute_initial_window_px(init_dpi);

    let mut app = Box::new(GalleryApp::new(init_dpi).expect("Failed to initialize Direct2D/DirectWrite"));

    unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class_name = w!("VoltiControlGalleryClass");
        let wc = WNDCLASSEXW {
            cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("Volti Control Gallery — UI 开发测试程序 (仅开发用)"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            init_w,
            init_h,
            None,
            None,
            Some(hinstance.into()),
            Some((&mut *app) as *mut GalleryApp as *const _),
        )
        .expect("Failed to create Gallery window");

        let _ = ShowWindow(hwnd, SW_SHOW);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        CoUninitialize();
    }
}
