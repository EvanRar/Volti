//! Windows 11 Taskbar Inline Bar (`WS_EX_LAYERED`, per-pixel transparent via `UpdateLayeredWindow`).
//! Docks snugly to the left of `TrayNotifyWnd`, owned by `Shell_TrayWnd` so it never sinks behind
//! the taskbar, hides only during true monitor-spanning fullscreen windows, and stays always hittable.

use volt_core::AppConfig;
use volt_model::{DeviceSnapshot, PointF, RectF, ThemeMode, WidgetStyle};
use volt_ui::icons::{GlyphKind, draw_glyph};
use volt_ui::pixel::dip_to_px;
use volt_ui::theme::detect_taskbar_dark_mode;
use volt_ui::typography::{HAlign, TextStyle, VAlign};
use volt_ui::widgets::draw_widget_style;
use volt_ui::{D2dCanvas, ThemeTokens};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW,
    FindWindowW, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindow, GetWindowLongPtrW,
    GetWindowRect, GW_HWNDPREV, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, IsWindowVisible,
    KillTimer, LoadCursorW, MA_NOACTIVATE, PostMessageW, RegisterClassExW, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, WM_CREATE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_DOCK_SYNC: usize = 1;

pub const WM_VOLT_BAR_CMD: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 30;
pub const BCMD_TOGGLE_FLYOUT: usize = 1;
pub const BCMD_SHOW_MENU: usize = 2;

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
}

impl TaskbarBarWindow {
    pub fn create(
        host_hwnd: HWND,
        cfg: &AppConfig,
        devices: &[DeviceSnapshot],
    ) -> windows::core::Result<Self> {
        ensure_class_registered();
        let state = Box::new(BarState {
            host_hwnd,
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
        crate::disable_window_ime(hwnd);

        unsafe {
            let _ = SetTimer(Some(hwnd), TIMER_DOCK_SYNC, 1000, None);
        }

        let mut bar = Self { hwnd, state };
        bar.sync(cfg, devices);
        Ok(bar)
    }

    pub fn sync(&mut self, cfg: &AppConfig, devices: &[DeviceSnapshot]) {
        self.state.cfg = cfg.clone();
        self.state.devices = devices.to_vec();
        let sig = self.state.compute_render_signature();
        let changed = sig != self.state.last_render_sig;
        if self.state.update_layout_and_render(self.hwnd, changed) && changed {
            self.state.last_render_sig = sig;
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
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_DOCK_SYNC);
                let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
    }
}

impl BarState {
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
            self.cfg.locale as u8,
            self.hovered as u8,
            detect_taskbar_dark_mode() as u8,
        ]);
        for d in &self.devices {
            mix(d.id.as_bytes());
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
        let Some((x_px, y_px, w_px, h_px, dpi)) = self.compute_dock_geometry(hwnd) else {
            if self.visible {
                self.visible = false;
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
            return true;
        };

        let geom_changed = x_px != self.last_x
            || y_px != self.last_y
            || w_px != self.last_w
            || h_px != self.last_h
            || (dpi - self.last_dpi).abs() > 0.5;

        if !force_repaint && !geom_changed && self.visible {
            unsafe {
                if !IsWindowVisible(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
                // Re-assert topmost only if another window slipped above us in Z-order.
                let prev = GetWindow(hwnd, GW_HWNDPREV).unwrap_or_default();
                if !prev.is_invalid() {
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
            unsafe {
                if !self.visible {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    self.visible = true;
                }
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
        rendered
    }

    fn compute_dock_geometry(&self, self_hwnd: HWND) -> Option<(i32, i32, i32, i32, f32)> {
        if !self.cfg.taskbar_bar_enabled {
            return None;
        }

        unsafe {
            let shell_tray = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
            if shell_tray.is_invalid() || !IsWindowVisible(shell_tray).as_bool() {
                return None;
            }
            if is_taskbar_covered_by_fullscreen(shell_tray, self_hwnd, self.host_hwnd) {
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
            let visible_count = self
                .devices
                .iter()
                .filter(|d| d.show_in_widget)
                .take(4)
                .count();
            let style = effective_bar_style(self.cfg.taskbar_bar_style);
            let w_dip = if visible_count == 0 {
                56.0
            } else {
                desired_bar_dip_width(style, visible_count)
            };
            let w_px = dip_to_px(w_dip, dpi).min((notify_rc.left - tray_rc.left - 16).max(32));
            let h_px = (tray_h - dip_to_px(8.0, dpi)).max(dip_to_px(36.0, dpi));
            let x_px = notify_rc.left - w_px - dip_to_px(4.0, dpi);
            let y_px = tray_rc.top + (tray_h - h_px) / 2;

            Some((x_px, y_px, w_px, h_px, dpi))
        }
    }
}

unsafe fn is_taskbar_covered_by_fullscreen(
    shell_tray: HWND,
    self_hwnd: HWND,
    host_hwnd: HWND,
) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_invalid() || fg == shell_tray || fg == self_hwnd || fg == host_hwnd {
        return false;
    }
    if !unsafe { IsWindowVisible(fg).as_bool() } {
        return false;
    }
    let mut cls = [0u16; 64];
    let n = unsafe { GetClassNameW(fg, &mut cls) } as usize;
    if n > 0 {
        let name = String::from_utf16_lossy(&cls[..n]);
        if matches!(
            name.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "VoltiQuickFlyoutWindow"
                | "VoltiFluentMenuWindow"
                | "VoltiFloatingWidgetWindow"
                | "VoltiTaskbarBarWindow"
        ) {
            return false;
        }
    }

    let mon = unsafe { MonitorFromWindow(shell_tray, MONITOR_DEFAULTTOPRIMARY) };
    let mut mi = MONITORINFO {
        cbSize: core::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(mon, &mut mi).as_bool() } {
        return false;
    }
    let mut fg_rc = RECT::default();
    if unsafe { GetWindowRect(fg, &mut fg_rc) }.is_err() {
        return false;
    }
    let mon_rc = mi.rcMonitor;
    fg_rc.left <= mon_rc.left
        && fg_rc.top <= mon_rc.top
        && fg_rc.right >= mon_rc.right
        && fg_rc.bottom >= mon_rc.bottom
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

fn desired_bar_dip_width(style: WidgetStyle, count: usize) -> f32 {
    let n = count.clamp(1, 4) as f32;
    let body = match style {
        WidgetStyle::Inline => n * 70.0 + (n - 1.0) * 12.0,
        WidgetStyle::Fill => n * 28.0 + (n - 1.0) * 14.0,
        WidgetStyle::Ring => n * 30.0 + (n - 1.0) * 12.0,
        WidgetStyle::Array => n * 34.0 + (n - 1.0) * 8.0 + 12.0,
        WidgetStyle::Numeric => n * 48.0 + (n - 1.0) * 10.0,
        _ => n * 70.0 + (n - 1.0) * 12.0,
    };
    body + 18.0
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
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                st.tracking_mouse = false;
                if st.hovered {
                    st.hovered = false;
                    st.update_layout_and_render(hwnd, true);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP => {
            if let Some(st) = unsafe { ptr.as_ref() } {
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
            if let Some(st) = unsafe { ptr.as_ref() } {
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
