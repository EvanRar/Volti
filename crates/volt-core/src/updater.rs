//! Zero-static-import GitHub Releases self-updater (`winhttp.dll` + `bcrypt.dll` loaded on demand).
//! Keeps `volti.exe` completely free of static network/TLS/crypto DLL imports when idle.

use core::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MoveFileExW};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{PCSTR, PCWSTR, s, w};

pub const GITHUB_REPO: &str = "EvanRar/Volti";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
const INTERNET_SCHEME_HTTPS: i32 = 2;
const MAX_DOWNLOAD_BYTES: usize = 24 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub tag_name: String,
    pub release_url: String,
    pub download_url: String,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckResult {
    UpToDate { current: String, latest: String },
    Available(UpdateInfo),
    Error(String),
}

struct DynamicLib(HMODULE);

impl DynamicLib {
    fn load(name: PCWSTR) -> Result<Self, String> {
        let h = unsafe { LoadLibraryW(name) }
            .map_err(|e| format!("Failed to load library: {e}"))?;
        if h.is_invalid() {
            return Err("Failed to load dynamic DLL".to_string());
        }
        Ok(Self(h))
    }

    unsafe fn sym<T>(&self, name: PCSTR) -> Result<T, String> {
        let p = unsafe { GetProcAddress(self.0, name) }
            .ok_or_else(|| "Missing expected DLL export".to_string())?;
        Ok(unsafe { core::mem::transmute_copy::<_, T>(&p) })
    }
}

impl Drop for DynamicLib {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = FreeLibrary(self.0);
            }
        }
    }
}

type HInternet = *mut c_void;
type Bool = i32;

#[repr(C)]
struct UrlComponentsW {
    dw_struct_size: u32,
    lpsz_scheme: *mut u16,
    dw_scheme_length: u32,
    n_scheme: i32,
    lpsz_host_name: *mut u16,
    dw_host_name_length: u32,
    n_port: u16,
    lpsz_user_name: *mut u16,
    dw_user_name_length: u32,
    lpsz_password: *mut u16,
    dw_password_length: u32,
    lpsz_url_path: *mut u16,
    dw_url_path_length: u32,
    lpsz_extra_info: *mut u16,
    dw_extra_info_length: u32,
}

type FnWinHttpOpen = unsafe extern "system" fn(*const u16, u32, *const u16, *const u16, u32) -> HInternet;
type FnWinHttpSetTimeouts = unsafe extern "system" fn(HInternet, i32, i32, i32, i32) -> Bool;
type FnWinHttpCrackUrl = unsafe extern "system" fn(*const u16, u32, u32, *mut UrlComponentsW) -> Bool;
type FnWinHttpConnect = unsafe extern "system" fn(HInternet, *const u16, u16, u32) -> HInternet;
type FnWinHttpOpenRequest =
    unsafe extern "system" fn(HInternet, *const u16, *const u16, *const u16, *const u16, *const *const u16, u32) -> HInternet;
type FnWinHttpSendRequest = unsafe extern "system" fn(HInternet, *const u16, u32, *const c_void, u32, u32, usize) -> Bool;
type FnWinHttpReceiveResponse = unsafe extern "system" fn(HInternet, *mut c_void) -> Bool;
type FnWinHttpQueryHeaders = unsafe extern "system" fn(HInternet, u32, *const u16, *mut c_void, *mut u32, *mut u32) -> Bool;
type FnWinHttpQueryDataAvailable = unsafe extern "system" fn(HInternet, *mut u32) -> Bool;
type FnWinHttpReadData = unsafe extern "system" fn(HInternet, *mut c_void, u32, *mut u32) -> Bool;
type FnWinHttpCloseHandle = unsafe extern "system" fn(HInternet) -> Bool;

type NtStatus = i32;
type FnBCryptOpenAlgorithmProvider = unsafe extern "system" fn(*mut *mut c_void, *const u16, *const u16, u32) -> NtStatus;
type FnBCryptCloseAlgorithmProvider = unsafe extern "system" fn(*mut c_void, u32) -> NtStatus;
type FnBCryptCreateHash = unsafe extern "system" fn(*mut c_void, *mut *mut c_void, *mut u8, u32, *const u8, u32, u32) -> NtStatus;
type FnBCryptHashData = unsafe extern "system" fn(*mut c_void, *const u8, u32, u32) -> NtStatus;
type FnBCryptFinishHash = unsafe extern "system" fn(*mut c_void, *mut u8, u32, u32) -> NtStatus;
type FnBCryptDestroyHash = unsafe extern "system" fn(*mut c_void) -> NtStatus;

