//! Native Direct2D Win11 Fluent Acrylic 3-level cascading context menu replacing classic Win32 menus.
//! Shares exact theme tokens, Transient Acrylic blur, rounded corners, geometric glyphs, and zero idle memory.

use crate::taskbar_bar::TASKBAR_BAR_STYLES;
use volt_core::AppConfig;
use volt_model::{
    BackdropMode, Color, FlyoutMode, Locale, PointF, RectF, ThemeMode, TrayIconStyle, WidgetStyle,
};
use volt_ui::ThemeTokens;
use volt_ui::dwm::apply_window_chrome;
use volt_ui::icons::{GlyphKind, draw_glyph};
use volt_ui::pixel::{dip_to_px, dpi_scale};
use volt_ui::render::D2dCanvas;
use volt_ui::typography::{HAlign, TextStyle, VAlign};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN,
    VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW,
    GetWindowRect, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, LoadCursorW, MA_NOACTIVATE, PostMessageW,
    RegisterClassExW, SET_WINDOW_POS_FLAGS, SPI_GETWORKAREA, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, SystemParametersInfoW, WA_INACTIVE, WM_ACTIVATE, WM_CREATE,
    WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_PAINT, WNDCLASSEXW, WS_CLIPCHILDREN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows::core::w;

const WM_MOUSELEAVE: u32 = 0x02A3;
const MAX_LEVELS: usize = 3;

pub const WM_VOLT_MENU_CMD: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 40;
pub const MCMD_OPEN_FLYOUT: usize = 1;
pub const MCMD_REFRESH: usize = 2;
pub const MCMD_OPEN_SETTINGS: usize = 3;
pub const MCMD_TOGGLE_BAR: usize = 4;
pub const MCMD_TOGGLE_MULTI_TRAY: usize = 5;
pub const MCMD_TOGGLE_WIDGET: usize = 6;
pub const MCMD_TOGGLE_AUTOSTART: usize = 7;
pub const MCMD_EXIT: usize = 8;
pub const MCMD_CHECK_UPDATES: usize = 9;

pub const MCMD_SET_BAR_STYLE: usize = 20;
pub const MCMD_SET_TRAY_STYLE: usize = 21;
pub const MCMD_SET_BACKDROP: usize = 22;
pub const MCMD_SET_THEME: usize = 23;
pub const MCMD_SET_FLYOUT_MODE: usize = 24;

const MENU_W_DIP: f32 = 218.0;
const ITEM_H_DIP: f32 = 30.0;
const SEP_H_DIP: f32 = 9.0;
const PAD_DIP: f32 = 6.0;

#[derive(Clone)]
struct MenuItem {
    cmd: usize,
    arg: usize,
    label: String,
    checked: Option<bool>,
    glyph: Option<GlyphKind>,
    children: Vec<MenuItem>,
    is_sep: bool,
}

#[derive(Default)]
struct MenuLevel {
    hwnd: HWND,
    canvas: Option<D2dCanvas>,
    items: Vec<MenuItem>,
    hovered_idx: Option<usize>,
    open_child_idx: Option<usize>,
    opened_left: bool,
    tracking_mouse: bool,
    visible: bool,
    dpi: f32,
    width_px: i32,
    height_px: i32,
    rect_px: RECT,
}

struct LevelBinding {
    stack: *mut MenuStack,
    level: usize,
}

struct MenuStack {
    host_hwnd: HWND,
    cfg: AppConfig,
    levels: [MenuLevel; MAX_LEVELS],
    bindings: Vec<Box<LevelBinding>>,
}

pub struct FluentMenuWindow {
    stack: Box<MenuStack>,
}

