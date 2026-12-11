//! Diagnostics for a `PATH` list: missing folders, duplicates, entries
//! shared with the other scope, and candidates for shortening.

use crate::pathlist::{self, normalize};
use crate::probe::Probe;
use std::collections::{HashMap, HashSet};

/// The most important problem of an entry, used for colouring and filtering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    Ok,
    /// The folder does not exist.
    Missing,
    /// An earlier entry in the same list resolves to the same folder.
    Duplicate,
    /// The other scope already contains this folder.
    Shared,
}

impl Status {
    pub fn is_issue(self) -> bool {
        self != Status::Ok
    }
}

/// Diagnostics for one entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntryInfo {
    /// The entry with environment variables expanded.
    pub expanded: String,
    pub exists: bool,
    pub is_junction: bool,
    pub has_vars: bool,
    /// Index of the first entry this one duplicates.
    pub duplicate_of: Option<usize>,
    pub in_other_scope: bool,
    /// Can be replaced by a short junction (see [`CompressPolicy`]).
    pub compressible: bool,
    /// A junction this tool created (inside [`CompressPolicy::junction_dir`]),
    /// so it can be expanded back. Junctions installed by other software
    /// (e.g. Oracle's `javapath`) are left as they are.
    pub expandable: bool,
    /// Length of the raw entry in UTF-16 code units.
    pub len: usize,
}

impl EntryInfo {
    pub fn status(&self) -> Status {
        if !self.exists {
            Status::Missing
        } else if self.duplicate_of.is_some() {
            Status::Duplicate
        } else if self.in_other_scope {
            Status::Shared
        } else {
            Status::Ok
        }
    }
}

/// Diagnostics for a whole list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Analysis {
    pub entries: Vec<EntryInfo>,
    /// Length of the joined value in UTF-16 code units.
    pub length: usize,
}

/// Per-category counters, convenient for badges and reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub total: usize,
    pub missing: usize,
    pub duplicates: usize,
    pub shared: usize,
    pub compressible: usize,
    pub junctions: usize,
    pub issues: usize,
}

impl Analysis {
    pub fn counts(&self) -> Counts {
        let mut c = Counts {
            total: self.entries.len(),
            ..Counts::default()
        };
        for e in &self.entries {
            c.missing += usize::from(!e.exists);
            c.duplicates += usize::from(e.duplicate_of.is_some());
            c.shared += usize::from(e.in_other_scope);
            c.compressible += usize::from(e.compressible);
            c.junctions += usize::from(e.is_junction);
            c.issues += usize::from(e.status().is_issue());
        }
        c
    }

    pub fn over_legacy_limit(&self) -> bool {
        self.length > pathlist::LEGACY_LIMIT
    }
}

/// Rules deciding which entries may be replaced by a short junction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressPolicy {
    /// Folder that holds the generated junctions, e.g. `C:\bin`.
    pub junction_dir: String,
    /// Entries shorter than this (UTF-16 units) are left alone.
    pub min_len: usize,
    /// Folders that must never be redirected (may contain `%VARS%`).
    pub protected: Vec<String>,
}

impl CompressPolicy {
    pub fn new(junction_dir: impl Into<String>, min_len: usize) -> Self {
        Self {
            junction_dir: junction_dir.into(),
            min_len,
            protected: vec!["%SystemRoot%".into(), r"C:\Windows".into()],
        }
    }

    fn allows(&self, raw: &str, info: &EntryInfo, probe: &dyn Probe) -> bool {
        info.exists
            && !info.is_junction
            && !info.has_vars
            && info.len >= self.min_len
            && pathlist::is_local_absolute(&info.expanded)
            && !pathlist::is_within(&info.expanded, &self.junction_dir)
            && !self
                .protected
                .iter()
                .any(|p| pathlist::is_within(&info.expanded, &probe.expand(p)))
            && !raw.is_empty()
    }
}

impl Default for CompressPolicy {
    fn default() -> Self {
        Self::new(r"C:\bin", 28)
    }
}

/// Comparison key of an entry: expanded and normalized.
pub fn entry_key(raw: &str, probe: &dyn Probe) -> String {
    normalize(&probe.expand(raw))
}