struct WinHttpHandle(HInternet, FnWinHttpCloseHandle);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = (self.1)(self.0);
            }
        }
    }
}

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn http_get_bytes(url: &str, max_bytes: usize) -> Result<(u32, Vec<u8>), String> {
    let lib = DynamicLib::load(w!("winhttp.dll"))?;
    let p_open: FnWinHttpOpen = unsafe { lib.sym(s!("WinHttpOpen"))? };
    let p_timeouts: FnWinHttpSetTimeouts = unsafe { lib.sym(s!("WinHttpSetTimeouts"))? };
    let p_crack: FnWinHttpCrackUrl = unsafe { lib.sym(s!("WinHttpCrackUrl"))? };
    let p_connect: FnWinHttpConnect = unsafe { lib.sym(s!("WinHttpConnect"))? };
    let p_req: FnWinHttpOpenRequest = unsafe { lib.sym(s!("WinHttpOpenRequest"))? };
    let p_send: FnWinHttpSendRequest = unsafe { lib.sym(s!("WinHttpSendRequest"))? };
    let p_recv: FnWinHttpReceiveResponse = unsafe { lib.sym(s!("WinHttpReceiveResponse"))? };
    let p_headers: FnWinHttpQueryHeaders = unsafe { lib.sym(s!("WinHttpQueryHeaders"))? };
    let p_avail: FnWinHttpQueryDataAvailable = unsafe { lib.sym(s!("WinHttpQueryDataAvailable"))? };
    let p_read: FnWinHttpReadData = unsafe { lib.sym(s!("WinHttpReadData"))? };
    let p_close: FnWinHttpCloseHandle = unsafe { lib.sym(s!("WinHttpCloseHandle"))? };

    let ua = to_wide_z(&format!("Volti/{CURRENT_VERSION}"));
    let url_w = to_wide_z(url);
    let mut host_buf = vec![0u16; 256];
    let mut path_buf = vec![0u16; 2048];
    let mut extra_buf = vec![0u16; 512];
    let mut uc = UrlComponentsW {
        dw_struct_size: core::mem::size_of::<UrlComponentsW>() as u32,
        lpsz_scheme: core::ptr::null_mut(),
        dw_scheme_length: 0,
        n_scheme: 0,
        lpsz_host_name: host_buf.as_mut_ptr(),
        dw_host_name_length: host_buf.len() as u32,
        n_port: 0,
        lpsz_user_name: core::ptr::null_mut(),
        dw_user_name_length: 0,
        lpsz_password: core::ptr::null_mut(),
        dw_password_length: 0,
        lpsz_url_path: path_buf.as_mut_ptr(),
        dw_url_path_length: path_buf.len() as u32,
        lpsz_extra_info: extra_buf.as_mut_ptr(),
        dw_extra_info_length: extra_buf.len() as u32,
    };

    if unsafe { p_crack(url_w.as_ptr(), (url_w.len() - 1) as u32, 0, &mut uc) } == 0 {
        return Err("Invalid update URL".to_string());
    }

    let host = String::from_utf16_lossy(&host_buf[..uc.dw_host_name_length as usize]);
    let mut full_path = String::from_utf16_lossy(&path_buf[..uc.dw_url_path_length as usize]);
    if uc.dw_extra_info_length > 0 {
        full_path.push_str(&String::from_utf16_lossy(
            &extra_buf[..uc.dw_extra_info_length as usize],
        ));
    }
    if full_path.is_empty() {
        full_path.push('/');
    }

    let mut session = unsafe {
        p_open(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            core::ptr::null(),
            core::ptr::null(),
            0,
        )
    };
    if session.is_null() {
        session = unsafe {
            p_open(
                ua.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                core::ptr::null(),
                core::ptr::null(),
                0,
            )
        };
    }
    if session.is_null() {
        return Err("WinHttpOpen failed".to_string());
    }
    let session_g = WinHttpHandle(session, p_close);
    unsafe {
        let _ = p_timeouts(session_g.0, 5000, 6000, 8000, 15000);
    }

    let host_w = to_wide_z(&host);
    let conn = unsafe { p_connect(session_g.0, host_w.as_ptr(), uc.n_port, 0) };
    if conn.is_null() {
        return Err("Connection failed".to_string());
    }
    let conn_g = WinHttpHandle(conn, p_close);

    let verb_w = to_wide_z("GET");
    let path_w = to_wide_z(&full_path);
    let flags = if uc.n_scheme == INTERNET_SCHEME_HTTPS {
        WINHTTP_FLAG_SECURE
    } else {
        0
    };
    let req = unsafe {
        p_req(
            conn_g.0,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            core::ptr::null(),
            flags,
        )
    };
    if req.is_null() {
        return Err("WinHttpOpenRequest failed".to_string());
    }
    let req_g = WinHttpHandle(req, p_close);

    let hdrs_w = to_wide_z("Accept: application/vnd.github+json\r\n");
    if unsafe {
        p_send(
            req_g.0,
            hdrs_w.as_ptr(),
            (hdrs_w.len() - 1) as u32,
            core::ptr::null(),
            0,
            0,
            0,
        )
    } == 0
        || unsafe { p_recv(req_g.0, core::ptr::null_mut()) } == 0
    {
        return Err("Network request failed".to_string());
    }

    let mut status_code: u32 = 0;
    let mut len: u32 = core::mem::size_of::<u32>() as u32;
    let mut index: u32 = 0;
    let _ = unsafe {
        p_headers(
            req_g.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            core::ptr::null(),
            &mut status_code as *mut u32 as *mut c_void,
            &mut len,
            &mut index,
        )
    };

    let mut body = Vec::new();
    let mut chunk = vec![0u8; 16384];
    loop {
        let mut avail: u32 = 0;
        if unsafe { p_avail(req_g.0, &mut avail) } == 0 {
            return Err("WinHttpQueryDataAvailable failed".to_string());
        }
        if avail == 0 {
            break;
        }
        let to_read = (avail as usize).min(chunk.len());
        if body.len().saturating_add(to_read) > max_bytes {
            return Err("Response exceeded safety size limit".to_string());
        }
        let mut read_bytes: u32 = 0;
        if unsafe {
            p_read(
                req_g.0,
                chunk.as_mut_ptr() as *mut c_void,
                to_read as u32,
                &mut read_bytes,
            )
        } == 0
        {
            return Err("WinHttpReadData failed".to_string());
        }
        if read_bytes == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read_bytes as usize]);
    }

    Ok((status_code, body))
}

