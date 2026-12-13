//! Windows 11 Taskbar Inline Bar (`WS_EX_LAYERED`, per-pixel transparent via `UpdateLayeredWindow`).
//! Docks snugly to the left of `TrayNotifyWnd`, owned by `Shell_TrayWnd` so it never sinks behind
//! the taskbar, hides only during true monitor-spanning fullscreen windows, and stays always hittable.

use volt_core::AppConfig;
use volt_model::{
    BackdropMode, Color, ConnectionState, DeviceSnapshot, EnduranceEstimate, Locale, PointF,
    PowerState, RectF, ThemeMode, WidgetStyle,
};
use volt_ui::controls::draw_device_outline_icon;
use volt_ui::dwm::{
    apply_window_chrome, clear_window_chrome, disable_window_transitions, is_window_cloaked,
};
use volt_ui::icons::{GlyphKind, draw_glyph};
use volt_ui::pixel::{dip_to_px, dpi_scale};
use volt_ui::theme::detect_taskbar_dark_mode;
use volt_ui::typography::{HAlign, TextStyle, VAlign};
use volt_ui::widgets::{draw_widget_style, estimated_bar_dip_width};
use volt_ui::{D2dCanvas, ThemeTokens};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, HDC, HMONITOR, InvalidateRect, MONITOR_DEFAULTTONULL,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW,
    FindWindowW, GWL_EXSTYLE, GW_HWNDPREV, GWLP_USERDATA, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetLayeredWindowAttributes, GetWindow, GetWindowLongPtrW, GetWindowRect,
    HWND_TOPMOST, IDC_ARROW, IsIconic, IsWindowVisible, KillTimer, LWA_ALPHA, LoadCursorW,
    MA_NOACTIVATE, PostMessageW, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WM_CREATE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_CLIPCHILDREN, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_DOCK_SYNC: usize = 1;
const TIMER_HOVER_TIP: usize = 2;
const TIMER_TRIM_WS: usize = 3;
const TIMER_DOCK_SETTLE: usize = 4;
const TIMER_DOCK_POST_SETTLE: usize = 5;
const DOCK_SYNC_MS: u32 = 2000;

pub const WM_VOLT_BAR_CMD: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 30;
pub const BCMD_TOGGLE_FLYOUT: usize = 1;
pub const BCMD_SHOW_MENU: usize = 2;
pub const BCMD_HOVER_TIP_SHOW: usize = 3;
pub const BCMD_TRIM_WS: usize = 4;

pub const TASKBAR_BAR_STYLES: [WidgetStyle; 5] = [
    WidgetStyle::Inline,
    WidgetStyle::Fill,
    WidgetStyle::Ring,
    WidgetStyle::Array,
    WidgetStyle::Numeric,
];

pub struct TaskbarBarWindow {
    pub hwnd: HWND,
    state: Box<BarState>,
}

struct BarState {
    host_hwnd: HWND,
    bar_hwnd: HWND,
    tip_hwnd: HWND,
    tip_visible: bool,
    tip_w_px: i32,
    tip_h_px: i32,
    tip_dpi: f32,
    tip_chrome_key: Option<(bool, BackdropMode)>,
    canvas: Option<D2dCanvas>,
    cfg: AppConfig,
    devices: Vec<DeviceSnapshot>,
    hovered: bool,
    tracking_mouse: bool,
    visible: bool,
    last_x: i32,
    last_y: i32,
    last_w: i32,
    last_h: i32,
    last_dpi: f32,
    last_render_sig: u64,
    last_fg: HWND,
    last_tray_prev: HWND,
    last_tray_rc: RECT,
    last_notify_rc: RECT,
    last_occluded: bool,
    pending_restore: bool,
    sync_paused: bool,
    dock_timer_active: bool,
}

