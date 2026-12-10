//! Parsing, serialising and comparing `PATH` strings.

/// Many tools (old `cmd.exe` builds, `setx`, some installers) silently
/// truncate `PATH` beyond this many characters.
pub const LEGACY_LIMIT: usize = 2047;

/// Hard limit for an environment variable value, in UTF-16 code units.
pub const MAX_LEN: usize = 32_767;

/// Splits a raw `PATH` value into entries.
///
/// Empty entries are dropped and whitespace is trimmed. Double quotes group
/// text, so `"C:\a;b"` is a single entry (`C:\a;b`), mirroring how
/// `cmd.exe` and `CreateProcess` interpret the variable.
pub fn split(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in raw.chars() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => push_entry(&mut out, &mut current),
            _ => current.push(c),
        }
    }
    push_entry(&mut out, &mut current);
    out
}

fn push_entry(out: &mut Vec<String>, current: &mut String) {
    let trimmed = current.trim();
    if !trimmed.is_empty() {
        out.push(trimmed.to_string());
    }
    current.clear();
}

/// Joins entries back into a `PATH` value. Entries that contain `;` are
/// quoted, empty entries are skipped. Inverse of [`split`].
pub fn join<S: AsRef<str>>(entries: &[S]) -> String {
    let mut out = String::new();
    for entry in entries.iter().map(|e| clean(e.as_ref())) {
        if entry.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(';');
        }
        if entry.contains(';') {
            out.push('"');
            out.push_str(&entry);
            out.push('"');
        } else {
            out.push_str(&entry);
        }
    }
    out
}

/// Trims whitespace and surrounding quotes from a user-supplied entry.
pub fn clean(entry: &str) -> String {
    entry.trim().trim_matches('"').trim().to_string()
}

/// Comparison key: case-insensitive, `/` treated as `\`, trailing
/// separators removed (but `C:\` stays a drive root).
pub fn normalize(path: &str) -> String {
    let mut s = clean(path).replace('/', "\\");
    while s.ends_with('\\') && !is_drive_root(&s) && s.len() > 1 {
        s.pop();
    }
    s.to_lowercase()
}

fn is_drive_root(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
}

/// Length of the joined value in UTF-16 code units — the unit Windows limits
/// are expressed in (a Cyrillic letter is 1 unit, not 2 bytes).
pub fn joined_len<S: AsRef<str>>(entries: &[S]) -> usize {
    join(entries).encode_utf16().count()
}

/// Length of a single entry in UTF-16 code units.
pub fn entry_len(entry: &str) -> usize {
    entry.encode_utf16().count()
}

/// Whether the entry references an environment variable such as `%JAVA_HOME%`.
pub fn has_env_vars(entry: &str) -> bool {
    // Segments between successive `%` signs; odd-indexed ones are candidate names.
    entry
        .split('%')
        .collect::<Vec<_>>()
        .windows(3)
        .step_by(2)
        .any(|w| is_var_name(w[1]))
}

fn is_var_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['\\', '/', ':'])
}

/// Whether `path` equals `dir` or lies inside it (component-wise,
/// case-insensitive). `C:\bin2` is *not* inside `C:\bin`.
pub fn is_within(path: &str, dir: &str) -> bool {
    let path = normalize(path);
    let dir = normalize(dir);
    if dir.is_empty() {
        return false;
    }
    if path == dir {
        return true;
    }
    let prefix = if dir.ends_with('\\') {
        dir
    } else {
        format!("{dir}\\")
    };
    path.starts_with(&prefix)
}

/// Whether the path is an absolute local drive path such as `D:\tools`.
pub fn is_local_absolute(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_basic() {
        assert_eq!(
            split(r"C:\a; C:\b ;;C:\c;"),
            vec![r"C:\a", r"C:\b", r"C:\c"]
        );
        assert!(split("").is_empty());
        assert!(split(" ; ; ").is_empty());
    }

    #[test]
    fn split_respects_quotes() {
        assert_eq!(
            split(r#"C:\x;"C:\with;semi";D:\y"#),
            vec![r"C:\x", r"C:\with;semi", r"D:\y"]
        );
    }

    #[test]
    fn join_quotes_semicolons_and_roundtrips() {
        let entries = vec![
            r"C:\x".to_string(),
            r"C:\with;semi".into(),
            "  ".into(),
            r"D:\y".into(),
        ];
        let joined = join(&entries);
        assert_eq!(joined, r#"C:\x;"C:\with;semi";D:\y"#);
        assert_eq!(split(&joined), vec![r"C:\x", r"C:\with;semi", r"D:\y"]);
    }

    #[test]
    fn normalize_cases() {
        assert_eq!(normalize(r"C:\Tools\"), r"c:\tools");
        assert_eq!(normalize("C:/Tools//"), r"c:\tools");
        assert_eq!(normalize(r"C:\"), r"c:\");
        assert_eq!(normalize(r#" "C:\Program Files" "#), r"c:\program files");
    }

    #[test]
    fn length_counts_utf16_units() {
        assert_eq!(joined_len(&["C:\\Инструменты"]), 14);
        assert_eq!(joined_len(&["a", "b"]), 3);
        assert_eq!(joined_len::<&str>(&[]), 0);
    }

    #[test]
    fn env_var_detection() {
        assert!(has_env_vars(r"%SystemRoot%\system32"));
        assert!(has_env_vars(r"C:\%A%\%B%"));
        assert!(!has_env_vars(r"C:\100%"));
        assert!(!has_env_vars(r"C:\50%off\%"));
        assert!(!has_env_vars(r"C:\plain"));
    }

    #[test]
    fn within_is_component_wise() {
        assert!(is_within(r"C:\bin\git", r"C:\bin"));
        assert!(is_within(r"c:\BIN", r"C:\bin\"));
        assert!(!is_within(r"C:\binaries", r"C:\bin"));
        assert!(is_within(r"C:\x", r"C:\"));
        assert!(!is_within(r"C:\x", ""));
    }

    #[test]
    fn local_absolute() {
        assert!(is_local_absolute(r"D:\x"));
        assert!(!is_local_absolute(r"\\server\share"));
        assert!(!is_local_absolute(r"relative\dir"));
        assert!(!is_local_absolute("C:"));
    }
}
