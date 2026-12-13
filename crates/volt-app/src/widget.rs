//! Optional floating desktop battery widget with 4 bespoke Win11 Fluent single-layer cards:
//! - `Inline`    ("极简条"): horizontal strip with semantic outline icon, tabular %, and accent bar
//! - `Linear`    ("明细卡"): Volti header + up to 4 rows with icon, name, subtitle, progress bar & %
//! - `Endurance` ("焦点卡"): hero primary-device card with large tabular %, bar, endurance & transport
//! - `Compact`   ("四宫格"): 2×2 / 2×1 hairline grid with icon, device name, % & progress bar
//! Eliminates double borders via unified DWM chrome + edge-to-edge surface, auto-hides on fullscreen,
//! and drops its `D2dCanvas` + trims working set (`400 ms`) when idle.

use crate::taskbar_bar::is_monitor_fullscreen_occluded;
use volt_core::AppConfig;
use volt_model::{
    BackdropMode, BatteryLevel, Color, ConnectionState, DeviceSnapshot, EnduranceEstimate, Locale,
    PointF, PowerState, RectF, WidgetStyle,
};
use volt_ui::controls::{draw_device_outline_icon, draw_progress_bar};
use volt_ui::dwm::{
    apply_window_chrome, clear_window_chrome, disable_window_transitions, set_window_cloaked,
};
use volt_ui::icons::{GlyphKind, draw_glyph, draw_volti_brand_mark};
use volt_ui::pixel::{dip_to_px, dpi_scale};
use volt_ui::typography::{HAlign, TextStyle, VAlign};
use volt_ui::{D2dCanvas, ThemeTokens};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, HDC, InvalidateRect, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromWindow, PAINTSTRUCT, UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GWLP_USERDATA, IDC_ARROW,
    KillTimer, LoadCursorW, MA_NOACTIVATE, PostMessageW, RegisterClassExW, SPI_GETWORKAREA,
    SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW, WM_CAPTURECHANGED,
    WM_CONTEXTMENU, WM_CREATE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP,
    WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows::core::w;

pub const WM_VOLT_WIDGET_CMD: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 20;
pub const WCMD_OPEN_FLYOUT: usize = 1;
pub const WCMD_POS_CHANGED: usize = 3;
pub const WCMD_TRIM_WS: usize = 5;
pub const WCMD_SHOW_MENU: usize = 6;

pub const DESKTOP_WIDGET_STYLES: [WidgetStyle; 4] = [
    WidgetStyle::Inline,
    WidgetStyle::Linear,
    WidgetStyle::Endurance,
    WidgetStyle::Compact,
];

pub fn effective_desktop_widget_style(style: WidgetStyle) -> WidgetStyle {
    match style {
        WidgetStyle::Inline | WidgetStyle::Linear | WidgetStyle::Endurance | WidgetStyle::Compact => {
            style
        }
        _ => WidgetStyle::Endurance,
    }
}

pub fn desktop_widget_style_label(style: WidgetStyle, locale: Locale) -> &'static str {
    match (effective_desktop_widget_style(style), locale) {
        (WidgetStyle::Inline, Locale::ZhCn) => "极简条",
        (WidgetStyle::Inline, Locale::EnUs) => "Strip",
        (WidgetStyle::Linear, Locale::ZhCn) => "明细卡",
        (WidgetStyle::Linear, Locale::EnUs) => "List",
        (WidgetStyle::Endurance, Locale::ZhCn) => "焦点卡",
        (WidgetStyle::Endurance, Locale::EnUs) => "Focus",
        (WidgetStyle::Compact, Locale::ZhCn) => "四宫格",
        (WidgetStyle::Compact, Locale::EnUs) => "Grid",
        _ => "Focus",
    }
}

const TIMER_WIDGET_FS: usize = 1;
const TIMER_WIDGET_TRIM: usize = 2;
const TIMER_WIDGET_RESTORE: usize = 3;
const WIDGET_FS_MS: u32 = 2000;

pub struct WidgetWindow {
    pub hwnd: HWND,
    state: Box<WidgetState>,
}

