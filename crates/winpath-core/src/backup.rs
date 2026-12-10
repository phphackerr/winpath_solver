//! JSON snapshots of both `PATH` lists, taken before every write.

use crate::scope::Scope;
use crate::store::PathStore;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Default number of snapshots kept on disk.
pub const DEFAULT_KEEP: usize = 50;

/// One snapshot. Field names match the files written by v0.1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backup {
    /// Seconds since the Unix epoch.
    pub timestamp_unix: u64,
    /// The scope whose save triggered the snapshot.
    pub trigger_scope: Scope,
    pub user_path: Vec<String>,
    #[serde(rename = "machine_path")]
    pub system_path: Vec<String>,
}

impl Backup {
    pub fn entries(&self, scope: Scope) -> &[String] {
        match scope {
            Scope::User => &self.user_path,
            Scope::System => &self.system_path,
        }
    }
}

/// A snapshot file found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupInfo {
    pub path: PathBuf,
    /// Milliseconds since the Unix epoch, parsed from the file name.
    pub timestamp_ms: u64,
    pub trigger_scope: Option<Scope>,
}

impl BackupInfo {
    /// File name without directory, for display.
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Parses `backup_<timestamp>_<scope>.json`. Old files used seconds,
    /// new ones milliseconds; both are normalized to milliseconds.
    fn from_path(path: PathBuf) -> Option<Self> {
        let stem = path.file_stem()?.to_str()?;
        if path.extension()?.to_str()? != "json" {
            return None;
        }
        let mut parts = stem.strip_prefix("backup_")?.splitn(2, '_');
        let raw: u64 = parts.next()?.parse().ok()?;
        let timestamp_ms = if raw < 100_000_000_000 {
            raw * 1000
        } else {
            raw
        };
        let trigger_scope = parts.next().and_then(|s| s.parse().ok());
        Some(Self {
            path,
            timestamp_ms,
            trigger_scope,
        })
    }
}

/// Folder of snapshots with automatic pruning.
#[derive(Debug, Clone)]
pub struct BackupStore {
    dir: PathBuf,
    keep: usize,
}

impl BackupStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            keep: DEFAULT_KEEP,
        }
    }

    /// How many snapshots to keep (minimum 1).
    pub fn keep(mut self, keep: usize) -> Self {
        self.keep = keep.max(1);
        self
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Snapshots the current stored state of *both* scopes. Fails (instead
    /// of writing an empty list) if either scope cannot be read, so a
    /// restore can never wipe a `PATH`.
    pub fn create(&self, store: &dyn PathStore, trigger: Scope) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.dir)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let backup = Backup {
            timestamp_unix: now.as_secs(),
            trigger_scope: trigger,
            user_path: store.read(Scope::User)?,
            system_path: store.read(Scope::System)?,
        };
        let json = serde_json::to_string_pretty(&backup).map_err(io::Error::other)?;

        let mut ms = now.as_millis() as u64;
        let path = loop {
            let candidate = self.dir.join(format!("backup_{ms}_{trigger}.json"));
            if !candidate.exists() {
                break candidate;
            }
            ms += 1;
        };
        fs::write(&path, json)?;
        self.prune()?;
        Ok(path)
    }

    /// All snapshots, newest first.
    pub fn list(&self) -> io::Result<Vec<BackupInfo>> {
        let mut out: Vec<BackupInfo> = match fs::read_dir(&self.dir) {
            Ok(rd) => rd
                .flatten()
                .filter_map(|e| BackupInfo::from_path(e.path()))
                .collect(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        out.sort_by(|a, b| {
            b.timestamp_ms
                .cmp(&a.timestamp_ms)
                .then_with(|| b.path.cmp(&a.path))
        });
        Ok(out)
    }

    pub fn load(&self, path: &Path) -> io::Result<Backup> {
        let text = fs::read_to_string(path)?;
        serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    /// The newest snapshot, if any.
    pub fn latest(&self) -> io::Result<Option<(BackupInfo, Backup)>> {
        match self.list()?.into_iter().next() {
            Some(info) => {
                let backup = self.load(&info.path)?;
                Ok(Some((info, backup)))
            }
            None => Ok(None),
        }
    }

    fn prune(&self) -> io::Result<()> {
        for old in self.list()?.into_iter().skip(self.keep) {
            fs::remove_file(old.path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryStore;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("winpath-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn create_list_load_prune() {
        let dir = temp_dir("backups");
        let store = MemoryStore::new([r"C:\u"], [r"C:\s"]);
        let backups = BackupStore::new(&dir).keep(2);

        assert!(
            backups.latest().unwrap().is_none(),
            "missing dir is just empty"
        );
        for _ in 0..3 {
            backups.create(&store, Scope::System).unwrap();
        }
        let list = backups.list().unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[0].timestamp_ms >= list[1].timestamp_ms);
        assert_eq!(list[0].trigger_scope, Some(Scope::System));

        let (_, latest) = backups.latest().unwrap().unwrap();
        assert_eq!(latest.entries(Scope::User), &[r"C:\u".to_string()]);
        assert_eq!(latest.entries(Scope::System), &[r"C:\s".to_string()]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_v01_files() {
        let dir = temp_dir("legacy");
        fs::create_dir_all(&dir).unwrap();
        let json = r#"{"timestamp_unix":1700000000,"trigger_scope":"user","user_path":["C:\\a"],"machine_path":["C:\\b"]}"#;
        fs::write(dir.join("backup_1700000000_user.json"), json).unwrap();
        fs::write(dir.join("notes.txt"), "ignored").unwrap();
        let backups = BackupStore::new(&dir);
        let list = backups.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].timestamp_ms, 1_700_000_000_000);
        let b = backups.load(&list[0].path).unwrap();
        assert_eq!(b.trigger_scope, Scope::User);
        assert_eq!(b.system_path, vec![r"C:\b"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unreadable_scope_aborts_backup() {
        struct Broken;
        impl PathStore for Broken {
            fn read(&self, scope: Scope) -> io::Result<Vec<String>> {
                match scope {
                    Scope::User => Ok(vec![]),
                    Scope::System => Err(io::Error::other("boom")),
                }
            }
            fn write(&self, _: Scope, _: &[String]) -> io::Result<()> {
                Ok(())
            }
        }
        let dir = temp_dir("broken");
        assert!(BackupStore::new(&dir).create(&Broken, Scope::User).is_err());
        assert!(BackupStore::new(&dir).list().unwrap().is_empty());
        let _ = fs::remove_dir_all(dir);
    }
}
