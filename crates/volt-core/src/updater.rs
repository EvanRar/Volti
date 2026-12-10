//! Zero-static-import dual-source Releases self-updater (`winhttp.dll` + `bcrypt.dll` loaded on demand).
//! Automatically switches between Gitee Releases and GitHub Releases with mandatory SHA-256 verification.
//! Keeps `volti.exe` completely free of static network/TLS/crypto DLL imports when idle.

use core::ffi::c_void;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{CloseHandle, FreeLibrary, HMODULE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MoveFileExW};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateProcessW, GetExitCodeProcess, PROCESS_INFORMATION, STARTUPINFOW,
    TerminateProcess, WaitForSingleObject,
};
use windows::core::{PCSTR, PCWSTR, PWSTR, s, w};

pub const GITHUB_REPO: &str = "EvanRar/Volti";
pub const GITEE_REPO: &str = "Evanr5/Volti";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
    fn GetUserDefaultLCID() -> u32;
}

fn prefer_gitee_primary() -> bool {
    // Primary language ID 0x0004 = LANG_CHINESE (match either Windows UI language or regional locale)
    let ui = unsafe { GetUserDefaultUILanguage() } & 0x03FF;
    let lcid = (unsafe { GetUserDefaultLCID() } & 0x03FF) as u16;
    ui == 0x0004 || lcid == 0x0004
}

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
    pub fallback_download_url: Option<String>,
    pub sha256: Option<String>,
    pub release_notes: Option<String>,
}

/// Returns current wall-clock Unix epoch seconds (0 if system clock precedes 1970).
pub fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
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
        let _ = p_timeouts(session_g.0, 4000, 4000, 8000, 15000);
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

    let accept_hdr = if host.eq_ignore_ascii_case("api.github.com") {
        "Accept: application/vnd.github+json\r\n"
    } else {
        "Accept: application/json, */*\r\n"
    };
    let hdrs_w = to_wide_z(accept_hdr);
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

fn skip_json_string(bytes: &[u8], start_quote: usize) -> Option<usize> {
    let mut i = start_quote + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some(i + 1),
            b'\\' => i += 2,
            _ => i += 1,
        }
    }
    None
}

fn extract_top_level_json_string(obj: &str, key: &str) -> Option<String> {
    let bytes = obj.as_bytes();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'"' => {
                if depth == 1
                    && let Some((parsed_key, consumed)) = parse_json_quoted(&obj[i..])
                {
                    let mut j = i + consumed;
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < bytes.len() && bytes[j] == b':' {
                        j += 1;
                        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                            j += 1;
                        }
                        if parsed_key == key && j < bytes.len() && bytes[j] == b'"' {
                            return parse_json_quoted(&obj[j..]).map(|(val, _)| val);
                        }
                    }
                    i += consumed;
                    continue;
                }
                i = skip_json_string(bytes, i)?;
            }
            _ => i += 1,
        }
    }
    None
}

fn find_assets_array_start(json: &str) -> Option<usize> {
    let bytes = json.as_bytes();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'"' => {
                if depth == 1
                    && let Some((parsed_key, consumed)) = parse_json_quoted(&json[i..])
                {
                    let mut j = i + consumed;
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if parsed_key == "assets" && j < bytes.len() && bytes[j] == b':' {
                        j += 1;
                        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                            j += 1;
                        }
                        if j < bytes.len() && bytes[j] == b'[' {
                            return Some(j);
                        }
                    }
                    i += consumed;
                    continue;
                }
                i = skip_json_string(bytes, i)?;
            }
            _ => i += 1,
        }
    }
    None
}