struct WidgetState {
    host_hwnd: HWND,
    widget_hwnd: HWND,
    canvas: Option<D2dCanvas>,
    dpi: f32,
    width_px: i32,
    height_px: i32,
    cfg: AppConfig,
    devices: Vec<DeviceSnapshot>,
    dragging: bool,
    drag_offset_x: i32,
    drag_offset_y: i32,
    hidden_for_fullscreen: bool,
    pending_restore: bool,
    last_fs_fg: HWND,
    last_fs_fg_rc: RECT,
    sync_paused: bool,
    last_render_sig: u64,
}

impl WidgetWindow {
    pub fn create(
        host_hwnd: HWND,
        cfg: &AppConfig,
        devices: &[DeviceSnapshot],
    ) -> windows::core::Result<Self> {
        ensure_class_registered();
        let sys_dpi = (unsafe { GetDpiForSystem() as f32 }).max(96.0);
        let style = effective_desktop_widget_style(cfg.widget_style);
        let (w_dip, h_dip) = desired_dip_size(style, devices);
        let w_px = dip_to_px(w_dip, sys_dpi);
        let h_px = dip_to_px(h_dip, sys_dpi);

        let (x_px, y_px) = resolve_initial_position(cfg.widget_x, cfg.widget_y, w_px, h_px);
        let mut state = Box::new(WidgetState {
            host_hwnd,
            widget_hwnd: HWND::default(),
            canvas: None,
            dpi: sys_dpi,
            width_px: w_px,
            height_px: h_px,
            cfg: cfg.clone(),
            devices: devices.to_vec(),
            dragging: false,
            drag_offset_x: 0,
            drag_offset_y: 0,
            hidden_for_fullscreen: false,
            pending_restore: false,
            last_fs_fg: HWND::default(),
            last_fs_fg_rc: RECT::default(),
            sync_paused: false,
            last_render_sig: 0,
        });

        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None)?;
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("VoltiFloatingWidgetWindow"),
                w!("Volti Widget"),
                WS_POPUP,
                x_px,
                y_px,
                w_px,
                h_px,
                None,
                None,
                Some(hinst.into()),
                Some((&*state) as *const WidgetState as *const _),
            )?
        };
        state.widget_hwnd = hwnd;
        crate::disable_window_ime(hwnd);
        disable_window_transitions(hwnd);

        let real_dpi = unsafe { GetDpiForWindow(hwnd) as f32 };
        if real_dpi > 0.0 {
            state.dpi = real_dpi;
        }
        state.last_render_sig = state.compute_render_signature();
        state.reveal_atomically(hwnd);
        unsafe {
            let _ = SetTimer(Some(hwnd), TIMER_WIDGET_FS, WIDGET_FS_MS, None);
        }

        Ok(Self { hwnd, state })
    }

    pub fn update(&mut self, cfg: &AppConfig, devices: &[DeviceSnapshot]) {
        let chrome_changed =
            self.state.cfg.theme_mode != cfg.theme_mode || self.state.cfg.backdrop != cfg.backdrop;
        self.state.cfg = cfg.clone();
        self.state.devices = devices.to_vec();

        let sig = self.state.compute_render_signature();
        let style = effective_desktop_widget_style(cfg.widget_style);
        let (w_dip, h_dip) = desired_dip_size(style, devices);
        let new_w = dip_to_px(w_dip, self.state.dpi);
        let new_h = dip_to_px(h_dip, self.state.dpi);
        let size_changed = new_w != self.state.width_px || new_h != self.state.height_px;
        let data_changed = sig != self.state.last_render_sig;

        if !chrome_changed && !size_changed && !data_changed {
            return;
        }
        self.state.last_render_sig = sig;

        if size_changed {
            self.state.width_px = new_w;
            self.state.height_px = new_h;
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    0,
                    0,
                    new_w,
                    new_h,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        if chrome_changed {
            let theme = ThemeTokens::resolve(cfg.theme_mode, None);
            apply_window_chrome(self.hwnd, theme.is_dark, cfg.backdrop);
        }
        if !self.state.hidden_for_fullscreen {
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn on_foreground_changed(&mut self) {
        self.state.sync_fullscreen(self.hwnd);
    }

    pub fn set_sync_paused(&mut self, paused: bool) {
        if paused == self.state.sync_paused || self.hwnd.is_invalid() {
            return;
        }
        self.state.sync_paused = paused;
        unsafe {
            if paused {
                let _ = KillTimer(Some(self.hwnd), TIMER_WIDGET_FS);
            } else {
                let _ = SetTimer(Some(self.hwnd), TIMER_WIDGET_FS, WIDGET_FS_MS, None);
            }
        }
        if !paused {
            self.state.sync_fullscreen(self.hwnd);
        }
    }
}

impl Drop for WidgetWindow {
    fn drop(&mut self) {
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_WIDGET_FS);
                let _ = KillTimer(Some(self.hwnd), TIMER_WIDGET_TRIM);
                let _ = KillTimer(Some(self.hwnd), TIMER_WIDGET_RESTORE);
                let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
    }
}

impl WidgetState {
    fn reveal_atomically(&mut self, hwnd: HWND) {
        if hwnd.is_invalid() {
            return;
        }
        set_window_cloaked(hwnd, true);
        let theme = ThemeTokens::resolve(self.cfg.theme_mode, None);
        apply_window_chrome(hwnd, theme.is_dark, self.cfg.backdrop);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(Some(hwnd), None, false);
            let _ = UpdateWindow(hwnd);
        }
        set_window_cloaked(hwnd, false);
    }

    fn sync_fullscreen(&mut self, hwnd: HWND) {
        if self.dragging || hwnd.is_invalid() {
            return;
        }
        let fg = unsafe { GetForegroundWindow() };
        let mut fg_rc = RECT::default();
        if !fg.is_invalid() {
            let _ = unsafe { GetWindowRect(fg, &mut fg_rc) };
        }
        if !self.hidden_for_fullscreen && fg == self.last_fs_fg && fg_rc == self.last_fs_fg_rc {
            return;
        }
        self.last_fs_fg = fg;
        self.last_fs_fg_rc = fg_rc;

        let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY) };
        let mut mi = MONITORINFO {
            cbSize: core::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(mon, &mut mi).as_bool() } {
            let occluded = unsafe {
                is_monitor_fullscreen_occluded(mon, mi.rcMonitor, None, &[hwnd, self.host_hwnd])
            };
            if occluded && !self.hidden_for_fullscreen {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_WIDGET_RESTORE);
                }
                self.pending_restore = false;
                self.hidden_for_fullscreen = true;
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                clear_window_chrome(hwnd);
                self.canvas = None;
                schedule_widget_trim(hwnd);
            } else if !occluded && self.hidden_for_fullscreen && !self.pending_restore {
                self.pending_restore = true;
                unsafe {
                    let _ = SetTimer(Some(hwnd), TIMER_WIDGET_RESTORE, 200, None);
                }
            }
        }
    }

    fn compute_render_signature(&self) -> u64 {
        let mut h: u64 = 0xCBF2_9CE4_8422_2325;
        let mut mix = |bytes: &[u8]| {
            for &b in bytes {
                h ^= b as u64;
                h = h.wrapping_mul(0x0100_0000_01B3);
            }
        };
        mix(&[
            effective_desktop_widget_style(self.cfg.widget_style) as u8,
            self.cfg.theme_mode as u8,
            self.cfg.backdrop as u8,
            self.cfg.locale as u8,
        ]);
        for d in &self.devices {
            mix(d.id.as_bytes());
            mix(d.name.as_bytes());
            mix(&[
                d.kind as u8,
                d.connection as u8,
                d.connection_state as u8,
                d.power_state as u8,
                d.battery.percent().unwrap_or(255),
                d.show_in_widget as u8,
            ]);
            mix(d.endurance.format_text(self.cfg.locale).as_bytes());
        }
        h
    }
}

