use crate::registry::{self, Scope};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct AppConfig {
    pub junction_dir: String,
    pub min_compress_len: usize,
    pub last_scope_is_machine: bool,
    pub window_width: f32,
    pub window_height: f32,
    pub lang: String,
}

impl AppConfig {
    pub fn default_config() -> Self {
        Self {
            junction_dir: r"C:\bin".to_string(),
            min_compress_len: 28,
            last_scope_is_machine: false,
            window_width: 760.0,
            window_height: 540.0,
            lang: "ru".to_string(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct PathBackup {
    pub timestamp_unix: u64,
    pub trigger_scope: String,
    pub user_path: Vec<String>,
    pub machine_path: Vec<String>,
}

fn base_app_dir() -> Option<PathBuf> {
    let mut dir = dirs::config_dir()?; // C:\Users\<user>\AppData\Roaming
    dir.push("WinPathSolver");
    let _ = fs::create_dir_all(&dir);
    Some(dir)
}

fn config_file_path() -> Option<PathBuf> {
    let mut dir = base_app_dir()?;
    dir.push("config.toml");
    Some(dir)
}

pub fn backups_dir() -> Option<PathBuf> {
    let mut dir = base_app_dir()?;
    dir.push("backups");
    let _ = fs::create_dir_all(&dir);
    Some(dir)
}

pub fn load_config() -> AppConfig {
    config_file_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| toml::from_str(&s).ok())
        .unwrap_or_else(AppConfig::default_config)
}

pub fn save_config(cfg: &AppConfig) {
    if let (Some(path), Ok(text)) = (config_file_path(), toml::to_string_pretty(cfg)) {
        let _ = fs::write(path, text);
    }
}

/// Сохраняет текущий снимок User и System PATH из реестра перед изменением
pub fn create_backup(trigger: Scope) -> io::Result<PathBuf> {
    let dir = backups_dir().ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "Не удалось определить папку AppData")
    })?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let scope_label = match trigger {
        Scope::User => "user",
        Scope::Machine => "system",
    };

    let backup = PathBackup {
        timestamp_unix: now,
        trigger_scope: scope_label.to_string(),
        user_path: registry::read_path(Scope::User).unwrap_or_default(),
        machine_path: registry::read_path(Scope::Machine).unwrap_or_default(),
    };

    let file_path = dir.join(format!("backup_{}_{}.json", now, scope_label));
    let json = serde_json::to_string_pretty(&backup)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    fs::write(&file_path, json)?;
    Ok(file_path)
}

/// Загружает самый свежий снимок из папки backups
pub fn load_latest_backup() -> io::Result<PathBackup> {
    let dir = backups_dir().ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "Папка бэкапов не найдена")
    })?;

    let mut latest_file: Option<PathBuf> = None;
    for entry in fs::read_dir(dir)?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("json") {
            if latest_file.as_ref().map_or(true, |cur| path.file_name() > cur.file_name()) {
                latest_file = Some(path);
            }
        }
    }

    let path = latest_file.ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "Нет ни одного файла бэкапа")
    })?;

    let content = fs::read_to_string(path)?;
    serde_json::from_str(&content).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}