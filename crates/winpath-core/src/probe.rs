//! Read-only queries about the machine that the analysis depends on.

use crate::pathlist::normalize;
use std::collections::{HashMap, HashSet};

/// Answers questions about the file system and the environment.
///
/// The real implementation is [`SystemProbe`]; tests use [`FakeProbe`].
pub trait Probe {
    /// Expands `%VAR%` references the way Windows does when it builds the
    /// process environment. Unknown variables are left untouched.
    fn expand(&self, raw: &str) -> String;

    /// Whether `path` (already expanded) is an existing directory.
    fn is_dir(&self, path: &str) -> bool;

    /// Whether `path` (already expanded) is an NTFS junction.
    fn is_junction(&self, path: &str) -> bool;
}

/// [`Probe`] backed by the real Windows APIs.
#[cfg(windows)]
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemProbe;

#[cfg(windows)]
impl Probe for SystemProbe {
    fn expand(&self, raw: &str) -> String {
        crate::sys::env::expand(raw)
    }

    fn is_dir(&self, path: &str) -> bool {
        std::path::Path::new(native_path(path).as_ref()).is_dir()
    }

    fn is_junction(&self, path: &str) -> bool {
        crate::sys::junction::is_junction(std::path::Path::new(native_path(path).as_ref()))
    }
}

/// The path as a 64-bit process would see it.
///
/// A 32-bit process on 64-bit Windows has `System32` silently redirected to
/// `SysWOW64`, so folders that exist only in the real `System32` (such as
/// `OpenSSH`) would look missing. `Sysnative` is the alias WOW64 provides to
/// reach the real folder; it exists only for 32-bit processes under WOW64.
#[cfg(windows)]
fn native_path(path: &str) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    use std::sync::OnceLock;

    if cfg!(target_pointer_width = "64") {
        return Cow::Borrowed(path);
    }
    static WINDIR: OnceLock<Option<String>> = OnceLock::new();
    let windir = WINDIR.get_or_init(|| {
        let dir = crate::sys::env::expand("%SystemRoot%");
        let sysnative = std::path::Path::new(&dir).join("Sysnative");
        (!dir.contains('%') && sysnative.is_dir()).then_some(dir)
    });
    match windir.as_deref().and_then(|w| redirect_system32(path, w)) {
        Some(p) => Cow::Owned(p),
        None => Cow::Borrowed(path),
    }
}

/// `C:\Windows\System32\x` → `C:\Windows\Sysnative\x` (case-insensitive);
/// `None` for paths outside `System32`.
#[cfg_attr(not(windows), allow(dead_code))]
fn redirect_system32(path: &str, windir: &str) -> Option<String> {
    let prefix = format!("{}\\system32", windir.trim_end_matches(['\\', '/']));
    let head = path.get(..prefix.len())?;
    let rest = &path[prefix.len()..];
    let at_boundary = rest.is_empty() || rest.starts_with(['\\', '/']);
    (head.eq_ignore_ascii_case(&prefix) && at_boundary).then(|| {
        format!(
            "{}\\Sysnative{rest}",
            &prefix[..prefix.len() - "\\system32".len()]
        )
    })
}

/// In-memory [`Probe`] for tests and dry runs.
#[derive(Debug, Default, Clone)]
pub struct FakeProbe {
    dirs: HashSet<String>,
    junctions: HashSet<String>,
    vars: HashMap<String, String>,
}

impl FakeProbe {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers existing directories.
    pub fn with_dirs<I: IntoIterator<Item = S>, S: AsRef<str>>(mut self, dirs: I) -> Self {
        self.dirs
            .extend(dirs.into_iter().map(|d| normalize(d.as_ref())));
        self
    }

    /// Registers junctions (they also count as existing directories).
    pub fn with_junctions<I: IntoIterator<Item = S>, S: AsRef<str>>(mut self, links: I) -> Self {
        for link in links {
            let key = normalize(link.as_ref());
            self.dirs.insert(key.clone());
            self.junctions.insert(key);
        }
        self
    }

    /// Defines an environment variable used by [`Probe::expand`].
    pub fn with_var(mut self, name: &str, value: &str) -> Self {
        self.vars.insert(name.to_lowercase(), value.to_string());
        self
    }
}

impl Probe for FakeProbe {
    fn expand(&self, raw: &str) -> String {
        let mut out = String::new();
        let mut rest = raw;
        while let Some(start) = rest.find('%') {
            let after = &rest[start + 1..];
            match after.find('%') {
                Some(end) => match self.vars.get(&after[..end].to_lowercase()) {
                    Some(value) => {
                        out.push_str(&rest[..start]);
                        out.push_str(value);
                        rest = &after[end + 1..];
                    }
                    None => {
                        out.push_str(&rest[..=start]);
                        rest = after;
                    }
                },
                None => break,
            }
        }
        out.push_str(rest);
        out
    }

    fn is_dir(&self, path: &str) -> bool {
        self.dirs.contains(&normalize(path))
    }

    fn is_junction(&self, path: &str) -> bool {
        self.junctions.contains(&normalize(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system32_is_redirected_to_sysnative() {
        let w = r"C:\Windows";
        assert_eq!(
            redirect_system32(r"C:\Windows\System32\OpenSSH\", w).as_deref(),
            Some(r"C:\Windows\Sysnative\OpenSSH\")
        );
        assert_eq!(
            redirect_system32(r"c:\windows\system32", w).as_deref(),
            Some(r"C:\Windows\Sysnative")
        );
        assert_eq!(redirect_system32(r"C:\Windows\System32x", w), None);
        assert_eq!(redirect_system32(r"C:\Windows\SysWOW64", w), None);
        assert_eq!(redirect_system32(r"D:\Tools", w), None);
        assert_eq!(redirect_system32(r"C:\Wi", w), None);
    }

    #[test]
    fn fake_expand() {
        let p = FakeProbe::new().with_var("SystemRoot", r"C:\Windows");
        assert_eq!(p.expand(r"%SYSTEMROOT%\system32"), r"C:\Windows\system32");
        assert_eq!(p.expand(r"%NOPE%\x"), r"%NOPE%\x");
        assert_eq!(p.expand(r"C:\100%"), r"C:\100%");
        assert_eq!(p.expand(r"%NOPE%%SystemRoot%"), r"%NOPE%C:\Windows");
    }

    #[test]
    fn fake_dirs_are_case_insensitive() {
        let p = FakeProbe::new()
            .with_dirs([r"C:\Tools"])
            .with_junctions([r"C:\bin\x"]);
        assert!(p.is_dir(r"c:\tools\"));
        assert!(p.is_dir(r"C:\bin\X"));
        assert!(p.is_junction(r"C:\BIN\x"));
        assert!(!p.is_junction(r"C:\Tools"));
    }
}
