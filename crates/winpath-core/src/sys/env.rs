//! Environment variable expansion.

use super::wide;
use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;

/// Expands `%VAR%` references using the current process environment.
/// Unknown variables stay as they are; on failure the input is returned.
pub fn expand(raw: &str) -> String {
    if !raw.contains('%') {
        return raw.to_string();
    }
    let src = wide(raw);
    let mut buf: Vec<u16> = vec![0; raw.len() + 64];
    loop {
        // SAFETY: `src` is NUL-terminated and `buf` is valid for `buf.len()` u16s.
        let needed =
            unsafe { ExpandEnvironmentStringsW(src.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) }
                as usize;
        if needed == 0 {
            return raw.to_string();
        }
        if needed <= buf.len() {
            return String::from_utf16_lossy(&buf[..needed - 1]);
        }
        buf.resize(needed, 0);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn expands_known_and_keeps_unknown() {
        let root = std::env::var("SystemRoot").unwrap();
        assert_eq!(super::expand(r"%SystemRoot%\x"), format!(r"{root}\x"));
        assert_eq!(
            super::expand(r"%WINPATH_SURELY_UNDEFINED%\x"),
            r"%WINPATH_SURELY_UNDEFINED%\x"
        );
        assert_eq!(super::expand(r"C:\plain"), r"C:\plain");
    }
}