fn ensure_class_registered() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        if let Ok(hinst) = GetModuleHandleW(None) {
            let wc = WNDCLASSEXW {
                cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
                lpfnWndProc: Some(widget_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: w!("VoltiFloatingWidgetWindow"),
                ..Default::default()
            };
            RegisterClassExW(&wc);
        }
    });
}

fn visible_devices(devices: &[DeviceSnapshot]) -> Vec<&DeviceSnapshot> {
    let filtered: Vec<&DeviceSnapshot> = devices.iter().filter(|d| d.show_in_widget).take(4).collect();
    if filtered.is_empty() {
        devices.iter().take(4).collect()
    } else {
        filtered
    }
}

fn desired_dip_size(style: WidgetStyle, devices: &[DeviceSnapshot]) -> (f32, f32) {
    let vis = visible_devices(devices);
    let n = vis.len().max(1);
    match effective_desktop_widget_style(style) {
        WidgetStyle::Inline => {
            if vis.is_empty() {
                (176.0, 44.0)
            } else {
                ((n as f32 * 76.0 + 16.0).max(96.0), 44.0)
            }
        }
        WidgetStyle::Linear => {
            let rows = n.clamp(1, 4) as f32;
            (248.0, 28.0 + rows * 42.0 + 8.0)
        }
        WidgetStyle::Endurance => (204.0, 116.0),
        WidgetStyle::Compact => {
            if n <= 2 {
                (212.0, 82.0)
            } else {
                (212.0, 148.0)
            }
        }
        _ => (204.0, 116.0),
    }
}

