//! Windows 11 Fluent Quick Flyout Window (`WS_POPUP`) with:
//! - Approved Control Gallery Tab 5 layout (`Compact` / `Detailed` modes, NO bottom footer buttons)
//! - Clean Overview -> Per-Device Detail drill-down inside the SAME Fluent Acrylic surface
//! - Borderless native IME inline rename + 7-icon override + adaptive polling + hide/unhide
//! - Inline Settings view (Mode, Tray Style & Scale, Theme, Backdrop, Bar, Widget, Animations, DND, Probe)
//! - Lazy `Option<D2dCanvas>` dropped 1.2s after hide + `K32EmptyWorkingSet` for `< 5 MB` idle footprint

use crate::taskbar_bar::TASKBAR_BAR_STYLES;
use crate::widget::{DESKTOP_WIDGET_STYLES, effective_desktop_widget_style};
use std::time::Instant;
use volt_core::config::normalize_tray_scale;
use volt_core::{AppConfig, CURRENT_VERSION, UpdateInfo};
use volt_model::{
    BackdropMode, Color, ControlState, DeviceKind, DeviceSnapshot, DndState, FlyoutMode, Locale,
    PointF, RectF, RefreshPolicy, ThemeMode, TrayIconStyle,
};
use volt_ui::D2dCanvas;
use volt_ui::ThemeTokens;
use volt_ui::controls::{
    draw_button, draw_device_row, draw_icon_button, draw_segmented_control, draw_toggle_switch,
};
use volt_ui::dwm::{apply_window_chrome, clear_window_chrome};
use volt_ui::icons::{GlyphKind, draw_device_icon_outline, draw_glyph, draw_volti_brand_mark};
use volt_ui::layout::{HitId, InteractionState, NodeKind};
use volt_ui::pixel::{dip_to_px, dpi_scale};
use volt_ui::typography::{HAlign, TextStyle, VAlign};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, HDC, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT,
    TrackMouseEvent, VK_ESCAPE, VK_RETURN, VK_SHIFT, VK_SPACE, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    ES_AUTOHSCROLL, GetParent, GetWindowLongPtrW, GWLP_USERDATA, GWLP_WNDPROC, HWND_TOPMOST,
    IDC_ARROW, KillTimer, LoadCursorW, MoveWindow, PostMessageW, RegisterClassExW, SW_HIDE,
    SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageW, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, SPI_GETWORKAREA, SystemParametersInfoW,
    WA_INACTIVE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_APP, WM_CHAR, WM_CREATE,
    WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_GETTEXT, WM_GETTEXTLENGTH, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETTINGCHANGE, WM_SETTEXT, WM_TIMER,
    WNDCLASSEXW, WNDPROC, WS_CHILD, WS_CLIPCHILDREN, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WS_VISIBLE,
};
use windows::core::w;

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_IME_COMPOSITION: u32 = 0x010F;
const WM_IME_ENDCOMPOSITION: u32 = 0x010E;
const WM_CUT: u32 = 0x0300;
const WM_PASTE: u32 = 0x0302;
const WM_CLEAR: u32 = 0x0303;
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;
const WM_APP_INLINE_COMMIT: u32 = WM_APP + 91;
const WM_APP_INLINE_CANCEL: u32 = WM_APP + 92;
const WM_APP_INLINE_REDRAW: u32 = WM_APP + 93;
const EM_GETSEL: u32 = 0x00B0;
const EM_SETSEL: u32 = 0x00B1;
const TIMER_IDLE_TRIM: usize = 2;
const TIMER_CARET: usize = 3;

pub const WM_VOLT_FLYOUT_EVENT: u32 = WM_APP + 10;
pub const FEVT_REFRESH_NOW: usize = 1;
pub const FEVT_CONFIG_CHANGED: usize = 2;
pub const FEVT_EXPORT_PROBE: usize = 3;
pub const FEVT_CHECK_UPDATES: usize = 4;
pub const FEVT_APPLY_UPDATE: usize = 5;
pub const FEVT_SKIP_UPDATE: usize = 6;

const FLYOUT_W_DIP: f32 = 376.0;

// Hit IDs
const ID_BTN_REFRESH: u32 = 10;
const ID_BTN_SETTINGS: u32 = 11;
const ID_BTN_PIN: u32 = 12;
const ID_BTN_BACK: u32 = 13;
const ID_HDR_MODE_BASE: u32 = 20;

const ID_ROW_BASE: u32 = 100;
const ID_DEV_REFRESH_BASE: u32 = 200;
const ID_DEV_THRESH_BASE: u32 = 210;
const ID_DEV_NOTIFY_FULL: u32 = 220;
const ID_DEV_SHOW_WIDGET: u32 = 221;
const ID_DEV_RENAME: u32 = 222;
const ID_DEV_RENAME_SAVE: u32 = 223;
const ID_DEV_RENAME_RESET: u32 = 224;
const ID_DEV_RENAME_CANCEL: u32 = 225;
const ID_DEV_RENAME_INPUT: u32 = 226;
const ID_DEV_ICON_BASE: u32 = 230;
const ID_DEV_ICON_RESET: u32 = 240;
const ID_DEV_HIDE: u32 = 241;

const ID_SET_TAB_BASE: u32 = 300;
const ID_SET_TRAY_BASE: u32 = 310;
const ID_SET_THEME_BASE: u32 = 320;
const ID_SET_BACKDROP_BASE: u32 = 330;
const ID_SET_WIDGET_TOGGLE: u32 = 340;
const ID_SET_ANIM_TOGGLE: u32 = 342;
const ID_SET_DND_TOGGLE: u32 = 343;
const ID_SET_PAUSE_OFF_TOGGLE: u32 = 344;
const ID_SET_NOTIFY_TOGGLE: u32 = 345;
const ID_SET_AUTOSTART_TOGGLE: u32 = 346;
const ID_SET_EXPORT_PROBE: u32 = 347;
const ID_SET_BAR_TOGGLE: u32 = 348;
const ID_SET_MULTI_TRAY_TOGGLE: u32 = 350;
const ID_SET_TRAY_SCALE_BASE: u32 = 360;
const ID_SET_UNHIDE_ALL: u32 = 370;
const ID_SET_CHECK_UPDATE: u32 = 371;
const ID_SET_BAR_STYLE_BASE: u32 = 380;
const ID_SET_UPDATE_SCHED_BASE: u32 = 390;
const ID_SET_WIDGET_STYLE_BASE: u32 = 395;

const ID_UPD_BANNER_APPLY: u32 = 400;
const ID_UPD_BANNER_LATER: u32 = 401;
const ID_UPD_BANNER_SKIP: u32 = 402;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Appearance,
    Widgets,
    General,
}

impl SettingsTab {
    fn index(self) -> usize {
        match self {
            Self::Appearance => 0,
            Self::Widgets => 1,
            Self::General => 2,
        }
    }

    fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Widgets,
            2 => Self::General,
            _ => Self::Appearance,
        }
    }
}

const DEVICE_KIND_ORDER: &[DeviceKind] = &[
    DeviceKind::Mouse,
    DeviceKind::Keyboard,
    DeviceKind::Headset,
    DeviceKind::Earbuds,
    DeviceKind::Gamepad,
    DeviceKind::Stylus,
    DeviceKind::Speaker,
];
const TRAY_SCALE_VALUES: &[u8] = &[100, 125, 150];
const REFRESH_LABELS_ZH: &[&str] = &["自适应", "30秒", "2分钟", "5分钟"];
const REFRESH_LABELS_EN: &[&str] = &["Adaptive", "30s", "2m", "5m"];
const REFRESH_POLICIES: &[RefreshPolicy] = &[
    RefreshPolicy::Adaptive,
    RefreshPolicy::Seconds(30),
    RefreshPolicy::Seconds(120),
    RefreshPolicy::Seconds(300),
];
const THRESH_VALUES: &[u8] = &[0, 15, 20, 30];
const THRESH_LABELS_ZH: &[&str] = &["关闭", "15%", "20%", "30%"];
const THRESH_LABELS_EN: &[&str] = &["Off", "15%", "20%", "30%"];

#[derive(Debug, Clone, PartialEq, Eq)]
enum FlyoutView {
    Overview,
    DeviceDetail(String),
    Settings,
}

pub struct FlyoutWindow {
    pub hwnd: HWND,
    state: Box<FlyoutState>,
}

struct FlyoutState {
    host_hwnd: HWND,
    canvas: Option<D2dCanvas>,
    interaction: InteractionState,
    tracking_mouse: bool,
    visible: bool,
    pinned: bool,
    view: FlyoutView,
    settings_tab: SettingsTab,
    suppress_auto_hide_once: bool,
    last_hidden_at: Option<Instant>,
    probe_feedback: Option<String>,
    available_update: Option<UpdateInfo>,
    update_banner_dismissed: bool,
    update_checking: bool,
    dpi: f32,
    width_px: i32,
    height_px: i32,
    anchor_x: Option<i32>,
    cfg: AppConfig,
    devices: Vec<DeviceSnapshot>,
    dnd_state: DndState,
    editing_name: bool,
    caret_on: bool,
    edit_hwnd: HWND,
    last_paint_us: u128,
}

