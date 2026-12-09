//! Zero-open CfgMgr32 hotplug diffing, SetupAPI HID interface enumeration,
//! Overlapped HID transport, and USB-IF standard HID battery usage parser.

use volt_model::DeviceKind;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_ListW, CR_SUCCESS, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList,
    SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_BUTTON_CAPS, HIDP_CAPS, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS,
    HidD_FlushQueue, HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetFeature, HidD_GetHidGuid,
    HidD_GetInputReport, HidD_GetManufacturerString, HidD_GetPreparsedData, HidD_GetProductString,
    HidD_GetSerialNumberString, HidD_SetFeature, HidD_SetOutputReport, HidP_Feature,
    HidP_GetButtonCaps, HidP_GetCaps, HidP_GetUsageValue, HidP_GetValueCaps, HidP_Output,
    PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE,
    INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};
use windows::core::PCWSTR;

/// Tracks `CM_Get_Device_Interface_ListW` FNV-1a hash so routine polls perform zero `CreateFileW`
/// enumeration opens when no USB/Bluetooth HID device was plugged or unplugged.
#[derive(Debug, Default, Clone)]
pub struct HotplugTracker {
    initialized: bool,
    hash: u64,
    iface_count: u32,
}

impl HotplugTracker {
    pub fn check_changed(&mut self) -> bool {
        unsafe {
            let hid_guid = HidD_GetHidGuid();
            let mut buf_chars: u32 = 0;
            if CM_Get_Device_Interface_List_SizeW(
                &mut buf_chars,
                &hid_guid,
                PCWSTR::null(),
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            ) != CR_SUCCESS
                || buf_chars == 0
            {
                return true;
            }

            let mut buf = vec![0u16; buf_chars as usize];
            if CM_Get_Device_Interface_ListW(
                &hid_guid,
                PCWSTR::null(),
                &mut buf,
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            ) != CR_SUCCESS
            {
                return true;
            }

            let mut h: u64 = 14695981039346656037;
            let mut count: u32 = 0;
            let mut idx = 0usize;
            while idx < buf.len() && buf[idx] != 0 {
                let start = idx;
                while idx < buf.len() && buf[idx] != 0 {
                    let mut c = buf[idx];
                    if (b'A' as u16..=b'Z' as u16).contains(&c) {
                        c += 32;
                    }
                    h ^= (c & 0xFF) as u64;
                    h = h.wrapping_mul(1099511628211);
                    h ^= ((c >> 8) & 0xFF) as u64;
                    h = h.wrapping_mul(1099511628211);
                    idx += 1;
                }
                if idx > start {
                    h ^= 0xFF;
                    h = h.wrapping_mul(1099511628211);
                    count += 1;
                }
                idx += 1;
            }

            let changed = !self.initialized || self.hash != h || self.iface_count != count;
            self.initialized = true;
            self.hash = h;
            self.iface_count = count;
            changed
        }
    }
}

#[derive(Debug, Clone)]
pub struct HidInterfaceInfo {
    pub path_wide: Vec<u16>,
    pub path: String,
    pub group_key: String,
    pub vid: u16,
    pub pid: u16,
    pub version: u16,
    pub interface_num: i8,
    pub usage_page: u16,
    pub usage: u16,
    pub input_len: u16,
    pub output_len: u16,
    pub feature_len: u16,
    pub is_bluetooth: bool,
    pub is_system_exclusive: bool,
    pub product: String,
    pub manufacturer: String,
    pub serial: String,
}

#[inline]
pub fn is_exclusive_hid_usage(usage_page: u16, usage: u16) -> bool {
    match usage_page {
        0x0001 => matches!(usage, 0x0001 | 0x0002 | 0x0006 | 0x0007),
        0x000D => matches!(usage, 0x0001 | 0x0002 | 0x0004 | 0x0005),
        _ => false,
    }
}

fn parse_hex4_after_ci(haystack_lower: &str, needle_lower: &str) -> Option<u16> {
    let pos = haystack_lower.find(needle_lower)?;
    let rest = haystack_lower.get(pos + needle_lower.len()..pos + needle_lower.len() + 4)?;
    u16::from_str_radix(rest, 16).ok()
}

