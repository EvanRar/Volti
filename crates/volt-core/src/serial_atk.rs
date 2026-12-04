//! ATK N9 Pro (`373B:11CB`/`11CA`) & N9 Ultra (`373B:1204`/`1203`) virtual COM port battery reader
//! ported from Wireless-Device-Battery-Monitor-CN (`atk_serial.cpp`).

use crate::frame::RawReading;
use std::time::{Duration, Instant};
use volt_model::{ConnectionKind, DeviceKind, PowerState};
use windows::Win32::Devices::Communication::{
    COMMTIMEOUTS, DCB, GetCommState, NOPARITY, ONESTOPBIT, PURGE_RXCLEAR, PURGE_TXCLEAR,
    PurgeComm, SetCommState, SetCommTimeouts,
};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DICS_FLAG_GLOBAL, DIGCF_PRESENT, DIREG_DEV, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList,
    SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW, SetupDiOpenDevRegKey,
};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_MODE, OPEN_EXISTING, ReadFile, WriteFile,
};
use windows::Win32::System::Registry::{KEY_READ, REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegQueryValueExW};
use windows::core::{GUID, PCWSTR, w};

const GUID_DEVCLASS_PORTS: GUID = GUID::from_u128(0x4D36E978_E325_11CE_BFC1_08002BE10318);

const ATK_SERIAL_MODELS: &[(u16, &str, bool)] = &[
    (0x11CB, "ATK N9 Pro", false),
    (0x11CA, "ATK N9 Pro", true),
    (0x1204, "ATK N9 Ultra", false),
    (0x1203, "ATK N9 Ultra", true),
];

pub fn poll_atk_serial_headsets() -> Vec<RawReading> {
    let mut out = Vec::new();
    unsafe {
        let Ok(di) = SetupDiGetClassDevsW(Some(&GUID_DEVCLASS_PORTS), PCWSTR::null(), None, DIGCF_PRESENT) else {
            return out;
        };
        if di.is_invalid() {
            return out;
        }

        let mut idx = 0u32;
        loop {
            let mut dd = SP_DEVINFO_DATA {
                cbSize: core::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInfo(di, idx, &mut dd).is_err() {
                break;
            }
            idx += 1;

            let mut inst_buf = [0u16; 256];
            if SetupDiGetDeviceInstanceIdW(di, &dd, Some(&mut inst_buf), None).is_err() {
                continue;
            }
            let len = inst_buf.iter().position(|&c| c == 0).unwrap_or(inst_buf.len());
            let inst_upper = String::from_utf16_lossy(&inst_buf[..len]).to_ascii_uppercase();

            let matched = ATK_SERIAL_MODELS.iter().find(|&&(pid, _, _)| {
                let pat = format!("VID_373B&PID_{pid:04X}");
                inst_upper.contains(&pat)
            });
            let Some(&(pid, model_name, wired)) = matched else {
                continue;
            };

            let Ok(hkey) = SetupDiOpenDevRegKey(di, &dd, DICS_FLAG_GLOBAL.0, 0, DIREG_DEV, KEY_READ.0) else {
                continue;
            };
            if hkey.is_invalid() {
                continue;
            }

            let mut port_buf = [0u16; 32];
            let mut sz = (port_buf.len() * 2 - 2) as u32;
            let mut rtype = REG_VALUE_TYPE::default();
            let got_port = RegQueryValueExW(
                hkey,
                w!("PortName"),
                None,
                Some(&mut rtype),
                Some(port_buf.as_mut_ptr() as *mut u8),
                Some(&mut sz),
            )
            .is_ok()
                && rtype == REG_SZ;
            let _ = RegCloseKey(hkey);
            if !got_port {
                continue;
            }

            let plen = port_buf.iter().position(|&c| c == 0).unwrap_or(0);
            if plen == 0 {
                continue;
            }
            let port_name = String::from_utf16_lossy(&port_buf[..plen]);
            if let Some(r) = query_atk_serial_port(&port_name, pid, model_name, wired) {
                out.push(r);
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(di);
    }
    out
}

fn query_atk_serial_port(port: &str, pid: u16, model_name: &str, wired: bool) -> Option<RawReading> {
    let mut full: Vec<u16> = format!(r"\\.\{port}").encode_utf16().collect();
    full.push(0);

    unsafe {
        let h = CreateFileW(
            PCWSTR(full.as_ptr()),
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_MODE(0),
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .unwrap_or(INVALID_HANDLE_VALUE);
        if h.is_invalid() {
            return None;
        }

        struct HandleGuard(windows::Win32::Foundation::HANDLE);
        impl Drop for HandleGuard {
            fn drop(&mut self) {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
        let guard = HandleGuard(h);

        let mut dcb = DCB {
            DCBlength: core::mem::size_of::<DCB>() as u32,
            ..Default::default()
        };
        let _ = GetCommState(guard.0, &mut dcb);
        dcb.BaudRate = 9600;
        dcb.ByteSize = 8;
        dcb.Parity = NOPARITY;
        dcb.StopBits = ONESTOPBIT;
        let to = COMMTIMEOUTS {
            ReadIntervalTimeout: 50,
            ReadTotalTimeoutMultiplier: 0,
            ReadTotalTimeoutConstant: 250,
            WriteTotalTimeoutMultiplier: 0,
            WriteTotalTimeoutConstant: 250,
        };
        if SetCommState(guard.0, &dcb).is_err() || SetCommTimeouts(guard.0, &to).is_err() {
            return None;
        }
        let _ = PurgeComm(guard.0, PURGE_RXCLEAR | PURGE_TXCLEAR);

        let send_cmd = |cmd: u8, sub: u8| -> Option<[u8; 61]> {
            let mut req = [0u8; 64];
            req[0] = 2;
            req[1] = cmd;
            req[2] = sub;
            let mut written = 0u32;
            if WriteFile(guard.0, Some(&req), Some(&mut written), None).is_err() || written != 64 {
                return None;
            }
            let deadline = Instant::now() + Duration::from_millis(650);
            let mut accum: Vec<u8> = Vec::with_capacity(128);
            let mut chunk = [0u8; 128];
            while Instant::now() < deadline {
                let mut n = 0u32;
                if ReadFile(guard.0, Some(&mut chunk), Some(&mut n), None).is_err() || n == 0 {
                    break;
                }
                accum.extend_from_slice(&chunk[..n as usize]);
                while accum.len() >= 64 {
                    if accum[1] == cmd && accum[2] == sub {
                        let mut data = [0u8; 61];
                        data.copy_from_slice(&accum[3..64]);
                        return Some(data);
                    }
                    accum.drain(..64);
                }
            }
            None
        };

        if !wired {
            let status = send_cmd(0x00, 0x04)?;
            if status[1] != 1 {
                return None;
            }
        }
        let batt = send_cmd(0x00, 0x03)?;
        let pct = batt[1] & 0x7F;
        if pct > 100 {
            return None;
        }
        let charging = (batt[1] & 0x80) != 0;

        let mut r = RawReading::new(
            DeviceKind::Headset,
            if wired {
                ConnectionKind::UsbWired
            } else {
                ConnectionKind::Dongle24G
            },
            "atk_serial",
        );
        r.vid = 0x373B;
        r.pid = pid;
        r.brand = "ATK".to_string();
        r.name = model_name.to_string();
        r.stable_id = format!("atk_serial:{model_name}");
        r.battery_percent = Some(pct);
        r.power_state = if charging {
            PowerState::Charging
        } else {
            PowerState::Discharging
        };
        Some(r)
    }
}