pub fn sha256_bytes(data: &[u8]) -> Result<String, String> {
    let lib = DynamicLib::load(w!("bcrypt.dll"))?;
    let p_open: FnBCryptOpenAlgorithmProvider = unsafe { lib.sym(s!("BCryptOpenAlgorithmProvider"))? };
    let p_close: FnBCryptCloseAlgorithmProvider = unsafe { lib.sym(s!("BCryptCloseAlgorithmProvider"))? };
    let p_create: FnBCryptCreateHash = unsafe { lib.sym(s!("BCryptCreateHash"))? };
    let p_hash: FnBCryptHashData = unsafe { lib.sym(s!("BCryptHashData"))? };
    let p_finish: FnBCryptFinishHash = unsafe { lib.sym(s!("BCryptFinishHash"))? };
    let p_destroy: FnBCryptDestroyHash = unsafe { lib.sym(s!("BCryptDestroyHash"))? };

    let alg_name = w!("SHA256");
    let mut alg: *mut c_void = core::ptr::null_mut();
    if unsafe { p_open(&mut alg, alg_name.as_ptr(), core::ptr::null(), 0) } < 0 || alg.is_null() {
        return Err("BCryptOpenAlgorithmProvider(SHA256) failed".to_string());
    }
    let mut hash: *mut c_void = core::ptr::null_mut();
    let res = (|| {
        if unsafe { p_create(alg, &mut hash, core::ptr::null_mut(), 0, core::ptr::null(), 0, 0) } < 0
            || hash.is_null()
        {
            return Err("BCryptCreateHash failed".to_string());
        }
        if !data.is_empty()
            && unsafe { p_hash(hash, data.as_ptr(), data.len() as u32, 0) } < 0
        {
            return Err("BCryptHashData failed".to_string());
        }
        let mut digest = [0u8; 32];
        if unsafe { p_finish(hash, digest.as_mut_ptr(), digest.len() as u32, 0) } < 0 {
            return Err("BCryptFinishHash failed".to_string());
        }
        let mut hex = String::with_capacity(64);
        for b in digest {
            hex.push_str(&format!("{b:02x}"));
        }
        Ok(hex)
    })();
    if !hash.is_null() {
        unsafe {
            let _ = p_destroy(hash);
        }
    }
    unsafe {
        let _ = p_close(alg, 0);
    }
    res
}