impl TaskbarBarWindow {
    pub fn create(
        host_hwnd: HWND,
        cfg: &AppConfig,
        devices: &[DeviceSnapshot],
    ) -> windows::core::Result<Self> {
        ensure_class_registered();
        let mut state = Box::new(BarState {
            host_hwnd,
            bar_hwnd: HWND::default(),
            tip_hwnd: HWND::default(),
            tip_visible: false,
            tip_w_px: 0,
            tip_h_px: 0,
            tip_dpi: 96.0,
            tip_chrome_key: None,
            canvas: None,
            cfg: cfg.clone(),
            devices: devices.to_vec(),
            hovered: false,
            tracking_mouse: false,
            visible: false,
            last_x: 0,
            last_y: 0,
            last_w: 0,
            last_h: 0,
            last_dpi: unsafe { GetDpiForSystem() as f32 }.max(96.0),
            last_render_sig: 0,
            last_fg: HWND::default(),
            last_tray_prev: HWND::default(),
            last_tray_rc: RECT::default(),
            last_notify_rc: RECT::default(),
            last_occluded: false,
            pending_restore: false,
            sync_paused: false,
            dock_timer_active: false,
        });

        let owner_tray = unsafe {
            FindWindowW(w!("Shell_TrayWnd"), None)
                .ok()
                .filter(|h| !h.is_invalid())
        };

        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None)?;
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                w!("VoltiTaskbarBarWindow"),
                w!("Volti Taskbar Bar"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                owner_tray,
                None,
                Some(hinst.into()),
                Some((&*state) as *const BarState as *const _),
            )?
        };
        state.bar_hwnd = hwnd;
        crate::disable_window_ime(hwnd);
        disable_window_transitions(hwnd);
        state.sync_dock_timer(hwnd);

        let mut bar = Self { hwnd, state };
        bar.sync(cfg, devices);
        Ok(bar)
    }

    pub fn sync(&mut self, cfg: &AppConfig, devices: &[DeviceSnapshot]) {
        self.state.cfg = cfg.clone();
        self.state.devices = devices.to_vec();
        self.state.sync_dock_timer(self.hwnd);
        let sig = self.state.compute_render_signature();
        let changed = sig != self.state.last_render_sig;
        if self.state.update_layout_and_render(self.hwnd, changed) && changed {
            self.state.last_render_sig = sig;
            if self.state.tip_visible {
                self.state.render_hover_tip(self.hwnd);
            }
        }
    }

    pub fn show_hover_tip(&mut self) {
        if self.state.hovered && self.state.visible {
            self.state.render_hover_tip(self.hwnd);
        }
    }

    pub fn hide_hover_tip(&mut self) {
        self.state.hide_tip(self.hwnd);
    }

    pub fn on_foreground_changed(&mut self) {
        if self.state.cfg.taskbar_bar_enabled {
            self.state.update_layout_and_render(self.hwnd, false);
        }
    }

    pub fn set_sync_paused(&mut self, paused: bool) {
        if paused == self.state.sync_paused || self.hwnd.is_invalid() {
            return;
        }
        self.state.sync_paused = paused;
        self.state.sync_dock_timer(self.hwnd);
        if !paused && self.state.cfg.taskbar_bar_enabled {
            self.state.update_layout_and_render(self.hwnd, false);
        }
    }

    pub fn anchor_x_center(&self) -> Option<i32> {
        if self.state.visible && self.state.last_w > 0 {
            Some(self.state.last_x + self.state.last_w / 2)
        } else {
            None
        }
    }

    /// Smoke-test verification: computes taskbar geometry & renders layered buffer cleanly.
    pub fn smoke_render(&mut self, cfg: &AppConfig, devices: &[DeviceSnapshot]) -> bool {
        self.state.cfg = cfg.clone();
        self.state.devices = devices.to_vec();
        self.state.update_layout_and_render(self.hwnd, true)
    }
}

impl Drop for TaskbarBarWindow {
    fn drop(&mut self) {
        if !self.state.tip_hwnd.is_invalid() {
            unsafe {
                let _ = SetWindowLongPtrW(self.state.tip_hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.state.tip_hwnd);
            }
            self.state.tip_hwnd = HWND::default();
            self.state.tip_visible = false;
        }
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_DOCK_SYNC);
                let _ = KillTimer(Some(self.hwnd), TIMER_HOVER_TIP);
                let _ = KillTimer(Some(self.hwnd), TIMER_TRIM_WS);
                let _ = KillTimer(Some(self.hwnd), TIMER_DOCK_SETTLE);
                let _ = KillTimer(Some(self.hwnd), TIMER_DOCK_POST_SETTLE);
                let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
    }
}

