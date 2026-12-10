//! User settings and application folders.

use crate::backup;
use crate::scope::Scope;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Persistent user settings (`%APPDATA%\WinPathSolver\config.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Folder that receives the short junctions.
    pub junction_dir: String,
    /// Minimum entry length (UTF-16 units) to suggest compressing.
    pub min_compress_len: usize,
    /// Scope shown on start-up.
    pub last_scope: Scope,
    /// UI language chosen by the user (`"ru"`, `"en"`); `None` follows the
    /// Windows display language.
    pub lang: Option<String>,
    /// Last window size of the GUI.
    pub window_size: Option<[f32; 2]>,
    /// Number of backups to keep.
    pub backups_keep: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            junction_dir: r"C:\bin".into(),
            min_compress_len: 28,
            last_scope: Scope::User,
            lang: None,
            window_size: None,
            backups_keep: backup::DEFAULT_KEEP,
        }
    }
}

impl Config {
    /// Loads settings; falls back to the v0.1 `config.toml` next to `path`,
    /// then to defaults. Never fails: a broken file just yields defaults.
    pub fn load(path: &Path) -> Self {
        if let Ok(text) = fs::read_to_string(path) {
            return serde_json::from_str(&text).unwrap_or_default();
        }
        let legacy = path.with_file_name("config.toml");
        fs::read_to_string(legacy)
            .map(|t| Self::from_legacy_toml(&t))
            .unwrap_or_default()
    }

    /// Writes settings atomically (temp file + rename).
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(tmp, path)
    }

    /// Reads the flat `key = value` file written by v0.1.
    pub fn from_legacy_toml(text: &str) -> Self {
        let mut cfg = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            let string = || {
                value
                    .strip_prefix('"')
                    .and_then(|v| v.strip_suffix('"'))
                    .map(|v| v.replace(r"\\", "\\"))
                    .or_else(|| {
                        value
                            .strip_prefix('\'')
                            .and_then(|v| v.strip_suffix('\''))
                            .map(str::to_string)
                    })
            };
            match key.trim() {
                "junction_dir" => {
                    if let Some(v) = string() {
                        cfg.junction_dir = v;
                    }
                }
                "min_compress_len" => {
                    if let Ok(v) = value.parse() {
                        cfg.min_compress_len = v;
                    }
                }
                "last_scope_is_machine" => {
                    cfg.last_scope = if value == "true" {
                        Scope::System
                    } else {
                        Scope::User
                    };
                }
                "lang" => cfg.lang = string(),
                _ => {}
            }
        }
        cfg
    }
}

/// Locations of the application's files.
#[derive(Debug, Clone)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// `%APPDATA%\WinPathSolver`, or `None` if `APPDATA` is not set.
    pub fn from_env() -> Option<Self> {
        let appdata = std::env::var_os("APPDATA").filter(|v| !v.is_empty())?;
        Some(Self::new(PathBuf::from(appdata).join("WinPathSolver")))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.json")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.root.join("backups")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_toml_migration() {
        let text = "junction_dir = \"D:\\\\links\"\nmin_compress_len = 40\nlast_scope_is_machine = true\nwindow_width = 800.0\nlang = \"en\"\n";
        let cfg = Config::from_legacy_toml(text);
        assert_eq!(cfg.junction_dir, r"D:\links");
        assert_eq!(cfg.min_compress_len, 40);
        assert_eq!(cfg.last_scope, Scope::System);
        assert_eq!(cfg.lang.as_deref(), Some("en"));
    }

    #[test]
    fn save_load_roundtrip_and_partial_json() {
        let dir = std::env::temp_dir().join(format!("winpath-cfg-{}", std::process::id()));
        let path = dir.join("config.json");
        let cfg = Config {
            junction_dir: r"E:\j".into(),
            window_size: Some([800.0, 600.0]),
            ..Config::default()
        };
        cfg.save(&path).unwrap();
        assert_eq!(Config::load(&path), cfg);

        fs::write(&path, r#"{"lang":"en"}"#).unwrap();
        let partial = Config::load(&path);
        assert_eq!(partial.lang.as_deref(), Some("en"));
        assert_eq!(partial.junction_dir, Config::default().junction_dir);

        fs::write(&path, "{ not json").unwrap();
        assert_eq!(Config::load(&path), Config::default());
        fs::remove_dir_all(dir).unwrap();
    }
}