pub fn parse_semver(tag: &str) -> Option<(u32, u32, u32)> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let main = clean.split(['-', '+']).next()?;
    let mut parts = main.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

fn extract_json_string_after(haystack: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut search_from = 0usize;
    while let Some(rel) = haystack[search_from..].find(&needle) {
        let mut idx = search_from + rel + needle.len();
        let bytes = haystack.as_bytes();
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx < bytes.len() && bytes[idx] == b':' {
            idx += 1;
            while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
                idx += 1;
            }
            if idx < bytes.len() && bytes[idx] == b'"' {
                return parse_json_quoted(&haystack[idx..]).map(|(s, _)| s);
            }
        }
        search_from += rel + needle.len();
    }
    None
}

fn parse_json_quoted(s: &str) -> Option<(String, usize)> {
    let bytes = s.as_bytes();
    if bytes.first().copied() != Some(b'"') {
        return None;
    }
    let mut out = String::new();
    let mut i = 1usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            return Some((out, i + 1));
        }
        if b == b'\\' && i + 1 < bytes.len() {
            i += 1;
            match bytes[i] {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                other => out.push(other as char),
            }
            i += 1;
        } else {
            let ch = s[i..].chars().next()?;
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    None
}

fn extract_asset_url(json: &str, asset_name: &str) -> Option<String> {
    let assets_pos = json.find("\"assets\"")?;
    let tail = &json[assets_pos..];
    let mut cursor = 0usize;
    let needle = format!("\"name\"");
    while let Some(rel) = tail[cursor..].find(&needle) {
        let obj_slice = &tail[cursor + rel..];
        if let Some(name) = extract_json_string_after(obj_slice, "name")
            && name.eq_ignore_ascii_case(asset_name)
        {
            let window_end = obj_slice.len().min(1200);
            if let Some(url) = extract_json_string_after(&obj_slice[..window_end], "browser_download_url") {
                return Some(url);
            }
        }
        cursor += rel + needle.len();
    }
    None
}

pub fn parse_sha256sums(text: &str, target_filename: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.len() < 66 {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let fname = parts.next()?.trim_start_matches('*');
        if hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && fname.eq_ignore_ascii_case(target_filename)
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn parse_release_json(json: &str) -> Option<(String, String, Option<String>, Option<String>, Option<String>, Option<String>)> {
    let tag = extract_json_string_after(json, "tag_name")
        .or_else(|| extract_json_string_after(json, "version"))?;
    let ver = tag.trim().trim_start_matches(['v', 'V']).to_string();
    let html_url = extract_json_string_after(json, "html_url")
        .unwrap_or_else(|| format!("https://github.com/{GITHUB_REPO}/releases/latest"));

    let exe_url = extract_asset_url(json, "volti.exe")
        .or_else(|| extract_json_string_after(json, "url"));
    let sums_url = extract_asset_url(json, "SHA256SUMS.txt");
    let inline_sha = extract_json_string_after(json, "sha256")
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));

    Some((ver, tag, Some(html_url), exe_url, sums_url, inline_sha))
}

pub fn check_for_updates(current_version: &str) -> UpdateCheckResult {
    let feed_url = std::env::var("VOLTI_UPDATE_FEED_URL").unwrap_or_else(|_| {
        format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest")
    });

    let (status, bytes) = match http_get_bytes(&feed_url, MAX_TEXT_BYTES) {
        Ok(r) => r,
        Err(e) => return UpdateCheckResult::Error(e),
    };
    if status == 404 {
        return UpdateCheckResult::Error("No public release published yet (HTTP 404)".to_string());
    }
    if !(200..300).contains(&status) {
        return UpdateCheckResult::Error(format!("HTTP {status}"));
    }

    let text = String::from_utf8_lossy(&bytes);
    let Some((ver, tag, html_url, exe_url, sums_url, mut sha256)) = parse_release_json(&text) else {
        return UpdateCheckResult::Error("Invalid release metadata".to_string());
    };

    if !is_newer_version(current_version, &ver) {
        return UpdateCheckResult::UpToDate {
            current: current_version.to_string(),
            latest: ver,
        };
    }

    if sha256.is_none()
        && let Some(ref su) = sums_url
        && let Ok((200..300, sum_bytes)) = http_get_bytes(su, MAX_TEXT_BYTES)
    {
        let sum_txt = String::from_utf8_lossy(&sum_bytes);
        sha256 = parse_sha256sums(&sum_txt, "volti.exe");
    }

    UpdateCheckResult::Available(UpdateInfo {
        version: ver,
        tag_name: tag,
        release_url: html_url.unwrap_or_else(|| format!("https://github.com/{GITHUB_REPO}/releases/latest")),
        download_url: exe_url.unwrap_or_default(),
        sha256,
    })
}