fn resolve_initial_position(x: i32, y: i32, w_px: i32, h_px: i32) -> (i32, i32) {
    let mut work = RECT::default();
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut work as *mut RECT as *mut _),
            windows::Win32::UI::WindowsAndMessaging::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    if x >= 0 && y >= 0 {
        let cx = x.clamp(work.left, (work.right - w_px).max(work.left));
        let cy = y.clamp(work.top, (work.bottom - h_px).max(work.top));
        (cx, cy)
    } else {
        let cx = (work.right - w_px - 20).max(work.left);
        let cy = (work.bottom - h_px - 20).max(work.top);
        (cx, cy)
    }
}

fn schedule_widget_trim(hwnd: HWND) {
    if !hwnd.is_invalid() {
        unsafe {
            let _ = SetTimer(Some(hwnd), TIMER_WIDGET_TRIM, 500, None);
        }
    }
}

fn render_widget_frame(st: &mut WidgetState, hdc: HDC) {
    if st.width_px <= 0 || st.height_px <= 0 {
        return;
    }
    if st.canvas.is_none() {
        st.canvas = D2dCanvas::new().ok();
    }
    let Some(canvas) = st.canvas.as_mut() else {
        return;
    };
    let theme = ThemeTokens::resolve(st.cfg.theme_mode, None);
    let scale = dpi_scale(st.dpi);
    let w_dip = st.width_px as f32 / scale;
    let h_dip = st.height_px as f32 / scale;
    let bounds = RectF::new(0.0, 0.0, w_dip, h_dip);
    let backdrop = st.cfg.backdrop;
    let locale = st.cfg.locale;
    let style = effective_desktop_widget_style(st.cfg.widget_style);
    let list = visible_devices(&st.devices);

    let _ = canvas.render_frame(
        Some(hdc),
        st.width_px,
        st.height_px,
        st.dpi,
        backdrop,
        &theme,
        |c| {
            // Single-layer Fluent glass matching FlyoutWindow & Hover Card (zero double borders).
            match backdrop {
                BackdropMode::Acrylic => c.fill_rounded_rect(bounds, 8.0, theme.panel_tint),
                BackdropMode::Mica => c.fill_rounded_rect(bounds, 8.0, theme.panel_tint_mica),
                BackdropMode::Solid | BackdropMode::AlphaGrid => {}
            }
            c.stroke_rounded_rect(bounds.inset(0.5), 8.0, 1.0, st.dpi, theme.stroke_subtle);
            let spec_col = if theme.is_dark {
                Color::new(1.0, 1.0, 1.0, 0.12)
            } else {
                Color::new(1.0, 1.0, 1.0, 0.62)
            };
            c.draw_line_snapped(
                PointF::new(8.0, 1.0),
                PointF::new(w_dip - 8.0, 1.0),
                1.0,
                st.dpi,
                spec_col,
            );

            if list.is_empty() {
                draw_empty_desktop_card(c, &theme, bounds, locale);
                return;
            }

            match style {
                WidgetStyle::Inline => draw_desktop_strip_card(c, &theme, st.dpi, bounds, &list),
                WidgetStyle::Linear => {
                    draw_desktop_list_card(c, &theme, st.dpi, bounds, &list, locale)
                }
                WidgetStyle::Endurance => {
                    draw_desktop_focus_card(c, &theme, st.dpi, bounds, &list, locale)
                }
                WidgetStyle::Compact => draw_desktop_grid_card(c, &theme, st.dpi, bounds, &list),
                _ => draw_desktop_focus_card(c, &theme, st.dpi, bounds, &list, locale),
            }
        },
    );
    schedule_widget_trim(st.widget_hwnd);
}