impl FluentMenuWindow {
    pub fn create(host_hwnd: HWND, cfg: &AppConfig) -> windows::core::Result<Self> {
        ensure_class_registered();
        let dpi = unsafe { GetDpiForSystem() as f32 }.max(96.0);
        let mut stack = Box::new(MenuStack {
            host_hwnd,
            cfg: cfg.clone(),
            levels: [MenuLevel::default(), MenuLevel::default(), MenuLevel::default()],
            bindings: Vec::with_capacity(MAX_LEVELS),
        });

        let stack_ptr: *mut MenuStack = &mut *stack;
        let hinst = unsafe { GetModuleHandleW(None)? };
        let theme = ThemeTokens::resolve(cfg.theme_mode, None);

        for level_idx in 0..MAX_LEVELS {
            let binding = Box::new(LevelBinding {
                stack: stack_ptr,
                level: level_idx,
            });
            let ex_style = if level_idx == 0 {
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW
            } else {
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
            };
            let hwnd = unsafe {
                CreateWindowExW(
                    ex_style,
                    w!("VoltiFluentMenuWindow"),
                    w!("Volti Menu"),
                    WS_POPUP | WS_CLIPCHILDREN,
                    0,
                    0,
                    dip_to_px(MENU_W_DIP, dpi),
                    dip_to_px(180.0, dpi),
                    None,
                    None,
                    Some(hinst.into()),
                    Some((&*binding) as *const LevelBinding as *const _),
                )?
            };
            crate::disable_window_ime(hwnd);
            let real_dpi = unsafe { GetDpiForWindow(hwnd) as f32 };
            stack.levels[level_idx].hwnd = hwnd;
            stack.levels[level_idx].dpi = if real_dpi > 0.0 { real_dpi } else { dpi };
            apply_window_chrome(hwnd, theme.is_dark, BackdropMode::Acrylic);
            stack.bindings.push(binding);
        }

        Ok(Self { stack })
    }

    pub fn show_at(&mut self, cfg: &AppConfig, cursor_pt: POINT) {
        self.stack.cfg = cfg.clone();
        self.stack.close_all();
        let root_items = build_items(cfg);
        self.stack.open_level_at(0, root_items, cursor_pt, None);
        unsafe {
            let _ = SetForegroundWindow(self.stack.levels[0].hwnd);
        }
    }

    pub fn refresh_theme(&mut self, cfg: &AppConfig) {
        self.stack.cfg = cfg.clone();
        let theme = ThemeTokens::resolve(cfg.theme_mode, None);
        for lvl in &mut self.stack.levels {
            if !lvl.hwnd.is_invalid() {
                apply_window_chrome(lvl.hwnd, theme.is_dark, BackdropMode::Acrylic);
                if lvl.visible {
                    unsafe {
                        let _ = InvalidateRect(Some(lvl.hwnd), None, false);
                    }
                }
            }
        }
    }

    pub fn is_visible(&self) -> bool {
        self.stack.levels.iter().any(|l| l.visible)
    }

    pub fn hide(&mut self) {
        self.stack.close_all();
    }

    pub fn smoke_paint(&mut self, cfg: &AppConfig) -> bool {
        self.stack.cfg = cfg.clone();
        let root_items = build_items(cfg);
        let sub1 = root_items
            .iter()
            .find(|it| !it.children.is_empty())
            .map(|it| it.children.clone());
        let l0 = &mut self.stack.levels[0];
        l0.items = root_items;
        l0.width_px = dip_to_px(MENU_W_DIP, l0.dpi);
        l0.height_px = dip_to_px(calc_menu_dip_height(&l0.items), l0.dpi);
        let ok0 = paint_level(&self.stack.cfg, l0, None);

        // Also exercise level-2 and level-3 submenu painting cleanly.
        let mut ok_sub = true;
        if let Some(sub1_items) = sub1 {
            let sub2 = sub1_items
                .iter()
                .find(|it| !it.children.is_empty())
                .map(|it| it.children.clone());
            let l1 = &mut self.stack.levels[1];
            l1.items = sub1_items;
            l1.width_px = dip_to_px(MENU_W_DIP, l1.dpi);
            l1.height_px = dip_to_px(calc_menu_dip_height(&l1.items), l1.dpi);
            ok_sub &= paint_level(&self.stack.cfg, l1, None);
            if let Some(sub2_items) = sub2 {
                let l2 = &mut self.stack.levels[2];
                l2.items = sub2_items;
                l2.width_px = dip_to_px(MENU_W_DIP, l2.dpi);
                l2.height_px = dip_to_px(calc_menu_dip_height(&l2.items), l2.dpi);
                ok_sub &= paint_level(&self.stack.cfg, l2, None);
            }
        }

        for lvl in &mut self.stack.levels {
            lvl.canvas = None;
        }
        ok0 && ok_sub
    }
}