pub fn download_and_install_update(info: &UpdateInfo) -> Result<(), String> {
    if info.download_url.is_empty() {
        return Err("No downloadable volti.exe asset in release".to_string());
    }
    let expected_sha = info
        .sha256
        .as_deref()
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| "Missing SHA-256 checksum for release".to_string())?;

    let (status, payload) = http_get_bytes(&info.download_url, MAX_DOWNLOAD_BYTES)?;
    if !(200..300).contains(&status) {
        return Err(format!("Download failed (HTTP {status})"));
    }
    if payload.len() < 64 * 1024 || &payload[..2] != b"MZ" {
        return Err("Downloaded payload is not a valid Windows executable".to_string());
    }

    let actual_sha = sha256_bytes(&payload)?;
    if !actual_sha.eq_ignore_ascii_case(expected_sha) {
        return Err("SHA-256 verification failed".to_string());
    }

    let cur_exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let staged_new = cur_exe.with_extension("exe.new");
    let backup_old = cur_exe.with_extension("exe.old");

    std::fs::write(&staged_new, &payload).map_err(|e| format!("Write update failed: {e}"))?;

    let move_file = |src: &Path, dst: &Path| -> Result<(), String> {
        let src_w = to_wide_z(&src.to_string_lossy());
        let dst_w = to_wide_z(&dst.to_string_lossy());
        unsafe {
            MoveFileExW(
                PCWSTR(src_w.as_ptr()),
                PCWSTR(dst_w.as_ptr()),
                MOVEFILE_REPLACE_EXISTING,
            )
            .map_err(|e| format!("MoveFileExW failed: {e}"))
        }
    };

    if let Err(e) = move_file(&cur_exe, &backup_old) {
        let _ = std::fs::remove_file(&staged_new);
        return Err(e);
    }
    if let Err(e) = move_file(&staged_new, &cur_exe) {
        let _ = move_file(&backup_old, &cur_exe);
        let _ = std::fs::remove_file(&staged_new);
        return Err(e);
    }

    std::process::Command::new(&cur_exe)
        .arg("--updated")
        .spawn()
        .map_err(|e| format!("Failed to relaunch updated Volti: {e}"))?;

    Ok(())
}

pub fn cleanup_old_executable(wait_briefly: bool) {
    let Ok(cur_exe) = std::env::current_exe() else {
        return;
    };
    let old_path: PathBuf = cur_exe.with_extension("exe.old");
    if !old_path.exists() {
        return;
    }
    let retries = if wait_briefly { 15 } else { 2 };
    for _ in 0..retries {
        if std::fs::remove_file(&old_path).is_ok() || !old_path.exists() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_ordering_handles_v_prefix_and_prerelease() {
        assert!(is_newer_version("0.2.0", "v0.2.1"));
        assert!(is_newer_version("0.2.0", "0.3.0"));
        assert!(is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.2.1", "v0.2.0"));
    }

    #[test]
    fn parses_github_release_json_and_sha256sums() {
        let json = r#"{
          "tag_name": "v0.2.1",
          "html_url": "https://github.com/EvanRar/Volti/releases/tag/v0.2.1",
          "assets": [
            {"name": "Volti-Setup-v0.2.1-x64.exe", "browser_download_url": "https://example.com/setup.exe"},
            {"name": "volti.exe", "browser_download_url": "https://example.com/volti.exe"},
            {"name": "SHA256SUMS.txt", "browser_download_url": "https://example.com/SHA256SUMS.txt"}
          ]
        }"#;
        let (ver, tag, html, exe, sums, inline) = parse_release_json(json).expect("release json");
        assert_eq!(ver, "0.2.1");
        assert_eq!(tag, "v0.2.1");
        assert_eq!(html.as_deref(), Some("https://github.com/EvanRar/Volti/releases/tag/v0.2.1"));
        assert_eq!(exe.as_deref(), Some("https://example.com/volti.exe"));
        assert_eq!(sums.as_deref(), Some("https://example.com/SHA256SUMS.txt"));
        assert!(inline.is_none());

        let sums_txt = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  Volti-Setup.exe\r\nba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  volti.exe\r\n";
        assert_eq!(
            parse_sha256sums(sums_txt, "volti.exe").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
    }

    #[test]
    fn bcrypt_sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_bytes(b"").unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_bytes(b"abc").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
