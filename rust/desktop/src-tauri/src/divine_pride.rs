//! The only native network capability is a user-initiated HTTPS DP monster
//! lookup. Neither URLs nor browser credentials are caller-provided.
use ro_host_core::divine_pride::{self as dp, MonsterLookup, RateLimit};
use std::path::Path;

#[derive(Default)]
pub struct DivinePride {
    key: Option<String>,
    limiter: RateLimit,
    remembered: bool,
    credential_error: Option<String>,
}
impl DivinePride {
    pub fn set_key(&mut self, key: Option<String>) -> Result<(), String> {
        self.key = key.as_deref().map(dp::checked_key).transpose()?;
        Ok(())
    }
    pub fn restore_remembered(&mut self) {
        match credentials::read() {
            Ok(Some(key)) => {
                self.key = Some(key);
                self.remembered = true;
                self.credential_error = None;
            }
            Ok(None) => {}
            Err(error) => self.credential_error = Some(error),
        }
    }
    pub fn preference_status(&self) -> serde_json::Value {
        serde_json::json!({"configured":self.key.is_some(),"remembered":self.remembered,"credentialError":self.credential_error})
    }
    /// Only an explicit preferences save may write or delete the persistent
    /// credential. The session-only lookup UI never reads it back.
    pub fn save_preference(&mut self, key: Option<String>, remember: bool) -> Result<(), String> {
        let key = match key.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(value) => Some(dp::checked_key(value)?),
            None => self.key.clone(),
        };
        if remember {
            credentials::save(
                key.as_deref()
                    .ok_or("Divine Pride API key not configured")?,
            )?;
        } else {
            credentials::clear()?;
        }
        self.key = key;
        self.remembered = remember;
        self.credential_error = None;
        Ok(())
    }
    pub fn clear_preference(&mut self) -> Result<(), String> {
        credentials::clear()?;
        self.key = None;
        self.remembered = false;
        self.credential_error = None;
        Ok(())
    }
    pub fn lookup(&mut self, dir: &Path, id: u32, fresh: bool) -> Result<MonsterLookup, String> {
        if !fresh {
            if let Ok(value) = dp::read_cache(dir, id) {
                return Ok(value);
            }
        }
        let key = self
            .key
            .as_deref()
            .ok_or("Divine Pride API key not configured for this session")?;
        self.limiter.begin()?;
        let (status, retry, body) = network::get(id, key)?;
        match status {
            200 => dp::validate_and_cache(dir, id, &body, key),
            429 => Err(self.limiter.limited(retry)),
            401 | 403 => Err("Divine Pride API key invalid or unauthorized".into()),
            404 => Err("Divine Pride monster ID not found".into()),
            _ => Err(format!("Divine Pride API HTTP {status}")),
        }
    }
}

pub fn open_entry(kind: &str, id: &str) -> Result<(), String> {
    network::open_public(&dp::public_url(kind, id)?)
}