impl Drop for FluentMenuWindow {
    fn drop(&mut self) {
        for lvl in &mut self.stack.levels {
            if !lvl.hwnd.is_invalid() {
                unsafe {
                    let _ = SetWindowLongPtrW(lvl.hwnd, GWLP_USERDATA, 0);
                    let _ = DestroyWindow(lvl.hwnd);
                }
                lvl.hwnd = HWND::default();
            }
        }
    }
}

impl MenuStack {
    fn owns_hwnd(&self, target: HWND) -> bool {
        !target.is_invalid() && self.levels.iter().any(|l| l.hwnd == target)
    }

    fn close_from_level(&mut self, from_level: usize) {
        for lvl in self.levels.iter_mut().skip(from_level) {
            lvl.visible = false;
            lvl.hovered_idx = None;
            lvl.open_child_idx = None;
            lvl.tracking_mouse = false;
            lvl.canvas = None;
            if !lvl.hwnd.is_invalid() {
                unsafe {
                    let _ = ShowWindow(lvl.hwnd, SW_HIDE);
                }
            }
        }
    }

    fn close_all(&mut self) {
        let was_visible = self.levels.iter().any(|l| l.visible);
        self.close_from_level(0);
        if was_visible {
            unsafe {
                let _ = K32EmptyWorkingSet(GetCurrentProcess());
            }
        }
    }

    fn open_level_at(
        &mut self,
        level_idx: usize,
        items: Vec<MenuItem>,
        anchor_pt: POINT,
        parent_rect: Option<RECT>,
    ) {
        if level_idx >= MAX_LEVELS || items.is_empty() {
            return;
        }
        self.close_from_level(level_idx);

        let theme = ThemeTokens::resolve(self.cfg.theme_mode, None);
        let parent_opened_left = if level_idx > 0 {
            self.levels[level_idx - 1].opened_left
        } else {
            false
        };
        let lvl = &mut self.levels[level_idx];
        let hwnd = lvl.hwnd;
        apply_window_chrome(hwnd, theme.is_dark, self.cfg.backdrop);

        let w_px = dip_to_px(MENU_W_DIP, lvl.dpi);
        let h_px = dip_to_px(calc_menu_dip_height(&items), lvl.dpi);
        lvl.items = items;
        lvl.width_px = w_px;
        lvl.height_px = h_px;
        lvl.hovered_idx = None;
        lvl.open_child_idx = None;
        lvl.visible = true;

        let mut work = RECT::default();
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some(&mut work as *mut RECT as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
        }
        let margin = dip_to_px(8.0, lvl.dpi);
        let overlap = dip_to_px(4.0, lvl.dpi);
        let max_x = (work.right - w_px - margin).max(work.left + margin);
        let max_y = (work.bottom - h_px - margin).max(work.top + margin);
        let (x, y) = if let Some(prc) = parent_rect {
            let right_x = prc.right - overlap;
            let left_x = prc.left - w_px + overlap;
            let px = if parent_opened_left {
                if left_x >= work.left + margin {
                    left_x
                } else if right_x + w_px <= work.right - margin {
                    right_x
                } else {
                    max_x
                }
            } else if right_x + w_px <= work.right - margin {
                right_x
            } else if left_x >= work.left + margin {
                left_x
            } else {
                max_x
            };
            lvl.opened_left = px < prc.left;
            let py = anchor_pt.y.clamp(work.top + margin, max_y);
            (px, py)
        } else {
            lvl.opened_left = false;
            let px = if anchor_pt.x + w_px > work.right - margin {
                (anchor_pt.x - w_px).clamp(work.left + margin, max_x)
            } else {
                anchor_pt.x.clamp(work.left + margin, max_x)
            };
            let py = (anchor_pt.y - h_px).clamp(work.top + margin, max_y);
            (px, py)
        };

        lvl.rect_px = RECT {
            left: x,
            top: y,
            right: x + w_px,
            bottom: y + h_px,
        };

        unsafe {
            let flags = if level_idx == 0 {
                WindowsPosFlags::ShowActive
            } else {
                WindowsPosFlags::ShowNoActivate
            };
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                w_px,
                h_px,
                flags.as_swp(),
            );
            let _ = ShowWindow(
                hwnd,
                if level_idx == 0 {
                    SW_SHOW
                } else {
                    SW_SHOWNOACTIVATE
                },
            );
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }

