//! Optional floating desktop battery widget reusing all 8 `volt_ui::widgets::WidgetStyle` cards.
//! Only created when `config.widget_enabled == true`; destroyed cleanly when disabled for zero overhead.

use volt_core::AppConfig;
use volt_model::{DeviceSnapshot, Locale, PointF, RectF, WidgetStyle};
use volt_ui::dwm::apply_window_chrome;
use volt_ui::pixel::{dip_to_px, dpi_scale};
use volt_ui::widgets::{
    draw_capsule_widget, draw_classic_battery_widget, draw_mini_bar_card_widget,
    draw_quad_grid_widget, draw_soft_tile_widget, draw_widget_style,
};
use volt_ui::{D2dCanvas, ThemeTokens};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyMenu, DestroyWindow, GetCursorPos, GetWindowRect, IDC_ARROW, LoadCursorW,
    MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, RegisterClassExW, SPI_GETWORKAREA, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SetForegroundWindow, SetWindowPos, ShowWindow, SystemParametersInfoW,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, TrackPopupMenuEx, WNDCLASSEXW, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, GWLP_USERDATA, SetWindowLongPtrW, WM_CONTEXTMENU, WM_CREATE, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_PAINT, WM_SETTINGCHANGE,
};
use windows::core::{PCWSTR, w};

pub const WM_VOLT_WIDGET_CMD: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 20;
pub const WCMD_OPEN_FLYOUT: usize = 1;
pub const WCMD_STYLE_CHANGED: usize = 2;
pub const WCMD_POS_CHANGED: usize = 3;
pub const WCMD_DISABLE_WIDGET: usize = 4;

const CMD_STYLE_BASE: u32 = 2000;
const CMD_WIDGET_HIDE: u32 = 2050;

pub struct WidgetWindow {
    pub hwnd: HWND,
    state: Box<WidgetState>,
}

struct WidgetState {
    host_hwnd: HWND,
    canvas: D2dCanvas,
    dpi: f32,
    width_px: i32,
    height_px: i32,
    cfg: AppConfig,
    devices: Vec<DeviceSnapshot>,
    dragging: bool,
    drag_offset_x: i32,
    drag_offset_y: i32,
}

impl WidgetWindow {
    pub fn create(host_hwnd: HWND, cfg: &AppConfig, devices: &[DeviceSnapshot]) -> windows::core::Result<Self> {
        ensure_class_registered();
        let sys_dpi = unsafe { GetDpiForSystem() as f32 };
        let (w_dip, h_dip) = desired_dip_size(cfg.widget_style, devices);
        let w_px = dip_to_px(w_dip, sys_dpi);
        let h_px = dip_to_px(h_dip, sys_dpi);

        let (x_px, y_px) = resolve_initial_position(cfg.widget_x, cfg.widget_y, w_px, h_px);
        let mut state = Box::new(WidgetState {
            host_hwnd,
            canvas: D2dCanvas::new()?,
            dpi: sys_dpi,
            width_px: w_px,
            height_px: h_px,
            cfg: cfg.clone(),
            devices: devices.to_vec(),
            dragging: false,
            drag_offset_x: 0,
            drag_offset_y: 0,
        });

        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None)?;
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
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
        crate::disable_window_ime(hwnd);

        let real_dpi = unsafe { GetDpiForWindow(hwnd) as f32 };
        if real_dpi > 0.0 {
            state.dpi = real_dpi;
        }
        let theme = ThemeTokens::resolve(cfg.theme_mode, None);
        apply_window_chrome(hwnd, theme.is_dark, cfg.backdrop);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(Some(hwnd), None, false);
        }

        Ok(Self { hwnd, state })
    }

    pub fn update(&mut self, cfg: &AppConfig, devices: &[DeviceSnapshot]) {
        let style_changed = self.state.cfg.widget_style != cfg.widget_style
            || self.state.cfg.theme_mode != cfg.theme_mode
            || self.state.cfg.backdrop != cfg.backdrop;
        self.state.cfg = cfg.clone();
        self.state.devices = devices.to_vec();

        let (w_dip, h_dip) = desired_dip_size(cfg.widget_style, devices);
        let new_w = dip_to_px(w_dip, self.state.dpi);
        let new_h = dip_to_px(h_dip, self.state.dpi);
        if new_w != self.state.width_px || new_h != self.state.height_px {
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
                    windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                        | windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER
                        | SWP_NOACTIVATE,
                );
            }
        }
        if style_changed {
            let theme = ThemeTokens::resolve(cfg.theme_mode, None);
            apply_window_chrome(self.hwnd, theme.is_dark, cfg.backdrop);
        }
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }
}