/// Analyses `entries` in the context of the `other` scope's list.
pub fn analyze(
    entries: &[String],
    other: &[String],
    probe: &dyn Probe,
    policy: &CompressPolicy,
) -> Analysis {
    let other_keys: HashSet<String> = other.iter().map(|p| entry_key(p, probe)).collect();
    let mut first_seen: HashMap<String, usize> = HashMap::new();

    let infos = entries
        .iter()
        .enumerate()
        .map(|(i, raw)| {
            let expanded = probe.expand(raw.trim());
            let key = normalize(&expanded);
            let exists = !key.is_empty() && probe.is_dir(&expanded);
            let duplicate_of = match first_seen.get(&key) {
                Some(&first) => Some(first),
                None => {
                    first_seen.insert(key.clone(), i);
                    None
                }
            };
            let mut info = EntryInfo {
                is_junction: exists && probe.is_junction(&expanded),
                has_vars: pathlist::has_env_vars(raw),
                in_other_scope: other_keys.contains(&key),
                len: pathlist::entry_len(raw.trim()),
                expanded,
                exists,
                duplicate_of,
                compressible: false,
                expandable: false,
            };
            info.compressible = policy.allows(raw, &info, probe);
            info.expandable = info.is_junction
                && pathlist::is_within(&info.expanded, &probe.expand(&policy.junction_dir));
            info
        })
        .collect();

    Analysis {
        entries: infos,
        length: pathlist::joined_len(entries),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::FakeProbe;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn probe() -> FakeProbe {
        FakeProbe::new()
            .with_var("SystemRoot", r"C:\Windows")
            .with_dirs([
                r"C:\Windows\system32",
                r"C:\Program Files\Some Vendor\Long Tool\bin",
                r"C:\tools",
            ])
            .with_junctions([r"C:\bin\Long_Tool_bin"])
    }

    #[test]
    fn detects_missing_duplicate_shared() {
        let entries = v(&[
            r"%SystemRoot%\system32",
            r"C:\Windows\System32\",
            r"C:\nope",
            r"C:\tools",
        ]);
        let other = v(&[r"c:\TOOLS"]);
        let a = analyze(&entries, &other, &probe(), &CompressPolicy::default());

        assert_eq!(a.entries[0].status(), Status::Ok);
        assert_eq!(
            a.entries[1].duplicate_of,
            Some(0),
            "expanded var must match literal path"
        );
        assert_eq!(a.entries[1].status(), Status::Duplicate);
        assert_eq!(a.entries[2].status(), Status::Missing);
        assert_eq!(a.entries[3].status(), Status::Shared);

        let c = a.counts();
        assert_eq!(
            (c.total, c.missing, c.duplicates, c.shared, c.issues),
            (4, 1, 1, 1, 3)
        );
    }

    #[test]
    fn env_var_entries_are_not_reported_missing() {
        let a = analyze(
            &v(&[r"%SystemRoot%\system32"]),
            &[],
            &probe(),
            &CompressPolicy::default(),
        );
        assert!(a.entries[0].exists);
        assert!(a.entries[0].has_vars);
    }

    #[test]
    fn compress_policy() {
        let entries = v(&[
            r"C:\Program Files\Some Vendor\Long Tool\bin", // long, exists → yes
            r"C:\tools",                                   // too short
            r"%SystemRoot%\system32",                      // vars + protected
            r"C:\bin\Long_Tool_bin",                       // already a junction in dir
            r"C:\Program Files\Some Vendor\Missing\bin",   // missing
        ]);
        let policy = CompressPolicy::new(r"C:\bin", 20);
        let a = analyze(&entries, &[], &probe(), &policy);
        let flags: Vec<bool> = a.entries.iter().map(|e| e.compressible).collect();
        assert_eq!(flags, vec![true, false, false, false, false]);
        assert!(a.entries[3].is_junction);
        assert!(a.entries[3].expandable);
    }

    #[test]
    fn foreign_junctions_are_not_expandable() {
        let javapath = r"C:\Program Files\Common Files\Oracle\Java\javapath";
        let p = FakeProbe::new()
            .with_dirs([javapath, r"C:\bin\tool"])
            .with_junctions([javapath, r"C:\bin\tool"]);
        let a = analyze(
            &v(&[javapath, r"C:\bin\tool"]),
            &[],
            &p,
            &CompressPolicy::default(),
        );
        assert!(a.entries[0].is_junction && !a.entries[0].expandable);
        assert!(!a.entries[0].compressible);
        assert!(a.entries[1].expandable);
    }

    #[test]
    fn protected_roots_are_never_compressed() {
        let p = FakeProbe::new()
            .with_var("SystemRoot", r"D:\Win")
            .with_dirs([r"D:\Win\Very\Long\Nested\Folder\Name"]);
        let a = analyze(
            &v(&[r"D:\Win\Very\Long\Nested\Folder\Name"]),
            &[],
            &p,
            &CompressPolicy::new(r"C:\bin", 5),
        );
        assert!(!a.entries[0].compressible);
    }

    #[test]
    fn length_and_limit() {
        let long = "C:\\".to_string() + &"x".repeat(2100);
        let a = analyze(&[long], &[], &FakeProbe::new(), &CompressPolicy::default());
        assert!(a.over_legacy_limit());
        assert_eq!(a.length, 2103);
    }
}