    fn on_hover_item(&mut self, level_idx: usize, item_idx: Option<usize>) {
        if level_idx >= MAX_LEVELS {
            return;
        }
        let changed = self.levels[level_idx].hovered_idx != item_idx;
        if !changed {
            return;
        }
        self.levels[level_idx].hovered_idx = item_idx;
        unsafe {
            let _ = InvalidateRect(Some(self.levels[level_idx].hwnd), None, false);
        }

        if level_idx + 1 >= MAX_LEVELS {
            return;
        }

        if let Some(idx) = item_idx {
            if self.levels[level_idx].open_child_idx == Some(idx) {
                return;
            }
            let children = self.levels[level_idx]
                .items
                .get(idx)
                .map(|it| it.children.clone())
                .unwrap_or_default();
            if children.is_empty() {
                self.levels[level_idx].open_child_idx = None;
                self.close_from_level(level_idx + 1);
            } else {
                let mut prc = self.levels[level_idx].rect_px;
                unsafe {
                    let _ = GetWindowRect(self.levels[level_idx].hwnd, &mut prc);
                }
                let dpi = self.levels[level_idx].dpi;
                let y_dip = item_top_dip(&self.levels[level_idx].items, idx) - PAD_DIP;
                let anchor_pt = POINT {
                    x: prc.right,
                    y: prc.top + dip_to_px(y_dip, dpi),
                };
                self.levels[level_idx].open_child_idx = Some(idx);
                self.open_level_at(level_idx + 1, children, anchor_pt, Some(prc));
            }
        }
    }

    fn activate_item(&mut self, level_idx: usize, idx: usize) {
        let Some(it) = self.levels[level_idx].items.get(idx).cloned() else {
            return;
        };
        if it.is_sep {
            return;
        }
        if !it.children.is_empty() {
            // Clicking a parent opens/keeps its submenu rather than closing.
            self.on_hover_item(level_idx, Some(idx));
            return;
        }
        let host = self.host_hwnd;
        self.close_all();
        unsafe {
            let _ = PostMessageW(Some(host), WM_VOLT_MENU_CMD, WPARAM(it.cmd), LPARAM(it.arg as isize));
        }
    }
}

enum WindowsPosFlags {
    ShowActive,
    ShowNoActivate,
}

impl WindowsPosFlags {
    fn as_swp(&self) -> SET_WINDOW_POS_FLAGS {
        match self {
            Self::ShowActive => SET_WINDOW_POS_FLAGS(0),
            Self::ShowNoActivate => SWP_NOACTIVATE,
        }
    }
}

fn bar_style_short_name(style: WidgetStyle, zh: bool) -> &'static str {
    match (style, zh) {
        (WidgetStyle::Inline, true) => "图标数字",
        (WidgetStyle::Inline, false) => "Inline",
        (WidgetStyle::Fill, true) => "渐变剪影",
        (WidgetStyle::Fill, false) => "Filled",
        (WidgetStyle::Ring, true) => "极简圆环",
        (WidgetStyle::Ring, false) => "Ring",
        (WidgetStyle::Array, true) => "图上数下",
        (WidgetStyle::Array, false) => "Stacked",
        (WidgetStyle::Numeric, true) => "纯数字",
        (WidgetStyle::Numeric, false) => "Numeric",
        (_, true) => "图标数字",
        (_, false) => "Inline",
    }
}

fn leaf(
    cmd: usize,
    arg: usize,
    label: impl Into<String>,
    checked: Option<bool>,
    glyph: Option<GlyphKind>,
) -> MenuItem {
    MenuItem {
        cmd,
        arg,
        label: label.into(),
        checked,
        glyph,
        children: Vec::new(),
        is_sep: false,
    }
}

fn branch(label: impl Into<String>, glyph: Option<GlyphKind>, children: Vec<MenuItem>) -> MenuItem {
    MenuItem {
        cmd: 0,
        arg: 0,
        label: label.into(),
        checked: None,
        glyph,
        children,
        is_sep: false,
    }
}