impl Drop for WidgetWindow {
    fn drop(&mut self) {
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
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

fn visible_count(devices: &[DeviceSnapshot], max_n: usize) -> usize {
    devices.iter().filter(|d| d.show_in_widget).take(max_n).count().max(1)
}

fn desired_dip_size(style: WidgetStyle, devices: &[DeviceSnapshot]) -> (f32, f32) {
    let n = visible_count(devices, 3) as f32;
    match style {
        WidgetStyle::Numeric => ((n * 46.0 + 16.0).max(96.0), 42.0),
        WidgetStyle::Inline => ((n * 68.0 + 14.0).max(118.0), 40.0),
        WidgetStyle::Array => ((n * 54.0 + 14.0).max(100.0), 48.0),
        WidgetStyle::Ring => ((n * 64.0 + 16.0).max(116.0), 46.0),
        WidgetStyle::Fill => ((n * 54.0 + 16.0).max(106.0), 48.0),
        WidgetStyle::Linear => {
            let rows = visible_count(devices, 4) as f32;
            (256.0, rows * 32.0 + 16.0)
        }
        WidgetStyle::Endurance => (148.0, 96.0),
        WidgetStyle::Compact => (166.0, 126.0),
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

fn render_widget_frame(st: &mut WidgetState, hdc: windows::Win32::Graphics::Gdi::HDC) {
    let theme = ThemeTokens::resolve(st.cfg.theme_mode, None);
    let scale = dpi_scale(st.dpi);
    let w_dip = st.width_px as f32 / scale;
    let h_dip = st.height_px as f32 / scale;
    let bounds = RectF::new(0.0, 0.0, w_dip, h_dip);

    let _ = st.canvas.render_frame(
        Some(hdc),
        st.width_px,
        st.height_px,
        st.dpi,
        st.cfg.backdrop,
        &theme,
        |c| {
            let visible: Vec<DeviceSnapshot> = st
                .devices
                .iter()
                .filter(|d| d.show_in_widget)
                .cloned()
                .collect();
            let list: &[DeviceSnapshot] = if visible.is_empty() { &st.devices } else { &visible };

            match st.cfg.widget_style {
                WidgetStyle::Compact => {
                    draw_quad_grid_widget(c, &theme, st.dpi, bounds.inset(4.0), list);
                }
                WidgetStyle::Linear => {
                    draw_mini_bar_card_widget(c, &theme, st.dpi, bounds.inset(4.0), list);
                }
                WidgetStyle::Endurance if !list.is_empty() => {
                    draw_soft_tile_widget(c, &theme, st.dpi, bounds.inset(4.0), &list[0]);
                }
                WidgetStyle::Fill if list.len() == 1 => {
                    draw_capsule_widget(c, &theme, st.dpi, bounds.inset(4.0), &list[0]);
                }
                WidgetStyle::Ring if list.len() == 1 => {
                    draw_classic_battery_widget(c, &theme, st.dpi, bounds.inset(4.0), &list[0]);
                }
                other => {
                    let inner = bounds.inset(2.0);
                    c.fill_rounded_rect(inner, 8.0, theme.card_bg);
                    c.stroke_rounded_rect(inner, 8.0, 1.0, st.dpi, theme.stroke_subtle);
                    draw_widget_style(
                        c,
                        &theme,
                        st.dpi,
                        inner.inset(4.0),
                        list,
                        other,
                        st.cfg.locale,
                        true,
                    );
                }
            }
            let _ = PointF::default();
        },
    );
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
                            | windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER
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
                        let packed = ((rc.left & 0xFFFF) as usize) | (((rc.top & 0xFFFF) as usize) << 16);
                        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                            Some(st.host_hwnd),
                            WM_VOLT_WIDGET_CMD,
                            WPARAM(WCMD_POS_CHANGED),
                            LPARAM(packed as isize),
                        );
                    }
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            if let Some(st) = unsafe { ptr.as_ref() } {
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                        Some(st.host_hwnd),
                        WM_VOLT_WIDGET_CMD,
                        WPARAM(WCMD_OPEN_FLYOUT),
                        LPARAM(0),
                    );
                }
            }
            LRESULT(0)
        }
        WM_CONTEXTMENU => {
            if let Some(st) = unsafe { ptr.as_ref() } {
                unsafe {
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    if let Ok(hmenu) = CreatePopupMenu() {
                        let zh = st.cfg.locale == Locale::ZhCn;
                        for (idx, &style) in WidgetStyle::ALL.iter().enumerate() {
                            let w: Vec<u16> = style.name(st.cfg.locale).encode_utf16().chain(Some(0)).collect();
                            let chk = if st.cfg.widget_style == style {
                                MF_CHECKED
                            } else {
                                MF_UNCHECKED
                            };
                            let _ = AppendMenuW(hmenu, MF_STRING | chk, (CMD_STYLE_BASE as usize) + idx, PCWSTR(w.as_ptr()));
                        }
                        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                        let hide_w: Vec<u16> = (if zh { "隐藏桌面组件" } else { "Hide Widget" })
                            .encode_utf16()
                            .chain(Some(0))
                            .collect();
                        let _ = AppendMenuW(hmenu, MF_STRING, CMD_WIDGET_HIDE as usize, PCWSTR(hide_w.as_ptr()));
                        let _ = SetForegroundWindow(hwnd);
                        let cmd = TrackPopupMenuEx(
                            hmenu,
                            (TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON
                                | windows::Win32::UI::WindowsAndMessaging::TPM_RETURNCMD)
                                .0,
                            pt.x,
                            pt.y,
                            hwnd,
                            None,
                        );
                        let _ = DestroyMenu(hmenu);
                        if cmd.0 as u32 == CMD_WIDGET_HIDE {
                            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                                Some(st.host_hwnd),
                                WM_VOLT_WIDGET_CMD,
                                WPARAM(WCMD_DISABLE_WIDGET),
                                LPARAM(0),
                            );
                        } else if cmd.0 as u32 >= CMD_STYLE_BASE
                            && ((cmd.0 as u32 - CMD_STYLE_BASE) as usize) < WidgetStyle::ALL.len()
                        {
                            let idx = (cmd.0 as u32 - CMD_STYLE_BASE) as usize;
                            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                                Some(st.host_hwnd),
                                WM_VOLT_WIDGET_CMD,
                                WPARAM(WCMD_STYLE_CHANGED),
                                LPARAM(idx as isize),
                            );
                        }
                    }
                }
            }
            LRESULT(0)
        }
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
