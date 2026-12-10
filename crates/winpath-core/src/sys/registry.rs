//! `PATH` stored in the registry.

use super::wide;
use crate::pathlist;
use crate::scope::Scope;
use crate::store::PathStore;
use std::io;
use std::ptr;
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, LPARAM, WPARAM,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_EXPAND_SZ, RRF_NOEXPAND,
    RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};

const USER_KEY: &str = "Environment";
const SYSTEM_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
const VALUE: &str = "Path";

fn location(scope: Scope) -> (HKEY, &'static str) {
    match scope {
        Scope::User => (HKEY_CURRENT_USER, USER_KEY),
        Scope::System => (HKEY_LOCAL_MACHINE, SYSTEM_KEY),
    }
}

fn check(code: u32) -> io::Result<()> {
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}

/// [`PathStore`] backed by the Windows registry. Writes broadcast
/// `WM_SETTINGCHANGE` so Explorer and new terminals pick up the change.
#[derive(Debug, Default, Clone, Copy)]
pub struct RegistryStore;

impl RegistryStore {
    /// Raw (unexpanded) `Path` value. A missing value is an empty string;
    /// any other failure is an error, so callers never mistake an
    /// unreadable `PATH` for an empty one and overwrite it.
    pub fn read_raw(scope: Scope) -> io::Result<String> {
        let (root, subkey) = location(scope);
        let subkey = wide(subkey);
        let value = wide(VALUE);
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
        let mut buf: Vec<u16> = vec![0; 4096];
        loop {
            let mut bytes = (buf.len() * 2) as u32;
            // SAFETY: all pointers are valid; `bytes` is the buffer size in bytes.
            let code = unsafe {
                RegGetValueW(
                    root,
                    subkey.as_ptr(),
                    value.as_ptr(),
                    flags,
                    ptr::null_mut(),
                    buf.as_mut_ptr().cast(),
                    &mut bytes,
                )
            };
            match code {
                ERROR_SUCCESS => {
                    let len = (bytes as usize / 2).min(buf.len());
                    let s = &buf[..len];
                    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
                    return Ok(String::from_utf16_lossy(&s[..end]));
                }
                ERROR_FILE_NOT_FOUND => return Ok(String::new()),
                ERROR_MORE_DATA => buf.resize((bytes as usize).div_ceil(2) + 1, 0),
                other => return Err(io::Error::from_raw_os_error(other as i32)),
            }
        }
    }

    /// Writes the raw value as `REG_EXPAND_SZ` (so `%VARS%` keep working).
    pub fn write_raw(scope: Scope, value: &str) -> io::Result<()> {
        let (root, subkey) = location(scope);
        let subkey = wide(subkey);
        let name = wide(VALUE);
        let data = wide(value);
        let mut key: HKEY = ptr::null_mut();
        // SAFETY: valid NUL-terminated strings and out-pointer.
        check(unsafe { RegOpenKeyExW(root, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut key) })?;
        // SAFETY: `key` was opened above; `data` is valid for its byte length.
        let result = check(unsafe {
            RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_EXPAND_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        });
        // SAFETY: closing the key we opened.
        unsafe { RegCloseKey(key) };
        result?;
        broadcast_environment_change();
        Ok(())
    }
}

impl PathStore for RegistryStore {
    fn read(&self, scope: Scope) -> io::Result<Vec<String>> {
        Ok(pathlist::split(&Self::read_raw(scope)?))
    }

    fn write(&self, scope: Scope, entries: &[String]) -> io::Result<()> {
        Self::write_raw(scope, &pathlist::join(entries))
    }
}

/// Tells running applications that environment variables changed.
pub fn broadcast_environment_change() {
    let param = wide("Environment");
    // SAFETY: `param` outlives the call; SMTO_ABORTIFHUNG bounds the wait.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0 as WPARAM,
            param.as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            1000,
            ptr::null_mut(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_scopes() {
        // Read-only smoke test against the real registry.
        let system = RegistryStore.read(Scope::System).unwrap();
        assert!(
            !system.is_empty(),
            "System PATH is never empty on a working Windows"
        );
        RegistryStore.read(Scope::User).unwrap();
    }
}
