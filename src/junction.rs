use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Генерирует безопасное и понятное имя ссылки (например, "C:\Program Files\LLVM\bin" -> "LLVM_bin")
fn generate_link_name(target: &Path) -> String {
    let generic_names = [
        "bin", "cmd", "shims", "tools", "current", "latest", "64", "x64",
    ];

    let last = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("tool");

    let raw_name = if generic_names.iter().any(|&g| last.eq_ignore_ascii_case(g)) {
        if let Some(parent) = target
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
        {
            format!("{}_{}", parent, last)
        } else {
            last.to_string()
        }
    } else {
        last.to_string()
    };

    raw_name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Создает junction-ссылку в `base_dir` и возвращает новый короткий путь
pub fn create_short_junction(target_str: &str, base_dir_str: &str) -> io::Result<String> {
    let target = PathBuf::from(target_str);
    if !target.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Целевой путь не существует или не является папкой",
        ));
    }

    let base_dir = Path::new(base_dir_str);
    fs::create_dir_all(base_dir)?;

    let link_name = generate_link_name(&target);
    let mut link_path = base_dir.join(&link_name);

    // Если ссылка с таким именем уже есть и ведет в другую папку, добавляем индекс
    let mut counter = 1;
    while link_path.exists() {
        if let Ok(existing_target) = ::junction::get_target(&link_path) {
            if existing_target == target {
                return Ok(link_path.to_string_lossy().to_string());
            }
        }
        link_path = base_dir.join(format!("{}_{}", link_name, counter));
        counter += 1;
    }

    ::junction::create(&target, &link_path)?;
    Ok(link_path.to_string_lossy().to_string())
}