fn extract_asset_url(json: &str, asset_name: &str) -> Option<String> {
    let arr_start = find_assets_array_start(json)?;
    let tail = &json[arr_start + 1..];
    let bytes = tail.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b']' => break,
            b'"' => i = skip_json_string(bytes, i)?,
            b'{' => {
                let obj_start = i;
                let mut depth = 0usize;
                while i < bytes.len() {
                    match bytes[i] {
                        b'{' => {
                            depth += 1;
                            i += 1;
                        }
                        b'}' => {
                            depth -= 1;
                            i += 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        b'"' => i = skip_json_string(bytes, i)?,
                        _ => i += 1,
                    }
                }
                let obj = &tail[obj_start..i];
                if let Some(name) = extract_top_level_json_string(obj, "name")
                    && name.eq_ignore_ascii_case(asset_name)
                    && let Some(url) = extract_top_level_json_string(obj, "browser_download_url")
                {
                    return Some(url);
                }
            }
            _ => i += 1,
        }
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

pub fn parse_release_json(
    json: &str,
) -> Option<(
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
)> {
    let tag = extract_top_level_json_string(json, "tag_name")
        .or_else(|| extract_top_level_json_string(json, "version"))
        .or_else(|| extract_json_string_after(json, "tag_name"))?;
    let ver = tag.trim().trim_start_matches(['v', 'V']).to_string();
    let html_url = extract_top_level_json_string(json, "html_url");

    let exe_url = extract_asset_url(json, "volti.exe")
        .or_else(|| extract_top_level_json_string(json, "url"));
    let sums_url = extract_asset_url(json, "SHA256SUMS.txt");
    let inline_sha = extract_top_level_json_string(json, "sha256")
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    let release_notes = extract_top_level_json_string(json, "body")
        .and_then(|b| summarize_release_body(&b));

    Some((ver, tag, html_url, exe_url, sums_url, inline_sha, release_notes))
}

fn summarize_release_body(body: &str) -> Option<String> {
    let mut parts = Vec::new();
    for raw in body.lines() {
        let mut t = raw.trim();
        if t.is_empty() || t.starts_with("<!--") || t.starts_with("---") {
            continue;
        }
        t = t.trim_start_matches('#').trim();
        t = t.trim_start_matches(['-', '*', '•']).trim();
        let cleaned: String = t.replace("**", "").replace('`', "");
        let cleaned = cleaned.trim();
        if cleaned.is_empty() {
            continue;
        }
        parts.push(cleaned.to_string());
        if parts.len() >= 2 {
            break;
        }
    }
    if parts.is_empty() {
        return None;
    }
    let joined = parts.join(" · ");
    let mut out = String::new();
    let mut count = 0usize;
    for ch in joined.chars() {
        if count >= 72 {
            out.push('…');
            break;
        }
        out.push(ch);
        count += 1;
    }
    Some(out)
}

#[derive(Copy, Clone)]
enum UpdateSource {
    Gitee,
    GitHub,
}

impl UpdateSource {
    fn feed_url(self) -> String {
        match self {
            Self::Gitee => format!("https://gitee.com/api/v5/repos/{GITEE_REPO}/releases/latest"),
            Self::GitHub => format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest"),
        }
    }

    fn default_release_url(self, tag: &str) -> String {
        match self {
            Self::Gitee => format!("https://gitee.com/{GITEE_REPO}/releases/tag/{tag}"),
            Self::GitHub => format!("https://github.com/{GITHUB_REPO}/releases/tag/{tag}"),
        }
    }

    fn counterpart_exe_url(self, tag: &str) -> String {
        match self {
            Self::Gitee => format!("https://github.com/{GITHUB_REPO}/releases/download/{tag}/volti.exe"),
            Self::GitHub => format!("https://gitee.com/{GITEE_REPO}/releases/download/{tag}/volti.exe"),
        }
    }

    fn counterpart_sums_url(self, tag: &str) -> String {
        match self {
            Self::Gitee => format!("https://github.com/{GITHUB_REPO}/releases/download/{tag}/SHA256SUMS.txt"),
            Self::GitHub => format!("https://gitee.com/{GITEE_REPO}/releases/download/{tag}/SHA256SUMS.txt"),
        }
    }
}

fn check_single_feed(
    current_version: &str,
    feed_url: &str,
    source: Option<UpdateSource>,
) -> UpdateCheckResult {
    let (status, bytes) = match http_get_bytes(feed_url, MAX_TEXT_BYTES) {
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
    let Some((ver, tag, html_url, exe_url, sums_url, mut sha256, release_notes)) =
        parse_release_json(&text)
    else {
        return UpdateCheckResult::Error("Invalid release metadata".to_string());
    };

    if !is_newer_version(current_version, &ver) {
        return UpdateCheckResult::UpToDate {
            current: current_version.to_string(),
            latest: ver,
        };
    }

    let download_url = exe_url.unwrap_or_default();
    if download_url.is_empty() {
        return UpdateCheckResult::Error("Release does not include volti.exe asset".to_string());
    }

    if sha256.is_none()
        && let Some(ref su) = sums_url
        && let Ok((200..300, sum_bytes)) = http_get_bytes(su, MAX_TEXT_BYTES)
    {
        let sum_txt = String::from_utf8_lossy(&sum_bytes);
        sha256 = parse_sha256sums(&sum_txt, "volti.exe");
    }

    if sha256.is_none()
        && let Some(src) = source
        && let Ok((200..300, sum_bytes)) = http_get_bytes(&src.counterpart_sums_url(&tag), MAX_TEXT_BYTES)
    {
        let sum_txt = String::from_utf8_lossy(&sum_bytes);
        sha256 = parse_sha256sums(&sum_txt, "volti.exe");
    }

    let release_url = html_url.unwrap_or_else(|| match source {
        Some(src) => src.default_release_url(&tag),
        None => format!("https://github.com/{GITHUB_REPO}/releases/latest"),
    });
    let fallback_download_url = source.map(|src| src.counterpart_exe_url(&tag));

    UpdateCheckResult::Available(UpdateInfo {
        version: ver,
        tag_name: tag,
        release_url,
        download_url,
        fallback_download_url,
        sha256,
        release_notes,
    })
}

pub fn check_for_updates(current_version: &str) -> UpdateCheckResult {
    if let Ok(feed_url) = std::env::var("VOLTI_UPDATE_FEED_URL") {
        let trimmed = feed_url.trim();
        if !trimmed.is_empty() {
            return check_single_feed(current_version, trimmed, None);
        }
    }

    let sources = if prefer_gitee_primary() {
        [UpdateSource::Gitee, UpdateSource::GitHub]
    } else {
        [UpdateSource::GitHub, UpdateSource::Gitee]
    };

    let mut last_err = String::from("Update check failed");
    for src in sources {
        match check_single_feed(current_version, &src.feed_url(), Some(src)) {
            res @ (UpdateCheckResult::UpToDate { .. } | UpdateCheckResult::Available(_)) => {
                return res;
            }
            UpdateCheckResult::Error(e) => {
                last_err = e;
            }
        }
    }

    UpdateCheckResult::Error(last_err)
}

fn push_kv_sanitized(out: &mut String, key: &str, val: &str) {
    out.push_str(key);
    out.push('=');
    for ch in val.chars() {
        out.push(if matches!(ch, '\r' | '\n' | '\0') { ' ' } else { ch });
    }
    out.push('\n');
}

pub fn encode_update_check_result(res: &UpdateCheckResult) -> String {
    let mut out = String::with_capacity(256);
    match res {
        UpdateCheckResult::UpToDate { current, latest } => {
            push_kv_sanitized(&mut out, "status", "uptodate");
            push_kv_sanitized(&mut out, "current", current);
            push_kv_sanitized(&mut out, "latest", latest);
        }
        UpdateCheckResult::Available(info) => {
            push_kv_sanitized(&mut out, "status", "available");
            push_kv_sanitized(&mut out, "version", &info.version);
            push_kv_sanitized(&mut out, "tag_name", &info.tag_name);
            push_kv_sanitized(&mut out, "release_url", &info.release_url);
            push_kv_sanitized(&mut out, "download_url", &info.download_url);
            if let Some(fb) = &info.fallback_download_url {
                push_kv_sanitized(&mut out, "fallback_download_url", fb);
            }
            if let Some(sha) = &info.sha256 {
                push_kv_sanitized(&mut out, "sha256", sha);
            }
            if let Some(notes) = &info.release_notes {
                push_kv_sanitized(&mut out, "release_notes", notes);
            }
        }
        UpdateCheckResult::Error(err) => {
            push_kv_sanitized(&mut out, "status", "error");
            push_kv_sanitized(&mut out, "error", err);
        }
    }
    out
}

pub fn decode_update_check_result(text: &str) -> Option<UpdateCheckResult> {
    let mut status = None;
    let mut current = None;
    let mut latest = None;
    let mut version = None;
    let mut tag_name = None;
    let mut release_url = None;
    let mut download_url = None;
    let mut fallback_download_url = None;
    let mut sha256 = None;
    let mut release_notes = None;
    let mut error = None;

    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k {
            "status" => status = Some(v),
            "current" => current = Some(v.to_string()),
            "latest" => latest = Some(v.to_string()),
            "version" => version = Some(v.to_string()),
            "tag_name" => tag_name = Some(v.to_string()),
            "release_url" => release_url = Some(v.to_string()),
            "download_url" => download_url = Some(v.to_string()),
            "fallback_download_url" => fallback_download_url = Some(v.to_string()),
            "sha256" => sha256 = Some(v.to_string()),
            "release_notes" => release_notes = Some(v.to_string()),
            "error" => error = Some(v.to_string()),
            _ => {}
        }
    }

    match status? {
        "uptodate" => Some(UpdateCheckResult::UpToDate {
            current: current?,
            latest: latest?,
        }),
        "available" => Some(UpdateCheckResult::Available(UpdateInfo {
            version: version?,
            tag_name: tag_name?,
            release_url: release_url?,
            download_url: download_url?,
            fallback_download_url,
            sha256,
            release_notes,
        })),
        "error" => Some(UpdateCheckResult::Error(
            error.unwrap_or_else(|| "Update check failed".to_string()),
        )),
        _ => None,
    }
}

pub fn spawn_exe_with_args(exe: &Path, args: &str, wait_ms: Option<u32>) -> Result<u32, String> {
    let exe_str = exe.to_string_lossy();
    let exe_w = to_wide_z(&exe_str);
    let mut cmd_str = String::with_capacity(exe_str.len() + args.len() + 4);
    cmd_str.push('"');
    cmd_str.push_str(&exe_str);
    cmd_str.push('"');
    if !args.is_empty() {
        cmd_str.push(' ');
        cmd_str.push_str(args);
    }
    let mut cmd_w = to_wide_z(&cmd_str);

    let si = STARTUPINFOW {
        cb: core::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessW(
            PCWSTR(exe_w.as_ptr()),
            Some(PWSTR(cmd_w.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            None,
            &si,
            &mut pi,
        )
        .map_err(|e| format!("CreateProcessW failed: {e}"))?;
    }

    let result = match wait_ms {
        Some(ms) => {
            let wr = unsafe { WaitForSingleObject(pi.hProcess, ms) };
            if wr != WAIT_OBJECT_0 {
                unsafe {
                    let _ = TerminateProcess(pi.hProcess, 1);
                }
                Err("Update worker timed out".to_string())
            } else {
                let mut code: u32 = 1;
                unsafe {
                    let _ = GetExitCodeProcess(pi.hProcess, &mut code);
                }
                Ok(code)
            }
        }
        None => Ok(0),
    };

    unsafe {
        if !pi.hThread.is_invalid() {
            let _ = CloseHandle(pi.hThread);
        }
        if !pi.hProcess.is_invalid() {
            let _ = CloseHandle(pi.hProcess);
        }
    }
    result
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

    let mut urls = vec![info.download_url.as_str()];
    if let Some(ref fb) = info.fallback_download_url
        && !fb.is_empty()
        && fb != &info.download_url
    {
        urls.push(fb.as_str());
    }

    let mut verified_payload = None;
    let mut last_err = String::from("Download failed");
    for url in urls {
        let (status, bytes) = match http_get_bytes(url, MAX_DOWNLOAD_BYTES) {
            Ok(r) => r,
            Err(e) => {
                last_err = e;
                continue;
            }
        };
        if !(200..300).contains(&status) {
            last_err = format!("Download failed (HTTP {status})");
            continue;
        }
        if bytes.len() < 64 * 1024 || &bytes[..2] != b"MZ" {
            last_err = "Downloaded payload is not a valid Windows executable".to_string();
            continue;
        }
        let actual_sha = match sha256_bytes(&bytes) {
            Ok(h) => h,
            Err(e) => {
                last_err = e;
                continue;
            }
        };
        if !actual_sha.eq_ignore_ascii_case(expected_sha) {
            last_err = "SHA-256 verification failed".to_string();
            continue;
        }
        verified_payload = Some(bytes);
        break;
    }
    let payload = verified_payload.ok_or(last_err)?;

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

    spawn_exe_with_args(&cur_exe, "--updated", None)
        .map(|_| ())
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
        let (ver, tag, html, exe, sums, inline, notes) = parse_release_json(json).expect("release json");
        assert_eq!(ver, "0.2.1");
        assert_eq!(tag, "v0.2.1");
        assert_eq!(html.as_deref(), Some("https://github.com/EvanRar/Volti/releases/tag/v0.2.1"));
        assert_eq!(exe.as_deref(), Some("https://example.com/volti.exe"));
        assert_eq!(sums.as_deref(), Some("https://example.com/SHA256SUMS.txt"));
        assert!(inline.is_none());
        assert!(notes.is_none());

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

    #[test]
    fn parses_gitee_release_json_with_reversed_asset_keys() {
        let gitee_json = r#"{
          "id": 987654,
          "tag_name": "v0.2.2",
          "target_commitish": "main",
          "name": "Volti v0.2.2",
          "body": "Release notes mentioning \"assets\" inside prose",
          "assets": [
            {"browser_download_url": "https://gitee.com/Evanr5/Volti/releases/download/v0.2.2/Volti-Setup-v0.2.2-x64.exe", "name": "Volti-Setup-v0.2.2-x64.exe"},
            {"browser_download_url": "https://gitee.com/Evanr5/Volti/releases/download/v0.2.2/volti.exe", "name": "volti.exe"},
            {"browser_download_url": "https://gitee.com/Evanr5/Volti/releases/download/v0.2.2/SHA256SUMS.txt", "name": "SHA256SUMS.txt"}
          ]
        }"#;
        let (ver, tag, html, exe, sums, inline, notes) =
            parse_release_json(gitee_json).expect("gitee json");
        assert_eq!(ver, "0.2.2");
        assert_eq!(tag, "v0.2.2");
        assert!(html.is_none());
        assert_eq!(
            exe.as_deref(),
            Some("https://gitee.com/Evanr5/Volti/releases/download/v0.2.2/volti.exe")
        );
        assert_eq!(
            sums.as_deref(),
            Some("https://gitee.com/Evanr5/Volti/releases/download/v0.2.2/SHA256SUMS.txt")
        );
        assert!(inline.is_none());
        assert_eq!(
            notes.as_deref(),
            Some("Release notes mentioning \"assets\" inside prose")
        );
    }

    #[test]
    fn release_body_strips_markdown_and_truncates_concisely() {
        let json = r####"{
          "tag_name": "v0.2.7",
          "body": "### 更新内容\n- **修复** 全屏任务栏小组件浮动问题\n- **优化** 设置页面分组排版"
        }"####;
        let (_, _, _, _, _, _, notes) = parse_release_json(json).expect("release json");
        assert_eq!(
            notes.as_deref(),
            Some("更新内容 · 修复 全屏任务栏小组件浮动问题")
        );
    }

    #[test]
    fn extract_asset_url_ignores_nested_uploader_object() {
        let github_json = r#"{
          "tag_name": "v0.2.2",
          "html_url": "https://github.com/EvanRar/Volti/releases/tag/v0.2.2",
          "assets": [
            {
              "url": "https://api.github.com/repos/EvanRar/Volti/releases/assets/1",
              "name": "Volti-Setup-v0.2.2-x64.exe",
              "uploader": {
                "name": "volti.exe",
                "login": "github-actions[bot]"
              },
              "browser_download_url": "https://github.com/EvanRar/Volti/releases/download/v0.2.2/Volti-Setup-v0.2.2-x64.exe"
            },
            {
              "name": "volti.exe",
              "uploader": {"login": "github-actions[bot]"},
              "browser_download_url": "https://github.com/EvanRar/Volti/releases/download/v0.2.2/volti.exe"
            }
          ]
        }"#;
        assert_eq!(
            extract_asset_url(github_json, "volti.exe").as_deref(),
            Some("https://github.com/EvanRar/Volti/releases/download/v0.2.2/volti.exe")
        );
    }

    #[test]
    fn update_check_ipc_round_trips_all_variants() {
        let up_to_date = UpdateCheckResult::UpToDate {
            current: "0.2.7".to_string(),
            latest: "0.2.7".to_string(),
        };
        assert_eq!(
            decode_update_check_result(&encode_update_check_result(&up_to_date)),
            Some(up_to_date)
        );

        let full = UpdateCheckResult::Available(UpdateInfo {
            version: "0.2.8".to_string(),
            tag_name: "v0.2.8".to_string(),
            release_url: "https://github.com/EvanRar/Volti/releases/tag/v0.2.8".to_string(),
            download_url: "https://gitee.com/Evanr5/Volti/releases/download/v0.2.8/volti.exe"
                .to_string(),
            fallback_download_url: Some(
                "https://github.com/EvanRar/Volti/releases/download/v0.2.8/volti.exe".to_string(),
            ),
            sha256: Some("a".repeat(64)),
            release_notes: Some("更新内容\n修复全屏\r\n优化体积".to_string()),
        });
        let decoded = decode_update_check_result(&encode_update_check_result(&full))
            .expect("decode available");
        assert_eq!(
            decoded,
            UpdateCheckResult::Available(UpdateInfo {
                version: "0.2.8".to_string(),
                tag_name: "v0.2.8".to_string(),
                release_url: "https://github.com/EvanRar/Volti/releases/tag/v0.2.8".to_string(),
                download_url: "https://gitee.com/Evanr5/Volti/releases/download/v0.2.8/volti.exe"
                    .to_string(),
                fallback_download_url: Some(
                    "https://github.com/EvanRar/Volti/releases/download/v0.2.8/volti.exe"
                        .to_string(),
                ),
                sha256: Some("a".repeat(64)),
                release_notes: Some("更新内容 修复全屏  优化体积".to_string()),
            })
        );

        let minimal = UpdateCheckResult::Available(UpdateInfo {
            version: "0.2.8".to_string(),
            tag_name: "v0.2.8".to_string(),
            release_url: "https://example.com/r".to_string(),
            download_url: "https://example.com/volti.exe".to_string(),
            fallback_download_url: None,
            sha256: None,
            release_notes: None,
        });
        assert_eq!(
            decode_update_check_result(&encode_update_check_result(&minimal)),
            Some(minimal)
        );

        let err = UpdateCheckResult::Error("network\ntimeout".to_string());
        assert_eq!(
            decode_update_check_result(&encode_update_check_result(&err)),
            Some(UpdateCheckResult::Error("network timeout".to_string()))
        );

        assert_eq!(decode_update_check_result(""), None);
        assert_eq!(decode_update_check_result("status=bogus\n"), None);
    }
}