fn sep() -> MenuItem {
    MenuItem {
        cmd: 0,
        arg: 0,
        label: String::new(),
        checked: None,
        glyph: None,
        children: Vec::new(),
        is_sep: true,
    }
}

fn build_items(cfg: &AppConfig) -> Vec<MenuItem> {
    let zh = cfg.locale == Locale::ZhCn;

    // Level 3 submenus under "外观与显示" (Level 2 -> Level 3)
    let bar_style_children: Vec<MenuItem> = TASKBAR_BAR_STYLES
        .iter()
        .enumerate()
        .map(|(i, &st)| {
            leaf(
                MCMD_SET_BAR_STYLE,
                i,
                bar_style_short_name(st, zh),
                Some(cfg.taskbar_bar_style == st),
                None,
            )
        })
        .collect();

    let tray_style_children: Vec<MenuItem> = TrayIconStyle::ALL
        .iter()
        .enumerate()
        .map(|(i, &st)| {
            leaf(
                MCMD_SET_TRAY_STYLE,
                i,
                st.name(cfg.locale),
                Some(cfg.tray_style == st),
                None,
            )
        })
        .collect();

    let backdrop_children = vec![
        leaf(
            MCMD_SET_BACKDROP,
            0,
            if zh { "Acrylic 磨砂" } else { "Acrylic" },
            Some(cfg.backdrop == BackdropMode::Acrylic),
            None,
        ),
        leaf(
            MCMD_SET_BACKDROP,
            1,
            "Mica",
            Some(cfg.backdrop == BackdropMode::Mica),
            None,
        ),
        leaf(
            MCMD_SET_BACKDROP,
            2,
            if zh { "纯色背景" } else { "Solid" },
            Some(cfg.backdrop == BackdropMode::Solid),
            None,
        ),
    ];

    let theme_children = vec![
        leaf(
            MCMD_SET_THEME,
            0,
            if zh { "跟随系统" } else { "System" },
            Some(cfg.theme_mode == ThemeMode::System),
            None,
        ),
        leaf(
            MCMD_SET_THEME,
            1,
            if zh { "深色主题" } else { "Dark" },
            Some(cfg.theme_mode == ThemeMode::Dark),
            None,
        ),
        leaf(
            MCMD_SET_THEME,
            2,
            if zh { "浅色主题" } else { "Light" },
            Some(cfg.theme_mode == ThemeMode::Light),
            None,
        ),
    ];

    let flyout_mode_children = vec![
        leaf(
            MCMD_SET_FLYOUT_MODE,
            0,
            if zh { "简约视图" } else { "Compact" },
            Some(cfg.flyout_mode == FlyoutMode::Compact),
            None,
        ),
        leaf(
            MCMD_SET_FLYOUT_MODE,
            1,
            if zh { "专业视图" } else { "Pro" },
            Some(cfg.flyout_mode == FlyoutMode::Detailed),
            None,
        ),
    ];

    let appearance_l2 = vec![
        branch(if zh { "任务栏样式" } else { "Taskbar Style" }, None, bar_style_children),
        branch(if zh { "托盘图标样式" } else { "Tray Icon Style" }, None, tray_style_children),
        branch(if zh { "背景材质" } else { "Backdrop" }, None, backdrop_children),
        branch(if zh { "主题风格" } else { "Theme" }, None, theme_children),
        branch(if zh { "面板视图" } else { "Flyout Mode" }, None, flyout_mode_children),
    ];

    let widget_l2 = vec![
        leaf(
            MCMD_TOGGLE_BAR,
            0,
            if zh { "任务栏内联条" } else { "Taskbar Inline Bar" },
            Some(cfg.taskbar_bar_enabled),
            None,
        ),
        leaf(
            MCMD_TOGGLE_MULTI_TRAY,
            0,
            if zh { "托盘多设备图标" } else { "Multi-Device Tray Icons" },
            Some(cfg.multi_tray_icons),
            None,
        ),
        leaf(
            MCMD_TOGGLE_WIDGET,
            0,
            if zh { "桌面迷你浮窗" } else { "Desktop Floating Widget" },
            Some(cfg.widget_enabled),
            None,
        ),
    ];

    vec![
        leaf(
            MCMD_OPEN_FLYOUT,
            0,
            if zh { "打开电量面板" } else { "Open Battery Flyout" },
            None,
            Some(GlyphKind::BatteryMini),
        ),
        leaf(
            MCMD_REFRESH,
            0,
            if zh { "立即刷新设备" } else { "Refresh Devices" },
            None,
            Some(GlyphKind::Refresh),
        ),
        sep(),
        branch(
            if zh { "外观与显示" } else { "Appearance" },
            None,
            appearance_l2,
        ),
        branch(
            if zh { "组件与托盘" } else { "Bar & Tray" },
            None,
            widget_l2,
        ),
        leaf(
            MCMD_OPEN_SETTINGS,
            0,
            if zh { "系统设置" } else { "Settings" },
            None,
            Some(GlyphKind::Settings),
        ),
        leaf(
            MCMD_TOGGLE_AUTOSTART,
            0,
            if zh { "开机静默自启" } else { "Launch at Startup" },
            Some(cfg.autostart),
            None,
        ),
        leaf(
            MCMD_CHECK_UPDATES,
            0,
            if zh { "检查更新" } else { "Check for Updates" },
            None,
            None,
        ),
        sep(),
        leaf(
            MCMD_EXIT,
            0,
            if zh { "退出 Volti" } else { "Exit Volti" },
            None,
            None,
        ),
    ]
}