fn parse_mi_index(path_lower: &str) -> i8 {
    if let Some(pos) = path_lower.find("mi_")
        && let Some(hex2) = path_lower.get(pos + 3..pos + 5)
        && let Ok(v) = u8::from_str_radix(hex2, 16)
    {
        return v as i8;
    }
    -1
}

fn build_group_key(path_lower: &str) -> String {
    let seg = match path_lower.find('#') {
        Some(i) => {
            let after = &path_lower[i + 1..];
            match after.find('#') {
                Some(j) => &after[..j],
                None => after,
            }
        }
        None => path_lower,
    };

    let mut out = String::with_capacity(seg.len());
    for tok in seg.split('&') {
        if !tok.is_empty() && !tok.starts_with("col") && !tok.starts_with("mi_") {
            if !out.is_empty() {
                out.push('&');
            }
            out.push_str(tok);
        }
    }
    out
}

fn decode_wide_z(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

pub fn enumerate_hid_interfaces() -> Vec<HidInterfaceInfo> {
    let mut out = Vec::with_capacity(64);
    unsafe {
        let hid_guid = HidD_GetHidGuid();
        let Ok(dev_info) =
            SetupDiGetClassDevsW(Some(&hid_guid), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE)
        else {
            return out;
        };
        if dev_info.is_invalid() {
            return out;
        }

        let mut detail_buf = [0u8; 2048];
        let mut index = 0u32;
        while out.len() < 256 {
            let mut iface_data = SP_DEVICE_INTERFACE_DATA {
                cbSize: core::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInterfaces(dev_info, None, &hid_guid, index, &mut iface_data).is_err() {
                break;
            }
            index += 1;

            let mut required = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(
                dev_info,
                &iface_data,
                None,
                0,
                Some(&mut required),
                None,
            );
            if required == 0 || (required as usize) > detail_buf.len() {
                continue;
            }

            let detail_ptr = detail_buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail_ptr).cbSize = core::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(
                dev_info,
                &iface_data,
                Some(detail_ptr),
                required,
                None,
                None,
            )
            .is_err()
            {
                continue;
            }

            let path_ptr = core::ptr::addr_of!((*detail_ptr).DevicePath) as *const u16;
            let max_u16 = (detail_buf.len() - 4) / 2;
            let slice = core::slice::from_raw_parts(path_ptr, max_u16);
            let wlen = slice.iter().position(|&c| c == 0).unwrap_or(0);
            if wlen == 0 {
                continue;
            }

            let mut path_wide = Vec::with_capacity(wlen + 1);
            path_wide.extend_from_slice(&slice[..wlen]);
            path_wide.push(0);

            if let Some(info) = probe_single_interface(path_wide) {
                out.push(info);
            }
        }

        let _ = SetupDiDestroyDeviceInfoList(dev_info);
    }
    out
}

unsafe fn probe_single_interface(path_wide: Vec<u16>) -> Option<HidInterfaceInfo> {
    let path = decode_wide_z(&path_wide);
    let lower = path.to_ascii_lowercase();
    let interface_num = parse_mi_index(&lower);
    let is_bluetooth = lower.contains("bthenum")
        || lower.contains("bthledevice")
        || lower.contains("vid&0002")
        || lower.contains("vid&0001")
        || lower.contains("{00001812")
        || lower.contains("{00001124");

    let mut vid = parse_hex4_after_ci(&lower, "vid_")
        .or_else(|| parse_hex4_after_ci(&lower, "vid&0002"))
        .or_else(|| parse_hex4_after_ci(&lower, "vid&0001"))
        .or_else(|| parse_hex4_after_ci(&lower, "vid&02"))
        .or_else(|| parse_hex4_after_ci(&lower, "vid&01"))
        .unwrap_or(0);
    let mut pid = parse_hex4_after_ci(&lower, "pid_")
        .or_else(|| parse_hex4_after_ci(&lower, "pid&"))
        .unwrap_or(0);
    let group_key = build_group_key(&lower);

    let mut info = HidInterfaceInfo {
        path_wide,
        path,
        group_key,
        vid,
        pid,
        version: 0,
        interface_num,
        usage_page: 0,
        usage: 0,
        input_len: 0,
        output_len: 0,
        feature_len: 0,
        is_bluetooth,
        is_system_exclusive: false,
        product: String::new(),
        manufacturer: String::new(),
        serial: String::new(),
    };

    // Always open with dwDesiredAccess = 0 during enumeration (zero interference with sleeping mice/OS).
    let Ok(h) = (unsafe {
        CreateFileW(
            PCWSTR(info.path_wide.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }) else {
        return (info.vid != 0).then_some(info);
    };
    if h.is_invalid() {
        return (info.vid != 0).then_some(info);
    }

    let mut attrs = HIDD_ATTRIBUTES {
        Size: core::mem::size_of::<HIDD_ATTRIBUTES>() as u32,
        ..Default::default()
    };
    if unsafe { HidD_GetAttributes(h, &mut attrs) } != 0 {
        if attrs.VendorID != 0 {
            vid = attrs.VendorID;
            info.vid = vid;
        }
        if attrs.ProductID != 0 {
            pid = attrs.ProductID;
            info.pid = pid;
        }
        info.version = attrs.VersionNumber;
    }

    let mut str_buf = [0u16; 128];
    if unsafe {
        HidD_GetProductString(
            h,
            str_buf.as_mut_ptr() as *mut _,
            (str_buf.len() * 2) as u32,
        )
    } != 0
    {
        info.product = decode_wide_z(&str_buf);
    }
    str_buf.fill(0);
    if unsafe {
        HidD_GetManufacturerString(
            h,
            str_buf.as_mut_ptr() as *mut _,
            (str_buf.len() * 2) as u32,
        )
    } != 0
    {
        info.manufacturer = decode_wide_z(&str_buf);
    }
    str_buf.fill(0);
    if unsafe {
        HidD_GetSerialNumberString(
            h,
            str_buf.as_mut_ptr() as *mut _,
            (str_buf.len() * 2) as u32,
        )
    } != 0
    {
        info.serial = decode_wide_z(&str_buf);
    }

    let mut preparsed = PHIDP_PREPARSED_DATA::default();
    if unsafe { HidD_GetPreparsedData(h, &mut preparsed) } != 0 && preparsed.0 != 0 {
        let mut caps = HIDP_CAPS::default();
        if unsafe { HidP_GetCaps(preparsed, &mut caps) } == HIDP_STATUS_SUCCESS {
            info.usage_page = caps.UsagePage;
            info.usage = caps.Usage;
            info.input_len = caps.InputReportByteLength;
            info.output_len = caps.OutputReportByteLength;
            info.feature_len = caps.FeatureReportByteLength;
            info.is_system_exclusive = is_exclusive_hid_usage(caps.UsagePage, caps.Usage);
        }
        let _ = unsafe { HidD_FreePreparsedData(preparsed) };
    }

    let _ = unsafe { CloseHandle(h) };
    (info.vid != 0).then_some(info)
}

/// Infers `DeviceKind` from an interface and its composite USB/BT siblings.
pub fn infer_kind_from_group(info: &HidInterfaceInfo, all: &[HidInterfaceInfo]) -> Option<DeviceKind> {
    if info.usage_page == 0x000D {
        return Some(DeviceKind::Stylus);
    }
    if info.usage_page == 0x0001 && info.usage == 0x0005 {
        return Some(DeviceKind::Gamepad);
    }

    let mut name_mouse = false;
    let mut name_kb = false;
    let mut name_buds = false;
    let mut name_headset = false;
    let mut name_gamepad = false;
    let mut has_mouse = false;
    let mut has_kb = false;
    let mut has_gamepad = false;
    let mut has_stylus = false;
    let mut mi0_mouse = false;
    let mut mi0_kb = false;

    for cur in all {
        if !info.group_key.is_empty() && cur.group_key != info.group_key {
            continue;
        }
        if !cur.product.is_empty() {
            let low = cur.product.to_ascii_lowercase();
            if low.contains("mouse") || low.contains("mice") {
                name_mouse = true;
            }
            if low.contains("keyboard") || low.contains("gaming kb") || low.contains("keychron") {
                name_kb = true;
            }
            if low.contains("earbud") || low.contains("buds") || low.contains("tws") || low.contains("airpods") {
                name_buds = true;
            }
            if low.contains("headset") || low.contains("headphone") {
                name_headset = true;
            }
            if low.contains("gamepad") || low.contains("controller") || low.contains("joystick") {
                name_gamepad = true;
            }
        }
        if cur.usage_page == 0x000D {
            has_stylus = true;
        }
        if cur.usage_page == 0x0001 {
            match cur.usage {
                0x0002 => {
                    has_mouse = true;
                    if cur.interface_num == 0 {
                        mi0_mouse = true;
                    }
                }
                0x0006 => {
                    has_kb = true;
                    if cur.interface_num == 0 {
                        mi0_kb = true;
                    }
                }
                0x0005 => has_gamepad = true,
                _ => {}
            }
        }
    }

    if name_mouse && !name_kb {
        return Some(DeviceKind::Mouse);
    }
    if name_kb && !name_mouse {
        return Some(DeviceKind::Keyboard);
    }
    if name_buds {
        return Some(DeviceKind::Earbuds);
    }
    if name_headset {
        return Some(DeviceKind::Headset);
    }
    if name_gamepad {
        return Some(DeviceKind::Gamepad);
    }
    if has_stylus && !has_mouse && !has_kb {
        return Some(DeviceKind::Stylus);
    }
    if has_gamepad && !has_mouse && !has_kb {
        return Some(DeviceKind::Gamepad);
    }
    if has_mouse && !has_kb {
        return Some(DeviceKind::Mouse);
    }
    if has_kb && !has_mouse {
        return Some(DeviceKind::Keyboard);
    }
    if has_mouse && has_kb {
        if mi0_mouse && !mi0_kb {
            return Some(DeviceKind::Mouse);
        }
        if mi0_kb && !mi0_mouse {
            return Some(DeviceKind::Keyboard);
        }
    }
    None
}

/// Safe RAII handle for Feature / Output / Overlapped Input HID operations.
pub struct HidHandle {
    h_ctrl: HANDLE,
    h_out: HANDLE,
    h_out_event: HANDLE,
    h_read: HANDLE,
    h_read_event: HANDLE,
    preparsed: PHIDP_PREPARSED_DATA,
    pub can_write: bool,
    pub can_read: bool,
    pub input_len: usize,
    pub output_len: usize,
    pub feature_len: usize,
}

impl HidHandle {
    pub fn open(path_wide: &[u16], want_write: bool, want_read: bool) -> Option<Self> {
        unsafe {
            let mut can_write = false;
            let access = if want_write {
                GENERIC_READ.0 | GENERIC_WRITE.0
            } else {
                0
            };
            let mut h_ctrl = CreateFileW(
                PCWSTR(path_wide.as_ptr()),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
            .unwrap_or(INVALID_HANDLE_VALUE);

            if !h_ctrl.is_invalid() {
                can_write = want_write;
            } else if want_write {
                // Fallback to zero-access handle for Feature IOCTLs (e.g. Razer mice on exclusive collections).
                h_ctrl = CreateFileW(
                    PCWSTR(path_wide.as_ptr()),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAGS_AND_ATTRIBUTES(0),
                    None,
                )
                .unwrap_or(INVALID_HANDLE_VALUE);
            }

            if h_ctrl.is_invalid() {
                return None;
            }

            let mut preparsed = PHIDP_PREPARSED_DATA::default();
            let mut input_len = 0usize;
            let mut output_len = 0usize;
            let mut feature_len = 0usize;
            if HidD_GetPreparsedData(h_ctrl, &mut preparsed) != 0 && preparsed.0 != 0 {
                let mut caps = HIDP_CAPS::default();
                if HidP_GetCaps(preparsed, &mut caps) == HIDP_STATUS_SUCCESS {
                    input_len = caps.InputReportByteLength as usize;
                    output_len = caps.OutputReportByteLength as usize;
                    feature_len = caps.FeatureReportByteLength as usize;
                }
            }

            let mut h_out = INVALID_HANDLE_VALUE;
            let mut h_out_event = HANDLE::default();
            if can_write && output_len > 0 {
                if let Ok(ho) = CreateFileW(
                    PCWSTR(path_wide.as_ptr()),
                    GENERIC_WRITE.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED,
                    None,
                ) && !ho.is_invalid()
                {
                    if let Ok(ev) = CreateEventW(None, true, false, PCWSTR::null()) {
                        h_out = ho;
                        h_out_event = ev;
                    } else {
                        let _ = CloseHandle(ho);
                    }
                }
            }

            let mut h_read = INVALID_HANDLE_VALUE;
            let mut h_read_event = HANDLE::default();
            let mut can_read = false;
            if want_read && input_len > 0 {
                if let Ok(hr) = CreateFileW(
                    PCWSTR(path_wide.as_ptr()),
                    GENERIC_READ.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED,
                    None,
                ) && !hr.is_invalid()
                {
                    if let Ok(ev) = CreateEventW(None, true, false, PCWSTR::null()) {
                        h_read = hr;
                        h_read_event = ev;
                        can_read = true;
                    } else {
                        let _ = CloseHandle(hr);
                    }
                }
            }

            Some(Self {
                h_ctrl,
                h_out,
                h_out_event,
                h_read,
                h_read_event,
                preparsed,
                can_write,
                can_read,
                input_len,
                output_len,
                feature_len,
            })
        }
    }

    pub fn flush(&self) {
        if !self.h_read.is_invalid() {
            unsafe {
                let _ = HidD_FlushQueue(self.h_read);
            }
        }
    }

    pub fn drain_inputs(&self, max_packets: usize) {
        if !self.can_read || self.input_len == 0 {
            return;
        }
        let mut discard = [0u8; 512];
        for _ in 0..max_packets.min(32) {
            match self.read_input(&mut discard, 8) {
                Some(n) if n > 0 => continue,
                _ => break,
            }
        }
    }

    pub fn get_feature(&self, report_id: u8, buf: &mut [u8]) -> bool {
        if self.h_ctrl.is_invalid() || buf.is_empty() {
            return false;
        }
        buf.fill(0);
        buf[0] = report_id;
        unsafe { HidD_GetFeature(self.h_ctrl, buf.as_mut_ptr() as *mut _, buf.len() as u32) != 0 }
    }

    pub fn set_feature(&self, buf: &[u8]) -> bool {
        if self.h_ctrl.is_invalid() || buf.is_empty() || buf.len() > 1024 {
            return false;
        }
        let mut tmp = [0u8; 1024];
        tmp[..buf.len()].copy_from_slice(buf);
        unsafe { HidD_SetFeature(self.h_ctrl, tmp.as_ptr() as *const _, buf.len() as u32) != 0 }
    }

    pub fn get_input_report(&self, report_id: u8, buf: &mut [u8]) -> bool {
        if self.h_ctrl.is_invalid() || buf.is_empty() {
            return false;
        }
        buf.fill(0);
        buf[0] = report_id;
        unsafe { HidD_GetInputReport(self.h_ctrl, buf.as_mut_ptr() as *mut _, buf.len() as u32) != 0 }
    }

    fn write_overlapped(&self, buf: &[u8], timeout_ms: u32) -> bool {
        if self.h_out.is_invalid() || self.h_out_event.is_invalid() || buf.is_empty() {
            return false;
        }
        unsafe {
            let _ = ResetEvent(self.h_out_event);
            let mut ov = OVERLAPPED {
                hEvent: self.h_out_event,
                ..Default::default()
            };
            let mut written = 0u32;
            if WriteFile(self.h_out, Some(buf), Some(&mut written), Some(&mut ov)).is_ok() {
                return true;
            }
            if GetLastError() != ERROR_IO_PENDING {
                return false;
            }
            if WaitForSingleObject(self.h_out_event, timeout_ms.max(50)) == WAIT_OBJECT_0 {
                return GetOverlappedResult(self.h_out, &ov, &mut written, false).is_ok();
            }
            let _ = CancelIoEx(self.h_out, Some(&ov));
            WaitForSingleObject(self.h_out_event, 150) == WAIT_OBJECT_0
                && GetOverlappedResult(self.h_out, &ov, &mut written, false).is_ok()
                && written > 0
        }
    }

    pub fn write_output(&self, buf: &[u8]) -> bool {
        if !self.can_write || self.h_ctrl.is_invalid() || buf.is_empty() || buf.len() > 1024 {
            return false;
        }
        let mut tmp = [0u8; 1024];
        tmp[..buf.len()].copy_from_slice(buf);
        unsafe {
            HidD_SetOutputReport(self.h_ctrl, tmp.as_ptr() as *const _, buf.len() as u32) != 0
                || self.write_overlapped(&tmp[..buf.len()], 250)
        }
    }

    pub fn write_output_intr(&self, buf: &[u8]) -> bool {
        if !self.can_write || self.h_ctrl.is_invalid() || buf.is_empty() || buf.len() > 1024 {
            return false;
        }
        let mut tmp = [0u8; 1024];
        tmp[..buf.len()].copy_from_slice(buf);
        unsafe {
            self.write_overlapped(&tmp[..buf.len()], 250)
                || HidD_SetOutputReport(self.h_ctrl, tmp.as_ptr() as *const _, buf.len() as u32) != 0
        }
    }

    pub fn read_input(&self, buf: &mut [u8], timeout_ms: u32) -> Option<usize> {
        if !self.can_read || self.h_read.is_invalid() || self.h_read_event.is_invalid() || buf.is_empty() {
            return None;
        }
        let read_len = if self.input_len > 0 {
            self.input_len.min(buf.len())
        } else {
            buf.len()
        };
        unsafe {
            let _ = ResetEvent(self.h_read_event);
            let mut ov = OVERLAPPED {
                hEvent: self.h_read_event,
                ..Default::default()
            };
            let mut bytes_read = 0u32;
            if ReadFile(
                self.h_read,
                Some(&mut buf[..read_len]),
                Some(&mut bytes_read),
                Some(&mut ov),
            )
            .is_ok()
            {
                return (bytes_read > 0).then_some(bytes_read as usize);
            }
            if GetLastError() != ERROR_IO_PENDING {
                return None;
            }
            if WaitForSingleObject(self.h_read_event, timeout_ms.max(1)) == WAIT_OBJECT_0 {
                if GetOverlappedResult(self.h_read, &ov, &mut bytes_read, false).is_ok()
                    && bytes_read > 0
                {
                    return Some(bytes_read as usize);
                }
                return None;
            }
            let _ = CancelIoEx(self.h_read, Some(&ov));
            if WaitForSingleObject(self.h_read_event, 150) == WAIT_OBJECT_0
                && GetOverlappedResult(self.h_read, &ov, &mut bytes_read, false).is_ok()
                && bytes_read > 0
            {
                return Some(bytes_read as usize);
            }
            None
        }
    }

    pub fn collect_output_rids(&self) -> Vec<u8> {
        let mut rids = Vec::with_capacity(8);
        if self.preparsed.0 == 0 {
            return rids;
        }
        unsafe {
            let mut cnt = 0u16;
            let _ = HidP_GetValueCaps(HidP_Output, core::ptr::null_mut(), &mut cnt, self.preparsed);
            if cnt > 0 {
                let mut caps = vec![HIDP_VALUE_CAPS::default(); (cnt as usize).min(64)];
                let mut n = caps.len() as u16;
                if HidP_GetValueCaps(HidP_Output, caps.as_mut_ptr(), &mut n, self.preparsed)
                    == HIDP_STATUS_SUCCESS
                {
                    for c in &caps[..n as usize] {
                        if !rids.contains(&c.ReportID) {
                            rids.push(c.ReportID);
                        }
                    }
                }
            }
            let mut bcnt = 0u16;
            let _ = HidP_GetButtonCaps(HidP_Output, core::ptr::null_mut(), &mut bcnt, self.preparsed);
            if bcnt > 0 {
                let mut bcaps = vec![HIDP_BUTTON_CAPS::default(); (bcnt as usize).min(64)];
                let mut bn = bcaps.len() as u16;
                if HidP_GetButtonCaps(HidP_Output, bcaps.as_mut_ptr(), &mut bn, self.preparsed)
                    == HIDP_STATUS_SUCCESS
                {
                    for b in &bcaps[..bn as usize] {
                        if !rids.contains(&b.ReportID) {
                            rids.push(b.ReportID);
                        }
                    }
                }
            }
        }
        rids
    }

    /// Reads USB-IF standard HID Battery Strength (`0x0006:0x0020`), Digitizer Battery (`0x000D:0x003B`),
    /// or Power Device (`0x0085:0x0001/0x0065/0x0066`) Feature reports.
    pub fn read_std_battery(&self) -> Option<(u8, Option<u8>, u16, u16)> {
        if self.preparsed.0 == 0 || self.feature_len == 0 {
            return None;
        }
        unsafe {
            let mut cnt = 0u16;
            let _ = HidP_GetValueCaps(HidP_Feature, core::ptr::null_mut(), &mut cnt, self.preparsed);
            if cnt == 0 {
                return None;
            }
            let mut caps = vec![HIDP_VALUE_CAPS::default(); (cnt as usize).min(64)];
            let mut n = caps.len() as u16;
            if HidP_GetValueCaps(HidP_Feature, caps.as_mut_ptr(), &mut n, self.preparsed)
                != HIDP_STATUS_SUCCESS
            {
                return None;
            }

            let mut battery: Option<(u8, u16, u16)> = None;
            let mut signal: Option<u8> = None;
            let rlen = self.feature_len.min(512);
            let mut report = [0u8; 512];

            for c in &caps[..n as usize] {
                let (u_min, u_max) = if c.IsRange != 0 {
                    (c.Anonymous.Range.UsageMin, c.Anonymous.Range.UsageMax)
                } else {
                    (c.Anonymous.NotRange.Usage, c.Anonymous.NotRange.Usage)
                };
                for u in u_min..=u_max {
                    let is_batt = (c.UsagePage == 0x0006 && u == 0x0020)
                        || (c.UsagePage == 0x000D && u == 0x003B)
                        || (c.UsagePage == 0x0085 && matches!(u, 0x0001 | 0x0065 | 0x0066));
                    let is_sig = c.UsagePage == 0x0006 && u == 0x0029;
                    if !is_batt && !is_sig {
                        continue;
                    }
                    if !self.get_feature(c.ReportID, &mut report[..rlen]) {
                        continue;
                    }
                    let mut val = 0u32;
                    if HidP_GetUsageValue(
                        HidP_Feature,
                        c.UsagePage,
                        Some(c.LinkCollection),
                        u,
                        &mut val,
                        self.preparsed,
                        &report[..rlen],
                    ) != HIDP_STATUS_SUCCESS
                    {
                        continue;
                    }
                    if val == 0 && report[1..rlen].iter().all(|&b| b == 0) {
                        continue;
                    }
                    let pct = scale_usage_value(val, c.LogicalMax);
                    if is_sig {
                        if signal.is_none() {
                            signal = Some(pct);
                        }
                    } else if battery.is_none() {
                        battery = Some((pct, c.UsagePage, u));
                    }
                }
            }

            battery.map(|(pct, up, u)| (pct, signal, up, u))
        }
    }
}

fn scale_usage_value(raw: u32, logical_max: i32) -> u8 {
    if logical_max <= 0 || logical_max == 100 {
        if raw > 100 {
            return (((raw as u64 * 100 + 127) / 255).min(100)) as u8;
        }
        return (raw.min(100)) as u8;
    }
    if logical_max == 0xFF && raw <= 100 {
        return raw as u8;
    }
    let lmax = logical_max as u64;
    (((raw as u64 * 100 + lmax / 2) / lmax).min(100)) as u8
}

impl Drop for HidHandle {
    fn drop(&mut self) {
        unsafe {
            if !self.h_read.is_invalid() {
                let _ = CancelIoEx(self.h_read, None);
                let _ = CloseHandle(self.h_read);
            }
            if !self.h_read_event.is_invalid() {
                let _ = CloseHandle(self.h_read_event);
            }
            if !self.h_out.is_invalid() {
                let _ = CancelIoEx(self.h_out, None);
                let _ = CloseHandle(self.h_out);
            }
            if !self.h_out_event.is_invalid() {
                let _ = CloseHandle(self.h_out_event);
            }
            if self.preparsed.0 != 0 {
                let _ = HidD_FreePreparsedData(self.preparsed);
            }
            if !self.h_ctrl.is_invalid() {
                let _ = CloseHandle(self.h_ctrl);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_key_strips_mi_and_col_tokens() {
        let p = r"\\?\hid#vid_046d&pid_c547&mi_02&col03#8&1a2b3c4d&0&0002#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(build_group_key(p), "vid_046d&pid_c547");
        assert_eq!(parse_mi_index(p), 2);
    }
}
