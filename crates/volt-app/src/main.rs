#![windows_subsystem = "windows"]

//! Volti formal Windows 11 peripheral battery monitor (`GPL-3.0-or-later`).
//! Strictly excludes `volt-gallery` and minimizes idle footprint via:
//! - Software Direct2D (`ID2D1DCRenderTarget`) with zero D3D11/DXGI GPU driver overhead
//! - Win11 Transient Acrylic flyout & Fluent Acrylic context menu + layered transparent taskbar bar
//! - Lazy `FlyoutWindow` DIB allocation dropped 1.2s after hide + `K32EmptyWorkingSet`
//! - Non-input windows detached from IME (`ImmAssociateContext`) & zero static network/CRT deps
//! - Dedicated MTA worker sleeping on `WaitForSingleObject(wake_event, adaptive_wait_ms)` (0% idle CPU)
//! - Zero-open `CfgMgr32` hotplug diffing + OS `WM_DEVICECHANGE` / display power events.

mod flyout;
mod menu;
mod taskbar_bar;
mod tray;
mod widget;

use flyout::{
    FEVT_APPLY_UPDATE, FEVT_CHECK_UPDATES, FEVT_CONFIG_CHANGED, FEVT_EXPORT_PROBE,
    FEVT_REFRESH_NOW, FEVT_SKIP_UPDATE, FlyoutWindow, WM_VOLT_FLYOUT_EVENT,
};
use menu::{
    FluentMenuWindow, MCMD_CHECK_UPDATES, MCMD_EXIT, MCMD_MENU_CLOSED, MCMD_OPEN_FLYOUT,
    MCMD_OPEN_SETTINGS, MCMD_REFRESH, MCMD_SET_BACKDROP, MCMD_SET_BAR_STYLE, MCMD_SET_FLYOUT_MODE,
    MCMD_SET_THEME, MCMD_SET_TRAY_STYLE, MCMD_SET_WIDGET_STYLE, MCMD_TOGGLE_AUTOSTART,
    MCMD_TOGGLE_BAR, MCMD_TOGGLE_MULTI_TRAY, MCMD_TOGGLE_WIDGET, WM_VOLT_MENU_CMD,
};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use taskbar_bar::{
    BCMD_HOVER_TIP_SHOW, BCMD_SHOW_MENU, BCMD_TOGGLE_FLYOUT, BCMD_TRIM_WS, TASKBAR_BAR_STYLES,
    TaskbarBarWindow, WM_VOLT_BAR_CMD,
};
use tray::{TrayController, WM_VOLT_TRAY, decode_tray_notify_msg, smoke_render_tray_hicon};
use volt_core::config::{app_data_dir, set_autostart};
use volt_core::{
    AdaptiveScheduler, AppConfig, CURRENT_VERSION, NotificationEngine, NotificationEvent,
    NotificationKind, PassiveHidWatcher, UpdateCheckResult, UpdateInfo, VoltEngine,
    check_for_updates, cleanup_old_executable, decode_update_check_result, detect_smart_dnd,
    download_and_install_update, encode_update_check_result, format_refresh_label,
    spawn_exe_with_args, unix_now_secs,
};
use volt_model::{
    BackdropMode, DeviceSnapshot, DndState, FlyoutMode, Locale, PowerState, RefreshPolicy,
    ThemeMode, TrayIconStyle,
};
use widget::{
    DESKTOP_WIDGET_STYLES, WCMD_OPEN_FLYOUT, WCMD_POS_CHANGED, WCMD_SHOW_MENU, WCMD_TRIM_WS,
    WM_VOLT_WIDGET_CMD, WidgetWindow,
};
use windows::Win32::Devices::HumanInterfaceDevice::HidD_GetHidGuid;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HMODULE, HWND, LPARAM, LRESULT,
    POINT, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    HPOWERNOTIFY, POWERBROADCAST_SETTING, RegisterPowerSettingNotification,
    UnregisterPowerSettingNotification,
};
use windows::Win32::System::ProcessStatus::{
    K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcess, SetEvent, WaitForSingleObject,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::Ime::{HIMC, ImmAssociateContext};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::Shell::NIN_SELECT;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DBT_DEVICEARRIVAL, DBT_DEVICEREMOVECOMPLETE, DBT_DEVTYP_DEVICEINTERFACE,
    DEV_BROADCAST_DEVICEINTERFACE_W, DEV_BROADCAST_HDR, DEVICE_NOTIFY_WINDOW_HANDLE,
    DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW,
    GetWindowLongPtrW, GWLP_USERDATA, HDEVNOTIFY, KillTimer, LoadIconW, MSG, PBT_APMRESUMEAUTOMATIC,
    PBT_POWERSETTINGCHANGE, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterDeviceNotificationW, RegisterWindowMessageW, SetTimer, SetWindowLongPtrW,
    TranslateMessage, UnregisterDeviceNotification, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP,
    WM_CONTEXTMENU, WM_CREATE, WM_DESTROY, WM_DEVICECHANGE, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_LBUTTONUP, WM_POWERBROADCAST, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW,
};
use windows::core::{GUID, PCWSTR, w};

const WM_VOLT_SNAPSHOT_READY: u32 = WM_APP + 2;
const WM_VOLT_UPDATE_RESULT: u32 = WM_APP + 3;
const WM_VOLT_FOREGROUND_CHANGED: u32 = WM_APP + 4;
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;
const TIMER_DEBOUNCE_HOTPLUG: usize = 10;
const TIMER_DEBOUNCE_RESUME: usize = 11;
const TIMER_AUTO_UPDATE: usize = 12;
const TIMER_DEBOUNCE_HOTPLUG_FOLLOWUP: usize = 13;
const TIMER_IDLE_WATCH: usize = 14;
const TIMER_WAKE_FROM_IDLE: usize = 15;
const USER_IDLE_THRESHOLD_MS: u32 = 90_000;
const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;
const DBT_DEVNODES_CHANGED: u32 = 0x0007;
const GUID_CONSOLE_DISPLAY_STATE: GUID = GUID::from_u128(0x6FE69556_704A_47A0_8F24_C28D936FDA47);
const GUID_DEVINTERFACE_USB_DEVICE: GUID = GUID::from_u128(0xA5DCBF10_6530_11D2_901F_00C04FB951ED);
const GUID_DEVINTERFACE_BLUETOOTH_DEVICE: GUID =
    GUID::from_u128(0x00F40965_E89D_4487_9890_87C3ABB211F4);
const NIN_KEYSELECT: u32 = NIN_SELECT + 1;
const NIN_BALLOONUSERCLICK: u32 = 0x0405;

type HWINEVENTHOOK = *mut core::ffi::c_void;
type WinEventProc = unsafe extern "system" fn(
    hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    id_event_thread: u32,
    dwms_event_time: u32,
);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetTickCount() -> u32;
    fn GetStdHandle(n_std_handle: u32) -> HANDLE;
    fn WriteFile(
        h_file: HANDLE,
        lp_buffer: *const u8,
        n_number_of_bytes_to_write: u32,
        lp_number_of_bytes_written: *mut u32,
        lp_overlapped: *mut core::ffi::c_void,
    ) -> i32;
}

