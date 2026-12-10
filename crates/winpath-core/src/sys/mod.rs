//! Safe wrappers over the Win32 APIs the application needs.

pub mod console;
pub mod elevation;
pub mod env;
pub mod junction;
pub mod locale;
pub mod registry;
pub mod time;

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

/// NUL-terminated UTF-16 copy of `s`.
pub(crate) fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}