fn draw_empty_desktop_card(c: &D2dCanvas, theme: &ThemeTokens, bounds: RectF, locale: Locale) {
    let msg = if locale == Locale::ZhCn {
        "Volti · 暂未检测到外设"
    } else {
        "Volti · No peripherals"
    };
    c.draw_text(
        msg,
        bounds.inset(8.0),
        TextStyle::Caption,
        theme.text_secondary,
        HAlign::Center,
        VAlign::Center,
        false,
        true,
    );
}

fn device_color(theme: &ThemeTokens, dev: &DeviceSnapshot) -> Color {
    if dev.connection_state == ConnectionState::Offline {
        theme.status_offline
    } else {
        theme.battery_vibrant_color(dev)
    }
}

/// 1. `Inline` ("极简条"): horizontal crisp strip with icon, bold tabular %, and slim semantic bar.
fn draw_desktop_strip_card(
    c: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    bounds: RectF,
    list: &[&DeviceSnapshot],
) {
    let pad_x = 8.0;
    let inner_w = (bounds.width - pad_x * 2.0).max(1.0);
    let slot_w = inner_w / list.len().max(1) as f32;

    for (i, &dev) in list.iter().enumerate() {
        let sx = pad_x + i as f32 * slot_w;
        if i > 0 {
            c.draw_line_snapped(
                PointF::new(sx, 9.0),
                PointF::new(sx, bounds.height - 9.0),
                1.0,
                dpi,
                theme.divider,
            );
        }

        let col = device_color(theme, dev);
        let pct_txt = dev.battery.format_short(true);
        let tw = c
            .measure_text(&pct_txt, TextStyle::DevicePercent, true)
            .width
            .max(16.0);
        let icon_sz = 16.0;
        let row_w = icon_sz + 5.0 + tw;
        let rx = sx + ((slot_w - row_w) * 0.5).max(3.0);

        let icon_r = RectF::new(rx, 8.0, icon_sz, icon_sz);
        draw_device_outline_icon(c, icon_r, dev.kind, theme.text_primary, 1.35);
        if dev.power_state == PowerState::Charging {
            draw_glyph(
                c,
                RectF::new(icon_r.right() - 5.0, icon_r.bottom() - 5.0, 9.5, 9.5),
                GlyphKind::ChargingBolt,
                theme.status_charging,
                1.2,
            );
        }
        c.draw_text(
            &pct_txt,
            RectF::new(rx + icon_sz + 5.0, 6.0, tw + 2.0, 20.0),
            TextStyle::DevicePercent,
            col,
            HAlign::Left,
            VAlign::Center,
            true,
            false,
        );

        let bar_w = (slot_w - 18.0).clamp(24.0, 48.0);
        draw_progress_bar(
            c,
            theme,
            dpi,
            RectF::new(sx + (slot_w - bar_w) * 0.5, bounds.height - 10.0, bar_w, 2.5),
            dev,
        );
    }
}