fn write_stdout_bytes(mut bytes: &[u8]) {
    const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;
    let h = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if h.is_invalid() {
        return;
    }
    while !bytes.is_empty() {
        let chunk = bytes.len().min(u32::MAX as usize) as u32;
        let mut written: u32 = 0;
        let ok = unsafe { WriteFile(h, bytes.as_ptr(), chunk, &mut written, core::ptr::null_mut()) };
        if ok == 0 || written == 0 {
            break;
        }
        bytes = &bytes[written as usize..];
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWinEventHook(
        event_min: u32,
        event_max: u32,
        hmod_win_event_proc: HMODULE,
        pfn_win_event_proc: WinEventProc,
        id_process: u32,
        id_thread: u32,
        dw_flags: u32,
    ) -> HWINEVENTHOOK;
    fn UnhookWinEvent(h_win_event_hook: HWINEVENTHOOK) -> i32;
}

static FOREGROUND_NOTIFY_HOST: AtomicIsize = AtomicIsize::new(0);
static FOREGROUND_NOTIFY_PENDING: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn win_event_foreground_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    let raw_host = FOREGROUND_NOTIFY_HOST.load(Ordering::Acquire);
    if raw_host == 0 {
        return;
    }
    if !FOREGROUND_NOTIFY_PENDING.swap(true, Ordering::AcqRel) {
        let host = HWND(raw_host as *mut core::ffi::c_void);
        unsafe {
            let _ = PostMessageW(Some(host), WM_VOLT_FOREGROUND_CHANGED, WPARAM(0), LPARAM(0));
        }
    }
}

