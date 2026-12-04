//! Zero-TX read-only overlapped HID event listener for wireless dongles that push
//! unsolicited status / cable-plug reports on their vendor HID input pipe.

use crate::frame::RawReading;
use crate::protocols::parse_mchose_by_wireless;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use volt_model::{ConnectionKind, DeviceKind, PowerState};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects,
};
use windows::core::PCWSTR;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassiveProto {
    MchoseBy20B,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassiveTarget {
    pub stable_id: String,
    pub path_wide: Vec<u16>,
    pub input_len: usize,
    pub proto: PassiveProto,
    pub initial_pct: Option<u8>,
    pub initial_power: PowerState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassiveBatteryUpdate {
    pub stable_id: String,
    pub battery_percent: Option<u8>,
    pub power_state: PowerState,
}

#[derive(Clone, Copy)]
struct SendHandle(HANDLE);
unsafe impl Send for SendHandle {}
unsafe impl Sync for SendHandle {}

struct ListenerEntry {
    stable_id: String,
    path_wide: Vec<u16>,
    stop_event: HANDLE,
    thread: Option<JoinHandle<()>>,
}

pub struct PassiveHidWatcher {
    wake_event: SendHandle,
    updates: Arc<Mutex<VecDeque<PassiveBatteryUpdate>>>,
    entries: Vec<ListenerEntry>,
}

impl PassiveHidWatcher {
    pub fn new(wake_event_raw: isize) -> Self {
        Self {
            wake_event: SendHandle(HANDLE(wake_event_raw as *mut core::ffi::c_void)),
            updates: Arc::new(Mutex::new(VecDeque::new())),
            entries: Vec::new(),
        }
    }

    pub fn sync_targets(&mut self, targets: &[PassiveTarget]) {
        // Stop entries that disappeared, changed interface path, or exited on unplug error.
        let mut kept = Vec::with_capacity(self.entries.len());
        for mut entry in self.entries.drain(..) {
            let still_wanted = targets
                .iter()
                .any(|t| t.stable_id == entry.stable_id && t.path_wide == entry.path_wide);
            let still_alive = !entry.thread.as_ref().is_some_and(|th| th.is_finished());
            if still_wanted && still_alive {
                kept.push(entry);
            } else {
                stop_and_join(&mut entry);
            }
        }
        self.entries = kept;

        for target in targets {
            let already_active = self
                .entries
                .iter()
                .any(|e| e.stable_id == target.stable_id && e.path_wide == target.path_wide);
            if already_active || target.path_wide.is_empty() || target.input_len == 0 {
                continue;
            }
            let Ok(stop_event) = (unsafe { CreateEventW(None, true, false, PCWSTR::null()) })
            else {
                continue;
            };
            if stop_event.is_invalid() {
                continue;
            }

            let target_clone = target.clone();
            let stop_send = SendHandle(stop_event);
            let wake_send = self.wake_event;
            let updates_arc = Arc::clone(&self.updates);
            let thread = std::thread::spawn(move || {
                run_listener(target_clone, stop_send, wake_send, updates_arc);
            });
            self.entries.push(ListenerEntry {
                stable_id: target.stable_id.clone(),
                path_wide: target.path_wide.clone(),
                stop_event,
                thread: Some(thread),
            });
        }
    }

    pub fn drain_updates(&self) -> Vec<PassiveBatteryUpdate> {
        let mut g = self.updates.lock().unwrap();
        g.drain(..).collect()
    }
}

impl Drop for PassiveHidWatcher {
    fn drop(&mut self) {
        for mut entry in self.entries.drain(..) {
            stop_and_join(&mut entry);
        }
    }
}

fn stop_and_join(entry: &mut ListenerEntry) {
    if !entry.stop_event.is_invalid() {
        unsafe {
            let _ = SetEvent(entry.stop_event);
        }
    }
    if let Some(th) = entry.thread.take() {
        let _ = th.join();
    }
    if !entry.stop_event.is_invalid() {
        unsafe {
            let _ = CloseHandle(entry.stop_event);
        }
        entry.stop_event = HANDLE::default();
    }
}

fn run_listener(
    target: PassiveTarget,
    stop_event: SendHandle,
    wake_event: SendHandle,
    updates: Arc<Mutex<VecDeque<PassiveBatteryUpdate>>>,
) {
    let handle = unsafe {
        CreateFileW(
            PCWSTR(target.path_wide.as_ptr()),
            GENERIC_READ.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            None,
        )
        .unwrap_or(INVALID_HANDLE_VALUE)
    };
    if handle.is_invalid() {
        return;
    }

    let Ok(io_event) = (unsafe { CreateEventW(None, true, false, PCWSTR::null()) }) else {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return;
    };
    if io_event.is_invalid() {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return;
    }

    let read_len = target.input_len.clamp(20, 260);
    let mut buf = vec![0u8; read_len];
    let mut last_state = (target.initial_pct, target.initial_power);
    let mut scratch = RawReading::new(
        DeviceKind::Keyboard,
        ConnectionKind::Dongle24G,
        "passive_hid",
    );

    loop {
        unsafe {
            let _ = ResetEvent(io_event);
        }
        let mut ov = OVERLAPPED {
            hEvent: io_event,
            ..Default::default()
        };
        let mut bytes_read = 0u32;
        let read_res = unsafe {
            ReadFile(
                handle,
                Some(&mut buf[..read_len]),
                Some(&mut bytes_read),
                Some(&mut ov),
            )
        };
        if read_res.is_err() {
            if unsafe { GetLastError() } != ERROR_IO_PENDING {
                break;
            }
            let wait_handles = [io_event, stop_event.0];
            let wr = unsafe { WaitForMultipleObjects(&wait_handles, false, INFINITE) };
            if wr == WAIT_OBJECT_0 {
                if unsafe { GetOverlappedResult(handle, &ov, &mut bytes_read, false) }.is_err() {
                    break;
                }
            } else {
                unsafe {
                    let _ = CancelIoEx(handle, Some(&ov));
                    let _ = GetOverlappedResult(handle, &ov, &mut bytes_read, true);
                }
                break;
            }
        }

        let n = bytes_read as usize;
        if n == 0 {
            continue;
        }
        let parsed = match target.proto {
            PassiveProto::MchoseBy20B => parse_mchose_by_wireless(&buf[..n], &mut scratch),
        };
        if !parsed {
            continue;
        }
        let next_state = (scratch.battery_percent, scratch.power_state);
        if next_state != last_state {
            last_state = next_state;
            if let Ok(mut g) = updates.lock() {
                g.push_back(PassiveBatteryUpdate {
                    stable_id: target.stable_id.clone(),
                    battery_percent: scratch.battery_percent,
                    power_state: scratch.power_state,
                });
            }
            if !wake_event.0.is_invalid() {
                unsafe {
                    let _ = SetEvent(wake_event.0);
                }
            }
        }
    }

    unsafe {
        let _ = CloseHandle(io_event);
        let _ = CloseHandle(handle);
    }
}