fn calc_menu_dip_height(items: &[MenuItem]) -> f32 {
    let body: f32 = items
        .iter()
        .map(|it| if it.is_sep { SEP_H_DIP } else { ITEM_H_DIP })
        .sum();
    body + PAD_DIP * 2.0
}

fn item_top_dip(items: &[MenuItem], target_idx: usize) -> f32 {
    let mut y = PAD_DIP;
    for (i, it) in items.iter().enumerate() {
        if i == target_idx {
            return y;
        }
        y += if it.is_sep { SEP_H_DIP } else { ITEM_H_DIP };
    }
    PAD_DIP
}

fn item_idx_at_dip_y(items: &[MenuItem], y_dip: f32) -> Option<usize> {
    let mut cur_y = PAD_DIP;
    for (i, it) in items.iter().enumerate() {
        let h = if it.is_sep { SEP_H_DIP } else { ITEM_H_DIP };
        if !it.is_sep && y_dip >= cur_y && y_dip <= cur_y + h {
            return Some(i);
        }
        cur_y += h;
    }
    None
}

fn paint_level(
    cfg: &AppConfig,
    lvl: &mut MenuLevel,
    hdc: Option<windows::Win32::Graphics::Gdi::HDC>,
) -> bool {
    if lvl.canvas.is_none() {
        match D2dCanvas::new() {
            Ok(c) => lvl.canvas = Some(c),
            Err(_) => return false,
        }
    }
    let theme = ThemeTokens::resolve(cfg.theme_mode, None);
    let scale = dpi_scale(lvl.dpi);
    let w_dip = lvl.width_px as f32 / scale;
    let h_dip = lvl.height_px as f32 / scale;
    let items = &lvl.items;
    let hovered = lvl.hovered_idx;
    let open_child = lvl.open_child_idx;
    let dpi = lvl.dpi;

    let Some(canvas) = lvl.canvas.as_mut() else {
        return false;
    };

    let backdrop = cfg.backdrop;
    canvas
        .render_frame(hdc, lvl.width_px, lvl.height_px, dpi, backdrop, &theme, |c| {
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

            let mut y = PAD_DIP;
            for (i, it) in items.iter().enumerate() {
                if it.is_sep {
                    let sy = y + SEP_H_DIP * 0.5;
                    c.draw_line_snapped(
                        PointF::new(10.0, sy),
                        PointF::new(w_dip - 10.0, sy),
                        1.0,
                        dpi,
                        theme.divider,
                    );
                    y += SEP_H_DIP;
                    continue;
                }

                let row_r = RectF::new(PAD_DIP, y, w_dip - PAD_DIP * 2.0, ITEM_H_DIP);
                if hovered == Some(i) || open_child == Some(i) {
                    c.fill_rounded_rect(row_r, 5.0, theme.control_hover);
                }

                let icon_r = RectF::new(row_r.x + 9.0, row_r.y + 8.0, 14.0, 14.0);
                if it.checked == Some(true) {
                    draw_glyph(c, icon_r, GlyphKind::Check, theme.accent, 1.35);
                } else if let Some(g) = it.glyph {
                    draw_glyph(c, icon_r, g, theme.text_secondary, 1.15);
                }

                let right_pad = if it.children.is_empty() { 10.0 } else { 24.0 };
                c.draw_text(
                    &it.label,
                    RectF::new(row_r.x + 31.0, row_r.y, row_r.width - 31.0 - right_pad, row_r.height),
                    TextStyle::SettingLabel,
                    theme.text_primary,
                    HAlign::Left,
                    VAlign::Center,
                    false,
                    true,
                );

                if !it.children.is_empty() {
                    let chev_r = RectF::new(row_r.right() - 18.0, row_r.y + 9.0, 11.0, 11.0);
                    draw_glyph(c, chev_r, GlyphKind::ChevronRight, theme.text_secondary, 1.2);
                }
                y += ITEM_H_DIP;
            }
        })
        .is_ok()
}

