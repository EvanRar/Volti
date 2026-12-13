//! Windows 11 DWM backdrop (continuous Acrylic via `SetWindowCompositionAttribute`,
//! Mica Alt, and Solid), rounded corners, and dark titlebar helpers.

use std::sync::OnceLock;
use volt_model::BackdropMode;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWMSBT_NONE, DWMSBT_TABBEDWINDOW, DWMSBT_TRANSIENTWINDOW,
    DWMWA_CLOAK, DWMWA_CLOAKED, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_TRANSITIONS_FORCEDISABLED,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmExtendFrameIntoClientArea, DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::Controls::MARGINS;
use windows::core::{BOOL, s, w};

const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_DISABLED: u32 = 0;
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;
const ACCENT_FLAG_LUMINOSITY: u32 = 2;

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut core::ffi::c_void,
    cb_data: usize,
}

type SetWindowCompositionAttributeFn =
    unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;

static SWCA_FN: OnceLock<Option<SetWindowCompositionAttributeFn>> = OnceLock::new();

fn set_accent_policy(hwnd: HWND, state: u32, flags: u32, gradient_color: u32) -> bool {
    let func = *SWCA_FN.get_or_init(|| unsafe {
        let hmod = GetModuleHandleW(w!("user32.dll")).ok()?;
        let proc = GetProcAddress(hmod, s!("SetWindowCompositionAttribute"))?;
        Some(core::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            SetWindowCompositionAttributeFn,
        >(proc))
    });
    let Some(f) = func else {
        return false;
    };
    let mut policy = AccentPolicy {
        accent_state: state,
        accent_flags: flags,
        gradient_color,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttribData {
        attrib: WCA_ACCENT_POLICY,
        pv_data: (&mut policy as *mut AccentPolicy).cast(),
        cb_data: core::mem::size_of::<AccentPolicy>(),
    };
    unsafe { f(hwnd, &mut data).as_bool() }
}

/// Applies Windows 11 dark mode, rounded corners, and continuous Acrylic / Mica Alt / Solid backdrop.
pub fn apply_window_chrome(hwnd: HWND, is_dark: bool, backdrop: BackdropMode) {
    let dark_val: i32 = if is_dark { 1 } else { 0 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            core::mem::size_of::<i32>() as u32,
        );
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            core::mem::size_of_val(&corner) as u32,
        );

        let full_margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let zero_margins = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 0,
            cyBottomHeight: 0,
        };

        match backdrop {
            BackdropMode::Acrylic => {
                let _ = DwmExtendFrameIntoClientArea(hwnd, &full_margins);
                let sbt_none: DWM_SYSTEMBACKDROP_TYPE = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    &sbt_none as *const _ as *const _,
                    core::mem::size_of_val(&sbt_none) as u32,
                );
                let grad = if is_dark { 0x01_221D1C } else { 0x01_FEFCFC };
                if !set_accent_policy(
                    hwnd,
                    ACCENT_ENABLE_ACRYLICBLURBEHIND,
                    ACCENT_FLAG_LUMINOSITY,
                    grad,
                ) {
                    let sbt = DWMSBT_TRANSIENTWINDOW;
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_SYSTEMBACKDROP_TYPE,
                        &sbt as *const _ as *const _,
                        core::mem::size_of_val(&sbt) as u32,
                    );
                }
            }
            BackdropMode::Mica => {
                let _ = set_accent_policy(hwnd, ACCENT_DISABLED, 0, 0);
                let _ = DwmExtendFrameIntoClientArea(hwnd, &full_margins);
                let sbt: DWM_SYSTEMBACKDROP_TYPE = DWMSBT_TABBEDWINDOW;
                if DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    &sbt as *const _ as *const _,
                    core::mem::size_of_val(&sbt) as u32,
                )
                .is_err()
                {
                    let fb = DWMSBT_TRANSIENTWINDOW;
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_SYSTEMBACKDROP_TYPE,
                        &fb as *const _ as *const _,
                        core::mem::size_of_val(&fb) as u32,
                    );
                }
            }
            BackdropMode::Solid | BackdropMode::AlphaGrid => {
                let _ = set_accent_policy(hwnd, ACCENT_DISABLED, 0, 0);
                let _ = DwmExtendFrameIntoClientArea(hwnd, &zero_margins);
                let sbt: DWM_SYSTEMBACKDROP_TYPE = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    &sbt as *const _ as *const _,
                    core::mem::size_of_val(&sbt) as u32,
                );
            }
        }
    }
}

/// Returns `true` when DWM currently cloaks `hwnd` (e.g., hidden UWP/virtual-desktop window).
pub fn is_window_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            core::mem::size_of::<u32>() as u32,
        )
    };
    hr.is_ok() && cloaked != 0
}

/// Disables Windows show/hide DWM fade-in transitions so restored overlays appear without flashing.
pub fn disable_window_transitions(hwnd: HWND) {
    let val: i32 = 1;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            &val as *const i32 as *const _,
            core::mem::size_of::<i32>() as u32,
        );
    }
}

/// Releases Acrylic/Mica DWM backdrop state when a popup/overlay window is hidden.
pub fn clear_window_chrome(hwnd: HWND) {
    let zero_margins = MARGINS {
        cxLeftWidth: 0,
        cxRightWidth: 0,
        cyTopHeight: 0,
        cyBottomHeight: 0,
    };
    let sbt_none: DWM_SYSTEMBACKDROP_TYPE = DWMSBT_NONE;
    unsafe {
        let _ = set_accent_policy(hwnd, ACCENT_DISABLED, 0, 0);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &sbt_none as *const _ as *const _,
            core::mem::size_of_val(&sbt_none) as u32,
        );
        let _ = DwmExtendFrameIntoClientArea(hwnd, &zero_margins);
    }
}

/// Temporarily cloaks/uncloaks a window in DWM so frame painting completes before becoming visible.
pub fn set_window_cloaked(hwnd: HWND, cloaked: bool) {
    let val: i32 = if cloaked { 1 } else { 0 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            &val as *const i32 as *const _,
            core::mem::size_of::<i32>() as u32,
        );
    }
}
