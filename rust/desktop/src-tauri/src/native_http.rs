//! Shared bounded native HTTPS stream. Source authority, credentials, response
//! limits and redirect policies are decided by each native service, not UI.
#[cfg(windows)]
mod platform {
    use std::{
        ffi::c_void,
        io::{self, Read},
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::Networking::WinHttp::*;

    struct Handle(*mut c_void);
    impl Handle {
        fn new(p: *mut c_void) -> Result<Self, String> {
            if p.is_null() {
                Err("HTTPS connection failed".into())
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
    pub(crate) fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    fn success(n: i32) -> Result<(), String> {
        if n == 0 {
            Err("HTTPS request failed".into())
        } else {
            Ok(())
        }
    }

    struct Body {
        request: Handle,
        _connection: Handle,
        _session: Handle,
    }
    impl Read for Body {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if buf.is_empty() {
                return Ok(0);
            }
            let mut received = 0u32;
            let count = buf.len().min(u32::MAX as usize) as u32;
            if unsafe {
                WinHttpReadData(
                    self.request.0,
                    buf.as_mut_ptr().cast(),
                    count,
                    &mut received,
                )
            } == 0
            {
                return Err(io::Error::other("HTTPS stream read failed"));
            }
            Ok(received as usize)
        }
    }
    pub(crate) struct Response {
        pub status: u32,
        pub content_range: Option<String>,
        pub retry_after: Option<String>,
        pub body: Box<dyn Read>,
    }
    fn header(request: &Handle, query: u32) -> Option<String> {
        let mut buf = [0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        if unsafe {
            WinHttpQueryHeaders(
                request.0,
                query,
                null(),
                buf.as_mut_ptr().cast(),
                &mut size,
                null_mut(),
            )
        } == 0
        {
            return None;
        }
        let n = buf.iter().position(|v| *v == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]))
    }
    pub(crate) fn get(
        url: &str,
        headers: &str,
        allow_https_redirects: bool,
    ) -> Result<Response, String> {
        let url = url::Url::parse(url).map_err(|_| "invalid HTTPS URL")?;
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
        {
            return Err("HTTPS URL with no credentials or fragment required".into());
        }
        let host = url.host_str().ok_or("HTTPS host missing")?;
        let path = match url.query() {
            Some(q) => format!("{}?{q}", url.path()),
            None => url.path().to_owned(),
        };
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
            let connection = Handle::new(WinHttpConnect(
                session.0,
                wide(host).as_ptr(),
                url.port_or_known_default().ok_or("HTTPS port missing")?,
                0,
            ))?;
            let request = Handle::new(WinHttpOpenRequest(
                connection.0,
                wide("GET").as_ptr(),
                wide(&path).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            let policy = if allow_https_redirects {
                WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP
            } else {
                WINHTTP_OPTION_REDIRECT_POLICY_NEVER
            };
            success(WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&policy as *const u32).cast(),
                4,
            ))?;
            let max_redirects = 5u32;
            success(WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS,
                (&max_redirects as *const u32).cast(),
                4,
            ))?;
            let headers = wide(headers);
            success(WinHttpSendRequest(
                request.0,
                headers.as_ptr(),
                (headers.len() - 1) as u32,
                null(),
                0,
                0,
                0,
            ))?;
            success(WinHttpReceiveResponse(request.0, null_mut()))?;
            let mut status = 0u32;
            let mut len = 4u32;
            success(WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut len,
                null_mut(),
            ))?;
            let content_range = header(&request, WINHTTP_QUERY_CONTENT_RANGE);
            let retry_after = header(&request, WINHTTP_QUERY_RETRY_AFTER);
            Ok(Response {
                status,
                content_range,
                retry_after,
                body: Box::new(Body {
                    request,
                    _connection: connection,
                    _session: session,
                }),
            })
        }
    }
}

#[cfg(windows)]
pub(crate) use platform::{get, wide};

#[cfg(windows)]
pub(crate) struct UpdateTransport;
#[cfg(windows)]
impl ro_host_core::updater::download::Transport for UpdateTransport {
    fn get(
        &mut self,
        url: &str,
        range: Option<(u64, u64)>,
    ) -> Result<ro_host_core::updater::download::Response, String> {
        let mut headers = String::from("Accept-Encoding: identity\r\n");
        if url.starts_with("https://api.github.com/") {
            headers.push_str("Accept: application/vnd.github+json\r\n");
        }
        if let Some((start, end)) = range {
            headers.push_str(&format!("Range: bytes={start}-{end}\r\n"));
        }
        // Updater carries no credentials. A release asset may redirect to an
        // HTTPS CDN; never permit a downgrade or unlimited redirect chain.
        let response = get(url, &headers, true)?;
        Ok(ro_host_core::updater::download::Response {
            status: response.status,
            content_range: response.content_range,
            body: response.body,
        })
    }
}

#[cfg(not(windows))]
pub(crate) struct UpdateTransport;
#[cfg(not(windows))]
impl ro_host_core::updater::download::Transport for UpdateTransport {
    fn get(
        &mut self,
        _: &str,
        _: Option<(u64, u64)>,
    ) -> Result<ro_host_core::updater::download::Response, String> {
        Err("native updater transport is available on Windows".into())
    }
}