impl BarState {
    fn sync_dock_timer(&mut self, hwnd: HWND) {
        if hwnd.is_invalid() {
            return;
        }
        let want = self.cfg.taskbar_bar_enabled && !self.sync_paused;
        if want && !self.dock_timer_active {
            unsafe {
                let _ = SetTimer(Some(hwnd), TIMER_DOCK_SYNC, DOCK_SYNC_MS, None);
            }
            self.dock_timer_active = true;
        } else if !want && self.dock_timer_active {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_DOCK_SYNC);
            }
            self.dock_timer_active = false;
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
            self.cfg.taskbar_bar_enabled as u8,
            self.cfg.taskbar_bar_style as u8,
            self.cfg.theme_mode as u8,
            self.cfg.backdrop as u8,
            self.cfg.locale as u8,
            self.hovered as u8,
            detect_taskbar_dark_mode() as u8,
        ]);
        for d in &self.devices {
            mix(d.id.as_bytes());
            mix(d.name.as_bytes());
            mix(&[
                d.kind as u8,
                d.battery.percent().unwrap_or(255),
                d.power_state as u8,
                d.connection_state as u8,
                d.show_in_widget as u8,
            ]);
        }
        h
    }

    fn update_layout_and_render(&mut self, hwnd: HWND, force_repaint: bool) -> bool {
        let allow_immediate_show = force_repaint || self.last_w == 0;
        self.update_layout_and_render_inner(hwnd, force_repaint, allow_immediate_show)
    }

    fn update_layout_and_render_inner(
        &mut self,
        hwnd: HWND,
        force_repaint: bool,
        allow_immediate_show: bool,
    ) -> bool {
        if !force_repaint && self.visible && self.cfg.taskbar_bar_enabled && !self.last_occluded {
            unsafe {
                if let Ok(shell_tray) = FindWindowW(w!("Shell_TrayWnd"), None)
                    && !shell_tray.is_invalid()
                    && IsWindowVisible(shell_tray).as_bool()
                    && let Ok(notify_tray) =
                        FindWindowExW(Some(shell_tray), None, w!("TrayNotifyWnd"), None)
                    && !notify_tray.is_invalid()
                {
                    let mut tray_rc = RECT::default();
                    let mut notify_rc = RECT::default();
                    let fg = GetForegroundWindow();
                    let tray_prev = GetWindow(shell_tray, GW_HWNDPREV).unwrap_or_default();
                    if GetWindowRect(shell_tray, &mut tray_rc).is_ok()
                        && GetWindowRect(notify_tray, &mut notify_rc).is_ok()
                        && tray_rc == self.last_tray_rc
                        && notify_rc == self.last_notify_rc
                        && fg == self.last_fg
                        && tray_prev == self.last_tray_prev
                    {
                        return true;
                    }
                }
            }
        }

        let Some((shell_tray, x_px, y_px, w_px, h_px, dpi)) = self.compute_dock_geometry(hwnd)
        else {
            self.pending_restore = false;
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_DOCK_SETTLE);
                let _ = KillTimer(Some(hwnd), TIMER_DOCK_POST_SETTLE);
            }
            self.hide_tip(hwnd);
            self.hovered = false;
            if self.visible {
                self.visible = false;
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                schedule_ws_trim(hwnd);
            }
            return true;
        };

        let size_or_dpi_changed = w_px != self.last_w
            || h_px != self.last_h
            || (dpi - self.last_dpi).abs() > 0.5;
        let pos_changed = x_px != self.last_x || y_px != self.last_y;

        if !force_repaint && !size_or_dpi_changed && self.last_w > 0 {
            let was_hidden = !self.visible || !unsafe { IsWindowVisible(hwnd).as_bool() };
            if was_hidden && !allow_immediate_show {
                if !self.pending_restore {
                    self.pending_restore = true;
                    unsafe {
                        let _ = SetTimer(Some(hwnd), TIMER_DOCK_SETTLE, 200, None);
                    }
                }
                return true;
            }
            self.pending_restore = false;
            unsafe {
                if pos_changed {
                    self.last_x = x_px;
                    self.last_y = y_px;
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        x_px,
                        y_px,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                if was_hidden {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    self.visible = true;
                    let _ = SetTimer(Some(hwnd), TIMER_DOCK_POST_SETTLE, 350, None);
                }
                ensure_above_tray(hwnd, shell_tray);
                self.last_tray_prev = GetWindow(shell_tray, GW_HWNDPREV).unwrap_or_default();
            }
            if was_hidden || pos_changed {
                schedule_ws_trim(hwnd);
            }
            return true;
        }

        self.last_x = x_px;
        self.last_y = y_px;
        self.last_w = w_px;
        self.last_h = h_px;
        self.last_dpi = dpi;

        let scale = dpi / 96.0;
        let w_dip = w_px as f32 / scale;
        let h_dip = h_px as f32 / scale;
        let dark = detect_taskbar_dark_mode();
        let mode = if dark { ThemeMode::Dark } else { ThemeMode::Light };
        let theme = ThemeTokens::resolve(mode, None);
        let hovered = self.hovered;
        let style = effective_bar_style(self.cfg.taskbar_bar_style);
        let locale = self.cfg.locale;
        let devices = self.devices.clone();

        let mut canvas = match self.canvas.take() {
            Some(c) => c,
            None => match D2dCanvas::new() {
                Ok(c) => c,
                Err(_) => return false,
            },
        };
        let rendered = canvas
            .render_layered(hwnd, x_px, y_px, w_px, h_px, dpi, |c| {
                // Use 1/255 alpha when idle so the bar blends seamlessly into any Win11 taskbar
                // wallpaper/tint without drawing a distracting box, while remaining 100% hittable.
                let pill = RectF::new(1.0, 1.0, w_dip - 2.0, h_dip - 2.0);
                if hovered {
                    let (pill_bg, pill_border) = if theme.is_dark {
                        (
                            volt_model::Color::new(1.0, 1.0, 1.0, 0.10),
                            volt_model::Color::new(1.0, 1.0, 1.0, 0.14),
                        )
                    } else {
                        (
                            volt_model::Color::new(1.0, 1.0, 1.0, 0.48),
                            theme.stroke_subtle,
                        )
                    };
                    c.fill_rounded_rect(pill, 6.5, pill_bg);
                    c.stroke_rounded_rect(pill, 6.5, 1.0, dpi, pill_border);
                } else {
                    c.fill_rounded_rect(pill, 6.5, volt_model::Color::new(0.0, 0.0, 0.0, 1.0 / 255.0));
                }

                let inner = RectF::new(pill.x + 8.0, pill.y + 1.0, pill.width - 16.0, pill.height - 2.0);
                if devices.is_empty() {
                    draw_empty_bar(c, &theme, inner);
                } else {
                    draw_widget_style(c, &theme, dpi, inner, &devices, style, locale, true);
                }
            })
            .is_ok();
        drop(canvas);

        if rendered {
            self.pending_restore = false;
            unsafe {
                if !self.visible {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    self.visible = true;
                    let _ = SetTimer(Some(hwnd), TIMER_DOCK_POST_SETTLE, 350, None);
                }
                ensure_above_tray(hwnd, shell_tray);
                self.last_tray_prev = GetWindow(shell_tray, GW_HWNDPREV).unwrap_or_default();
            }
            schedule_ws_trim(hwnd);
        }
        rendered
    }

    fn hide_tip(&mut self, bar_hwnd: HWND) {
        if !bar_hwnd.is_invalid() {
            unsafe {
                let _ = KillTimer(Some(bar_hwnd), TIMER_HOVER_TIP);
            }
        }
        if self.tip_visible {
            self.tip_visible = false;
            self.tip_chrome_key = None;
            if !self.tip_hwnd.is_invalid() {
                unsafe {
                    let _ = ShowWindow(self.tip_hwnd, SW_HIDE);
                }
                clear_window_chrome(self.tip_hwnd);
            }
            schedule_ws_trim(bar_hwnd);
        }
    }

    fn ensure_tip_hwnd(&mut self) -> Option<HWND> {
        if !self.tip_hwnd.is_invalid() {
            return Some(self.tip_hwnd);
        }
        ensure_tip_class_registered();
        let owner_tray = unsafe {
            FindWindowW(w!("Shell_TrayWnd"), None)
                .ok()
                .filter(|h| !h.is_invalid())
        };
        let state_ptr: *const BarState = self;
        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None).ok()?;
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                w!("VoltiTaskbarTipWindow"),
                w!("Volti Taskbar Tooltip"),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                1,
                1,
                owner_tray,
                None,
                Some(hinst.into()),
                Some(state_ptr as *const _),
            )
            .ok()?
        };
        crate::disable_window_ime(hwnd);
        disable_window_transitions(hwnd);
        let theme = ThemeTokens::resolve(self.cfg.theme_mode, None);
        apply_window_chrome(hwnd, theme.is_dark, self.cfg.backdrop);
        self.tip_chrome_key = Some((theme.is_dark, self.cfg.backdrop));
        self.tip_hwnd = hwnd;
        Some(hwnd)
    }

    fn render_hover_tip(&mut self, bar_hwnd: HWND) {
        if !self.hovered || !self.visible {
            self.hide_tip(bar_hwnd);
            return;
        }
        let Some(tip_hwnd) = self.ensure_tip_hwnd() else {
            return;
        };
        let Some((_shell_tray, tray_rc, mon_rc)) = taskbar_and_monitor_rects() else {
            return;
        };

        let dpi = self.last_dpi.max(96.0);
        let theme = ThemeTokens::resolve(self.cfg.theme_mode, None);
        let chrome_key = (theme.is_dark, self.cfg.backdrop);
        if self.tip_chrome_key != Some(chrome_key) {
            apply_window_chrome(tip_hwnd, theme.is_dark, self.cfg.backdrop);
            self.tip_chrome_key = Some(chrome_key);
        }

        let dev_count = self.devices.len().min(6);
        let w_dip = 264.0f32;
        let header_h = 30.0f32;
        let card_h = 42.0f32;
        let card_gap = 5.0f32;
        let footer_h = 20.0f32;
        let h_dip = if dev_count == 0 {
            header_h + 44.0 + 10.0
        } else {
            header_h
                + (dev_count as f32) * card_h
                + ((dev_count.saturating_sub(1)) as f32) * card_gap
                + 8.0
                + footer_h
                + 6.0
        };

        let w_px = dip_to_px(w_dip, dpi);
        let h_px = dip_to_px(h_dip, dpi);
        let gap_px = dip_to_px(8.0, dpi);
        let margin_px = dip_to_px(8.0, dpi);

        let anchor_x = self.last_x + self.last_w / 2;
        let max_x = (mon_rc.right - margin_px - w_px).max(mon_rc.left + margin_px);
        let x_px = (anchor_x - w_px / 2).clamp(mon_rc.left + margin_px, max_x);
        let above_y = tray_rc.top - h_px - gap_px;
        let y_px = if above_y >= mon_rc.top + margin_px {
            above_y
        } else {
            (tray_rc.bottom + gap_px).min(mon_rc.bottom - margin_px - h_px)
        };

        self.tip_w_px = w_px;
        self.tip_h_px = h_px;
        self.tip_dpi = dpi;

        unsafe {
            let _ = SetWindowPos(
                tip_hwnd,
                Some(HWND_TOPMOST),
                x_px,
                y_px,
                w_px,
                h_px,
                SWP_NOACTIVATE,
            );
            if !self.tip_visible {
                let _ = ShowWindow(tip_hwnd, SW_SHOWNOACTIVATE);
                self.tip_visible = true;
            }
            let _ = InvalidateRect(Some(tip_hwnd), None, false);
        }
        schedule_ws_trim(bar_hwnd);
    }

    fn paint_hover_tip(&mut self, hdc: HDC) {
        if self.tip_w_px <= 0 || self.tip_h_px <= 0 {
            return;
        }
        let dpi = self.tip_dpi.max(96.0);
        let scale = dpi_scale(dpi);
        let w_dip = self.tip_w_px as f32 / scale;
        let h_dip = self.tip_h_px as f32 / scale;
        let theme = ThemeTokens::resolve(self.cfg.theme_mode, None);
        let backdrop = self.cfg.backdrop;
        let locale = self.cfg.locale;
        let devices: Vec<DeviceSnapshot> = self.devices.iter().take(6).cloned().collect();

        let mut canvas = match self.canvas.take() {
            Some(c) => c,
            None => match D2dCanvas::new() {
                Ok(c) => c,
                Err(_) => return,
            },
        };
        let _ = canvas.render_frame(
            Some(hdc),
            self.tip_w_px,
            self.tip_h_px,
            dpi,
            backdrop,
            &theme,
            |c| {
                draw_hover_tip_surface(c, &theme, backdrop, dpi, w_dip, h_dip, &devices, locale);
            },
        );
        drop(canvas);
        schedule_ws_trim(self.bar_hwnd);
    }

    fn compute_dock_geometry(&mut self, self_hwnd: HWND) -> Option<(HWND, i32, i32, i32, i32, f32)> {
        if !self.cfg.taskbar_bar_enabled {
            self.last_occluded = false;
            return None;
        }

        unsafe {
            let shell_tray = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
            if shell_tray.is_invalid() || !IsWindowVisible(shell_tray).as_bool() {
                self.last_occluded = false;
                return None;
            }
            let notify_tray =
                FindWindowExW(Some(shell_tray), None, w!("TrayNotifyWnd"), None).ok()?;
            if notify_tray.is_invalid() {
                return None;
            }

            let mut tray_rc = RECT::default();
            let mut notify_rc = RECT::default();
            if GetWindowRect(shell_tray, &mut tray_rc).is_err()
                || GetWindowRect(notify_tray, &mut notify_rc).is_err()
            {
                return None;
            }
            self.last_tray_rc = tray_rc;
            self.last_notify_rc = notify_rc;
            self.last_fg = GetForegroundWindow();
            self.last_tray_prev = GetWindow(shell_tray, GW_HWNDPREV).unwrap_or_default();

            let mon = MonitorFromWindow(shell_tray, MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO {
                cbSize: core::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(mon, &mut mi).as_bool() {
                return None;
            }
            let mon_rc = mi.rcMonitor;

            let occluded = is_taskbar_occluded(
                shell_tray,
                self_hwnd,
                self.tip_hwnd,
                self.host_hwnd,
                mon,
                mon_rc,
                tray_rc,
            );
            self.last_occluded = occluded;
            if occluded {
                return None;
            }

            let tray_w = tray_rc.right - tray_rc.left;
            let tray_h = tray_rc.bottom - tray_rc.top;
            if tray_w < 200 || tray_h < 24 {
                return None;
            }
            // Skip when taskbar is auto-hidden off the bottom edge of monitor.
            if notify_rc.right <= tray_rc.left || notify_rc.left <= tray_rc.left {
                return None;
            }

            let dpi = (GetDpiForWindow(shell_tray) as f32).max(96.0);
            let style = effective_bar_style(self.cfg.taskbar_bar_style);
            let w_dip = if self.devices.iter().any(|d| d.show_in_widget) {
                estimated_bar_dip_width(style, &self.devices)
            } else {
                56.0
            };
            let w_px = dip_to_px(w_dip, dpi).min((notify_rc.left - tray_rc.left - 12).max(32));
            let h_px = (tray_h - dip_to_px(8.0, dpi)).max(dip_to_px(36.0, dpi));
            let x_px = notify_rc.left - w_px - dip_to_px(2.0, dpi);
            let y_px = tray_rc.top + (tray_h - h_px) / 2;

            Some((shell_tray, x_px, y_px, w_px, h_px, dpi))
        }
    }
}

/// Ensures `hwnd` remains strictly above `shell_tray` in Z-order.
/// Only re-promotes via `HWND_TOPMOST` when `hwnd` actually fell behind `shell_tray` (e.g. after
/// fullscreen exit), avoiding constant Z-order fighting while letting Start/Search stay on top.
unsafe fn ensure_above_tray(hwnd: HWND, shell_tray: HWND) {
    let mut cur = shell_tray;
    for _ in 0..64 {
        let Ok(prev) = (unsafe { GetWindow(cur, GW_HWNDPREV) }) else {
            break;
        };
        if prev.is_invalid() || prev == cur {
            break;
        }
        if prev == hwnd {
            return;
        }
        cur = prev;
    }
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

fn utf16_eq_ascii(slice: &[u16], ascii: &[u8]) -> bool {
    slice.len() == ascii.len()
        && slice
            .iter()
            .zip(ascii.iter())
            .all(|(&u, &b)| u == u16::from(b))
}

unsafe fn is_fullscreen_window_on_monitor(w: HWND, skip_hwnds: &[HWND], mon_rc: RECT) -> bool {
    if w.is_invalid()
        || skip_hwnds.contains(&w)
        || !unsafe { IsWindowVisible(w).as_bool() }
        || unsafe { IsIconic(w).as_bool() }
    {
        return false;
    }

    // Reject non-fullscreen windows via cheap rect check before any DWM RPC or class lookup.
    let mut w_rc = RECT::default();
    if unsafe { GetWindowRect(w, &mut w_rc) }.is_err() {
        return false;
    }
    if !(w_rc.left <= mon_rc.left + 2
        && w_rc.top <= mon_rc.top + 2
        && w_rc.right >= mon_rc.right - 2
        && w_rc.bottom >= mon_rc.bottom - 2)
    {
        return false;
    }

    let ex_style = unsafe { GetWindowLongPtrW(w, GWL_EXSTYLE) } as u32;
    if (ex_style & WS_EX_LAYERED.0) != 0 {
        if (ex_style & WS_EX_TRANSPARENT.0) != 0 {
            return false;
        }
        let mut alpha: u8 = 255;
        let mut flags = windows::Win32::UI::WindowsAndMessaging::LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
        if unsafe { GetLayeredWindowAttributes(w, None, Some(&mut alpha), Some(&mut flags)) }
            .is_ok()
            && flags.contains(LWA_ALPHA)
            && alpha == 0
        {
            return false;
        }
    }

    let mut cls = [0u16; 64];
    let n = unsafe { GetClassNameW(w, &mut cls) } as usize;
    if n > 0 {
        let s = &cls[..n];
        if utf16_eq_ascii(s, b"Progman")
            || utf16_eq_ascii(s, b"WorkerW")
            || utf16_eq_ascii(s, b"Shell_TrayWnd")
            || utf16_eq_ascii(s, b"Shell_SecondaryTrayWnd")
            || utf16_eq_ascii(s, b"VoltiQuickFlyoutWindow")
            || utf16_eq_ascii(s, b"VoltiFluentMenuWindow")
            || utf16_eq_ascii(s, b"VoltiFloatingWidgetWindow")
            || utf16_eq_ascii(s, b"VoltiTaskbarBarWindow")
            || utf16_eq_ascii(s, b"VoltiTaskbarTipWindow")
        {
            return false;
        }
    }

    !is_window_cloaked(w)
}

/// Checks whether a monitor is currently covered by an exclusive D3D or monitor-spanning fullscreen window.
pub(crate) unsafe fn is_monitor_fullscreen_occluded(
    mon: HMONITOR,
    mon_rc: RECT,
    shell_tray_opt: Option<HWND>,
    skip_hwnds: &[HWND],
) -> bool {
    let fg = unsafe { GetForegroundWindow() };

    if let Ok(QUNS_RUNNING_D3D_FULL_SCREEN) = unsafe { SHQueryUserNotificationState() }
        && !fg.is_invalid()
        && unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONULL) } == mon
    {
        return true;
    }

    if let Some(shell_tray) = shell_tray_opt {
        let mut cur = shell_tray;
        for _ in 0..64 {
            let Ok(prev) = (unsafe { GetWindow(cur, GW_HWNDPREV) }) else {
                break;
            };
            if prev.is_invalid() || prev == cur {
                break;
            }
            if unsafe { is_fullscreen_window_on_monitor(prev, skip_hwnds, mon_rc) } {
                return true;
            }
            cur = prev;
        }
    }

    !fg.is_invalid()
        && shell_tray_opt != Some(fg)
        && unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONULL) } == mon
        && unsafe { is_fullscreen_window_on_monitor(fg, skip_hwnds, mon_rc) }
}