fn ensure_class_registered() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        if let Ok(hinst) = GetModuleHandleW(None) {
            let wc = WNDCLASSEXW {
                cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(menu_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: w!("VoltiFluentMenuWindow"),
                ..Default::default()
            };
            RegisterClassExW(&wc);
        }
    });
}

unsafe extern "system" fn menu_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = unsafe {
            &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW)
        };
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        }
        return LRESULT(0);
    }

    let bptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut LevelBinding };
    let Some(binding) = (unsafe { bptr.as_ref() }) else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    let Some(stack) = (unsafe { binding.stack.as_mut() }) else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    let level_idx = binding.level;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEACTIVATE => {
            if level_idx > 0 {
                LRESULT(MA_NOACTIVATE as isize)
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let cfg = stack.cfg.clone();
            if let Some(lvl) = stack.levels.get_mut(level_idx) {
                paint_level(&cfg, lvl, Some(hdc));
            }
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if ((wparam.0 & 0xFFFF) as u32) == WA_INACTIVE {
                let other = HWND(lparam.0 as *mut _);
                if !stack.owns_hwnd(other) {
                    stack.close_all();
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(lvl) = stack.levels.get_mut(level_idx) {
                if !lvl.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    lvl.tracking_mouse = true;
                }
                let y_px = ((lparam.0 as u32 >> 16) & 0xFFFF) as i16 as f32;
                let y_dip = y_px / dpi_scale(lvl.dpi);
                let hit = item_idx_at_dip_y(&lvl.items, y_dip);
                stack.on_hover_item(level_idx, hit);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(lvl) = stack.levels.get_mut(level_idx) {
                lvl.tracking_mouse = false;
                if lvl.open_child_idx.is_none() && lvl.hovered_idx.take().is_some() {
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Some(lvl) = stack.levels.get(level_idx) {
                let y_px = ((lparam.0 as u32 >> 16) & 0xFFFF) as i16 as f32;
                let y_dip = y_px / dpi_scale(lvl.dpi);
                if let Some(idx) = item_idx_at_dip_y(&lvl.items, y_dip) {
                    stack.activate_item(level_idx, idx);
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                stack.close_all();
            } else if vk == VK_LEFT.0 && level_idx > 0 {
                stack.close_from_level(level_idx);
            } else if vk == VK_RIGHT.0 {
                if let Some(idx) = stack.levels[level_idx].hovered_idx {
                    stack.on_hover_item(level_idx, Some(idx));
                }
            } else if vk == VK_DOWN.0 || vk == VK_UP.0 {
                let down = vk == VK_DOWN.0;
                let lvl = &mut stack.levels[level_idx];
                let n = lvl.items.len();
                if n > 0 {
                    let mut cur = lvl.hovered_idx.unwrap_or(if down { n - 1 } else { 0 });
                    for _ in 0..n {
                        cur = if down { (cur + 1) % n } else { (cur + n - 1) % n };
                        if !lvl.items[cur].is_sep {
                            stack.on_hover_item(level_idx, Some(cur));
                            break;
                        }
                    }
                }
            } else if (vk == VK_RETURN.0 || vk == VK_SPACE.0)
                && let Some(idx) = stack.levels[level_idx].hovered_idx
            {
                stack.activate_item(level_idx, idx);
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
