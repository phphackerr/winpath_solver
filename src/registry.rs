use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::Foundation::{LPARAM, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
};
use winreg::enums::*;
use winreg::{RegKey, RegValue};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    User,
    Machine,
}

fn open_env_key(scope: Scope, write: bool) -> io::Result<RegKey> {
    let flags = if write {
        KEY_READ | KEY_WRITE
    } else {
        KEY_READ
    };
    match scope {
        Scope::User => {
            RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags("Environment", flags)
        }
        Scope::Machine => RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(
            r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
            flags,
        ),
    }
}

pub fn read_path(scope: Scope) -> io::Result<Vec<String>> {
    let key = open_env_key(scope, false)?;
    let raw: String = key.get_value("Path").unwrap_or_default();
    Ok(raw
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect())
}

pub fn write_path(scope: Scope, paths: &[String]) -> io::Result<()> {
    let key = open_env_key(scope, true)?;
    let joined = paths.join(";");

    let reg_val = RegValue {
        bytes: joined
            .encode_utf16()
            .chain(std::iter::once(0))
            .flat_map(|u| u.to_le_bytes())
            .collect(),
        vtype: REG_EXPAND_SZ,
    };

    key.set_raw_value("Path", &reg_val)?;
    broadcast_env_change();
    Ok(())
}

fn broadcast_env_change() {
    let env_wide: Vec<u16> = OsStr::new("Environment")
        .encode_wide()
        .chain(Some(0))
        .collect();
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0 as WPARAM,
            env_wide.as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            2000,
            std::ptr::null_mut(),
        );
    }
}
