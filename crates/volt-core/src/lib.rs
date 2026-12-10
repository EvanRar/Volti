//! Volti core peripheral battery monitoring engine (`GPL-3.0-or-later`).
//!
//! Combines peripheral protocol coverage from `Octans`, `Wireless-Device-Battery-Monitor-CN`,
//! GameSir G7 Pro telemetry, Windows Bluetooth/BLE, Xbox One (GIP), and Xbox 360 (XInput).

pub mod battery;
pub mod bluetooth;
pub mod config;
pub mod engine;
pub mod frame;
pub mod gamepad_os;
pub mod hid;
pub mod hidpp;
pub mod notifications;
pub mod passive_hid;
pub mod protocols;
pub mod scheduler;
pub mod serial_atk;
pub mod updater;
pub mod user_rules;

pub mod device {
    //! Legacy type alias kept for early workspace callers.
    pub type Snapshot = volt_model::DeviceSnapshot;
}

pub use config::{AppConfig, DevicePrefs, default_config_path, default_rules_path};
pub use engine::{PollResult, VoltEngine, format_refresh_label};
pub use notifications::{NotificationEngine, NotificationEvent, NotificationKind, detect_smart_dnd};
pub use passive_hid::{PassiveBatteryUpdate, PassiveHidWatcher, PassiveProto, PassiveTarget};
pub use scheduler::AdaptiveScheduler;
pub use updater::{
    CURRENT_VERSION, GITEE_REPO, GITHUB_REPO, UpdateCheckResult, UpdateInfo, check_for_updates,
    cleanup_old_executable, decode_update_check_result, download_and_install_update,
    encode_update_check_result, spawn_exe_with_args, unix_now_secs,
};