impl FlyoutWindow {
    pub fn create(
        host_hwnd: HWND,
        cfg: &AppConfig,
        devices: &[DeviceSnapshot],
        dnd_state: DndState,
    ) -> windows::core::Result<Self> {
        ensure_class_registered();
        let dpi = unsafe { GetDpiForSystem() as f32 }.max(96.0);
        let mut state = Box::new(FlyoutState {
            host_hwnd,
            canvas: None,
            interaction: InteractionState::default(),
            tracking_mouse: false,
            visible: false,
            pinned: false,
            view: FlyoutView::Overview,
            settings_tab: SettingsTab::Appearance,
            suppress_auto_hide_once: false,
            last_hidden_at: None,
            probe_feedback: None,
            available_update: None,
            update_banner_dismissed: false,
            update_checking: false,
            dpi,
            width_px: dip_to_px(FLYOUT_W_DIP, dpi),
            height_px: dip_to_px(260.0, dpi),
            anchor_x: None,
            cfg: cfg.clone(),
            devices: devices.to_vec(),
            dnd_state,
            editing_name: false,
            caret_on: true,
            edit_hwnd: HWND::default(),
            last_paint_us: 0,
        });

        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None)?;
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                w!("VoltiQuickFlyoutWindow"),
                w!("Volti"),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                state.width_px,
                state.height_px,
                None,
                None,
                Some(hinst.into()),
                Some((&*state) as *const FlyoutState as *const _),
            )?
        };
        crate::disable_window_ime(hwnd);

        let real_dpi = unsafe { GetDpiForWindow(hwnd) as f32 };
        if real_dpi > 0.0 {
            state.dpi = real_dpi;
        }

        Ok(Self { hwnd, state })
    }

    pub fn config(&self) -> &AppConfig {
        &self.state.cfg
    }

    pub fn set_data(&mut self, cfg: &AppConfig, devices: &[DeviceSnapshot], dnd_state: DndState) {
        let chrome_dirty = self.state.cfg.theme_mode != cfg.theme_mode
            || self.state.cfg.backdrop != cfg.backdrop;
        self.state.cfg = cfg.clone();
        self.state.devices = devices.to_vec();
        self.state.dnd_state = dnd_state;
        if let FlyoutView::DeviceDetail(ref dev_id) = self.state.view
            && !self.state.devices.iter().any(|d| &d.id == dev_id)
        {
            self.state.cancel_inline_rename();
            self.state.view = FlyoutView::Overview;
        }
        if self.state.visible {
            if chrome_dirty {
                let theme = ThemeTokens::resolve(cfg.theme_mode, None);
                apply_window_chrome(self.hwnd, theme.is_dark, cfg.backdrop);
            }
            self.state.reposition_and_resize(self.hwnd);
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn show_at_anchor(&mut self, open_settings: bool, anchor_x: Option<i32>) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_IDLE_TRIM);
        }
        self.state.cancel_inline_rename();
        self.state.anchor_x = anchor_x;
        self.state.view = if open_settings {
            FlyoutView::Settings
        } else {
            FlyoutView::Overview
        };
        self.state.probe_feedback = None;
        self.state.visible = true;
        self.state.last_hidden_at = None;
        self.state.suppress_auto_hide_once = false;
        let theme = ThemeTokens::resolve(self.state.cfg.theme_mode, None);
        apply_window_chrome(self.hwnd, theme.is_dark, self.state.cfg.backdrop);
        self.state.reposition_and_resize(self.hwnd);
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn hide(&mut self) {
        self.state.hide_self(self.hwnd);
    }

    pub fn toggle_at_anchor(&mut self, anchor_x: Option<i32>) {
        if self.state.visible {
            self.hide();
        } else if self
            .state
            .last_hidden_at
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(220))
        {
            // Recently closed via WM_ACTIVATE blur from clicking the tray/bar icon; do not reopen immediately.
        } else {
            self.show_at_anchor(false, anchor_x);
        }
    }

    pub fn is_visible(&self) -> bool {
        self.state.visible
    }

    pub fn set_probe_feedback(&mut self, msg: String) {
        self.state.probe_feedback = Some(msg);
        if self.state.visible {
            self.state.reposition_and_resize(self.hwnd);
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn set_update_state(
        &mut self,
        msg: Option<String>,
        available: Option<UpdateInfo>,
        checking: bool,
    ) {
        self.state.update_checking = checking;
        if let Some(info) = available {
            let changed_ver = self
                .state
                .available_update
                .as_ref()
                .is_none_or(|cur| cur.version != info.version);
            if changed_ver {
                self.state.update_banner_dismissed = false;
            }
            self.state.available_update = Some(info);
        }
        if msg.is_some() {
            self.state.probe_feedback = msg;
        }
        if self.state.visible {
            self.state.reposition_and_resize(self.hwnd);
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn set_update_banner_dismissed(&mut self, dismissed: bool) {
        self.state.update_banner_dismissed = dismissed;
        if self.state.visible {
            self.state.reposition_and_resize(self.hwnd);
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    /// Used by `--smoke-test` to measure real D2D paint in Compact + Detailed modes and then release DIB.
    pub fn run_smoke_paint_cycle(&mut self) -> u128 {
        self.state.visible = true;
        self.state.view = FlyoutView::Overview;
        self.state.cfg.flyout_mode = FlyoutMode::Compact;
        let _ = self.state.paint_to_hdc(None);
        self.state.cfg.flyout_mode = FlyoutMode::Detailed;
        let us = self.state.paint_to_hdc(None);
        self.state.visible = false;
        self.trim_idle_resources();
        us
    }

    pub fn trim_idle_resources(&mut self) {
        self.state.trim_idle();
    }
}

impl Drop for FlyoutWindow {
    fn drop(&mut self) {
        self.state.destroy_edit_resources();
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_IDLE_TRIM);
                let _ = KillTimer(Some(self.hwnd), TIMER_CARET);
                let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
    }
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_KEYDOWN {
        let vk = wparam.0 as u16;
        if vk == VK_RETURN.0 {
            if let Ok(parent) = unsafe { GetParent(hwnd) } {
                unsafe {
                    let _ = PostMessageW(Some(parent), WM_APP_INLINE_COMMIT, WPARAM(0), LPARAM(0));
                }
            }
            return LRESULT(0);
        }
        if vk == VK_ESCAPE.0 {
            if let Ok(parent) = unsafe { GetParent(hwnd) } {
                unsafe {
                    let _ = PostMessageW(Some(parent), WM_APP_INLINE_CANCEL, WPARAM(0), LPARAM(0));
                }
            }
            return LRESULT(0);
        }
    } else if msg == WM_CHAR {
        let ch = wparam.0 as u16;
        if ch == b'\r' as u16 || ch == b'\n' as u16 || ch == 0x1B {
            return LRESULT(0);
        }
    }

    let orig_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    let orig: WNDPROC = if orig_ptr != 0 {
        unsafe { core::mem::transmute::<isize, WNDPROC>(orig_ptr) }
    } else {
        None
    };
    let res = unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) };
    if matches!(
        msg,
        WM_CHAR
            | WM_KEYDOWN
            | WM_KEYUP
            | WM_IME_COMPOSITION
            | WM_IME_ENDCOMPOSITION
            | WM_SETTEXT
            | WM_CUT
            | WM_PASTE
            | WM_CLEAR
    ) && let Ok(parent) = unsafe { GetParent(hwnd) }
    {
        unsafe {
            let _ = PostMessageW(Some(parent), WM_APP_INLINE_REDRAW, WPARAM(0), LPARAM(0));
        }
    }
    res
}

fn utf16_index_to_byte(text: &str, u16_pos: usize) -> usize {
    let mut utf16_count = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        if utf16_count >= u16_pos {
            return byte_idx;
        }
        utf16_count += ch.len_utf16();
    }
    text.len()
}

impl FlyoutState {
    fn destroy_edit_resources(&mut self) {
        if !self.edit_hwnd.is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.edit_hwnd);
            }
            self.edit_hwnd = HWND::default();
        }
        self.editing_name = false;
    }

    fn start_inline_rename(&mut self, parent_hwnd: HWND, current_name: &str) {
        self.editing_name = true;
        self.caret_on = true;
        if self.edit_hwnd.is_invalid()
            && let Ok(hinst) = unsafe { GetModuleHandleW(None) }
        {
            let ex = dip_to_px(36.0, self.dpi);
            let ey = dip_to_px(89.0, self.dpi);
            let eh = dip_to_px(18.0, self.dpi);
            if let Ok(ehwnd) = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("EDIT"),
                    w!(""),
                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                    ex,
                    ey,
                    0,
                    eh,
                    Some(parent_hwnd),
                    None,
                    Some(hinst.into()),
                    None,
                )
            } {
                let orig = unsafe {
                    SetWindowLongPtrW(ehwnd, GWLP_WNDPROC, edit_subclass_proc as *const () as isize)
                };
                unsafe {
                    SetWindowLongPtrW(ehwnd, GWLP_USERDATA, orig);
                }
                self.edit_hwnd = ehwnd;
            }
        }

        self.reposition_and_resize(parent_hwnd);
        if !self.edit_hwnd.is_invalid() {
            let cur_w: Vec<u16> = current_name.encode_utf16().chain(Some(0)).collect();
            unsafe {
                let _ = SendMessageW(
                    self.edit_hwnd,
                    WM_SETTEXT,
                    None,
                    Some(LPARAM(cur_w.as_ptr() as isize)),
                );
                let _ = ShowWindow(self.edit_hwnd, SW_SHOW);
                let _ = SendMessageW(
                    self.edit_hwnd,
                    EM_SETSEL,
                    Some(WPARAM(0)),
                    Some(LPARAM(-1)),
                );
                let _ = SetFocus(Some(self.edit_hwnd));
                let _ = SetTimer(Some(parent_hwnd), TIMER_CARET, 530, None);
            }
        }
    }

    fn cancel_inline_rename(&mut self) {
        self.editing_name = false;
        self.caret_on = false;
        if !self.edit_hwnd.is_invalid() {
            unsafe {
                if let Ok(parent) = GetParent(self.edit_hwnd) {
                    let _ = KillTimer(Some(parent), TIMER_CARET);
                }
                let _ = ShowWindow(self.edit_hwnd, SW_HIDE);
            }
        }
    }

    fn read_inline_rename_state(&self) -> (String, usize, usize) {
        if self.edit_hwnd.is_invalid() {
            return (String::new(), 0, 0);
        }
        unsafe {
            let len = SendMessageW(self.edit_hwnd, WM_GETTEXTLENGTH, None, None).0 as usize;
            let mut buf = vec![0u16; len + 1];
            let read = SendMessageW(
                self.edit_hwnd,
                WM_GETTEXT,
                Some(WPARAM(buf.len())),
                Some(LPARAM(buf.as_mut_ptr() as isize)),
            )
            .0 as usize;
            let text = String::from_utf16_lossy(&buf[..read.min(len)]);
            let mut sel_start: u32 = 0;
            let mut sel_end: u32 = 0;
            let _ = SendMessageW(
                self.edit_hwnd,
                EM_GETSEL,
                Some(WPARAM(&mut sel_start as *mut u32 as usize)),
                Some(LPARAM(&mut sel_end as *mut u32 as isize)),
            );
            let s = utf16_index_to_byte(&text, sel_start as usize);
            let e = utf16_index_to_byte(&text, sel_end as usize);
            (text, s.min(e), s.max(e))
        }
    }

    fn commit_inline_rename(&mut self, hwnd: HWND, reset_default: bool) {
        let FlyoutView::DeviceDetail(ref dev_id) = self.view else {
            self.cancel_inline_rename();
            return;
        };
        let target_id = dev_id.clone();
        let new_val = if reset_default {
            String::new()
        } else {
            self.read_inline_rename_state().0.trim().to_string()
        };
        self.cancel_inline_rename();
        let prefs = self.cfg.devices.entry(target_id.clone()).or_default();
        if new_val.is_empty() {
            prefs.custom_name = None;
        } else {
            prefs.custom_name = Some(new_val.clone());
            if let Some(dev) = self.devices.iter_mut().find(|d| d.id == target_id) {
                dev.name = new_val;
            }
        }
        self.reposition_and_resize(hwnd);
        self.notify_config_changed(hwnd);
    }

    fn sync_edit_geometry(&self) {
        if !self.editing_name || self.edit_hwnd.is_invalid() {
            return;
        }
        let ex = dip_to_px(36.0, self.dpi);
        let ey = dip_to_px(89.0, self.dpi);
        let eh = dip_to_px(18.0, self.dpi);
        unsafe {
            let _ = MoveWindow(self.edit_hwnd, ex, ey, 0, eh, false);
        }
    }

    fn hide_self(&mut self, hwnd: HWND) {
        self.destroy_edit_resources();
        self.visible = false;
        self.pinned = false;
        self.last_hidden_at = Some(Instant::now());
        if let Some(c) = &mut self.canvas {
            c.release_dib();
        }
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_CARET);
            let _ = ShowWindow(hwnd, SW_HIDE);
            clear_window_chrome(hwnd);
            let _ = SetTimer(Some(hwnd), TIMER_IDLE_TRIM, 400, None);
        }
    }

    fn trim_idle(&mut self) {
        if !self.visible {
            self.canvas = None;
            self.interaction.nodes.clear();
            unsafe {
                let _ = K32EmptyWorkingSet(GetCurrentProcess());
            }
        }
    }

    fn visible_update_banner(&self) -> Option<&UpdateInfo> {
        if self.update_banner_dismissed {
            return None;
        }
        let info = self.available_update.as_ref()?;
        if self.cfg.skipped_update_version.as_deref() == Some(info.version.as_str()) {
            return None;
        }
        Some(info)
    }

    fn desired_dip_height(&self) -> f32 {
        match self.view {
            FlyoutView::Settings => {
                // Header (48) + Segmented Tab Bar (28) + Gap (12) = 88.0 top offset
                let body_h = match self.settings_tab {
                    // Card1 (166) + Gap (12) + Card2 (166)
                    SettingsTab::Appearance => 166.0 + 12.0 + 166.0,
                    // Card1 (144) + Gap (12) + Card2 (144)
                    SettingsTab::Widgets => 144.0 + 12.0 + 144.0,
                    SettingsTab::General => {
                        let has_hidden = self.cfg.devices.values().any(|p| p.hidden);
                        let card2_h = if has_hidden { 204.0 } else { 166.0 };
                        let fb_h = if self.probe_feedback.is_some() { 24.0 } else { 0.0 };
                        194.0 + 12.0 + card2_h + fb_h
                    }
                };
                88.0 + body_h + 16.0
            }
            FlyoutView::DeviceDetail(_) => {
                if self.editing_name {
                    488.0
                } else {
                    452.0
                }
            }
            FlyoutView::Overview => {
                let header_h = 50.0;
                let upd_h = match self.visible_update_banner() {
                    Some(info) if info.release_notes.is_some() => 90.0,
                    Some(_) => 74.0,
                    None => 0.0,
                };
                let dnd_h = if self.dnd_state != DndState::Inactive { 28.0 } else { 0.0 };
                let shown = self.devices.len().min(6);
                let row_h = if self.cfg.flyout_mode == FlyoutMode::Compact {
                    46.0
                } else {
                    82.0
                };
                let row_gap = 8.0;
                let list_h = if shown == 0 {
                    86.0
                } else {
                    (shown as f32) * (row_h + row_gap)
                };
                (header_h + upd_h + dnd_h + list_h + 12.0).clamp(140.0, 680.0)
            }
        }
    }

    fn reposition_and_resize(&mut self, hwnd: HWND) {
        let w_px = dip_to_px(FLYOUT_W_DIP, self.dpi);
        let h_px = dip_to_px(self.desired_dip_height(), self.dpi);
        self.width_px = w_px;
        self.height_px = h_px;

        let mut work = RECT::default();
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some(&mut work as *mut RECT as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
        }
        let margin = dip_to_px(12.0, self.dpi);
        let x = if let Some(ax) = self.anchor_x {
            (ax - w_px / 2).clamp(work.left + margin, (work.right - w_px - margin).max(work.left))
        } else {
            (work.right - w_px - margin).max(work.left)
        };
        let y = (work.bottom - h_px - margin).max(work.top);

        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                x,
                y,
                w_px,
                h_px,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        self.sync_edit_geometry();
    }

    fn paint_to_hdc(&mut self, hdc: Option<HDC>) -> u128 {
        let t0 = Instant::now();
        if self.canvas.is_none() {
            match D2dCanvas::new() {
                Ok(c) => self.canvas = Some(c),
                Err(_) => return 0,
            }
        }
        let theme = ThemeTokens::resolve(self.cfg.theme_mode, None);
        let scale = dpi_scale(self.dpi);
        let w_dip = self.width_px as f32 / scale;
        let h_dip = self.height_px as f32 / scale;

        let edit_state = if self.editing_name {
            Some((self.read_inline_rename_state(), self.caret_on))
        } else {
            None
        };
        let visible_banner = self.visible_update_banner().cloned();
        let Some(canvas) = self.canvas.as_mut() else {
            return 0;
        };

        self.interaction.begin_layout();
        let cfg = &self.cfg;
        let devices = &self.devices;
        let dnd_state = self.dnd_state;
        let view = self.view.clone();
        let pinned = self.pinned;
        let editing_name = self.editing_name;
        let probe_feedback = self.probe_feedback.as_deref();
        let available_update = self.available_update.as_ref();
        let update_checking = self.update_checking;
        let settings_tab = self.settings_tab;
        let interaction = &mut self.interaction;

        let _ = canvas.render_frame(
            hdc,
            self.width_px,
            self.height_px,
            self.dpi,
            cfg.backdrop,
            &theme,
            |c| {
                let bounds = RectF::new(0.0, 0.0, w_dip, h_dip);
                match cfg.backdrop {
                    BackdropMode::Acrylic => c.fill_rounded_rect(bounds, 8.0, theme.panel_tint),
                    BackdropMode::Mica => c.fill_rounded_rect(bounds, 8.0, theme.panel_tint_mica),
                    BackdropMode::Solid | BackdropMode::AlphaGrid => {}
                }
                c.stroke_rounded_rect(bounds.inset(0.5), 9.0, 1.0, self.dpi, theme.stroke_subtle);
                let spec_col = if theme.is_dark {
                    Color::new(1.0, 1.0, 1.0, 0.12)
                } else {
                    Color::new(1.0, 1.0, 1.0, 0.55)
                };
                c.draw_line_snapped(
                    PointF::new(10.0, 1.0),
                    PointF::new(w_dip - 10.0, 1.0),
                    1.0,
                    self.dpi,
                    spec_col,
                );

                let pad = 16.0;
                let ix = pad;
                let iw = w_dip - pad * 2.0;

                match &view {
                    FlyoutView::Settings => {
                        draw_glyph(
                            c,
                            RectF::new(ix, 17.0, 18.0, 18.0),
                            GlyphKind::Settings,
                            theme.accent,
                            1.2,
                        );
                        c.draw_text(
                            if cfg.locale == Locale::ZhCn { "设置" } else { "Settings" },
                            RectF::new(ix + 26.0, 13.0, 180.0, 26.0),
                            TextStyle::PanelTitle,
                            theme.text_primary,
                            HAlign::Left,
                            VAlign::Center,
                            false,
                            true,
                        );
                        let back_r = RectF::new(w_dip - pad - 28.0, 12.0, 28.0, 28.0);
                        interaction.push(HitId(ID_BTN_BACK), NodeKind::IconButton, back_r, true, true);
                        draw_icon_button(
                            c,
                            &theme,
                            self.dpi,
                            back_r,
                            GlyphKind::BackArrow,
                            interaction.state_for(HitId(ID_BTN_BACK), true, false),
                            false,
                        );

                        draw_settings_body(
                            c,
                            interaction,
                            &theme,
                            self.dpi,
                            ix,
                            48.0,
                            iw,
                            cfg,
                            settings_tab,
                            probe_feedback,
                            available_update,
                            update_checking,
                        );
                    }
                    FlyoutView::DeviceDetail(dev_id) => {
                        let back_r = RectF::new(ix - 2.0, 12.0, 28.0, 28.0);
                        interaction.push(HitId(ID_BTN_BACK), NodeKind::IconButton, back_r, true, true);
                        draw_icon_button(
                            c,
                            &theme,
                            self.dpi,
                            back_r,
                            GlyphKind::BackArrow,
                            interaction.state_for(HitId(ID_BTN_BACK), true, false),
                            false,
                        );
                        c.draw_text(
                            if cfg.locale == Locale::ZhCn { "设备详情" } else { "Device Detail" },
                            RectF::new(ix + 32.0, 13.0, 130.0, 26.0),
                            TextStyle::PanelTitle,
                            theme.text_primary,
                            HAlign::Left,
                            VAlign::Center,
                            false,
                            true,
                        );
                        if let Some(dev) = devices.iter().find(|d| &d.id == dev_id) {
                            let badge = format!(
                                "{} · {}",
                                dev.battery.format_short(true),
                                dev.connection.display_label(cfg.locale)
                            );
                            c.draw_text(
                                &badge,
                                RectF::new(ix + 166.0, 13.0, iw - 166.0, 26.0),
                                TextStyle::SettingLabel,
                                theme.battery_accent_color(dev),
                                HAlign::Right,
                                VAlign::Center,
                                true,
                                true,
                            );
                            draw_device_detail_body(
                                c,
                                interaction,
                                &theme,
                                self.dpi,
                                ix,
                                52.0,
                                iw,
                                cfg,
                                dev,
                                editing_name,
                                edit_state.as_ref().map(|(s, caret)| (s, *caret)),
                            );
                        }
                    }
                    FlyoutView::Overview => {
                        let dot_col = if theme.is_dark {
                            Color::from_hex_rgb(0x94B4D6)
                        } else {
                            Color::from_hex_rgb(0x4E73A6)
                        };
                        draw_volti_brand_mark(
                            c,
                            RectF::new(ix - 1.0, 15.0, 22.0, 22.0),
                            theme.text_primary,
                            dot_col,
                            1.05,
                        );
                        c.draw_text(
                            "Volti",
                            RectF::new(ix + 25.0, 13.0, 110.0, 26.0),
                            TextStyle::PanelTitle,
                            theme.text_primary,
                            HAlign::Left,
                            VAlign::Center,
                            false,
                            true,
                        );

                        let mode_r = RectF::new(w_dip - pad - 90.0 - 8.0 - 94.0, 14.0, 94.0, 24.0);
                        draw_segmented_control(
                            c,
                            interaction,
                            &theme,
                            self.dpi,
                            mode_r,
                            if cfg.locale == Locale::ZhCn { &["简约", "专业"] } else { &["Min", "Pro"] },
                            if cfg.flyout_mode == FlyoutMode::Compact { 0 } else { 1 },
                            ID_HDR_MODE_BASE,
                            true,
                            true,
                        );

                        let btns = [
                            (ID_BTN_REFRESH, GlyphKind::Refresh, false),
                            (ID_BTN_SETTINGS, GlyphKind::Settings, false),
                            (ID_BTN_PIN, GlyphKind::Pin, pinned),
                        ];
                        for (i, (raw_id, glyph, active)) in btns.iter().enumerate() {
                            let bx = w_dip - pad - (3 - i) as f32 * 30.0 + 2.0;
                            let br = RectF::new(bx, 12.0, 28.0, 28.0);
                            let id = HitId(*raw_id);
                            interaction.push(id, NodeKind::IconButton, br, true, true);
                            draw_icon_button(
                                c,
                                &theme,
                                self.dpi,
                                br,
                                *glyph,
                                interaction.state_for(id, true, false),
                                *active,
                            );
                            if *raw_id == ID_BTN_SETTINGS && available_update.is_some() {
                                c.fill_ellipse(
                                    PointF::new(br.right() - 5.5, br.y + 5.5),
                                    3.0,
                                    3.0,
                                    theme.accent,
                                );
                            }
                        }

                        draw_flyout_devices_body(
                            c,
                            interaction,
                            &theme,
                            self.dpi,
                            ix,
                            50.0,
                            iw,
                            cfg,
                            devices,
                            dnd_state,
                            visible_banner.as_ref(),
                        );
                    }
                }
            },
        );

        let us = t0.elapsed().as_micros();
        self.last_paint_us = us;
        us
    }

    fn handle_click(&mut self, hwnd: HWND, hit: HitId) {
        let id = hit.0;
        if id == ID_BTN_REFRESH {
            unsafe {
                let _ = PostMessageW(Some(self.host_hwnd), WM_VOLT_FLYOUT_EVENT, WPARAM(FEVT_REFRESH_NOW), LPARAM(0));
            }
            return;
        }
        if id == ID_BTN_SETTINGS {
            self.cancel_inline_rename();
            self.view = FlyoutView::Settings;
            self.probe_feedback = None;
            self.reposition_and_resize(hwnd);
            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
            return;
        }
        if id == ID_BTN_BACK {
            self.cancel_inline_rename();
            self.view = FlyoutView::Overview;
            self.reposition_and_resize(hwnd);
            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
            return;
        }
        if id == ID_BTN_PIN {
            self.pinned = !self.pinned;
            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
            return;
        }
        if (ID_HDR_MODE_BASE..ID_HDR_MODE_BASE + 2).contains(&id) {
            self.cfg.flyout_mode = if id == ID_HDR_MODE_BASE {
                FlyoutMode::Compact
            } else {
                FlyoutMode::Detailed
            };
            self.reposition_and_resize(hwnd);
            self.notify_config_changed(hwnd);
            return;
        }

        if (ID_ROW_BASE..ID_ROW_BASE + 16).contains(&id) {
            let idx = (id - ID_ROW_BASE) as usize;
            if let Some(dev_id) = self.devices.get(idx).map(|d| d.id.clone()) {
                self.cancel_inline_rename();
                self.view = FlyoutView::DeviceDetail(dev_id);
                self.reposition_and_resize(hwnd);
                unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
            }
            return;
        }

        // Device Detail controls
        if let FlyoutView::DeviceDetail(ref dev_id) = self.view.clone()
            && let Some(dev) = self.devices.iter_mut().find(|d| &d.id == dev_id)
        {
            let prefs = self.cfg.devices.entry(dev.id.clone()).or_default();
            if (ID_DEV_REFRESH_BASE..ID_DEV_REFRESH_BASE + 4).contains(&id) {
                let sidx = (id - ID_DEV_REFRESH_BASE) as usize;
                let pol = REFRESH_POLICIES[sidx];
                prefs.refresh_policy = pol;
                dev.refresh_policy = pol;
                self.notify_config_changed(hwnd);
                return;
            }
            if (ID_DEV_THRESH_BASE..ID_DEV_THRESH_BASE + 4).contains(&id) {
                let tidx = (id - ID_DEV_THRESH_BASE) as usize;
                let th = THRESH_VALUES[tidx];
                prefs.low_threshold = th;
                prefs.critical_threshold = (th / 2).min(10);
                dev.low_threshold = th;
                dev.critical_threshold = prefs.critical_threshold;
                self.notify_config_changed(hwnd);
                return;
            }
            if id == ID_DEV_NOTIFY_FULL {
                prefs.notify_on_full = !prefs.notify_on_full;
                dev.notify_on_full = prefs.notify_on_full;
                self.notify_config_changed(hwnd);
                return;
            }
            if id == ID_DEV_SHOW_WIDGET {
                prefs.show_in_widget = !prefs.show_in_widget;
                dev.show_in_widget = prefs.show_in_widget;
                self.notify_config_changed(hwnd);
                return;
            }
            if id == ID_DEV_RENAME {
                let cur = dev.name.clone();
                self.start_inline_rename(hwnd, &cur);
                unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                return;
            }
            if id == ID_DEV_RENAME_INPUT {
                self.caret_on = true;
                if !self.edit_hwnd.is_invalid() {
                    unsafe {
                        let _ = SetFocus(Some(self.edit_hwnd));
                    }
                }
                return;
            }
            if id == ID_DEV_RENAME_SAVE {
                self.commit_inline_rename(hwnd, false);
                return;
            }
            if id == ID_DEV_RENAME_RESET {
                self.commit_inline_rename(hwnd, true);
                return;
            }
            if id == ID_DEV_RENAME_CANCEL {
                self.cancel_inline_rename();
                self.reposition_and_resize(hwnd);
                unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                return;
            }
            if (ID_DEV_ICON_BASE..ID_DEV_ICON_BASE + DEVICE_KIND_ORDER.len() as u32).contains(&id) {
                let kidx = (id - ID_DEV_ICON_BASE) as usize;
                let chosen = DEVICE_KIND_ORDER[kidx];
                prefs.custom_kind = Some(chosen);
                dev.kind = chosen;
                self.notify_config_changed(hwnd);
                return;
            }
            if id == ID_DEV_ICON_RESET {
                prefs.custom_kind = None;
                self.notify_config_changed(hwnd);
                return;
            }
            if id == ID_DEV_HIDE {
                prefs.hidden = true;
                let removed_id = dev.id.clone();
                self.cancel_inline_rename();
                self.view = FlyoutView::Overview;
                self.devices.retain(|d| d.id != removed_id);
                self.reposition_and_resize(hwnd);
                self.notify_config_changed(hwnd);
                return;
            }
        }

        // Settings tabs & page controls
        if (ID_SET_TAB_BASE..ID_SET_TAB_BASE + 3).contains(&id) {
            let next_tab = SettingsTab::from_index((id - ID_SET_TAB_BASE) as usize);
            if self.settings_tab != next_tab {
                self.settings_tab = next_tab;
                self.reposition_and_resize(hwnd);
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
        } else if id == ID_UPD_BANNER_APPLY {
            self.suppress_auto_hide_once = true;
            self.update_banner_dismissed = true;
            self.reposition_and_resize(hwnd);
            unsafe {
                let _ = PostMessageW(
                    Some(self.host_hwnd),
                    WM_VOLT_FLYOUT_EVENT,
                    WPARAM(FEVT_APPLY_UPDATE),
                    LPARAM(0),
                );
            }
        } else if id == ID_UPD_BANNER_LATER {
            self.update_banner_dismissed = true;
            self.reposition_and_resize(hwnd);
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        } else if id == ID_UPD_BANNER_SKIP {
            self.update_banner_dismissed = true;
            if let Some(ref info) = self.available_update {
                self.cfg.skipped_update_version = Some(info.version.clone());
            }
            self.reposition_and_resize(hwnd);
            unsafe {
                let _ = PostMessageW(
                    Some(self.host_hwnd),
                    WM_VOLT_FLYOUT_EVENT,
                    WPARAM(FEVT_SKIP_UPDATE),
                    LPARAM(0),
                );
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        } else if (ID_SET_TRAY_BASE..ID_SET_TRAY_BASE + 4).contains(&id) {
            if let Some(&style) = TrayIconStyle::ALL.get((id - ID_SET_TRAY_BASE) as usize) {
                self.cfg.tray_style = style;
                self.notify_config_changed(hwnd);
            }
        } else if (ID_SET_BAR_STYLE_BASE..ID_SET_BAR_STYLE_BASE + 5).contains(&id) {
            if let Some(&style) = TASKBAR_BAR_STYLES.get((id - ID_SET_BAR_STYLE_BASE) as usize) {
                self.cfg.taskbar_bar_style = style;
                self.notify_config_changed(hwnd);
            }
        } else if (ID_SET_TRAY_SCALE_BASE..ID_SET_TRAY_SCALE_BASE + 3).contains(&id) {
            let sidx = (id - ID_SET_TRAY_SCALE_BASE) as usize;
            self.cfg.tray_icon_scale = normalize_tray_scale(TRAY_SCALE_VALUES[sidx]);
            self.notify_config_changed(hwnd);
        } else if (ID_SET_THEME_BASE..ID_SET_THEME_BASE + 3).contains(&id) {
            self.cfg.theme_mode = match id - ID_SET_THEME_BASE {
                0 => ThemeMode::System,
                1 => ThemeMode::Light,
                _ => ThemeMode::Dark,
            };
            let theme = ThemeTokens::resolve(self.cfg.theme_mode, None);
            apply_window_chrome(hwnd, theme.is_dark, self.cfg.backdrop);
            self.notify_config_changed(hwnd);
        } else if (ID_SET_BACKDROP_BASE..ID_SET_BACKDROP_BASE + 3).contains(&id) {
            self.cfg.backdrop = match id - ID_SET_BACKDROP_BASE {
                0 => BackdropMode::Acrylic,
                1 => BackdropMode::Mica,
                _ => BackdropMode::Solid,
            };
            let theme = ThemeTokens::resolve(self.cfg.theme_mode, None);
            apply_window_chrome(hwnd, theme.is_dark, self.cfg.backdrop);
            self.notify_config_changed(hwnd);
        } else if id == ID_SET_BAR_TOGGLE {
            self.cfg.taskbar_bar_enabled = !self.cfg.taskbar_bar_enabled;
            self.notify_config_changed(hwnd);
        } else if id == ID_SET_WIDGET_TOGGLE {
            self.cfg.widget_enabled = !self.cfg.widget_enabled;
            self.notify_config_changed(hwnd);
        } else if (ID_SET_WIDGET_STYLE_BASE..ID_SET_WIDGET_STYLE_BASE + 4).contains(&id) {
            if let Some(&style) =
                DESKTOP_WIDGET_STYLES.get((id - ID_SET_WIDGET_STYLE_BASE) as usize)
            {
                self.cfg.widget_style = style;
                self.notify_config_changed(hwnd);
            }
        } else if id == ID_SET_MULTI_TRAY_TOGGLE {
            self.cfg.multi_tray_icons = !self.cfg.multi_tray_icons;
            self.notify_config_changed(hwnd);
        } else if (ID_SET_UPDATE_SCHED_BASE..ID_SET_UPDATE_SCHED_BASE + 3).contains(&id) {
            let hours = match id - ID_SET_UPDATE_SCHED_BASE {
                0 => 0,
                1 => 24,
                _ => 168,
            };
            self.cfg.update_check_interval_hours = hours;
            self.cfg.auto_check_updates = hours > 0;
            self.notify_config_changed(hwnd);
        } else if id == ID_SET_CHECK_UPDATE {
            self.suppress_auto_hide_once = true;
            let evt = if self.available_update.is_some() {
                FEVT_APPLY_UPDATE
            } else {
                FEVT_CHECK_UPDATES
            };
            unsafe {
                let _ = PostMessageW(Some(self.host_hwnd), WM_VOLT_FLYOUT_EVENT, WPARAM(evt), LPARAM(0));
            }
        } else if id == ID_SET_ANIM_TOGGLE {
            self.cfg.animations_enabled = !self.cfg.animations_enabled;
            self.notify_config_changed(hwnd);
        } else if id == ID_SET_DND_TOGGLE {
            self.cfg.smart_dnd = !self.cfg.smart_dnd;
            self.notify_config_changed(hwnd);
        } else if id == ID_SET_PAUSE_OFF_TOGGLE {
            self.cfg.pause_on_display_off = !self.cfg.pause_on_display_off;
            self.notify_config_changed(hwnd);
        } else if id == ID_SET_NOTIFY_TOGGLE {
            self.cfg.notifications_enabled = !self.cfg.notifications_enabled;
            self.notify_config_changed(hwnd);
        } else if id == ID_SET_AUTOSTART_TOGGLE {
            self.cfg.autostart = !self.cfg.autostart;
            self.notify_config_changed(hwnd);
        } else if id == ID_SET_UNHIDE_ALL {
            for p in self.cfg.devices.values_mut() {
                p.hidden = false;
            }
            self.reposition_and_resize(hwnd);
            self.notify_config_changed(hwnd);
        } else if id == ID_SET_EXPORT_PROBE {
            self.suppress_auto_hide_once = true;
            unsafe {
                let _ = PostMessageW(Some(self.host_hwnd), WM_VOLT_FLYOUT_EVENT, WPARAM(FEVT_EXPORT_PROBE), LPARAM(0));
            }
        }
    }

    fn notify_config_changed(&self, hwnd: HWND) {
        unsafe {
            let _ = PostMessageW(Some(self.host_hwnd), WM_VOLT_FLYOUT_EVENT, WPARAM(FEVT_CONFIG_CHANGED), LPARAM(0));
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_flyout_devices_body(
    c: &D2dCanvas,
    interaction: &mut InteractionState,
    theme: &ThemeTokens,
    dpi: f32,
    ix: f32,
    mut ry: f32,
    iw: f32,
    cfg: &AppConfig,
    devices: &[DeviceSnapshot],
    dnd_state: DndState,
    update_banner: Option<&UpdateInfo>,
) {
    let zh = cfg.locale == Locale::ZhCn;

    if let Some(info) = update_banner {
        let has_notes = info.release_notes.is_some();
        let card_h = if has_notes { 80.0 } else { 64.0 };
        let upd_r = RectF::new(ix, ry, iw, card_h);
        let fill = theme.accent.with_alpha(if theme.is_dark { 0.14 } else { 0.08 });
        let border = theme.accent.with_alpha(0.36);
        c.fill_rounded_rect(upd_r, 10.0, fill);
        c.stroke_rounded_rect(upd_r, 10.0, 1.0, dpi, border);

        let sx = ix + 12.0;
        let sw = iw - 24.0;
        c.fill_ellipse(PointF::new(sx + 4.0, ry + 17.0), 3.5, 3.5, theme.accent);
        let title = if zh {
            format!("发现新版本 v{}", info.version)
        } else {
            format!("Update available: v{}", info.version)
        };
        c.draw_text(
            &title,
            RectF::new(sx + 13.0, ry + 7.0, sw - 16.0, 20.0),
            TextStyle::SettingLabel,
            theme.text_primary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );

        let mut btn_y = ry + 32.0;
        if let Some(ref notes) = info.release_notes {
            c.draw_text(
                notes,
                RectF::new(sx, ry + 27.0, sw, 16.0),
                TextStyle::Caption,
                theme.text_secondary,
                HAlign::Left,
                VAlign::Center,
                false,
                true,
            );
            btn_y = ry + 48.0;
        }

        let apply_w = 88.0;
        let later_w = 64.0;
        let skip_w = 72.0;
        let gap = 8.0;
        let apply_r = RectF::new(sx, btn_y, apply_w, 24.0);
        interaction.push(HitId(ID_UPD_BANNER_APPLY), NodeKind::Button, apply_r, true, true);
        let apply_st = interaction.state_for(HitId(ID_UPD_BANNER_APPLY), true, true);
        let apply_bg = match apply_st {
            ControlState::Hover => theme.accent.lighten(0.08),
            ControlState::Pressed => theme.accent.darken(0.08),
            _ => theme.accent,
        };
        c.fill_rounded_rect(apply_r, 5.0, apply_bg);
        c.draw_text(
            if zh { "立即更新" } else { "Update Now" },
            apply_r,
            TextStyle::Caption,
            theme.on_accent_color(),
            HAlign::Center,
            VAlign::Center,
            false,
            false,
        );

        let later_r = RectF::new(sx + apply_w + gap, btn_y, later_w, 24.0);
        interaction.push(HitId(ID_UPD_BANNER_LATER), NodeKind::Button, later_r, true, true);
        draw_button(
            c,
            theme,
            dpi,
            later_r,
            if zh { "稍后" } else { "Later" },
            interaction.state_for(HitId(ID_UPD_BANNER_LATER), true, false),
        );

        let skip_r = RectF::new(sx + apply_w + gap + later_w + gap, btn_y, skip_w, 24.0);
        interaction.push(HitId(ID_UPD_BANNER_SKIP), NodeKind::Button, skip_r, true, true);
        draw_button(
            c,
            theme,
            dpi,
            skip_r,
            if zh { "跳过此版" } else { "Skip" },
            interaction.state_for(HitId(ID_UPD_BANNER_SKIP), true, false),
        );

        ry += card_h + 10.0;
    }

    if dnd_state != DndState::Inactive {
        let dnd_r = RectF::new(ix, ry - 4.0, iw, 24.0);
        c.fill_rounded_rect(dnd_r, 6.0, theme.recessed_bg);
        draw_glyph(
            c,
            RectF::new(dnd_r.x + 8.0, dnd_r.y + 6.0, 12.0, 12.0),
            GlyphKind::Moon,
            theme.accent,
            1.1,
        );
        c.draw_text(
            if zh {
                "全屏智能免打扰已激活 · 仅 ≤4% 紧急电量提醒"
            } else {
                "Smart DND active · Only ≤4% urgent alerts"
            },
            RectF::new(dnd_r.x + 25.0, dnd_r.y, dnd_r.width - 32.0, dnd_r.height),
            TextStyle::Caption,
            theme.text_secondary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        ry += 28.0;
    }

    if devices.is_empty() {
        let empty_r = RectF::new(ix, ry, iw, 74.0);
        c.fill_rounded_rect(empty_r, 8.0, theme.card_bg);
        c.stroke_rounded_rect(empty_r, 8.0, 1.0, dpi, theme.stroke_subtle);
        c.draw_text(
            if zh {
                "暂未发现支持的外设"
            } else {
                "No supported peripherals detected"
            },
            RectF::new(empty_r.x + 14.0, empty_r.y + 14.0, empty_r.width - 28.0, 22.0),
            TextStyle::DeviceName,
            theme.text_primary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        c.draw_text(
            if zh {
                "支持鼠标/键盘/耳机/手柄/音箱 · 2.4GHz / 蓝牙 / 星闪 / Xbox"
            } else {
                "Mice, Keyboards, Headsets, Gamepads · 2.4GHz / BT / NearLink / Xbox"
            },
            RectF::new(empty_r.x + 14.0, empty_r.y + 38.0, empty_r.width - 28.0, 20.0),
            TextStyle::Caption,
            theme.text_secondary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        return;
    }

    let row_h = if cfg.flyout_mode == FlyoutMode::Compact { 46.0 } else { 82.0 };
    let row_gap = 8.0;

    for (i, dev) in devices.iter().take(6).enumerate() {
        let row_r = RectF::new(ix, ry, iw, row_h);
        let id = HitId(ID_ROW_BASE + i as u32);
        interaction.push(id, NodeKind::DeviceRow, row_r, true, true);
        let st = interaction.state_for(id, true, false);
        draw_device_row(c, theme, dpi, row_r, dev, cfg.locale, st, cfg.flyout_mode, None);
        ry += row_h + row_gap;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_device_detail_body(
    c: &D2dCanvas,
    interaction: &mut InteractionState,
    theme: &ThemeTokens,
    dpi: f32,
    ix: f32,
    mut y: f32,
    iw: f32,
    cfg: &AppConfig,
    dev: &DeviceSnapshot,
    editing_name: bool,
    edit_state: Option<(&(String, usize, usize), bool)>,
) {
    let zh = cfg.locale == Locale::ZhCn;
    let pad = 12.0;
    let sx = ix + pad;
    let sw = iw - pad * 2.0;

    // Card 1: Device Name + Protocol + Borderless Inline Rename + Estimated Endurance Strip
    let card1_h = if editing_name { 130.0 } else { 94.0 };
    let card1 = RectF::new(ix, y, iw, card1_h);
    c.fill_rounded_rect(card1, 8.0, theme.card_bg);
    c.stroke_rounded_rect(card1, 8.0, 1.0, dpi, theme.stroke_subtle);

    c.draw_text(
        if zh { "设备名称" } else { "Device Name" },
        RectF::new(sx, y + 10.0, 72.0, 16.0),
        TextStyle::Caption,
        theme.text_secondary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    c.draw_text(
        &dev.protocol_label,
        RectF::new(sx + 76.0, y + 10.0, sw - 76.0, 16.0),
        TextStyle::Caption,
        theme.text_tertiary,
        HAlign::Right,
        VAlign::Center,
        true,
        true,
    );

    if !editing_name {
        c.draw_text(
            &dev.name,
            RectF::new(sx, y + 32.0, sw - 86.0, 26.0),
            TextStyle::DeviceName,
            theme.text_primary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        let ren_r = RectF::new(sx + sw - 78.0, y + 32.0, 78.0, 26.0);
        interaction.push(HitId(ID_DEV_RENAME), NodeKind::Button, ren_r, true, true);
        let rst = interaction.state_for(HitId(ID_DEV_RENAME), true, false);
        let ren_bg = match rst {
            ControlState::Hover => theme.control_hover,
            ControlState::Pressed => theme.control_pressed,
            _ => theme.control_bg,
        };
        c.fill_rounded_rect(ren_r, 6.0, ren_bg);
        c.stroke_rounded_rect(ren_r, 6.0, 1.0, dpi, theme.stroke_subtle);
        draw_glyph(
            c,
            RectF::new(ren_r.x + 10.0, ren_r.y + 7.0, 12.0, 12.0),
            GlyphKind::Edit,
            theme.text_secondary,
            1.15,
        );
        c.draw_text(
            if zh { "重命名" } else { "Rename" },
            RectF::new(ren_r.x + 24.0, ren_r.y, ren_r.width - 30.0, ren_r.height),
            TextStyle::Caption,
            theme.text_primary,
            HAlign::Center,
            VAlign::Center,
            false,
            true,
        );
    } else {
        let cap_r = RectF::new(sx, y + 32.0, sw, 28.0);
        interaction.push(HitId(ID_DEV_RENAME_INPUT), NodeKind::Button, cap_r, true, true);
        c.fill_rounded_rect(cap_r, 6.0, theme.recessed_bg);
        c.stroke_rounded_rect(cap_r, 6.0, 1.5, dpi, theme.accent);

        if let Some(((text, sel_start, sel_end), caret_on)) = edit_state {
            let safe_start = (*sel_start).min(text.len());
            let safe_end = (*sel_end).min(text.len());
            let text_r = RectF::new(cap_r.x + 10.0, cap_r.y, cap_r.width - 20.0, cap_r.height);
            let w0 = if safe_start > 0 && text.is_char_boundary(safe_start) {
                c.measure_text(&text[..safe_start], TextStyle::SettingLabel, false)
                    .width
            } else {
                0.0
            };
            let w1 = if safe_end > 0 && text.is_char_boundary(safe_end) {
                c.measure_text(&text[..safe_end], TextStyle::SettingLabel, false)
                    .width
            } else {
                0.0
            };
            let scroll_x = (w1 - (text_r.width - 4.0)).max(0.0);

            c.push_clip(text_r);
            if safe_start != safe_end && w1 > w0 {
                let sel_x0 = (text_r.x + w0 - scroll_x).max(text_r.x);
                let sel_x1 = (text_r.x + w1 - scroll_x).min(text_r.right());
                if sel_x1 > sel_x0 {
                    c.fill_rounded_rect(
                        RectF::new(sel_x0, cap_r.y + 5.0, sel_x1 - sel_x0, cap_r.height - 10.0),
                        3.0,
                        theme.accent.with_alpha(0.38),
                    );
                }
            }
            if !text.is_empty() {
                c.draw_text(
                    text,
                    RectF::new(
                        text_r.x - scroll_x,
                        text_r.y,
                        (text_r.width + scroll_x + 400.0).max(text_r.width),
                        text_r.height,
                    ),
                    TextStyle::SettingLabel,
                    theme.text_primary,
                    HAlign::Left,
                    VAlign::Center,
                    false,
                    false,
                );
            }
            if caret_on {
                let cx = (text_r.x + w1 - scroll_x).clamp(text_r.x, text_r.right() - 1.5);
                c.draw_line_aa(
                    PointF::new(cx, cap_r.y + 6.0),
                    PointF::new(cx, cap_r.bottom() - 6.0),
                    1.5,
                    theme.text_primary,
                    false,
                );
            }
            c.pop_clip();
        }

        let btn_y = y + 68.0;
        let btn_h = 24.0;
        let save_r = RectF::new(sx + sw - 216.0, btn_y, 66.0, btn_h);
        interaction.push(HitId(ID_DEV_RENAME_SAVE), NodeKind::Button, save_r, true, true);
        let sst = interaction.state_for(HitId(ID_DEV_RENAME_SAVE), true, true);
        let save_bg = match sst {
            ControlState::Hover => theme.accent.lighten(0.08),
            ControlState::Pressed => theme.accent.darken(0.08),
            _ => theme.accent,
        };
        c.fill_rounded_rect(save_r, 5.0, save_bg);
        c.draw_text(
            if zh { "保存" } else { "Save" },
            save_r,
            TextStyle::Caption,
            theme.on_accent_color(),
            HAlign::Center,
            VAlign::Center,
            false,
            false,
        );

        let rst_r = RectF::new(sx + sw - 142.0, btn_y, 74.0, btn_h);
        interaction.push(HitId(ID_DEV_RENAME_RESET), NodeKind::Button, rst_r, true, true);
        draw_button(
            c,
            theme,
            dpi,
            rst_r,
            if zh { "恢复默认" } else { "Reset" },
            interaction.state_for(HitId(ID_DEV_RENAME_RESET), true, false),
        );

        let cnl_r = RectF::new(sx + sw - 60.0, btn_y, 60.0, btn_h);
        interaction.push(HitId(ID_DEV_RENAME_CANCEL), NodeKind::Button, cnl_r, true, true);
        draw_button(
            c,
            theme,
            dpi,
            cnl_r,
            if zh { "取消" } else { "Cancel" },
            interaction.state_for(HitId(ID_DEV_RENAME_CANCEL), true, false),
        );
    }
    let end_div_y = if editing_name { y + 98.0 } else { y + 64.0 };
    c.draw_line_snapped(
        PointF::new(sx, end_div_y),
        PointF::new(sx + sw, end_div_y),
        1.0,
        dpi,
        theme.divider,
    );
    let end_y = end_div_y + 3.0;
    c.draw_text(
        if zh { "预估续航" } else { "Est. Endurance" },
        RectF::new(sx, end_y, 108.0, 22.0),
        TextStyle::Caption,
        theme.text_secondary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    let end_col = if matches!(
        dev.power_state,
        volt_model::PowerState::Charging | volt_model::PowerState::Full
    ) {
        theme.battery_accent_color(dev)
    } else if matches!(
        dev.endurance,
        volt_model::EnduranceEstimate::ExactHours(_)
            | volt_model::EnduranceEstimate::Days(_)
            | volt_model::EnduranceEstimate::DayRange(_, _)
    ) {
        theme.text_primary
    } else {
        theme.text_secondary
    };
    c.draw_text(
        &dev.endurance.format_text(cfg.locale),
        RectF::new(sx + 112.0, end_y, sw - 112.0, 22.0),
        TextStyle::Caption,
        end_col,
        HAlign::Right,
        VAlign::Center,
        false,
        true,
    );
    y += card1_h + 10.0;

    // Card 2: Custom Device Icon Picker (7 icons + reset default)
    let card2 = RectF::new(ix, y, iw, 84.0);
    c.fill_rounded_rect(card2, 8.0, theme.card_bg);
    c.stroke_rounded_rect(card2, 8.0, 1.0, dpi, theme.stroke_subtle);

    c.draw_text(
        if zh { "设备图标" } else { "Device Icon" },
        RectF::new(sx, y + 10.0, 120.0, 18.0),
        TextStyle::SettingLabel,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    let has_custom_kind = cfg
        .devices
        .get(&dev.id)
        .is_some_and(|p| p.custom_kind.is_some());
    if has_custom_kind {
        let rst_r = RectF::new(sx + sw - 68.0, y + 9.0, 68.0, 20.0);
        interaction.push(HitId(ID_DEV_ICON_RESET), NodeKind::Button, rst_r, true, true);
        let rst_st = interaction.state_for(HitId(ID_DEV_ICON_RESET), true, false);
        if rst_st == ControlState::Hover {
            c.fill_rounded_rect(rst_r, 4.0, theme.accent.with_alpha(0.12));
        }
        c.draw_text(
            if zh { "恢复默认" } else { "Reset" },
            rst_r,
            TextStyle::Caption,
            theme.accent,
            HAlign::Center,
            VAlign::Center,
            false,
            false,
        );
    }

    let gap = 6.0;
    let count = DEVICE_KIND_ORDER.len() as f32;
    let tile_w = (sw - gap * (count - 1.0)) / count;
    let tile_h = 38.0;
    let tile_y = y + 34.0;
    for (kidx, &kind) in DEVICE_KIND_ORDER.iter().enumerate() {
        let tx = sx + kidx as f32 * (tile_w + gap);
        let tile_r = RectF::new(tx, tile_y, tile_w, tile_h);
        let hid = HitId(ID_DEV_ICON_BASE + kidx as u32);
        let active = dev.kind == kind;
        interaction.push(hid, NodeKind::Button, tile_r, true, true);
        let st = interaction.state_for(hid, true, active);
        let (fill, border, icon_col) = if active {
            (
                theme.accent.with_alpha(0.16),
                theme.accent,
                theme.accent,
            )
        } else if st == ControlState::Hover {
            (theme.control_hover, theme.stroke_subtle, theme.text_primary)
        } else if st == ControlState::Pressed {
            (theme.control_pressed, theme.stroke_subtle, theme.text_secondary)
        } else {
            (theme.recessed_bg, theme.stroke_subtle, theme.text_secondary)
        };
        c.fill_rounded_rect(tile_r, 7.0, fill);
        c.stroke_rounded_rect(tile_r, 7.0, if active { 1.35 } else { 1.0 }, dpi, border);
        let isz = 20.0;
        let ir = RectF::new(
            tile_r.x + (tile_r.width - isz) * 0.5,
            tile_r.y + (tile_r.height - isz) * 0.5,
            isz,
            isz,
        );
        draw_device_icon_outline(c, ir, kind, icon_col, if active { 1.35 } else { 1.15 });
    }
    y += 84.0 + 10.0;

    // Card 3: Polling & Notification Settings
    let card3 = RectF::new(ix, y, iw, 146.0);
    c.fill_rounded_rect(card3, 8.0, theme.card_bg);
    c.stroke_rounded_rect(card3, 8.0, 1.0, dpi, theme.stroke_subtle);
    let mut sy = y + 12.0;

    c.draw_text(
        if zh { "刷新策略" } else { "Polling" },
        RectF::new(sx, sy, 86.0, 26.0),
        TextStyle::SettingLabel,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    let cur_ref = REFRESH_POLICIES
        .iter()
        .position(|&p| p == dev.refresh_policy)
        .unwrap_or(0);
    let ref_lbls = if zh { REFRESH_LABELS_ZH } else { REFRESH_LABELS_EN };
    draw_segmented_control(
        c,
        interaction,
        theme,
        dpi,
        RectF::new(sx + sw - 210.0, sy, 210.0, 26.0),
        ref_lbls,
        cur_ref,
        ID_DEV_REFRESH_BASE,
        true,
        true,
    );
    sy += 34.0;

    c.draw_text(
        if zh { "低电提醒" } else { "Low Alert" },
        RectF::new(sx, sy, 90.0, 26.0),
        TextStyle::SettingLabel,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    let cur_th = THRESH_VALUES
        .iter()
        .position(|&v| v == dev.low_threshold)
        .unwrap_or(2);
    let th_lbls = if zh { THRESH_LABELS_ZH } else { THRESH_LABELS_EN };
    draw_segmented_control(
        c,
        interaction,
        theme,
        dpi,
        RectF::new(sx + sw - 210.0, sy, 210.0, 26.0),
        th_lbls,
        cur_th,
        ID_DEV_THRESH_BASE,
        true,
        false,
    );
    sy += 34.0;

    c.draw_text(
        if zh { "充满时通知" } else { "Notify When Full" },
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
        c,
        theme,
        dpi,
        sw1,
        dev.notify_on_full,
        interaction.state_for(HitId(ID_DEV_NOTIFY_FULL), true, false),
    );
    sy += 30.0;

    c.draw_text(
        if zh { "显示在任务栏组件" } else { "Show in Taskbar Bar" },
        RectF::new(sx, sy, 180.0, 24.0),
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
        c,
        theme,
        dpi,
        sw2,
        dev.show_in_widget,
        interaction.state_for(HitId(ID_DEV_SHOW_WIDGET), true, false),
    );
    y += 146.0 + 10.0;

    // Hide Device Footer Action
    let hide_r = RectF::new(ix, y, iw, 32.0);
    interaction.push(HitId(ID_DEV_HIDE), NodeKind::Button, hide_r, true, true);
    let hst = interaction.state_for(HitId(ID_DEV_HIDE), true, false);
    let (hbg, hfg, hbd) = match hst {
        ControlState::Hover | ControlState::Pressed => (
            theme.status_critical.with_alpha(0.14),
            theme.status_critical,
            theme.status_critical.with_alpha(0.45),
        ),
        _ => (theme.card_bg, theme.text_secondary, theme.stroke_subtle),
    };
    c.fill_rounded_rect(hide_r, 8.0, hbg);
    c.stroke_rounded_rect(hide_r, 8.0, 1.0, dpi, hbd);
    c.draw_text(
        if zh { "从列表中隐藏此设备" } else { "Hide This Device" },
        hide_r,
        TextStyle::SettingLabel,
        hfg,
        HAlign::Center,
        VAlign::Center,
        false,
        false,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_settings_body(
    c: &D2dCanvas,
    interaction: &mut InteractionState,
    theme: &ThemeTokens,
    dpi: f32,
    ix: f32,
    mut y: f32,
    iw: f32,
    cfg: &AppConfig,
    active_tab: SettingsTab,
    probe_feedback: Option<&str>,
    available_update: Option<&UpdateInfo>,
    update_checking: bool,
) {
    let zh = cfg.locale == Locale::ZhCn;
    let pad = 14.0;
    let sx = ix + pad;
    let sw = iw - pad * 2.0;

    // Segmented Tab Bar: Appearance | Widgets | General
    let tab_r = RectF::new(ix, y, iw, 28.0);
    let tab_labels = if zh {
        ["外观", "组件", "常规"]
    } else {
        ["Appearance", "Widgets", "General"]
    };
    draw_segmented_control(
        c,
        interaction,
        theme,
        dpi,
        tab_r,
        &tab_labels,
        active_tab.index(),
        ID_SET_TAB_BASE,
        true,
        true,
    );
    if available_update.is_some() && active_tab != SettingsTab::General {
        let general_seg_right = tab_r.x + (iw - 4.0) + 2.0;
        c.fill_ellipse(
            PointF::new(general_seg_right - 14.0, tab_r.y + 7.0),
            2.8,
            2.8,
            theme.accent,
        );
    }
    y += 28.0 + 12.0;

    let draw_card_frame = |c: &D2dCanvas, cy: f32, ch: f32, title: &str| {
        let card = RectF::new(ix, cy, iw, ch);
        c.fill_rounded_rect(card, 10.0, theme.card_bg);
        c.stroke_rounded_rect(card, 10.0, 1.0, dpi, theme.stroke_subtle);
        c.draw_text(
            title,
            RectF::new(sx, cy + 8.0, sw, 16.0),
            TextStyle::Caption,
            theme.text_tertiary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );
    };

    let draw_divider = |c: &D2dCanvas, dy: f32| {
        c.draw_line_snapped(
            PointF::new(sx, dy),
            PointF::new(sx + sw, dy),
            1.0,
            dpi,
            theme.divider,
        );
    };

    let draw_seg_row = |c: &D2dCanvas,
                        inter: &mut InteractionState,
                        ry: f32,
                        row_h: f32,
                        label: &str,
                        opts: &[&str],
                        sel: usize,
                        base_id: u32,
                        seg_w: f32,
                        accent: bool| {
        c.draw_text(
            label,
            RectF::new(sx, ry, (sw - seg_w - 8.0).max(60.0), row_h),
            TextStyle::SettingLabel,
            theme.text_primary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        let seg_h = 28.0;
        draw_segmented_control(
            c,
            inter,
            theme,
            dpi,
            RectF::new(sx + sw - seg_w, ry + (row_h - seg_h) * 0.5, seg_w, seg_h),
            opts,
            sel,
            base_id,
            true,
            accent,
        );
    };

    let draw_toggle_row = |c: &D2dCanvas,
                           inter: &mut InteractionState,
                           ry: f32,
                           row_h: f32,
                           tid: u32,
                           label: &str,
                           subtitle: Option<&str>,
                           checked: bool| {
        if let Some(sub) = subtitle {
            c.draw_text(
                label,
                RectF::new(sx, ry + 7.0, sw - 52.0, 18.0),
                TextStyle::SettingLabel,
                theme.text_primary,
                HAlign::Left,
                VAlign::Center,
                false,
                true,
            );
            c.draw_text(
                sub,
                RectF::new(sx, ry + 26.0, sw - 52.0, 15.0),
                TextStyle::Caption,
                theme.text_tertiary,
                HAlign::Left,
                VAlign::Center,
                false,
                true,
            );
        } else {
            c.draw_text(
                label,
                RectF::new(sx, ry, sw - 52.0, row_h),
                TextStyle::SettingLabel,
                theme.text_primary,
                HAlign::Left,
                VAlign::Center,
                false,
                true,
            );
        }
        let sw_r = RectF::new(sx + sw - 40.0, ry + (row_h - 20.0) * 0.5, 40.0, 20.0);
        inter.push(HitId(tid), NodeKind::Toggle, sw_r, true, true);
        draw_toggle_switch(
            c,
            theme,
            dpi,
            sw_r,
            checked,
            inter.state_for(HitId(tid), true, false),
        );
    };

    match active_tab {
        SettingsTab::Appearance => {
            // Card 1: 外观与材质 (166 DIP)
            draw_card_frame(
                c,
                y,
                166.0,
                if zh { "外观与材质" } else { "APPEARANCE & BACKDROP" },
            );
            draw_seg_row(
                c,
                interaction,
                y + 28.0,
                42.0,
                if zh { "界面主题" } else { "Theme" },
                if zh { &["系统", "浅色", "深色"] } else { &["System", "Light", "Dark"] },
                match cfg.theme_mode {
                    ThemeMode::Light => 1,
                    ThemeMode::Dark => 2,
                    _ => 0,
                },
                ID_SET_THEME_BASE,
                192.0,
                false,
            );
            draw_divider(c, y + 70.0);
            draw_seg_row(
                c,
                interaction,
                y + 70.0,
                42.0,
                if zh { "窗口材质" } else { "Backdrop" },
                &["Acrylic", "Mica", if zh { "纯色" } else { "Solid" }],
                match cfg.backdrop {
                    BackdropMode::Acrylic => 0,
                    BackdropMode::Mica => 1,
                    BackdropMode::Solid | BackdropMode::AlphaGrid => 2,
                },
                ID_SET_BACKDROP_BASE,
                192.0,
                false,
            );
            draw_divider(c, y + 112.0);
            draw_toggle_row(
                c,
                interaction,
                y + 112.0,
                48.0,
                ID_SET_ANIM_TOGGLE,
                if zh { "界面微动画" } else { "UI Micro-Animations" },
                Some(if zh {
                    "关闭后可减少静态窗口重绘与功耗"
                } else {
                    "Disable for lower idle power consumption"
                }),
                cfg.animations_enabled,
            );
            y += 166.0 + 12.0;

            // Card 2: 托盘图标 (166 DIP)
            draw_card_frame(
                c,
                y,
                166.0,
                if zh { "系统托盘图标" } else { "SYSTEM TRAY ICON" },
            );
            draw_seg_row(
                c,
                interaction,
                y + 28.0,
                42.0,
                if zh { "图标样式" } else { "Tray Style" },
                if zh {
                    &["默认", "环形", "剪影", "数字"]
                } else {
                    &["Brand", "Ring", "Fill", "Num"]
                },
                TrayIconStyle::ALL
                    .iter()
                    .position(|&s| s == cfg.tray_style)
                    .unwrap_or(0),
                ID_SET_TRAY_BASE,
                204.0,
                true,
            );
            draw_divider(c, y + 70.0);
            draw_seg_row(
                c,
                interaction,
                y + 70.0,
                42.0,
                if zh { "图标缩放" } else { "Tray Size" },
                &["100%", "125%", "150%"],
                match normalize_tray_scale(cfg.tray_icon_scale) {
                    100 => 0,
                    125 => 1,
                    _ => 2,
                },
                ID_SET_TRAY_SCALE_BASE,
                192.0,
                true,
            );
            draw_divider(c, y + 112.0);
            draw_toggle_row(
                c,
                interaction,
                y + 112.0,
                48.0,
                ID_SET_MULTI_TRAY_TOGGLE,
                if zh { "多设备独立图标" } else { "Multi-Device Tray Icons" },
                Some(if zh {
                    "非默认标志样式下，在托盘分别显示各外设电量"
                } else {
                    "Show separate tray icons when using battery styles"
                }),
                cfg.multi_tray_icons,
            );
        }
        SettingsTab::Widgets => {
            // Card 1: 任务栏小组件 (144 DIP)
            draw_card_frame(
                c,
                y,
                144.0,
                if zh { "任务栏小组件" } else { "TASKBAR BAR" },
            );
            draw_toggle_row(
                c,
                interaction,
                y + 28.0,
                48.0,
                ID_SET_BAR_TOGGLE,
                if zh { "启用任务栏小组件" } else { "Enable Taskbar Bar" },
                Some(if zh {
                    "在系统托盘左侧实时显示外设电量"
                } else {
                    "Show compact battery strip beside system tray"
                }),
                cfg.taskbar_bar_enabled,
            );
            draw_divider(c, y + 76.0);
            c.draw_text(
                if zh { "显示样式" } else { "Bar Style" },
                RectF::new(sx, y + 81.0, sw, 18.0),
                TextStyle::SettingLabel,
                theme.text_primary,
                HAlign::Left,
                VAlign::Center,
                false,
                true,
            );
            let bar_idx = TASKBAR_BAR_STYLES
                .iter()
                .position(|&s| s == cfg.taskbar_bar_style)
                .unwrap_or(0);
            draw_segmented_control(
                c,
                interaction,
                theme,
                dpi,
                RectF::new(sx, y + 104.0, sw, 28.0),
                if zh {
                    &["内联", "填充", "环形", "阵列", "纯数字"]
                } else {
                    &["Inline", "Fill", "Ring", "Array", "Numeric"]
                },
                bar_idx,
                ID_SET_BAR_STYLE_BASE,
                true,
                true,
            );
            y += 144.0 + 12.0;

            // Card 2: 桌面悬浮窗 (144 DIP)
            draw_card_frame(
                c,
                y,
                144.0,
                if zh { "桌面悬浮窗" } else { "DESKTOP WIDGET" },
            );
            draw_toggle_row(
                c,
                interaction,
                y + 28.0,
                48.0,
                ID_SET_WIDGET_TOGGLE,
                if zh { "启用桌面悬浮窗" } else { "Enable Desktop Widget" },
                Some(if zh {
                    "单层原生毛玻璃卡片，全屏自动隐藏"
                } else {
                    "Single-layer Fluent card, hides on fullscreen"
                }),
                cfg.widget_enabled,
            );
            draw_divider(c, y + 76.0);
            c.draw_text(
                if zh { "悬浮窗样式" } else { "Widget Style" },
                RectF::new(sx, y + 81.0, sw, 18.0),
                TextStyle::SettingLabel,
                theme.text_primary,
                HAlign::Left,
                VAlign::Center,
                false,
                true,
            );
            let active_wstyle = effective_desktop_widget_style(cfg.widget_style);
            let wstyle_idx = DESKTOP_WIDGET_STYLES
                .iter()
                .position(|&s| s == active_wstyle)
                .unwrap_or(2);
            draw_segmented_control(
                c,
                interaction,
                theme,
                dpi,
                RectF::new(sx, y + 104.0, sw, 28.0),
                if zh {
                    &["极简条", "明细卡", "焦点卡", "四宫格"]
                } else {
                    &["Strip", "List", "Focus", "Grid"]
                },
                wstyle_idx,
                ID_SET_WIDGET_STYLE_BASE,
                true,
                true,
            );
        }
        SettingsTab::General => {
            // Card 1: 通知与节能 (194 DIP)
            draw_card_frame(
                c,
                y,
                194.0,
                if zh { "通知与节能" } else { "NOTIFICATIONS & POWER" },
            );
            draw_toggle_row(
                c,
                interaction,
                y + 28.0,
                38.0,
                ID_SET_NOTIFY_TOGGLE,
                if zh { "低电与满电通知" } else { "Battery Notifications" },
                None,
                cfg.notifications_enabled,
            );
            draw_divider(c, y + 66.0);
            draw_toggle_row(
                c,
                interaction,
                y + 66.0,
                46.0,
                ID_SET_DND_TOGGLE,
                if zh { "全屏智能免打扰" } else { "Smart Fullscreen DND" },
                Some(if zh {
                    "全屏游戏或演示时推迟普通提醒"
                } else {
                    "Defer non-urgent alerts during fullscreen"
                }),
                cfg.smart_dnd,
            );
            draw_divider(c, y + 112.0);
            draw_toggle_row(
                c,
                interaction,
                y + 112.0,
                38.0,
                ID_SET_PAUSE_OFF_TOGGLE,
                if zh { "息屏暂停轮询" } else { "Pause Polling on Display Off" },
                None,
                cfg.pause_on_display_off,
            );
            draw_divider(c, y + 150.0);
            draw_toggle_row(
                c,
                interaction,
                y + 150.0,
                38.0,
                ID_SET_AUTOSTART_TOGGLE,
                if zh { "开机静默自启" } else { "Launch Silently at Startup" },
                None,
                cfg.autostart,
            );
            y += 194.0 + 12.0;

            // Card 2: 更新与诊断 (166 DIP or 204 DIP if hidden devices exist)
            let hidden_count = cfg.devices.values().filter(|p| p.hidden).count();
            let card2_h = if hidden_count > 0 { 204.0 } else { 166.0 };
            draw_card_frame(
                c,
                y,
                card2_h,
                if zh { "更新与诊断" } else { "UPDATES & DIAGNOSTICS" },
            );
            let sched_sel = match cfg.update_check_interval_hours {
                0 => 0,
                1..=72 => 1,
                _ => 2,
            };
            draw_seg_row(
                c,
                interaction,
                y + 28.0,
                42.0,
                if zh { "自动检查更新" } else { "Auto-Check Updates" },
                if zh { &["关闭", "每天", "每周"] } else { &["Off", "Daily", "Weekly"] },
                sched_sel,
                ID_SET_UPDATE_SCHED_BASE,
                176.0,
                true,
            );
            draw_divider(c, y + 70.0);

            let ver_title = format!("Volti v{CURRENT_VERSION}");
            let ver_sub = if let Some(info) = available_update {
                if zh {
                    format!("新版本 v{} 可用，确认后自动校验升级", info.version)
                } else {
                    format!("v{} ready to verify & install", info.version)
                }
            } else if update_checking {
                if zh { "正在检查发行版..." } else { "Checking releases..." }.to_string()
            } else if zh {
                "双源发布 · SHA-256 校验更新".to_string()
            } else {
                "SHA-256 verified self-updater".to_string()
            };
            c.draw_text(
                &ver_title,
                RectF::new(sx, y + 77.0, sw - 140.0, 18.0),
                TextStyle::SettingLabel,
                theme.text_primary,
                HAlign::Left,
                VAlign::Center,
                false,
                true,
            );
            c.draw_text(
                &ver_sub,
                RectF::new(sx, y + 96.0, sw - 140.0, 15.0),
                TextStyle::Caption,
                if available_update.is_some() {
                    theme.accent
                } else {
                    theme.text_tertiary
                },
                HAlign::Left,
                VAlign::Center,
                false,
                true,
            );

            let upd_btn_r = RectF::new(sx + sw - 132.0, y + 80.0, 132.0, 28.0);
            interaction.push(
                HitId(ID_SET_CHECK_UPDATE),
                NodeKind::Button,
                upd_btn_r,
                !update_checking,
                !update_checking,
            );
            let upd_lbl = if update_checking {
                if zh { "正在检查..." } else { "Checking..." }.to_string()
            } else if let Some(info) = available_update {
                if zh {
                    format!("立即升级 v{}", info.version)
                } else {
                    format!("Update v{}", info.version)
                }
            } else if zh {
                "检查更新".to_string()
            } else {
                "Check Updates".to_string()
            };
            let upd_st = interaction.state_for(HitId(ID_SET_CHECK_UPDATE), !update_checking, false);
            if available_update.is_some() && !update_checking {
                let ubg = match upd_st {
                    ControlState::Hover => theme.accent.lighten(0.08),
                    ControlState::Pressed => theme.accent.darken(0.08),
                    _ => theme.accent,
                };
                c.fill_rounded_rect(upd_btn_r, 5.0, ubg);
                c.draw_text(
                    &upd_lbl,
                    upd_btn_r.inset(4.0),
                    TextStyle::Caption,
                    theme.on_accent_color(),
                    HAlign::Center,
                    VAlign::Center,
                    true,
                    true,
                );
            } else {
                draw_button(c, theme, dpi, upd_btn_r, &upd_lbl, upd_st);
            }

            draw_divider(c, y + 118.0);
            let probe_r = RectF::new(sx, y + 128.0, sw, 28.0);
            interaction.push(HitId(ID_SET_EXPORT_PROBE), NodeKind::Button, probe_r, true, true);
            draw_button(
                c,
                theme,
                dpi,
                probe_r,
                if zh { "导出硬件诊断报告 (probe.txt)" } else { "Export Hardware Probe Report" },
                interaction.state_for(HitId(ID_SET_EXPORT_PROBE), true, false),
            );

            if hidden_count > 0 {
                draw_divider(c, y + 162.0);
                let unhide_r = RectF::new(sx, y + 168.0, sw, 28.0);
                interaction.push(HitId(ID_SET_UNHIDE_ALL), NodeKind::Button, unhide_r, true, true);
                let unhide_lbl = if zh {
                    format!("恢复已隐藏设备 ({hidden_count})")
                } else {
                    format!("Restore Hidden Devices ({hidden_count})")
                };
                draw_button(
                    c,
                    theme,
                    dpi,
                    unhide_r,
                    &unhide_lbl,
                    interaction.state_for(HitId(ID_SET_UNHIDE_ALL), true, false),
                );
            }

            y += card2_h;
            if let Some(msg) = probe_feedback {
                c.draw_text(
                    msg,
                    RectF::new(ix, y + 6.0, iw, 18.0),
                    TextStyle::Caption,
                    theme.accent,
                    HAlign::Center,
                    VAlign::Center,
                    false,
                    true,
                );
            }
        }
    }
}

fn ensure_class_registered() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        if let Ok(hinst) = GetModuleHandleW(None) {
            let wc = WNDCLASSEXW {
                cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(flyout_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: w!("VoltiQuickFlyoutWindow"),
                ..Default::default()
            };
            RegisterClassExW(&wc);
        }
    });
}

fn lparam_to_dip(lparam: LPARAM, dpi: f32) -> PointF {
    let raw = lparam.0 as u32;
    let x_px = (raw & 0xFFFF) as i16 as f32;
    let y_px = ((raw >> 16) & 0xFFFF) as i16 as f32;
    let s = dpi_scale(dpi);
    PointF::new(x_px / s, y_px / s)
}

unsafe extern "system" fn flyout_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut FlyoutState };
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
                let _ = st.paint_to_hdc(Some(hdc));
            }
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                if wparam.0 == TIMER_IDLE_TRIM {
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_IDLE_TRIM);
                    }
                    st.trim_idle();
                } else if wparam.0 == TIMER_CARET {
                    if st.editing_name {
                        st.caret_on = !st.caret_on;
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    } else {
                        unsafe {
                            let _ = KillTimer(Some(hwnd), TIMER_CARET);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_APP_INLINE_REDRAW => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                st.caret_on = true;
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_APP_INLINE_COMMIT => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                st.commit_inline_rename(hwnd, false);
            }
            LRESULT(0)
        }
        WM_APP_INLINE_CANCEL => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                st.cancel_inline_rename();
                st.reposition_and_resize(hwnd);
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                let active_flag = (wparam.0 & 0xFFFF) as u32;
                if active_flag == WA_INACTIVE && st.visible && !st.pinned {
                    if st.suppress_auto_hide_once {
                        st.suppress_auto_hide_once = false;
                    } else {
                        st.hide_self(hwnd);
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
                let pt = lparam_to_dip(lparam, st.dpi);
                let hit = st.interaction.hit_test(pt);
                if st.interaction.hovered != hit {
                    st.interaction.hovered = hit;
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                st.tracking_mouse = false;
                if st.interaction.hovered.take().is_some() {
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                let pt = lparam_to_dip(lparam, st.dpi);
                let hit = st.interaction.hit_test(pt);
                st.interaction.hovered = hit;
                st.interaction.pressed = hit;
                st.interaction.focused = None;
                unsafe {
                    SetCapture(hwnd);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                unsafe {
                    let _ = ReleaseCapture();
                }
                let pt = lparam_to_dip(lparam, st.dpi);
                let hit = st.interaction.hit_test(pt);
                let pressed = st.interaction.pressed.take();
                st.interaction.hovered = hit;
                if let (Some(p), Some(h)) = (pressed, hit)
                    && p == h
                {
                    st.handle_click(hwnd, h);
                }
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                let vk = wparam.0 as u16;
                if vk == VK_ESCAPE.0 {
                    if st.editing_name {
                        st.cancel_inline_rename();
                        st.reposition_and_resize(hwnd);
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    } else if st.view != FlyoutView::Overview {
                        st.view = FlyoutView::Overview;
                        st.reposition_and_resize(hwnd);
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    } else {
                        st.hide_self(hwnd);
                    }
                } else if vk == VK_TAB.0 {
                    let shift = unsafe { (GetKeyState(VK_SHIFT.0 as i32) & 0x8000u16 as i16) != 0 };
                    if st.interaction.focus_next(shift) {
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    }
                } else if (vk == VK_RETURN.0 || vk == VK_SPACE.0)
                    && let Some(fid) = st.interaction.focused
                {
                    st.handle_click(hwnd, fid);
                }
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if let Some(st) = unsafe { ptr.as_mut() } {
                st.dpi = ((wparam.0 & 0xFFFF) as u32 as f32).max(96.0);
                st.reposition_and_resize(hwnd);
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            if let Some(st) = unsafe { ptr.as_ref() } {
                let theme = ThemeTokens::resolve(st.cfg.theme_mode, None);
                apply_window_chrome(hwnd, theme.is_dark, st.cfg.backdrop);
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
