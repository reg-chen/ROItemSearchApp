//! User-initiated HTTPS monster providers. Neither URLs nor stored credentials
//! are caller-controlled or returned to a renderer.
use ro_host_core::monster_api::{MonsterLookupOutcome, Provider, RateLimit};
use std::path::Path;

#[derive(Default)]
struct CredentialSession {
    provider: Provider,
    key: Option<String>,
    limiter: RateLimit,
    remembered: bool,
    credential_error: Option<String>,
}
impl CredentialSession {
    pub fn set_key(&mut self, key: Option<String>) -> Result<(), String> {
        self.key = key
            .as_deref()
            .map(|key| self.provider.checked_key(key))
            .transpose()?;
        Ok(())
    }
    pub fn restore_remembered(&mut self) {
        match credentials::read(self.provider) {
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
            Some(value) => Some(self.provider.checked_key(value)?),
            None => self.key.clone(),
        };
        if remember {
            credentials::save(
                self.provider,
                key.as_deref()
                    .ok_or_else(|| format!("{} API key not configured", self.provider.name()))?,
            )?;
        } else {
            credentials::clear(self.provider)?;
        }
        self.key = key;
        self.remembered = remember;
        self.credential_error = None;
        Ok(())
    }
    pub fn clear_preference(&mut self) -> Result<(), String> {
        credentials::clear(self.provider)?;
        self.key = None;
        self.remembered = false;
        self.credential_error = None;
        Ok(())
    }
    pub fn lookup(
        &mut self,
        dir: &Path,
        id: u32,
        fresh: bool,
        local: Option<&ro_core::monster::Monster>,
    ) -> Result<MonsterLookupOutcome, String> {
        if !fresh {
            if let Ok(value) = self.provider.read_cache(dir, id) {
                return Ok(MonsterLookupOutcome::Full(Box::new(value)));
            }
        }
        let body = self.fetch(id)?;
        self.provider
            .inspect_response(id, &body, self.key.as_deref().unwrap_or_default(), local)
    }
    /// Both ordinary and drop lookups share the same rate limiter/credential.
    fn fetch(&mut self, id: u32) -> Result<Vec<u8>, String> {
        let key = self.key.as_deref().ok_or_else(|| {
            format!(
                "{} API key not configured for this session",
                self.provider.name()
            )
        })?;
        self.limiter
            .begin()
            .map_err(|e| format!("{} {e}", self.provider.name()))?;
        let (status, retry, body) = network::get(self.provider, id, key)?;
        match status {
            200 => Ok(body),
            429 => Err(format!(
                "{} {}",
                self.provider.name(),
                self.limiter.limited(retry)
            )),
            401 | 403 => Err(format!(
                "{} API key invalid or unauthorized",
                self.provider.name()
            )),
            404 => Err(format!("{} monster ID not found", self.provider.name())),
            _ => Err(format!("{} API HTTP {status}", self.provider.name())),
        }
    }
    fn fetch_drops(
        &mut self,
        root: &Path,
        id: u32,
    ) -> Result<ro_host_core::monster_api::DropLookup, String> {
        let body = self.fetch(id)?;
        ro_host_core::monster_api::validate_and_cache_drops(
            root,
            id,
            self.provider,
            &body,
            self.key.as_deref().unwrap_or_default(),
        )
    }
}

pub struct MonsterApis {
    active: Provider,
    dp: CredentialSession,
    ragna: CredentialSession,
}
impl Default for MonsterApis {
    fn default() -> Self {
        Self {
            active: Provider::DivinePride,
            dp: CredentialSession::default(),
            ragna: CredentialSession {
                provider: Provider::RagnaPlace,
                ..Default::default()
            },
        }
    }
}
impl MonsterApis {
    pub fn active(&self) -> Provider {
        self.active
    }
    pub fn restore_remembered(&mut self, root: Option<&Path>) {
        self.dp.restore_remembered();
        self.ragna.restore_remembered();
        if let Some(root) = root {
            self.active = self.active.restore_selection(root);
        }
    }
    pub fn select(&mut self, provider: Provider, root: &Path) -> Result<(), String> {
        provider.save_selection(root)?;
        self.active = provider;
        Ok(())
    }
    fn session(&mut self, provider: Provider) -> &mut CredentialSession {
        match provider {
            Provider::DivinePride => &mut self.dp,
            Provider::RagnaPlace => &mut self.ragna,
        }
    }
    pub fn preference_status(&self) -> serde_json::Value {
        serde_json::json!({"active":self.active,"divine_pride":self.dp.preference_status(),"ragnaplace":self.ragna.preference_status()})
    }
    pub fn save_preference(
        &mut self,
        provider: Provider,
        key: Option<String>,
        remember: bool,
    ) -> Result<(), String> {
        self.session(provider).save_preference(key, remember)
    }
    pub fn clear_preference(&mut self, provider: Provider) -> Result<(), String> {
        self.session(provider).clear_preference()
    }
    pub fn set_key(&mut self, key: Option<String>) -> Result<(), String> {
        self.dp.set_key(key)
    }
    pub fn lookup(
        &mut self,
        root: &Path,
        id: u32,
        fresh: bool,
        local: Option<&ro_core::monster::Monster>,
    ) -> Result<MonsterLookupOutcome, String> {
        self.session(self.active).lookup(root, id, fresh, local)
    }
    pub fn drops(
        &mut self,
        root: &Path,
        data: Option<&Path>,
        id: u32,
        fresh: bool,
    ) -> Result<ro_host_core::monster_api::DropLookup, String> {
        if !fresh {
            if let Ok(cached) = ro_host_core::monster_api::read_drop_cache(root, id, self.active) {
                return Ok(cached);
            }
            if let Some(local) =
                data.and_then(|path| ro_host_core::monster_api::read_local_drops(path, id).ok())
            {
                return Ok(local);
            }
        }
        self.session(self.active).fetch_drops(root, id)
    }
}
pub fn open_entry(provider: Provider, kind: &str, id: &str) -> Result<(), String> {
    network::open_public(&provider.public_url(kind, id)?)
}

