use std::ffi::OsStr;
use std::io;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LPARAM, WPARAM};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, SW_SHOWNORMAL, WM_SETTINGCHANGE,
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

/// Проверяет, запущено ли приложение от имени администратора (UAC Elevated)
pub fn is_admin() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }

        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);

        ok != 0 && elevation.TokenIsElevated != 0
    }
}

/// Проверяет, включен ли «Режим разработчика» в Windows
pub fn is_developer_mode() -> bool {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock")
        .and_then(|key| key.get_value::<u32, _>("AllowDevelopmentWithoutDevLicense"))
        .map(|val| val == 1)
        .unwrap_or(false)
}

/// Запускает копию текущего приложения с запросом прав администратора (UAC)
pub fn restart_as_admin() -> io::Result<()> {
    let exe_path = std::env::current_exe()?;
    let exe_wide: Vec<u16> = exe_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let verb_wide: Vec<u16> = OsStr::new("runas")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb_wide.as_ptr(),
            exe_wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };

    // По документации Win32, значение > 32 означает успешный запуск процесса
    if (result as isize) > 32 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