#[cfg(windows)]
mod network {
    use ro_host_core::divine_pride::{api_path, RESPONSE_LIMIT};
    use std::{
        ffi::c_void,
        ptr::{null, null_mut},
        time::{SystemTime, UNIX_EPOCH},
    };
    use windows_sys::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        Networking::WinHttp::*,
        System::Time::SystemTimeToFileTime,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    struct Handle(*mut c_void);
    impl Handle {
        fn new(p: *mut c_void) -> Result<Self, String> {
            if p.is_null() {
                Err("Divine Pride network connection failed".into())
            } else {
                Ok(Self(p))
            }
        }
    }
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    fn success(n: i32) -> Result<(), String> {
        if n == 0 {
            Err("Divine Pride network request failed".into())
        } else {
            Ok(())
        }
    }
    fn retry_after(header: &str) -> Option<u64> {
        let trimmed = header.trim();
        if let Ok(value) = trimmed.parse::<u64>() {
            return Some(value.max(1));
        }
        let mut date = SYSTEMTIME::default();
        let mut ft = FILETIME::default();
        unsafe {
            if WinHttpTimeToSystemTime(wide(trimmed).as_ptr(), &mut date) == 0
                || SystemTimeToFileTime(&date, &mut ft) == 0
            {
                return None;
            }
        }
        let ticks = (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime);
        let unix = ticks.checked_div(10_000_000)?.checked_sub(11_644_473_600)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
        Some(unix.saturating_sub(now).max(1))
    }
    pub fn get(id: u32, key: &str) -> Result<(u32, Option<u64>, Vec<u8>), String> {
        unsafe {
            let session = Handle::new(WinHttpOpen(
                wide("ROItemSearchApp/1.0").as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ))?;
            success(WinHttpSetTimeouts(
                session.0, 10_000, 10_000, 10_000, 10_000,
            ))?;
            let conn = Handle::new(WinHttpConnect(
                session.0,
                wide("www.divine-pride.net").as_ptr(),
                443,
                0,
            ))?;
            let path = wide(&api_path(id, key));
            let req = Handle::new(WinHttpOpenRequest(
                conn.0,
                wide("GET").as_ptr(),
                path.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            // Never follow a redirect or perform an HTTP downgrade carrying a key.
            success(WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&WINHTTP_OPTION_REDIRECT_POLICY_NEVER as *const u32).cast(),
                4,
            ))?;
            let headers =
                wide("Accept-Language: cn\r\nx-server: twRO\r\nAccept: application/json\r\n");
            success(WinHttpSendRequest(
                req.0,
                headers.as_ptr(),
                (headers.len() - 1) as u32,
                null(),
                0,
                0,
                0,
            ))?;
            success(WinHttpReceiveResponse(req.0, null_mut()))?;
            let mut status = 0u32;
            let mut len = 4u32;
            success(WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut len,
                null_mut(),
            ))?;
            if status == 429 {
                let mut buf = [0u16; 256];
                let mut size = (buf.len() * 2) as u32;
                let retry = if WinHttpQueryHeaders(
                    req.0,
                    WINHTTP_QUERY_RETRY_AFTER,
                    null(),
                    buf.as_mut_ptr().cast(),
                    &mut size,
                    null_mut(),
                ) != 0
                {
                    let length = buf.iter().position(|v| *v == 0).unwrap_or(buf.len());
                    retry_after(&String::from_utf16_lossy(&buf[..length]))
                } else {
                    None
                };
                return Ok((status, retry, vec![]));
            }
            if status != 200 {
                return Ok((status, None, vec![]));
            }
            let mut body = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let mut got = 0u32;
                success(WinHttpReadData(
                    req.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut got,
                ))?;
                if got == 0 {
                    break;
                }
                if body.len() + got as usize > RESPONSE_LIMIT {
                    return Err("Divine Pride response exceeds size limit".into());
                }
                body.extend_from_slice(&chunk[..got as usize]);
            }
            Ok((status, None, body))
        }
    }
    pub fn open_public(url: &str) -> Result<(), String> {
        // No shell interpretation, only a fixed numeric DP public URL.
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                wide("open").as_ptr(),
                wide(url).as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        if result as usize <= 32 {
            Err("Cannot open Divine Pride in the default browser".into())
        } else {
            Ok(())
        }
    }
}
#[cfg(not(windows))]
mod network {
    pub fn get(_: u32, _: &str) -> Result<(u32, Option<u64>, Vec<u8>), String> {
        Err("Native Divine Pride network lookup requires Windows".into())
    }
    pub fn open_public(url: &str) -> Result<(), String> {
        // Fixed URL, no shell; Linux development hosts may not have a browser.
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|_| "Cannot open Divine Pride in the default browser".into())
    }
}

#[cfg(windows)]
mod credentials {
    use super::dp;
    use std::ptr::null_mut;
    use windows_sys::Win32::{
        Foundation::{GetLastError, ERROR_NOT_FOUND},
        Security::Credentials::{
            CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
            CRED_TYPE_GENERIC,
        },
    };
    const TARGET: &str = "ROItemSearchApp/DivinePride";
    fn target() -> Vec<u16> {
        TARGET.encode_utf16().chain(std::iter::once(0)).collect()
    }
    pub fn read() -> Result<Option<String>, String> {
        let mut ptr = null_mut();
        let name = target();
        unsafe {
            if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) == 0 {
                return if GetLastError() == ERROR_NOT_FOUND {
                    Ok(None)
                } else {
                    Err("Cannot read saved Divine Pride credential".into())
                };
            }
            if ptr.is_null() {
                return Err("Invalid saved Divine Pride credential".into());
            }
            let record: &CREDENTIALW = &*ptr;
            let size = record.CredentialBlobSize as usize;
            let result = if size > 0 && size <= 1024 && !record.CredentialBlob.is_null() {
                std::str::from_utf8(std::slice::from_raw_parts(record.CredentialBlob, size))
                    .map_err(|_| "Invalid saved Divine Pride credential".to_owned())
                    .and_then(dp::checked_key)
                    .map(Some)
            } else {
                Err("Invalid saved Divine Pride credential".into())
            };
            CredFree(ptr.cast());
            result
        }
    }
    pub fn save(key: &str) -> Result<(), String> {
        let mut name = target();
        let mut username: Vec<u16> = "Divine Pride API"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut blob = dp::checked_key(key)?.into_bytes();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: username.as_mut_ptr(),
            ..Default::default()
        };
        let success = unsafe { CredWriteW(&credential, 0) };
        blob.fill(0);
        if success == 0 {
            Err("Cannot save Divine Pride credential".into())
        } else {
            Ok(())
        }
    }
    pub fn clear() -> Result<(), String> {
        let name = target();
        unsafe {
            if CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) != 0
                || GetLastError() == ERROR_NOT_FOUND
            {
                Ok(())
            } else {
                Err("Cannot remove saved Divine Pride credential".into())
            }
        }
    }
}
#[cfg(not(windows))]
mod credentials {
    pub fn read() -> Result<Option<String>, String> {
        Ok(None)
    }
    pub fn save(_: &str) -> Result<(), String> {
        Err("Native saved credentials are not available on this platform".into())
    }
    pub fn clear() -> Result<(), String> {
        Ok(())
    }
}