/// 2. `Linear` ("明细卡"): unified Volti header + per-device icon, name, status subtitle, bar & %.
fn draw_desktop_list_card(
    c: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    bounds: RectF,
    list: &[&DeviceSnapshot],
    locale: Locale,
) {
    let zh = locale == Locale::ZhCn;
    let sx = 12.0;
    let sw = bounds.width - 24.0;

    draw_volti_brand_mark(
        c,
        RectF::new(sx, 7.0, 14.0, 14.0),
        theme.text_primary,
        theme.accent,
        1.1,
    );
    c.draw_text(
        "Volti",
        RectF::new(sx + 18.0, 4.0, 72.0, 20.0),
        TextStyle::Caption,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        false,
    );
    let cnt = if zh {
        format!("{} 台设备", list.len())
    } else if list.len() == 1 {
        "1 device".to_string()
    } else {
        format!("{} devices", list.len())
    };
    c.draw_text(
        &cnt,
        RectF::new(sx + 92.0, 4.0, sw - 92.0, 20.0),
        TextStyle::Caption,
        theme.text_tertiary,
        HAlign::Right,
        VAlign::Center,
        true,
        false,
    );
    c.draw_line_snapped(
        PointF::new(sx, 27.0),
        PointF::new(sx + sw, 27.0),
        1.0,
        dpi,
        theme.divider,
    );

    let mut y = 30.0;
    let row_h = 42.0;
    for (idx, &dev) in list.iter().enumerate() {
        if idx > 0 {
            c.draw_line_snapped(
                PointF::new(sx + 26.0, y),
                PointF::new(sx + sw, y),
                1.0,
                dpi,
                theme.divider,
            );
        }
        let col = device_color(theme, dev);
        let icon_col = if dev.connection_state == ConnectionState::Offline {
            theme.status_offline
        } else {
            theme.text_primary.with_alpha(0.88)
        };
        draw_device_outline_icon(
            c,
            RectF::new(sx, y + 7.0, 18.0, 18.0),
            dev.kind,
            icon_col,
            1.35,
        );
        c.draw_text(
            &dev.name,
            RectF::new(sx + 25.0, y + 4.0, sw - 74.0, 17.0),
            TextStyle::SettingLabel,
            theme.text_primary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );

        let sub = match (dev.connection_state, dev.power_state) {
            (ConnectionState::Offline, _) => if zh { "已离线" } else { "Offline" }.to_string(),
            (_, PowerState::Charging) => if zh { "充电中" } else { "Charging" }.to_string(),
            (_, PowerState::Full) => if zh { "已充满" } else { "Full" }.to_string(),
            (ConnectionState::Stale, _) => if zh { "休眠中" } else { "Asleep" }.to_string(),
            _ => match dev.endurance {
                EnduranceEstimate::ExactHours(_)
                | EnduranceEstimate::Days(_)
                | EnduranceEstimate::DayRange(_, _) => format!(
                    "{} · {}",
                    dev.connection.display_label(locale),
                    dev.endurance.format_text(locale)
                ),
                _ => dev.connection.display_label(locale).to_string(),
            },
        };
        c.draw_text(
            &sub,
            RectF::new(sx + 25.0, y + 20.0, sw - 74.0, 14.0),
            TextStyle::Caption,
            if dev.power_state == PowerState::Charging {
                theme.status_charging
            } else {
                theme.text_tertiary
            },
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );

        let pct = dev.battery.format_short(true);
        c.draw_text(
            &pct,
            RectF::new(sx + sw - 46.0, y + 4.0, 46.0, 26.0),
            TextStyle::DevicePercent,
            col,
            HAlign::Right,
            VAlign::Center,
            true,
            false,
        );
        draw_progress_bar(
            c,
            theme,
            dpi,
            RectF::new(sx, y + 36.0, sw, 2.5),
            dev,
        );
        y += row_h;
    }
}

