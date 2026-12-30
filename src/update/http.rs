use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Networking::WinHttp::*;
use windows::core::{Error, HSTRING, Result, w};

struct Internet(*mut c_void);

impl Internet {
    fn new(handle: *mut c_void) -> Result<Self> {
        if handle.is_null() {
            return Err(Error::from_thread());
        }
        Ok(Self(handle))
    }
}

impl Drop for Internet {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

// Use Windows' TLS verification and proxy configuration. Never follow HTTP downgrades.
pub(super) fn get(host: &str, path: &str, limit: usize) -> Result<Vec<u8>> {
    let agent = HSTRING::from(concat!(
        "BluetoothHeadsetAutoConnect/",
        env!("CARGO_PKG_VERSION")
    ));
    let host = HSTRING::from(host);
    let path = HSTRING::from(path);
    unsafe {
        let session = Internet::new(WinHttpOpen(
            &agent,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            None,
            None,
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 8000, 10000, 10000, 20000)?;
        let connection = Internet::new(WinHttpConnect(session.0, &host, 443, 0))?;
        let request = Internet::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &path,
            None,
            None,
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP.to_ne_bytes();
        WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&policy),
        )?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, null_mut())?;
        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some((&raw mut status).cast()),
            &mut size,
            null_mut(),
        )?;
        if status != 200 {
            return Err(Error::new(E_FAIL, format!("{host} 返回 HTTP {status}。")));
        }
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 32 * 1024];
        loop {
            let mut read = 0;
            WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut read,
            )?;
            if read == 0 {
                return Ok(bytes);
            }
            if bytes.len() + read as usize > limit {
                return Err(Error::new(E_FAIL, "下载文件超出预期大小。"));
            }
            bytes.extend_from_slice(&buffer[..read as usize]);
        }
    }
}
