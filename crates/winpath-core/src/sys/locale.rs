//! The user's Windows display language.

use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};

/// ISO 639-1 code of the Windows UI language (`"ru"`, `"en"`, `"de"`…),
/// or `None` if it cannot be determined.
pub fn ui_language() -> Option<String> {
    // SAFETY: no arguments; returns a LANGID.
    let langid = unsafe { GetUserDefaultUILanguage() };
    let mut buf = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
    // SAFETY: `buf` is valid for its length; a LANGID is a valid LCID.
    let len = unsafe { LCIDToLocaleName(u32::from(langid), buf.as_mut_ptr(), buf.len() as i32, 0) };
    if len <= 1 {
        return None;
    }
    let name = String::from_utf16_lossy(&buf[..len as usize - 1]);
    primary_subtag(&name)
}

/// `"ru-RU"` → `"ru"`.
fn primary_subtag(locale: &str) -> Option<String> {
    let code = locale.split(['-', '_']).next()?.to_ascii_lowercase();
    (!code.is_empty()).then_some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtags() {
        assert_eq!(primary_subtag("ru-RU").as_deref(), Some("ru"));
        assert_eq!(primary_subtag("en").as_deref(), Some("en"));
        assert_eq!(primary_subtag("zh_Hans_CN").as_deref(), Some("zh"));
        assert_eq!(primary_subtag(""), None);
    }

    #[test]
    fn detects_something() {
        let lang = ui_language().expect("Windows always has a UI language");
        assert_eq!(lang.len(), 2, "{lang}");
    }
}