unsafe fn is_taskbar_occluded(
    shell_tray: HWND,
    self_hwnd: HWND,
    tip_hwnd: HWND,
    host_hwnd: HWND,
    mon: HMONITOR,
    mon_rc: RECT,
    tray_rc: RECT,
) -> bool {
    // 1. Auto-hide taskbar pushed off-screen (overlap with monitor < 20px).
    let overlap_w = tray_rc.right.min(mon_rc.right) - tray_rc.left.max(mon_rc.left);
    let overlap_h = tray_rc.bottom.min(mon_rc.bottom) - tray_rc.top.max(mon_rc.top);
    if overlap_w < 20 || overlap_h < 20 {
        return true;
    }

    unsafe {
        is_monitor_fullscreen_occluded(
            mon,
            mon_rc,
            Some(shell_tray),
            &[self_hwnd, tip_hwnd, host_hwnd],
        )
    }
}

fn effective_bar_style(style: WidgetStyle) -> WidgetStyle {
    match style {
        WidgetStyle::Inline
        | WidgetStyle::Fill
        | WidgetStyle::Ring
        | WidgetStyle::Array
        | WidgetStyle::Numeric => style,
        _ => WidgetStyle::Inline,
    }
}

fn draw_empty_bar(c: &D2dCanvas, theme: &ThemeTokens, bounds: RectF) {
    let r = bounds.sanitize();
    let mid_y = r.y + (r.height - 16.0) * 0.5;
    draw_glyph(
        c,
        RectF::new(r.x + 2.0, mid_y, 16.0, 16.0),
        GlyphKind::BatteryMini,
        theme.text_secondary,
        1.35,
    );
    draw_glyph(
        c,
        RectF::new(r.x + 21.0, mid_y + 1.5, 13.0, 13.0),
        GlyphKind::ChargingBolt,
        theme.accent,
        1.3,
    );
    let _ = (TextStyle::TaskbarSub, HAlign::Left, VAlign::Center, PointF::default());
}