fn user_idle_ms() -> u32 {
    let mut lii = LASTINPUTINFO {
        cbSize: core::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if unsafe { GetLastInputInfo(&mut lii) }.as_bool() {
        let now = unsafe { GetTickCount() };
        now.wrapping_sub(lii.dwTime)
    } else {
        0
    }
}

enum UpdateOutcome {
    Checked { quiet: bool, result: UpdateCheckResult },
    Installed(Result<(), String>),
}

fn join2(a: &str, b: &str) -> String {
    let mut s = String::with_capacity(a.len() + b.len());
    s.push_str(a);
    s.push_str(b);
    s
}

fn join3(a: &str, b: &str, c: &str) -> String {
    let mut s = String::with_capacity(a.len() + b.len() + c.len());
    s.push_str(a);
    s.push_str(b);
    s.push_str(c);
    s
}

pub fn disable_window_ime(hwnd: HWND) {
    if !hwnd.is_invalid() {
        unsafe {
            let _ = ImmAssociateContext(hwnd, HIMC::default());
        }
    }
}

struct SharedState {
    cfg: AppConfig,
    force_rescan: bool,
    manual_refresh: bool,
    config_dirty: bool,
    display_is_off: bool,
    user_is_idle: bool,
    latest_devices: Vec<DeviceSnapshot>,
    latest_dnd: DndState,
    latest_drain_rates: HashMap<String, u32>,
    latest_endurance_anchors: HashMap<String, (u64, u8, u64)>,
    pending_notifications: VecDeque<NotificationEvent>,
}

struct SendHandle(HANDLE);
unsafe impl Send for SendHandle {}
unsafe impl Sync for SendHandle {}

struct SendHwnd(HWND);
unsafe impl Send for SendHwnd {}
unsafe impl Sync for SendHwnd {}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(worker_idx) = args.iter().position(|a| a == "--update-check-worker") {
        let res = check_for_updates(CURRENT_VERSION);
        let payload = encode_update_check_result(&res);
        if let Some(path) = args.get(worker_idx + 1).filter(|p| !p.starts_with("--")) {
            let _ = std::fs::write(path, payload.as_bytes());
        } else {
            write_stdout_bytes(payload.as_bytes());
        }
        return;
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let is_updated_relaunch = args.iter().any(|a| a == "--updated");
    if is_updated_relaunch {
        cleanup_old_executable(true);
    }

    if args.iter().any(|a| a == "--probe") {
        run_probe_cli();
        return;
    }
    if args.iter().any(|a| a == "--smoke-test") {
        let code = run_smoke_test();
        std::process::exit(code);
    }
    let show_on_launch = args.iter().any(|a| a == "--show");

    let show_msg_id = unsafe { RegisterWindowMessageW(w!("VoltiShowFlyoutMsg")) };
    let mut mutex = unsafe { CreateMutexW(None, true, w!("Local\\VoltiBatteryMonitorSingleInstance")) };
    if is_updated_relaunch && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        for _ in 0..40 {
            if let Ok(m) = mutex
                && !m.is_invalid()
            {
                unsafe {
                    let _ = CloseHandle(m);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            mutex = unsafe {
                CreateMutexW(None, true, w!("Local\\VoltiBatteryMonitorSingleInstance"))
            };
            if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
                break;
            }
        }
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if let Ok(existing) = unsafe { FindWindowW(w!("VoltiHostWindow"), PCWSTR::null()) }
            && !existing.is_invalid()
        {
            unsafe {
                let _ = PostMessageW(Some(existing), show_msg_id, WPARAM(0), LPARAM(0));
            }
        }
        if let Ok(m) = mutex
            && !m.is_invalid()
        {
            unsafe {
                let _ = CloseHandle(m);
            }
        }
        return;
    }

    run_resident_app(show_on_launch, show_msg_id);

    if let Ok(m) = mutex
        && !m.is_invalid()
    {
        unsafe {
            let _ = CloseHandle(m);
        }
    }
}

fn attach_parent_console_if_needed() {
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn run_probe_cli() {
    attach_parent_console_if_needed();
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let cfg = AppConfig::load_default();
    let mut engine = VoltEngine::new();
    let report = engine.generate_probe_report(&cfg);
    unsafe { CoUninitialize() };

    let out_dir = app_data_dir();
    let _ = std::fs::create_dir_all(&out_dir);
    let _ = std::fs::write(out_dir.join("probe.txt"), &report);

    write_stdout_bytes(report.as_bytes());
}

fn read_private_ws_hundredths_mb() -> u64 {
    unsafe {
        let proc_h = GetCurrentProcess();
        let mut ex2 = PROCESS_MEMORY_COUNTERS_EX2 {
            cb: core::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
            ..Default::default()
        };
        let bytes = if K32GetProcessMemoryInfo(
            proc_h,
            &mut ex2 as *mut PROCESS_MEMORY_COUNTERS_EX2 as *mut PROCESS_MEMORY_COUNTERS,
            ex2.cb,
        )
        .as_bool()
        {
            ex2.PrivateWorkingSetSize as u64
        } else {
            let mut basic = PROCESS_MEMORY_COUNTERS {
                cb: core::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                ..Default::default()
            };
            if K32GetProcessMemoryInfo(proc_h, &mut basic, basic.cb).as_bool() {
                basic.WorkingSetSize as u64
            } else {
                0
            }
        };
        (bytes.saturating_mul(100) + 524_288) / (1024 * 1024)
    }
}

fn run_smoke_test() -> i32 {
    attach_parent_console_if_needed();
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let cfg = AppConfig::load_default();
    let mut engine = VoltEngine::new();
    let res = engine.poll_once(&cfg, true);
    unsafe { CoUninitialize() };
    let tray_ok = smoke_render_tray_hicon(&res.devices, &cfg);

    let bar_ok = TaskbarBarWindow::create(HWND::default(), &cfg, &res.devices)
        .map(|mut b| b.smoke_render(&cfg, &res.devices))
        .unwrap_or(false);
    let menu_ok = FluentMenuWindow::create(HWND::default(), &cfg)
        .map(|mut m| m.smoke_paint(&cfg))
        .unwrap_or(false);
    let paint_us = match FlyoutWindow::create(HWND::default(), &cfg, &res.devices, DndState::Inactive)
    {
        Ok(mut flyout) => flyout.run_smoke_paint_cycle(),
        Err(_) => 0,
    };
    let ws100 = read_private_ws_hundredths_mb();

    let line = format!(
        "VOLTI_APP_SMOKE_OK devices={} poll_ms={} paint_us={} private_ws_mb={}.{:02} tray_ok={} bar_ok={} menu_ok={}\n",
        res.devices.len(),
        res.elapsed_ms,
        paint_us,
        ws100 / 100,
        ws100 % 100,
        tray_ok,
        bar_ok,
        menu_ok
    );
    write_stdout_bytes(line.as_bytes());

    if tray_ok && bar_ok && menu_ok && paint_us > 0 {
        0
    } else {
        1
    }
}

struct HostAppState {
    cfg: AppConfig,
    devices: Vec<DeviceSnapshot>,
    dnd_state: DndState,
    shared: Arc<Mutex<SharedState>>,
    wake_event: HANDLE,
    stop_flag: Arc<AtomicBool>,
    show_msg_id: u32,
    taskbar_created_msg: u32,
    taskbar_dpi: u32,
    tray: TrayController,
    taskbar_bar: TaskbarBarWindow,
    flyout: FlyoutWindow,
    menu: Option<FluentMenuWindow>,
    widget: Option<WidgetWindow>,
    last_tray_left_at: Option<Instant>,
    last_tray_right_at: Option<Instant>,
    hdev_notifies: Vec<HDEVNOTIFY>,
    hpower_notify: HPOWERNOTIFY,
    fg_hook: HWINEVENTHOOK,
    was_user_idle: bool,
    display_is_off: bool,
    update_busy: bool,
    auto_update_initial_done: bool,
    pending_update_balloon: bool,
    latest_update: Option<UpdateInfo>,
    last_snapshot_at: Option<Instant>,
}

fn run_resident_app(show_on_launch: bool, show_msg_id: u32) {
    let cfg = AppConfig::load_default();
    let shared = Arc::new(Mutex::new(SharedState {
        cfg: cfg.clone(),
        force_rescan: true,
        manual_refresh: true,
        config_dirty: false,
        display_is_off: false,
        user_is_idle: false,
        latest_devices: Vec::new(),
        latest_dnd: DndState::Inactive,
        latest_drain_rates: HashMap::new(),
        latest_endurance_anchors: HashMap::new(),
        pending_notifications: VecDeque::new(),
    }));
    let stop_flag = Arc::new(AtomicBool::new(false));
    let wake_event = unsafe { CreateEventW(None, false, true, PCWSTR::null()) }
        .unwrap_or(HANDLE::default());

    let hinst: HMODULE = match unsafe { GetModuleHandleW(None) } {
        Ok(h) => h,
        Err(_) => return,
    };

    unsafe {
        let app_icon = LoadIconW(Some(hinst.into()), PCWSTR(1 as *const u16)).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(host_wnd_proc),
            hInstance: hinst.into(),
            hIcon: app_icon,
            lpszClassName: w!("VoltiHostWindow"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    }

    let host_hwnd = match unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("VoltiHostWindow"),
            w!("Volti Host"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        )
    } {
        Ok(h) => h,
        Err(_) => {
            if !wake_event.is_invalid() {
                unsafe { let _ = CloseHandle(wake_event); }
            }
            return;
        }
    };

    let Ok(flyout) = FlyoutWindow::create(host_hwnd, &cfg, &[], DndState::Inactive) else {
        unsafe {
            let _ = DestroyWindow(host_hwnd);
            if !wake_event.is_invalid() {
                let _ = CloseHandle(wake_event);
            }
        }
        return;
    };
    disable_window_ime(host_hwnd);
    let Ok(taskbar_bar) = TaskbarBarWindow::create(host_hwnd, &cfg, &[]) else {
        unsafe {
            let _ = DestroyWindow(host_hwnd);
            if !wake_event.is_invalid() {
                let _ = CloseHandle(wake_event);
            }
        }
        return;
    };

    let widget = if cfg.widget_enabled {
        WidgetWindow::create(host_hwnd, &cfg, &[]).ok()
    } else {
        None
    };

    let mut tray = TrayController::new(host_hwnd);
    let taskbar_dpi = unsafe { GetDpiForSystem() }.max(96);
    tray.sync(&[], &cfg, taskbar_dpi);

    let mut hdev_notifies = Vec::with_capacity(3);
    let dev_guids = unsafe {
        [
            HidD_GetHidGuid(),
            GUID_DEVINTERFACE_USB_DEVICE,
            GUID_DEVINTERFACE_BLUETOOTH_DEVICE,
        ]
    };
    for guid in dev_guids {
        let handle = unsafe {
            let mut dbi = DEV_BROADCAST_DEVICEINTERFACE_W {
                dbcc_size: core::mem::size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32,
                dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE.0,
                dbcc_classguid: guid,
                ..Default::default()
            };
            RegisterDeviceNotificationW(
                HANDLE(host_hwnd.0),
                &mut dbi as *mut DEV_BROADCAST_DEVICEINTERFACE_W as *const _,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            )
            .unwrap_or_default()
        };
        if !handle.is_invalid() {
            hdev_notifies.push(handle);
        }
    }
    let hpower_notify = unsafe {
        RegisterPowerSettingNotification(
            HANDLE(host_hwnd.0),
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        )
        .unwrap_or_default()
    };

    let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let mut host_state = Box::new(HostAppState {
        cfg,
        devices: Vec::new(),
        dnd_state: DndState::Inactive,
        shared: Arc::clone(&shared),
        wake_event,
        stop_flag: Arc::clone(&stop_flag),
        show_msg_id,
        taskbar_created_msg,
        taskbar_dpi,
        tray,
        taskbar_bar,
        flyout,
        menu: None,
        widget,
        last_tray_left_at: None,
        last_tray_right_at: None,
        hdev_notifies,
        hpower_notify,
        fg_hook: core::ptr::null_mut(),
        was_user_idle: false,
        display_is_off: false,
        update_busy: false,
        auto_update_initial_done: false,
        pending_update_balloon: false,
        latest_update: None,
        last_snapshot_at: None,
    });

    host_state.sync_foreground_hook(host_hwnd);

    unsafe {
        SetWindowLongPtrW(host_hwnd, GWLP_USERDATA, (&*host_state) as *const HostAppState as isize);
        let _ = SetTimer(Some(host_hwnd), TIMER_IDLE_WATCH, 10_000, None);
        let _ = SetTimer(Some(host_hwnd), TIMER_AUTO_UPDATE, 90_000, None);
    }

    if show_on_launch {
        host_state
            .flyout
            .show_at_anchor(false, host_state.taskbar_bar.anchor_x_center());
    }

    let worker_shared = Arc::clone(&shared);
    let worker_stop = Arc::clone(&stop_flag);
    let worker_wake = SendHandle(wake_event);
    let worker_host = SendHwnd(host_hwnd);

    let worker = std::thread::spawn(move || {
        let worker_wake = worker_wake;
        let worker_host = worker_host;
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut engine = VoltEngine::new();
        let mut scheduler = AdaptiveScheduler::new();
        let mut notify_engine = NotificationEngine::new();
        let mut passive_watcher = PassiveHidWatcher::new(worker_wake.0.0 as isize);
        let mut wait_timed_out = true;

        while !worker_stop.load(Ordering::Acquire) {
            let passive_updates = passive_watcher.drain_updates();
            let (
                cfg_snap,
                force_rescan,
                manual_refresh,
                config_dirty,
                pause_off,
                disp_off,
                user_is_idle,
                any_charging,
            ) = {
                let mut g = worker_shared.lock().unwrap();
                let f = g.force_rescan;
                let m = g.manual_refresh;
                let cd = g.config_dirty;
                g.force_rescan = false;
                g.manual_refresh = false;
                g.config_dirty = false;
                let any_chg = g
                    .latest_devices
                    .iter()
                    .any(|d| d.power_state == PowerState::Charging);
                (
                    g.cfg.clone(),
                    f,
                    m,
                    cd,
                    g.cfg.pause_on_display_off,
                    g.display_is_off,
                    g.user_is_idle,
                    any_chg,
                )
            };

            let dnd = if cfg_snap.smart_dnd && !(pause_off && disp_off) {
                detect_smart_dnd()
            } else {
                DndState::Inactive
            };
            scheduler.set_display_policy(pause_off, disp_off);
            scheduler.set_activity_state(user_is_idle, dnd == DndState::FullscreenGame);
            let want_full_poll = force_rescan || manual_refresh || wait_timed_out;

            let poll_res_opt = if want_full_poll
                && !scheduler.is_paused()
                && (force_rescan || manual_refresh || !scheduler.should_skip_poll(any_charging))
            {
                let poll_res = engine.poll_once(&cfg_snap, force_rescan);
                passive_watcher.sync_targets(engine.passive_targets());
                Some(poll_res)
            } else if !passive_updates.is_empty() {
                engine.apply_passive_updates(&passive_updates, &cfg_snap)
            } else if config_dirty {
                Some(engine.rebuild_snapshots(&cfg_snap))
            } else {
                None
            };

            if let Some(poll_res) = poll_res_opt {
                let events = notify_engine.evaluate(
                    &poll_res.devices,
                    cfg_snap.notifications_enabled,
                    cfg_snap.smart_dnd,
                    dnd,
                );

                let policy_map: HashMap<String, RefreshPolicy> = poll_res
                    .devices
                    .iter()
                    .map(|d| (d.id.clone(), d.refresh_policy))
                    .collect();
                scheduler.update_after_poll(Instant::now(), &poll_res.devices, &policy_map);

                {
                    let rates = engine.learned_drain_rates();
                    let anchors = engine.endurance_anchors();
                    let mut g = worker_shared.lock().unwrap();
                    g.latest_devices = poll_res.devices;
                    g.latest_dnd = dnd;
                    g.latest_drain_rates = rates;
                    g.latest_endurance_anchors = anchors;
                    for ev in events {
                        g.pending_notifications.push_back(ev);
                    }
                }
                unsafe {
                    let _ = PostMessageW(
                        Some(worker_host.0),
                        WM_VOLT_SNAPSHOT_READY,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }

            let wait_ms = scheduler.next_wait_ms(Instant::now());
            wait_timed_out = if !worker_wake.0.is_invalid() {
                let wr = unsafe { WaitForSingleObject(worker_wake.0, wait_ms) };
                wr == WAIT_TIMEOUT
            } else {
                std::thread::sleep(std::time::Duration::from_millis(u64::from(wait_ms)));
                true
            };
        }
        drop(passive_watcher);
        unsafe { CoUninitialize() };
    });

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    FOREGROUND_NOTIFY_HOST.store(0, Ordering::Release);
    FOREGROUND_NOTIFY_PENDING.store(false, Ordering::Release);
    if !host_state.fg_hook.is_null() {
        unsafe {
            let _ = UnhookWinEvent(host_state.fg_hook);
        }
        host_state.fg_hook = core::ptr::null_mut();
    }

    host_state.stop_flag.store(true, Ordering::Release);
    if !wake_event.is_invalid() {
        unsafe {
            let _ = SetEvent(wake_event);
        }
    }
    let _ = worker.join();
    drop(host_state);
    if !wake_event.is_invalid() {
        unsafe {
            let _ = CloseHandle(wake_event);
        }
    }
}

impl HostAppState {
    fn sync_foreground_hook(&mut self, host_hwnd: HWND) {
        let want = self.cfg.taskbar_bar_enabled || self.cfg.widget_enabled;
        if want && self.fg_hook.is_null() {
            FOREGROUND_NOTIFY_PENDING.store(false, Ordering::Release);
            FOREGROUND_NOTIFY_HOST.store(host_hwnd.0 as isize, Ordering::Release);
            self.fg_hook = unsafe {
                SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    HMODULE::default(),
                    win_event_foreground_proc,
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
        } else if !want && !self.fg_hook.is_null() {
            FOREGROUND_NOTIFY_HOST.store(0, Ordering::Release);
            FOREGROUND_NOTIFY_PENDING.store(false, Ordering::Release);
            unsafe {
                let _ = UnhookWinEvent(self.fg_hook);
            }
            self.fg_hook = core::ptr::null_mut();
        }
    }

    fn sync_idle_timer_pause(&mut self) {
        let pause = self.was_user_idle || self.display_is_off;
        self.taskbar_bar.set_sync_paused(pause);
        if let Some(w) = &mut self.widget {
            w.set_sync_paused(pause);
        }
    }

    fn show_context_menu(&mut self, host_hwnd: HWND, pt: POINT) {
        if self.menu.is_none()
            && let Ok(m) = FluentMenuWindow::create(host_hwnd, &self.cfg)
        {
            self.menu = Some(m);
        }
        if let Some(m) = &mut self.menu {
            m.show_at(&self.cfg, pt);
        }
    }

    fn show_widget_context_menu(&mut self, host_hwnd: HWND, pt: POINT) {
        if self.menu.is_none()
            && let Ok(m) = FluentMenuWindow::create(host_hwnd, &self.cfg)
        {
            self.menu = Some(m);
        }
        if let Some(m) = &mut self.menu {
            m.show_widget_menu_at(&self.cfg, pt);
        }
    }

    fn hide_context_menu(&mut self) {
        if let Some(m) = &mut self.menu {
            m.hide();
        }
    }

    fn sync_all_views(&mut self, host_hwnd: HWND) {
        let _ = self.cfg.save_default();
        self.devices
            .retain(|d| !self.cfg.devices.get(&d.id).is_some_and(|p| p.hidden));
        for dev in &mut self.devices {
            if let Some(prefs) = self.cfg.devices.get(&dev.id) {
                if let Some(custom) = &prefs.custom_name {
                    dev.name = custom.clone();
                }
                if let Some(kind) = prefs.custom_kind {
                    dev.kind = kind;
                }
                dev.low_threshold = prefs.low_threshold;
                dev.critical_threshold = prefs.critical_threshold;
                dev.notify_on_full = prefs.notify_on_full;
                dev.show_in_widget = prefs.show_in_widget;
                dev.refresh_policy = prefs.refresh_policy;
                dev.refresh_interval_label =
                    format_refresh_label(prefs.refresh_policy, self.cfg.locale);
            }
        }
        {
            let mut g = self.shared.lock().unwrap();
            g.cfg = self.cfg.clone();
            g.config_dirty = true;
        }
        self.tray.sync(&self.devices, &self.cfg, self.taskbar_dpi);
        self.taskbar_bar.sync(&self.cfg, &self.devices);
        self.flyout.set_data(&self.cfg, &self.devices, self.dnd_state);
        if self.cfg.widget_enabled {
            match &mut self.widget {
                Some(w) => w.update(&self.cfg, &self.devices),
                None => {
                    self.widget = WidgetWindow::create(host_hwnd, &self.cfg, &self.devices).ok();
                    if let Some(w) = &mut self.widget {
                        w.set_sync_paused(self.was_user_idle || self.display_is_off);
                    }
                }
            }
        } else {
            if self.widget.take().is_some()
                && !self.flyout.is_visible()
                && !self.menu.as_ref().is_some_and(|m| m.is_visible())
            {
                unsafe {
                    let _ = K32EmptyWorkingSet(GetCurrentProcess());
                }
            }
        }
        self.sync_foreground_hook(host_hwnd);
    }

    fn trigger_rescan(&self) {
        if let Ok(mut g) = self.shared.lock() {
            g.force_rescan = true;
            g.manual_refresh = true;
        }
        if !self.wake_event.is_invalid() {
            unsafe {
                let _ = SetEvent(self.wake_event);
            }
        }
    }

    fn refresh_if_stale(&self) {
        let stale = self
            .last_snapshot_at
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(3));
        if stale {
            if let Ok(mut g) = self.shared.lock() {
                g.manual_refresh = true;
            }
            if !self.wake_event.is_invalid() {
                unsafe {
                    let _ = SetEvent(self.wake_event);
                }
            }
        }
    }

    fn start_update_check(&mut self, host_hwnd: HWND, quiet: bool) {
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        if !quiet {
            self.cfg.skipped_update_version = None;
            let zh = self.cfg.locale == Locale::ZhCn;
            self.flyout.set_update_state(
                Some(if zh { "正在检查更新..." } else { "Checking for updates..." }.to_string()),
                None,
                true,
            );
        }
        let target = SendHwnd(host_hwnd);
        std::thread::spawn(move || {
            let target = target;
            let result = match std::env::current_exe() {
                Ok(exe) => {
                    let out_dir = app_data_dir();
                    let _ = std::fs::create_dir_all(&out_dir);
                    let out_path = out_dir.join("update-check.tmp");
                    let _ = std::fs::remove_file(&out_path);
                    let arg_str = join3("--update-check-worker \"", &out_path.to_string_lossy(), "\"");
                    let res = match spawn_exe_with_args(&exe, &arg_str, Some(35_000)) {
                        Ok(0) => match std::fs::read_to_string(&out_path) {
                            Ok(txt) => decode_update_check_result(&txt).unwrap_or_else(|| {
                                UpdateCheckResult::Error(
                                    "Update worker returned unreadable result".to_string(),
                                )
                            }),
                            Err(e) => {
                                UpdateCheckResult::Error(format!("Update result read failed: {e}"))
                            }
                        },
                        Ok(code) => UpdateCheckResult::Error(format!("Update worker exited ({code})")),
                        Err(e) => UpdateCheckResult::Error(e),
                    };
                    let _ = std::fs::remove_file(&out_path);
                    res
                }
                Err(e) => UpdateCheckResult::Error(format!("current_exe failed: {e}")),
            };
            let boxed = Box::into_raw(Box::new(UpdateOutcome::Checked { quiet, result }));
            unsafe {
                let _ = PostMessageW(
                    Some(target.0),
                    WM_VOLT_UPDATE_RESULT,
                    WPARAM(0),
                    LPARAM(boxed as isize),
                );
            }
        });
    }

    fn start_update_install(&mut self, host_hwnd: HWND) {
        if self.update_busy {
            return;
        }
        let Some(info) = self.latest_update.clone() else {
            self.start_update_check(host_hwnd, false);
            return;
        };
        self.update_busy = true;
        let zh = self.cfg.locale == Locale::ZhCn;
        self.flyout.set_update_state(
            Some(if zh {
                join3("正在下载并校验 v", &info.version, "...")
            } else {
                join3("Downloading & verifying v", &info.version, "...")
            }),
            None,
            true,
        );
        let target = SendHwnd(host_hwnd);
        std::thread::spawn(move || {
            let target = target;
            let res = download_and_install_update(&info);
            let boxed = Box::into_raw(Box::new(UpdateOutcome::Installed(res)));
            unsafe {
                let _ = PostMessageW(Some(target.0), WM_VOLT_UPDATE_RESULT, WPARAM(0), LPARAM(boxed as isize));
            }
        });
    }

    fn dispatch_notifications(&mut self, events: Vec<NotificationEvent>) {
        let zh = self.cfg.locale == Locale::ZhCn;
        for ev in events {
            let (title, body) = match ev.kind {
                NotificationKind::Urgent(pct) => (
                    if zh { "Volti 紧急低电提醒" } else { "Volti Urgent Battery" },
                    if zh {
                        format!("{} 仅剩 {}%，请尽快充电", ev.device_name, pct)
                    } else {
                        format!("{} is at {}% — charge immediately", ev.device_name, pct)
                    },
                ),
                NotificationKind::Critical(pct) => (
                    if zh { "Volti 严重低电提醒" } else { "Volti Critical Battery" },
                    if zh {
                        format!("{} 电量剩 {}%", ev.device_name, pct)
                    } else {
                        format!("{} battery critical: {}%", ev.device_name, pct)
                    },
                ),
                NotificationKind::Low(pct) => (
                    if zh { "Volti 低电量提醒" } else { "Volti Low Battery" },
                    if zh {
                        format!("{} 电量已降至 {}%", ev.device_name, pct)
                    } else {
                        format!("{} battery low: {}%", ev.device_name, pct)
                    },
                ),
                NotificationKind::Full => (
                    if zh { "Volti 充电完成" } else { "Volti Battery Full" },
                    if zh {
                        format!("{} 已充满电 (100%)", ev.device_name)
                    } else {
                        format!("{} is fully charged", ev.device_name)
                    },
                ),
            };
            self.tray.show_balloon(title, &body);
        }
    }
}

unsafe extern "system" fn host_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        return LRESULT(0);
    }

    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut HostAppState };
    let Some(st) = (unsafe { ptr.as_mut() }) else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };

    if st.show_msg_id != 0 && msg == st.show_msg_id {
        st.flyout.show_at_anchor(false, st.taskbar_bar.anchor_x_center());
        return LRESULT(0);
    }
    if st.taskbar_created_msg != 0 && msg == st.taskbar_created_msg {
        st.tray
            .re_register_on_explorer_restart(&st.devices, &st.cfg, st.taskbar_dpi);
        if let Ok(rebuilt_bar) = TaskbarBarWindow::create(hwnd, &st.cfg, &st.devices) {
            st.taskbar_bar = rebuilt_bar;
            st.sync_idle_timer_pause();
        } else {
            st.taskbar_bar.sync(&st.cfg, &st.devices);
        }
        return LRESULT(0);
    }

    match msg {
        WM_VOLT_FOREGROUND_CHANGED => {
            FOREGROUND_NOTIFY_PENDING.store(false, Ordering::Release);
            st.taskbar_bar.on_foreground_changed();
            if let Some(w) = &mut st.widget {
                w.on_foreground_changed();
            }
            LRESULT(0)
        }
        WM_VOLT_SNAPSHOT_READY => {
            let (devices, dnd, rates, anchors, events) = {
                let mut g = st.shared.lock().unwrap();
                let evs: Vec<NotificationEvent> = g.pending_notifications.drain(..).collect();
                (
                    g.latest_devices.clone(),
                    g.latest_dnd,
                    g.latest_drain_rates.clone(),
                    g.latest_endurance_anchors.clone(),
                    evs,
                )
            };
            st.last_snapshot_at = Some(Instant::now());
            let mut prefs_changed = false;
            for (id, rate) in rates {
                let prefs = st.cfg.devices.entry(id).or_default();
                if prefs
                    .drain_rate_hundredths
                    .is_none_or(|old| old.abs_diff(rate) >= 5)
                {
                    prefs.drain_rate_hundredths = Some(rate);
                    prefs_changed = true;
                }
            }
            for (id, (ts, pct, active_secs)) in anchors {
                let prefs = st.cfg.devices.entry(id).or_default();
                let pct_changed = prefs.endurance_anchor_pct != Some(pct)
                    || prefs.endurance_anchor_ts.is_none_or(|old_ts| old_ts != ts);
                let active_jumped = active_secs
                    >= prefs.endurance_active_secs.unwrap_or(0).saturating_add(900);
                if pct_changed || active_jumped {
                    prefs.endurance_anchor_ts = Some(ts);
                    prefs.endurance_anchor_pct = Some(pct);
                    prefs.endurance_active_secs = Some(active_secs);
                    prefs_changed = true;
                }
            }
            if prefs_changed {
                let _ = st.cfg.save_default();
                if let Ok(mut g) = st.shared.lock() {
                    g.cfg = st.cfg.clone();
                }
            }
            st.devices = devices;
            st.dnd_state = dnd;
            st.tray.sync(&st.devices, &st.cfg, st.taskbar_dpi);
            st.taskbar_bar.sync(&st.cfg, &st.devices);
            st.flyout.set_data(&st.cfg, &st.devices, st.dnd_state);
            if let Some(w) = &mut st.widget {
                w.update(&st.cfg, &st.devices);
            }
            if !events.is_empty() {
                st.dispatch_notifications(events);
            }
            if st.pending_update_balloon
                && st.dnd_state == DndState::Inactive
                && st.cfg.notifications_enabled
                && let Some(ref info) = st.latest_update
            {
                st.pending_update_balloon = false;
                let zh = st.cfg.locale == Locale::ZhCn;
                let title = if zh {
                    join2("Volti 有新版本 v", &info.version)
                } else {
                    join2("Volti Update v", &info.version)
                };
                let body = if zh {
                    "点击此处查看更新内容并确认自动升级".to_string()
                } else {
                    "Click to review release notes and update".to_string()
                };
                st.tray.show_balloon(&title, &body);
            }
            if !st.flyout.is_visible() && !st.menu.as_ref().is_some_and(|m| m.is_visible()) {
                unsafe {
                    let _ = K32EmptyWorkingSet(GetCurrentProcess());
                }
            }
            LRESULT(0)
        }
        WM_VOLT_UPDATE_RESULT => {
            st.update_busy = false;
            if lparam.0 != 0 {
                let outcome = unsafe { Box::from_raw(lparam.0 as *mut UpdateOutcome) };
                let zh = st.cfg.locale == Locale::ZhCn;
                match *outcome {
                    UpdateOutcome::Checked { quiet, result } => match result {
                        UpdateCheckResult::UpToDate { latest, .. } => {
                            st.cfg.last_update_check_unix = unix_now_secs();
                            let _ = st.cfg.save_default();
                            if let Ok(mut g) = st.shared.lock() {
                                g.cfg = st.cfg.clone();
                            }
                            if !quiet {
                                let msg = if zh {
                                    join3("当前已为最新版 (v", &latest, ")")
                                } else {
                                    join3("Up to date (v", &latest, ")")
                                };
                                st.flyout.set_update_state(Some(msg), None, false);
                            } else {
                                st.flyout.set_update_state(None, None, false);
                            }
                        }
                        UpdateCheckResult::Available(info) => {
                            let ver = info.version.clone();
                            st.cfg.last_update_check_unix = unix_now_secs();
                            let _ = st.cfg.save_default();
                            if let Ok(mut g) = st.shared.lock() {
                                g.cfg = st.cfg.clone();
                            }
                            st.latest_update = Some(info.clone());
                            let is_skipped = quiet
                                && st.cfg.skipped_update_version.as_deref() == Some(ver.as_str());
                            let msg = if quiet {
                                None
                            } else if zh {
                                Some(join3("发现新版本 v", &ver, "，点击按钮即可升级"))
                            } else {
                                Some(join3("Update v", &ver, " ready to install"))
                            };
                            st.flyout.set_update_state(msg, Some(info), false);
                            st.flyout.set_update_banner_dismissed(is_skipped);
                            if !is_skipped && quiet && st.cfg.notifications_enabled {
                                if st.dnd_state == DndState::Inactive {
                                    let title = if zh {
                                        join2("Volti 有新版本 v", &ver)
                                    } else {
                                        join2("Volti Update v", &ver)
                                    };
                                    let body = if zh {
                                        "点击查看更新内容并确认自动升级"
                                    } else {
                                        "Click to review release notes and update"
                                    };
                                    st.tray.show_balloon(&title, body);
                                } else {
                                    st.pending_update_balloon = true;
                                }
                            }
                        }
                        UpdateCheckResult::Error(err) => {
                            if !quiet {
                                let msg = if zh {
                                    join2("检查更新失败: ", &err)
                                } else {
                                    join2("Update check failed: ", &err)
                                };
                                st.flyout.set_update_state(Some(msg), None, false);
                            } else {
                                st.flyout.set_update_state(None, None, false);
                            }
                        }
                    },
                    UpdateOutcome::Installed(res) => match res {
                        Ok(()) => {
                            st.tray.remove();
                            unsafe {
                                let _ = DestroyWindow(hwnd);
                            }
                        }
                        Err(err) => {
                            let msg = if zh {
                                join2("升级失败: ", &err)
                            } else {
                                join2("Update failed: ", &err)
                            };
                            st.flyout.set_update_state(Some(msg), None, false);
                        }
                    },
                }
            }
            if !st.flyout.is_visible() && !st.menu.as_ref().is_some_and(|m| m.is_visible()) {
                unsafe {
                    let _ = K32EmptyWorkingSet(GetCurrentProcess());
                }
            }
            LRESULT(0)
        }
        WM_VOLT_TRAY => {
            let ev = decode_tray_notify_msg(lparam, wparam);
            if ev == WM_LBUTTONUP || ev == NIN_SELECT || ev == NIN_KEYSELECT {
                // NOTIFYICON_VERSION_4 dispatches both WM_LBUTTONUP and NIN_SELECT for one click;
                // debounce 220ms so a single click never toggles open -> immediately closed.
                let allow = st
                    .last_tray_left_at
                    .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(220));
                if allow {
                    st.last_tray_left_at = Some(Instant::now());
                    st.taskbar_bar.hide_hover_tip();
                    st.hide_context_menu();
                    let mut pt = POINT::default();
                    unsafe {
                        let _ = GetCursorPos(&mut pt);
                    }
                    let anchor_x = st.taskbar_bar.anchor_x_center().or((pt.x > 0).then_some(pt.x));
                    st.refresh_if_stale();
                    st.flyout.toggle_at_anchor(anchor_x);
                }
            } else if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                let allow = st
                    .last_tray_right_at
                    .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(220));
                if allow {
                    st.last_tray_right_at = Some(Instant::now());
                    st.taskbar_bar.hide_hover_tip();
                    st.flyout.hide();
                    let mut pt = POINT::default();
                    unsafe {
                        let _ = GetCursorPos(&mut pt);
                    }
                    st.show_context_menu(hwnd, pt);
                }
            } else if ev == NIN_BALLOONUSERCLICK && st.latest_update.is_some() {
                st.flyout.set_update_banner_dismissed(false);
                st.taskbar_bar.hide_hover_tip();
                st.hide_context_menu();
                st.flyout
                    .show_at_anchor(false, st.taskbar_bar.anchor_x_center());
            }
            LRESULT(0)
        }
        WM_VOLT_BAR_CMD => {
            match wparam.0 {
                BCMD_TOGGLE_FLYOUT => {
                    st.taskbar_bar.hide_hover_tip();
                    st.hide_context_menu();
                    st.refresh_if_stale();
                    let ax = lparam.0 as i32;
                    st.flyout.toggle_at_anchor((ax > 0).then_some(ax));
                }
                BCMD_SHOW_MENU => {
                    st.taskbar_bar.hide_hover_tip();
                    st.flyout.hide();
                    let raw = lparam.0 as usize;
                    let pt = POINT {
                        x: (raw & 0xFFFF) as i16 as i32,
                        y: ((raw >> 16) & 0xFFFF) as i16 as i32,
                    };
                    st.show_context_menu(hwnd, pt);
                }
                BCMD_HOVER_TIP_SHOW => {
                    if !st.flyout.is_visible()
                        && !st.menu.as_ref().is_some_and(|m| m.is_visible())
                    {
                        st.taskbar_bar.show_hover_tip();
                    }
                }
                BCMD_TRIM_WS => {
                    if !st.flyout.is_visible()
                        && !st.menu.as_ref().is_some_and(|m| m.is_visible())
                    {
                        unsafe {
                            let _ = K32EmptyWorkingSet(GetCurrentProcess());
                        }
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_VOLT_MENU_CMD => {
            match wparam.0 {
                MCMD_OPEN_FLYOUT => {
                    st.taskbar_bar.hide_hover_tip();
                    st.refresh_if_stale();
                    st.flyout.show_at_anchor(false, st.taskbar_bar.anchor_x_center());
                }
                MCMD_OPEN_SETTINGS => {
                    st.taskbar_bar.hide_hover_tip();
                    st.flyout.show_at_anchor(true, st.taskbar_bar.anchor_x_center());
                }
                MCMD_REFRESH => st.trigger_rescan(),
                MCMD_TOGGLE_BAR => {
                    st.cfg.taskbar_bar_enabled = !st.cfg.taskbar_bar_enabled;
                    st.sync_all_views(hwnd);
                }
                MCMD_TOGGLE_MULTI_TRAY => {
                    st.cfg.multi_tray_icons = !st.cfg.multi_tray_icons;
                    st.sync_all_views(hwnd);
                }
                MCMD_TOGGLE_WIDGET => {
                    st.cfg.widget_enabled = !st.cfg.widget_enabled;
                    st.sync_all_views(hwnd);
                }
                MCMD_TOGGLE_AUTOSTART => {
                    st.cfg.autostart = !st.cfg.autostart;
                    set_autostart(st.cfg.autostart);
                    st.sync_all_views(hwnd);
                }
                MCMD_CHECK_UPDATES => {
                    st.flyout.show_at_anchor(true, st.taskbar_bar.anchor_x_center());
                    st.start_update_check(hwnd, false);
                }
                MCMD_SET_BAR_STYLE => {
                    let idx = lparam.0 as usize;
                    if let Some(&style) = TASKBAR_BAR_STYLES.get(idx) {
                        st.cfg.taskbar_bar_style = style;
                        st.sync_all_views(hwnd);
                    }
                }
                MCMD_SET_TRAY_STYLE => {
                    let idx = lparam.0 as usize;
                    if let Some(&style) = TrayIconStyle::ALL.get(idx) {
                        st.cfg.tray_style = style;
                        st.sync_all_views(hwnd);
                    }
                }
                MCMD_SET_BACKDROP => {
                    st.cfg.backdrop = match lparam.0 {
                        1 => BackdropMode::Mica,
                        2 => BackdropMode::Solid,
                        _ => BackdropMode::Acrylic,
                    };
                    st.sync_all_views(hwnd);
                }
                MCMD_SET_THEME => {
                    st.cfg.theme_mode = match lparam.0 {
                        1 => ThemeMode::Dark,
                        2 => ThemeMode::Light,
                        _ => ThemeMode::System,
                    };
                    st.sync_all_views(hwnd);
                    if let Some(m) = &mut st.menu {
                        m.refresh_theme(&st.cfg);
                    }
                }
                MCMD_SET_FLYOUT_MODE => {
                    st.cfg.flyout_mode = if lparam.0 == 0 {
                        FlyoutMode::Compact
                    } else {
                        FlyoutMode::Detailed
                    };
                    st.sync_all_views(hwnd);
                }
                MCMD_SET_WIDGET_STYLE => {
                    let idx = lparam.0 as usize;
                    if let Some(&style) = DESKTOP_WIDGET_STYLES.get(idx) {
                        st.cfg.widget_style = style;
                        st.sync_all_views(hwnd);
                    }
                }
                MCMD_MENU_CLOSED => {
                    if !st.menu.as_ref().is_some_and(|m| m.is_visible()) {
                        st.menu = None;
                        if !st.flyout.is_visible() {
                            unsafe {
                                let _ = K32EmptyWorkingSet(GetCurrentProcess());
                            }
                        }
                    }
                }
                MCMD_EXIT => {
                    st.tray.remove();
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_VOLT_FLYOUT_EVENT => {
            match wparam.0 {
                FEVT_REFRESH_NOW => st.trigger_rescan(),
                FEVT_CONFIG_CHANGED => {
                    let prev_autostart = st.cfg.autostart;
                    st.cfg = st.flyout.config().clone();
                    if st.cfg.autostart != prev_autostart {
                        set_autostart(st.cfg.autostart);
                    }
                    st.sync_all_views(hwnd);
                    if !st.wake_event.is_invalid() {
                        unsafe {
                            let _ = SetEvent(st.wake_event);
                        }
                    }
                }
                FEVT_EXPORT_PROBE => {
                    let cfg_snap = st.cfg.clone();
                    let report = std::thread::spawn(move || {
                        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                        let mut engine = VoltEngine::new();
                        let out = engine.generate_probe_report(&cfg_snap);
                        unsafe { CoUninitialize() };
                        out
                    })
                    .join()
                    .unwrap_or_default();
                    let dir = app_data_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let path = dir.join("probe.txt");
                    let ok = !report.is_empty() && std::fs::write(&path, report).is_ok();
                    let msg = if st.cfg.locale == Locale::ZhCn {
                        if ok {
                            format!("已导出至 {}", path.display())
                        } else {
                            "导出失败".to_string()
                        }
                    } else if ok {
                        format!("Saved to {}", path.display())
                    } else {
                        "Export failed".to_string()
                    };
                    st.flyout.set_probe_feedback(msg);
                }
                FEVT_CHECK_UPDATES => st.start_update_check(hwnd, false),
                FEVT_APPLY_UPDATE => st.start_update_install(hwnd),
                FEVT_SKIP_UPDATE => {
                    if let Some(info) = st.latest_update.clone() {
                        st.cfg.skipped_update_version = Some(info.version);
                        st.pending_update_balloon = false;
                        st.sync_all_views(hwnd);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_VOLT_WIDGET_CMD => {
            match wparam.0 {
                WCMD_OPEN_FLYOUT => {
                    st.refresh_if_stale();
                    st.flyout.show_at_anchor(false, st.taskbar_bar.anchor_x_center());
                }
                WCMD_SHOW_MENU => {
                    st.taskbar_bar.hide_hover_tip();
                    st.flyout.hide();
                    let raw = lparam.0 as usize;
                    let pt = POINT {
                        x: (raw & 0xFFFF) as i16 as i32,
                        y: ((raw >> 16) & 0xFFFF) as i16 as i32,
                    };
                    st.show_widget_context_menu(hwnd, pt);
                }
                WCMD_POS_CHANGED => {
                    let raw = lparam.0 as usize;
                    st.cfg.widget_x = (raw & 0xFFFF) as i16 as i32;
                    st.cfg.widget_y = ((raw >> 16) & 0xFFFF) as i16 as i32;
                    let _ = st.cfg.save_default();
                }
                WCMD_TRIM_WS => {
                    if !st.flyout.is_visible() && !st.menu.as_ref().is_some_and(|m| m.is_visible())
                    {
                        unsafe {
                            let _ = K32EmptyWorkingSet(GetCurrentProcess());
                        }
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DEVICECHANGE => {
            let ev = wparam.0 as u32;
            if ev == DBT_DEVICEARRIVAL || ev == DBT_DEVICEREMOVECOMPLETE || ev == DBT_DEVNODES_CHANGED
            {
                let hdr = lparam.0 as *const DEV_BROADCAST_HDR;
                if ev == DBT_DEVNODES_CHANGED
                    || hdr.is_null()
                    || unsafe { (*hdr).dbch_devicetype } == DBT_DEVTYP_DEVICEINTERFACE
                {
                    unsafe {
                        let _ = SetTimer(Some(hwnd), TIMER_DEBOUNCE_HOTPLUG, 700, None);
                        let _ = SetTimer(Some(hwnd), TIMER_DEBOUNCE_HOTPLUG_FOLLOWUP, 2800, None);
                    }
                }
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            let ev = wparam.0 as u32;
            if ev == PBT_APMRESUMEAUTOMATIC {
                unsafe {
                    let _ = SetTimer(Some(hwnd), TIMER_DEBOUNCE_RESUME, 1500, None);
                }
            } else if ev == PBT_POWERSETTINGCHANGE && lparam.0 != 0 {
                let pbs = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
                if pbs.PowerSetting == GUID_CONSOLE_DISPLAY_STATE && pbs.DataLength >= 4 {
                    let disp_state = pbs.Data[0];
                    let off = disp_state == 0;
                    let mut woke = false;
                    let mut disp_changed = false;
                    if let Ok(mut g) = st.shared.lock() {
                        woke = g.display_is_off && !off;
                        disp_changed = st.display_is_off != off;
                        g.display_is_off = off;
                        if woke {
                            g.manual_refresh = true;
                        }
                    }
                    if disp_changed {
                        st.display_is_off = off;
                        st.sync_idle_timer_pause();
                    }
                    if woke && !st.wake_event.is_invalid() {
                        unsafe {
                            let _ = SetEvent(st.wake_event);
                        }
                    }
                }
            }
            LRESULT(1)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_DEBOUNCE_HOTPLUG
                || wparam.0 == TIMER_DEBOUNCE_RESUME
                || wparam.0 == TIMER_DEBOUNCE_HOTPLUG_FOLLOWUP
                || wparam.0 == TIMER_WAKE_FROM_IDLE
            {
                unsafe {
                    let _ = KillTimer(Some(hwnd), wparam.0);
                }
                st.trigger_rescan();
            } else if wparam.0 == TIMER_IDLE_WATCH {
                let idle_now = user_idle_ms() >= USER_IDLE_THRESHOLD_MS;
                if idle_now != st.was_user_idle {
                    st.was_user_idle = idle_now;
                    if let Ok(mut g) = st.shared.lock() {
                        g.user_is_idle = idle_now;
                    }
                    st.sync_idle_timer_pause();
                    unsafe {
                        if idle_now {
                            let _ = KillTimer(Some(hwnd), TIMER_WAKE_FROM_IDLE);
                        } else {
                            let _ = SetTimer(Some(hwnd), TIMER_WAKE_FROM_IDLE, 1500, None);
                        }
                    }
                }
            } else if wparam.0 == TIMER_AUTO_UPDATE {
                if !st.auto_update_initial_done {
                    st.auto_update_initial_done = true;
                    unsafe {
                        let _ = SetTimer(Some(hwnd), TIMER_AUTO_UPDATE, 3_600_000, None);
                    }
                }
                let interval_hours = st.cfg.update_check_interval_hours;
                if interval_hours > 0 {
                    let due = unix_now_secs().saturating_sub(st.cfg.last_update_check_unix)
                        >= u64::from(interval_hours) * 3600;
                    if due {
                        st.start_update_check(hwnd, true);
                    }
                }
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED | WM_DPICHANGED | WM_DISPLAYCHANGE => {
            if msg == WM_DPICHANGED {
                st.taskbar_dpi = ((wparam.0 & 0xFFFF) as u32).max(96);
            }
            st.tray.sync(&st.devices, &st.cfg, st.taskbar_dpi);
            st.taskbar_bar.sync(&st.cfg, &st.devices);
            st.flyout.set_data(&st.cfg, &st.devices, st.dnd_state);
            if let Some(m) = &mut st.menu {
                m.refresh_theme(&st.cfg);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            FOREGROUND_NOTIFY_HOST.store(0, Ordering::Release);
            FOREGROUND_NOTIFY_PENDING.store(false, Ordering::Release);
            if !st.fg_hook.is_null() {
                unsafe {
                    let _ = UnhookWinEvent(st.fg_hook);
                }
                st.fg_hook = core::ptr::null_mut();
            }
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_IDLE_WATCH);
                let _ = KillTimer(Some(hwnd), TIMER_WAKE_FROM_IDLE);
            }
            for h in &st.hdev_notifies {
                if !h.is_invalid() {
                    unsafe {
                        let _ = UnregisterDeviceNotification(*h);
                    }
                }
            }
            if !st.hpower_notify.is_invalid() {
                unsafe {
                    let _ = UnregisterPowerSettingNotification(st.hpower_notify);
                }
            }
            st.tray.remove();
            unsafe {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