/// 3. `Endurance` ("焦点卡"): Apple-proportioned hero focus card for primary device.
fn draw_desktop_focus_card(
    c: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    bounds: RectF,
    list: &[&DeviceSnapshot],
    locale: Locale,
) {
    let dev = list[0];
    let zh = locale == Locale::ZhCn;
    let sx = 14.0;
    let sw = bounds.width - 28.0;
    let col = device_color(theme, dev);

    // Top row: Device icon + Name + subtle (+N) badge if more devices connected
    let extra_w = if list.len() > 1 { 26.0 } else { 0.0 };
    draw_device_outline_icon(
        c,
        RectF::new(sx, 12.0, 18.0, 18.0),
        dev.kind,
        col,
        1.4,
    );
    c.draw_text(
        &dev.name,
        RectF::new(sx + 24.0, 11.0, sw - 24.0 - extra_w, 20.0),
        TextStyle::DeviceName,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    if list.len() > 1 {
        let badge = format!("+{}", list.len() - 1);
        let badge_r = RectF::new(sx + sw - 24.0, 13.0, 24.0, 16.0);
        c.fill_rounded_rect(badge_r, 8.0, theme.recessed_bg);
        c.draw_text(
            &badge,
            badge_r,
            TextStyle::Caption,
            theme.text_secondary,
            HAlign::Center,
            VAlign::Center,
            true,
            false,
        );
    }

    // Center Hero Percentage
    let num_str = dev.battery.format_short(false);
    let unit = if matches!(dev.battery, BatteryLevel::Known(_)) {
        "%"
    } else {
        ""
    };
    c.draw_value_with_unit(
        &num_str,
        unit,
        RectF::new(sx, 36.0, sw, 36.0),
        TextStyle::DisplayLarge,
        TextStyle::UnitSmall,
        theme.text_primary,
        theme.text_secondary,
        HAlign::Left,
    );
    if dev.power_state == PowerState::Charging {
        draw_glyph(
            c,
            RectF::new(sx + sw - 16.0, 46.0, 15.0, 15.0),
            GlyphKind::ChargingBolt,
            theme.status_charging,
            1.35,
        );
    }

    // Full-width sleek semantic bar
    draw_progress_bar(c, theme, dpi, RectF::new(sx, 78.0, sw, 4.0), dev);

    // Bottom status row: Endurance left, Connection right
    let left_status = match (dev.connection_state, dev.power_state) {
        (ConnectionState::Offline, _) => if zh { "已离线" } else { "Offline" }.to_string(),
        (ConnectionState::Stale, _) => if zh { "休眠中" } else { "Asleep" }.to_string(),
        _ => dev.endurance.format_text(locale),
    };
    c.draw_text(
        &left_status,
        RectF::new(sx, 89.0, sw * 0.62, 16.0),
        TextStyle::Caption,
        if dev.power_state == PowerState::Charging {
            theme.status_charging
        } else {
            theme.text_secondary
        },
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    c.draw_text(
        dev.connection.display_label(locale),
        RectF::new(sx + sw * 0.60, 89.0, sw * 0.40, 16.0),
        TextStyle::Caption,
        theme.text_tertiary,
        HAlign::Right,
        VAlign::Center,
        false,
        true,
    );
}

/// 4. `Compact` ("四宫格"): 2×2 or 2×1 hairline grid with device icon, name, % & progress bar.
fn draw_desktop_grid_card(
    c: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    bounds: RectF,
    list: &[&DeviceSnapshot],
) {
    let two_rows = list.len() > 2;
    let cw = bounds.width * 0.5;
    let ch = if two_rows {
        bounds.height * 0.5
    } else {
        bounds.height
    };

    c.draw_line_snapped(
        PointF::new(cw, 10.0),
        PointF::new(cw, bounds.height - 10.0),
        1.0,
        dpi,
        theme.divider,
    );
    if two_rows {
        c.draw_line_snapped(
            PointF::new(10.0, ch),
            PointF::new(bounds.width - 10.0, ch),
            1.0,
            dpi,
            theme.divider,
        );
    }

    for (i, &dev) in list.iter().take(4).enumerate() {
        let col_idx = (i % 2) as f32;
        let row_idx = (i / 2) as f32;
        let cx = col_idx * cw + 10.0;
        let cy = row_idx * ch + 8.0;
        let cell_w = cw - 20.0;
        let accent = device_color(theme, dev);

        draw_device_outline_icon(c, RectF::new(cx, cy + 1.0, 14.0, 14.0), dev.kind, accent, 1.3);
        c.draw_text(
            &dev.name,
            RectF::new(cx + 18.0, cy, cell_w - 18.0, 16.0),
            TextStyle::Caption,
            theme.text_secondary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );

        let num_str = dev.battery.format_short(false);
        let unit = if matches!(dev.battery, BatteryLevel::Known(_)) {
            "%"
        } else {
            ""
        };
        c.draw_value_with_unit(
            &num_str,
            unit,
            RectF::new(cx, cy + 20.0, cell_w, 26.0),
            TextStyle::DisplayMedium,
            TextStyle::Caption,
            theme.text_primary,
            theme.text_secondary,
            HAlign::Left,
        );
        if dev.power_state == PowerState::Charging {
            draw_glyph(
                c,
                RectF::new(cx + cell_w - 12.0, cy + 26.0, 12.0, 12.0),
                GlyphKind::ChargingBolt,
                theme.status_charging,
                1.25,
            );
        }

        draw_progress_bar(c, theme, dpi, RectF::new(cx, cy + ch - 21.0, cell_w, 3.0), dev);
    }
}

unsafe extern "system" fn widget_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WidgetState };
    match msg {
        WM_CREATE => {
            let cs = unsafe {
                &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW)
            };
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            if let Some(st) = unsafe { ptr.as_mut() } {
                render_widget_frame(st, hdc);
            }
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_WIDGET_TRIM {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_WIDGET_TRIM);
                }
                if let Some(st) = unsafe { ptr.as_mut() } {
                    st.canvas = None;
                    unsafe {
                        let _ = PostMessageW(
                            Some(st.host_hwnd),
                            WM_VOLT_WIDGET_CMD,
                            WPARAM(WCMD_TRIM_WS),
                            LPARAM(0),
                        );
                    }
                }
            } else if wparam.0 == TIMER_WIDGET_FS
                && let Some(st) = unsafe { ptr.as_mut() }
            {
                st.sync_fullscreen(hwnd);
            } else if wparam.0 == TIMER_WIDGET_RESTORE {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_WIDGET_RESTORE);
                }
                if let Some(st) = unsafe { ptr.as_mut() } {
                    st.pending_restore = false;
                    if st.hidden_for_fullscreen {
                        let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY) };
                        let mut mi = MONITORINFO {
                            cbSize: core::mem::size_of::<MONITORINFO>() as u32,
                            ..Default::default()
                        };
                        let occluded = unsafe { GetMonitorInfoW(mon, &mut mi).as_bool() }
                            && unsafe {
                                is_monitor_fullscreen_occluded(
                                    mon,
                                    mi.rcMonitor,
                                    None,
                                    &[hwnd, st.host_hwnd],
                                )
                            };
                        if !occluded {
                            st.hidden_for_fullscreen = false;
                            st.reveal_atomically(hwnd);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_CAPTURECHANGED => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                st.dragging = false;
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                let mut cur = POINT::default();
                let mut rc = RECT::default();
                unsafe {
                    let _ = GetCursorPos(&mut cur);
                    let _ = GetWindowRect(hwnd, &mut rc);
                    SetCapture(hwnd);
                }
                st.dragging = true;
                st.drag_offset_x = cur.x - rc.left;
                st.drag_offset_y = cur.y - rc.top;
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(st) = unsafe { ptr.as_mut() }
                && st.dragging
            {
                let mut cur = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut cur);
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        cur.x - st.drag_offset_x,
                        cur.y - st.drag_offset_y,
                        0,
                        0,
                        windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                            | SWP_NOZORDER
                            | SWP_NOACTIVATE,
                    );
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Some(st) = unsafe { ptr.as_mut() }
                && st.dragging
            {
                st.dragging = false;
                unsafe {
                    let _ = ReleaseCapture();
                    let mut rc = RECT::default();
                    if GetWindowRect(hwnd, &mut rc).is_ok() {
                        let packed =
                            ((rc.left & 0xFFFF) as usize) | (((rc.top & 0xFFFF) as usize) << 16);
                        let _ = PostMessageW(
                            Some(st.host_hwnd),
                            WM_VOLT_WIDGET_CMD,
                            WPARAM(WCMD_POS_CHANGED),
                            LPARAM(packed as isize),
                        );
                    }
                }
                schedule_widget_trim(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            if let Some(st) = unsafe { ptr.as_ref() } {
                unsafe {
                    let _ = PostMessageW(
                        Some(st.host_hwnd),
                        WM_VOLT_WIDGET_CMD,
                        WPARAM(WCMD_OPEN_FLYOUT),
                        LPARAM(0),
                    );
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if let Some(st) = unsafe { ptr.as_ref() } {
                let mut pt = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                    let packed =
                        ((pt.x & 0xFFFF) as usize) | (((pt.y & 0xFFFF) as usize) << 16);
                    let _ = PostMessageW(
                        Some(st.host_hwnd),
                        WM_VOLT_WIDGET_CMD,
                        WPARAM(WCMD_SHOW_MENU),
                        LPARAM(packed as isize),
                    );
                }
            }
            LRESULT(0)
        }
        WM_CONTEXTMENU => LRESULT(0),
        WM_DPICHANGED => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                st.dpi = ((wparam.0 & 0xFFFF) as u32 as f32).max(96.0);
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            if let Some(st) = unsafe { ptr.as_ref() } {
                let theme = ThemeTokens::resolve(st.cfg.theme_mode, None);
                apply_window_chrome(hwnd, theme.is_dark, st.cfg.backdrop);
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