fn ensure_class_registered() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        if let Ok(hinst) = GetModuleHandleW(None) {
            let wc = WNDCLASSEXW {
                cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(bar_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: w!("VoltiTaskbarBarWindow"),
                ..Default::default()
            };
            RegisterClassExW(&wc);
        }
    });
}

fn ensure_tip_class_registered() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        if let Ok(hinst) = GetModuleHandleW(None) {
            let wc = WNDCLASSEXW {
                cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(tip_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: w!("VoltiTaskbarTipWindow"),
                ..Default::default()
            };
            RegisterClassExW(&wc);
        }
    });
}

unsafe extern "system" fn tip_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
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
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut BarState };
            if let Some(st) = unsafe { ptr.as_mut() } {
                st.paint_hover_tip(hdc);
            }
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn schedule_ws_trim(bar_hwnd: HWND) {
    if !bar_hwnd.is_invalid() {
        unsafe {
            let _ = SetTimer(Some(bar_hwnd), TIMER_TRIM_WS, 400, None);
        }
    }
}

fn taskbar_and_monitor_rects() -> Option<(HWND, RECT, RECT)> {
    unsafe {
        let shell_tray = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
        if shell_tray.is_invalid() {
            return None;
        }
        let mut tray_rc = RECT::default();
        if GetWindowRect(shell_tray, &mut tray_rc).is_err() {
            return None;
        }
        let mon = MonitorFromWindow(shell_tray, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: core::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return None;
        }
        Some((shell_tray, tray_rc, mi.rcMonitor))
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_hover_tip_surface(
    c: &D2dCanvas,
    theme: &ThemeTokens,
    backdrop: BackdropMode,
    dpi: f32,
    w_dip: f32,
    h_dip: f32,
    devices: &[DeviceSnapshot],
    locale: Locale,
) {
    let bounds = RectF::new(0.0, 0.0, w_dip, h_dip);
    match backdrop {
        BackdropMode::Acrylic => c.fill_rounded_rect(bounds, 8.0, theme.panel_tint),
        BackdropMode::Mica => c.fill_rounded_rect(bounds, 8.0, theme.panel_tint_mica),
        BackdropMode::Solid | BackdropMode::AlphaGrid => {}
    }
    c.stroke_rounded_rect(bounds.inset(0.5), 8.0, 1.0, dpi, theme.stroke_subtle);
    let spec_col = if theme.is_dark {
        Color::new(1.0, 1.0, 1.0, 0.12)
    } else {
        Color::new(1.0, 1.0, 1.0, 0.65)
    };
    c.draw_line_snapped(
        PointF::new(8.0, 1.0),
        PointF::new(w_dip - 8.0, 1.0),
        1.0,
        dpi,
        spec_col,
    );

    // Compact header matching FlyoutWindow's Volti V• geometric mark
    let sx = 12.0;
    let sw = w_dip - 24.0;
    c.draw_line_aa(
        PointF::new(sx + 2.0, 12.0),
        PointF::new(sx + 6.0, 21.0),
        2.0,
        theme.text_primary,
        true,
    );
    c.draw_line_aa(
        PointF::new(sx + 6.0, 21.0),
        PointF::new(sx + 10.2, 13.5),
        2.0,
        theme.text_primary,
        true,
    );
    c.fill_ellipse(PointF::new(sx + 12.5, 11.2), 1.8, 1.8, theme.accent);
    c.draw_text(
        "Volti",
        RectF::new(sx + 19.0, 6.0, 80.0, 20.0),
        TextStyle::DeviceName,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        false,
    );
    let count_lbl = if locale == Locale::ZhCn {
        format!("{} 台设备", devices.len())
    } else if devices.len() == 1 {
        "1 device".to_string()
    } else {
        format!("{} devices", devices.len())
    };
    c.draw_text(
        &count_lbl,
        RectF::new(sx + 90.0, 6.0, sw - 90.0, 20.0),
        TextStyle::Caption,
        theme.text_tertiary,
        HAlign::Right,
        VAlign::Center,
        true,
        false,
    );

    let mut y = 30.0;
    if devices.is_empty() {
        let empty_card = RectF::new(sx, y, sw, 40.0);
        c.fill_rounded_rect(empty_card, 7.0, theme.card_bg);
        c.stroke_rounded_rect(empty_card, 7.0, 1.0, dpi, theme.stroke_subtle);
        let msg = if locale == Locale::ZhCn {
            "暂未检测到无线外设"
        } else {
            "No wireless peripherals"
        };
        c.draw_text(
            msg,
            empty_card,
            TextStyle::Caption,
            theme.text_secondary,
            HAlign::Center,
            VAlign::Center,
            false,
            true,
        );
        return;
    }

    let card_h = 42.0;
    for dev in devices {
        let card = RectF::new(sx, y, sw, card_h);
        c.fill_rounded_rect(card, 7.0, theme.card_bg);
        c.stroke_rounded_rect(card, 7.0, 1.0, dpi, theme.stroke_subtle);

        let icon_col = if dev.connection_state == ConnectionState::Offline {
            theme.status_offline
        } else {
            theme.battery_vibrant_color(dev)
        };
        draw_device_outline_icon(
            c,
            RectF::new(sx + 10.0, y + (card_h - 18.0) * 0.5, 18.0, 18.0),
            dev.kind,
            icon_col,
            1.45,
        );

        let name_rect = RectF::new(sx + 35.0, y + 4.5, sw - 96.0, 17.0);
        c.draw_text(
            &dev.name,
            name_rect,
            TextStyle::DeviceName,
            theme.text_primary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );

        let conn_label = dev.connection.display_label(locale);
        let (sub_text, sub_col) = match (dev.connection_state, dev.power_state) {
            (ConnectionState::Offline, _) => (
                if locale == Locale::ZhCn {
                    format!("已离线 · {conn_label}")
                } else {
                    format!("Offline · {conn_label}")
                },
                theme.status_offline,
            ),
            (_, PowerState::Charging) => (
                if locale == Locale::ZhCn {
                    format!("充电中 · {conn_label}")
                } else {
                    format!("Charging · {conn_label}")
                },
                theme.status_charging,
            ),
            (_, PowerState::Full) => (
                if locale == Locale::ZhCn {
                    format!("已充满 · {conn_label}")
                } else {
                    format!("Full · {conn_label}")
                },
                theme.status_charging,
            ),
            (ConnectionState::Stale, _) => (
                if locale == Locale::ZhCn {
                    format!("休眠中 · {conn_label}")
                } else {
                    format!("Asleep · {conn_label}")
                },
                theme.text_secondary,
            ),
            _ => match dev.endurance {
                EnduranceEstimate::ExactHours(_)
                | EnduranceEstimate::Days(_)
                | EnduranceEstimate::DayRange(_, _) => (
                    format!("{} · {conn_label}", dev.endurance.format_text(locale)),
                    theme.text_secondary,
                ),
                _ => (conn_label.to_string(), theme.text_secondary),
            },
        };
        c.draw_text(
            &sub_text,
            RectF::new(sx + 35.0, y + 21.5, sw - 96.0, 15.0),
            TextStyle::Caption,
            sub_col,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );

        let pct_text = dev.battery.format_short(true);
        let pct_col = if dev.connection_state == ConnectionState::Offline {
            theme.status_offline
        } else {
            theme.battery_vibrant_color(dev)
        };
        let has_bolt = dev.power_state == PowerState::Charging;
        let pct_w = if has_bolt { 40.0 } else { 48.0 };
        c.draw_text(
            &pct_text,
            RectF::new(
                sx + sw - 10.0 - pct_w - if has_bolt { 11.0 } else { 0.0 },
                y,
                pct_w,
                card_h,
            ),
            TextStyle::DevicePercent,
            pct_col,
            HAlign::Right,
            VAlign::Center,
            true,
            false,
        );
        if has_bolt {
            draw_glyph(
                c,
                RectF::new(sx + sw - 20.0, y + (card_h - 11.0) * 0.5, 11.0, 11.0),
                GlyphKind::ChargingBolt,
                pct_col,
                1.35,
            );
        }

        y += card_h + 5.0;
    }

    let hint = if locale == Locale::ZhCn {
        "左键展开面板 · 右键设置菜单"
    } else {
        "Click flyout · Right-click menu"
    };
    c.draw_text(
        hint,
        RectF::new(sx, h_dip - 22.0, sw, 18.0),
        TextStyle::Caption,
        theme.text_tertiary,
        HAlign::Center,
        VAlign::Center,
        false,
        true,
    );
}

unsafe extern "system" fn bar_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut BarState };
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
        WM_TIMER => {
            if wparam.0 == TIMER_DOCK_SYNC
                && let Some(st) = unsafe { ptr.as_mut() }
            {
                st.update_layout_and_render(hwnd, false);
            } else if wparam.0 == TIMER_DOCK_SETTLE {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_DOCK_SETTLE);
                }
                if let Some(st) = unsafe { ptr.as_mut() } {
                    st.pending_restore = false;
                    st.update_layout_and_render_inner(hwnd, false, true);
                }
            } else if wparam.0 == TIMER_DOCK_POST_SETTLE {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_DOCK_POST_SETTLE);
                }
                if let Some(st) = unsafe { ptr.as_mut() } {
                    st.update_layout_and_render(hwnd, false);
                }
            } else if wparam.0 == TIMER_HOVER_TIP {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_HOVER_TIP);
                }
                if let Some(st) = unsafe { ptr.as_ref() }
                    && st.hovered
                {
                    unsafe {
                        let _ = PostMessageW(
                            Some(st.host_hwnd),
                            WM_VOLT_BAR_CMD,
                            WPARAM(BCMD_HOVER_TIP_SHOW),
                            LPARAM(0),
                        );
                    }
                }
            } else if wparam.0 == TIMER_TRIM_WS {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_TRIM_WS);
                }
                if let Some(st) = unsafe { ptr.as_ref() } {
                    unsafe {
                        let _ = PostMessageW(
                            Some(st.host_hwnd),
                            WM_VOLT_BAR_CMD,
                            WPARAM(BCMD_TRIM_WS),
                            LPARAM(0),
                        );
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                if !st.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    st.tracking_mouse = true;
                }
                if !st.hovered {
                    st.hovered = true;
                    st.update_layout_and_render(hwnd, true);
                    unsafe {
                        let _ = SetTimer(Some(hwnd), TIMER_HOVER_TIP, 320, None);
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                st.tracking_mouse = false;
                st.hide_tip(hwnd);
                if st.hovered {
                    st.hovered = false;
                    st.update_layout_and_render(hwnd, true);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                st.hide_tip(hwnd);
                let anchor_x = st.last_x + st.last_w / 2;
                unsafe {
                    let _ = PostMessageW(
                        Some(st.host_hwnd),
                        WM_VOLT_BAR_CMD,
                        WPARAM(BCMD_TOGGLE_FLYOUT),
                        LPARAM(anchor_x as isize),
                    );
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                st.hide_tip(hwnd);
                let mut pt = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                    let packed = ((pt.x & 0xFFFF) as isize) | (((pt.y & 0xFFFF) as isize) << 16);
                    let _ = PostMessageW(
                        Some(st.host_hwnd),
                        WM_VOLT_BAR_CMD,
                        WPARAM(BCMD_SHOW_MENU),
                        LPARAM(packed),
                    );
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