#[cfg(windows)]
mod network {
    use ro_host_core::monster_api::{Provider, RESPONSE_LIMIT};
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
                Err("Monster API network connection failed".into())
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
            Err("Monster API network request failed".into())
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
    pub fn get(
        provider: Provider,
        id: u32,
        key: &str,
    ) -> Result<(u32, Option<u64>, Vec<u8>), String> {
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
                wide(provider.host()).as_ptr(),
                443,
                0,
            ))?;
            let (path, request_headers) = provider.request(id, key);
            let path = wide(&path);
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
            let headers = wide(&request_headers);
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
                    return Err("Monster API response exceeds size limit".into());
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
            Err("Cannot open database in the default browser".into())
        } else {
            Ok(())
        }
    }
}
#[cfg(not(windows))]
mod network {
    pub fn get(_: super::Provider, _: u32, _: &str) -> Result<(u32, Option<u64>, Vec<u8>), String> {
        Err("Native monster API lookup requires Windows".into())
    }
    pub fn open_public(url: &str) -> Result<(), String> {
        // Fixed URL, no shell; Linux development hosts may not have a browser.
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|_| "Cannot open database in the default browser".into())
    }
}

#[cfg(windows)]
mod credentials {
    use super::Provider;
    use std::ptr::null_mut;
    use windows_sys::Win32::{
        Foundation::{GetLastError, ERROR_NOT_FOUND},
        Security::Credentials::{
            CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
            CRED_TYPE_GENERIC,
        },
    };
    fn target(provider: Provider) -> Vec<u16> {
        provider
            .credential_target()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect()
    }
    pub fn read(provider: Provider) -> Result<Option<String>, String> {
        let mut ptr = null_mut();
        let name = target(provider);
        unsafe {
            if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) == 0 {
                return if GetLastError() == ERROR_NOT_FOUND {
                    Ok(None)
                } else {
                    Err("Cannot read saved monster API credential".into())
                };
            }
            if ptr.is_null() {
                return Err("Invalid saved monster API credential".into());
            }
            let record: &CREDENTIALW = &*ptr;
            let size = record.CredentialBlobSize as usize;
            let result = if size > 0 && size <= 1024 && !record.CredentialBlob.is_null() {
                std::str::from_utf8(std::slice::from_raw_parts(record.CredentialBlob, size))
                    .map_err(|_| "Invalid saved monster API credential".to_owned())
                    .and_then(|key| provider.checked_key(key))
                    .map(Some)
            } else {
                Err("Invalid saved monster API credential".into())
            };
            CredFree(ptr.cast());
            result
        }
    }
    pub fn save(provider: Provider, key: &str) -> Result<(), String> {
        let mut name = target(provider);
        let mut username: Vec<u16> = provider
            .name()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut blob = provider.checked_key(key)?.into_bytes();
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
            Err("Cannot save monster API credential".into())
        } else {
            Ok(())
        }
    }
    pub fn clear(provider: Provider) -> Result<(), String> {
        let name = target(provider);
        unsafe {
            if CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) != 0
                || GetLastError() == ERROR_NOT_FOUND
            {
                Ok(())
            } else {
                Err("Cannot remove saved monster API credential".into())
            }
        }
    }
}
#[cfg(not(windows))]
mod credentials {
    pub fn read(_: super::Provider) -> Result<Option<String>, String> {
        Ok(None)
    }
    pub fn save(_: super::Provider, _: &str) -> Result<(), String> {
        Err("Native saved credentials are not available on this platform".into())
    }
    pub fn clear(_: super::Provider) -> Result<(), String> {
        Ok(())
    }
}
