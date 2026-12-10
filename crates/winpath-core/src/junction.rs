//! Shortening long entries with NTFS junctions.
//!
//! A long folder such as `C:\Program Files\LLVM\bin` is linked as
//! `C:\bin\LLVM_bin`, and the short link goes into `PATH` instead.

use std::path::Path;

/// Folder names too generic to identify a tool on their own.
const GENERIC_NAMES: &[&str] = &[
    "bin", "cmd", "shims", "tools", "current", "latest", "64", "x64", "sbin", "scripts",
];

/// Readable link name for a target folder: `...\LLVM\bin` → `LLVM_bin`.
pub fn link_name(target: &str) -> String {
    let path = Path::new(target.trim_end_matches(['\\', '/']));
    let last = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let raw = if last.is_empty() {
        "tool".to_string()
    } else if GENERIC_NAMES.iter().any(|g| last.eq_ignore_ascii_case(g)) {
        match path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
        {
            Some(parent) => format!("{parent}_{last}"),
            None => last.to_string(),
        }
    } else {
        last.to_string()
    };
    raw.chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Result of [`expand`].
#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expanded {
    /// The folder the junction pointed to.
    pub target: String,
    /// Whether the junction itself was deleted.
    pub link_removed: bool,
}

/// Creates (or reuses) a junction for `target` inside `dir` and returns the
/// short path.
#[cfg(windows)]
pub fn compress(target: &str, dir: &str) -> std::io::Result<String> {
    use crate::sys::junction as sys;
    use std::io::{Error, ErrorKind};
    use std::path::PathBuf;

    if !sys::supports_junctions(Path::new(dir)) {
        return Err(Error::new(
            ErrorKind::Unsupported,
            format!("the drive of '{dir}' does not support NTFS junctions"),
        ));
    }
    let target_path = PathBuf::from(target);
    if !target_path.is_dir() {
        return Err(Error::new(
            ErrorKind::NotFound,
            format!("'{target}' is not an existing folder"),
        ));
    }
    std::fs::create_dir_all(dir)?;

    let base = link_name(target);
    let target_key = crate::pathlist::normalize(target);
    for n in 0.. {
        let name = if n == 0 {
            base.clone()
        } else {
            format!("{base}_{n}")
        };
        let link = Path::new(dir).join(&name);
        // `symlink_metadata` also sees dangling junctions that `exists()` misses.
        if std::fs::symlink_metadata(&link).is_err() {
            sys::create(&target_path, &link)?;
            return Ok(link.to_string_lossy().into_owned());
        }
        if let Ok(existing) = sys::target(&link)
            && crate::pathlist::normalize(&existing.to_string_lossy()) == target_key
        {
            return Ok(link.to_string_lossy().into_owned());
        }
    }
    unreachable!("ran out of link names")
}

/// Resolves a junction back to its target. The link is deleted only when it
/// lives inside `managed_dir` (i.e. we created it) and `remove_link` is set —
/// junctions owned by other tools (e.g. Scoop's `current`) are never touched.
#[cfg(windows)]
pub fn expand(link: &str, managed_dir: &str, remove_link: bool) -> std::io::Result<Expanded> {
    use crate::sys::junction as sys;
    let target = sys::target(Path::new(link))?.to_string_lossy().into_owned();
    let link_removed = remove_link && crate::pathlist::is_within(link, managed_dir);
    if link_removed {
        std::fs::remove_dir(link)?;
    }
    Ok(Expanded {
        target,
        link_removed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(link_name(r"C:\Program Files\LLVM\bin"), "LLVM_bin");
        assert_eq!(link_name(r"C:\Program Files\LLVM\bin\"), "LLVM_bin");
        assert_eq!(link_name(r"C:\Program Files\Git\cmd"), "Git_cmd");
        assert_eq!(link_name(r"C:\Program Files\nodejs"), "nodejs");
        assert_eq!(link_name(r"C:\Program Files (x86)\Some Tool"), "Some_Tool");
        assert_eq!(link_name(r"C:\Утилиты\bin"), "Утилиты_bin");
        assert_eq!(link_name(r"C:\"), "tool");
    }
}
