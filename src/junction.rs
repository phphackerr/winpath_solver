use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW;

const FILE_SUPPORTS_REPARSE_POINTS: u32 = 0x00000080;

/// Проверяет, поддерживает ли диск точки соединения NTFS Junction
pub fn supports_junctions(dir_str: &str) -> bool {
    let path = Path::new(dir_str);
    let root = match path.components().next() {
        Some(std::path::Component::Prefix(prefix)) => {
            format!("{}\\", prefix.as_os_str().to_string_lossy())
        }
        Some(std::path::Component::RootDir) => {
            // UNC path like \\server\share — take first two components
            let comps: Vec<_> = path.components().take(2).collect();
            if comps.len() == 2 {
                comps.iter().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("\\")
            } else {
                return false;
            }
        }
        _ => return false,
    };

    let root_wide: Vec<u16> = OsStr::new(&root)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut fs_flags: u32 = 0;
    let ok = unsafe {
        GetVolumeInformationW(
            root_wide.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut fs_flags,
            std::ptr::null_mut(),
            0,
        )
    };

    ok != 0 && (fs_flags & FILE_SUPPORTS_REPARSE_POINTS) != 0
}

/// Проверяет, является ли указанный путь NTFS junction-ссылкой
pub fn is_junction(path_str: &str) -> bool {
    ::junction::exists(path_str).unwrap_or(false)
}

/// Безопасно удаляет junction-ссылку и возвращает исходный полный путь
pub fn expand_junction(link_str: &str) -> io::Result<String> {
    let link_path = Path::new(link_str);
    let target = ::junction::get_target(link_path)?;

    ::junction::delete(link_path)?;
    let _ = fs::remove_dir(link_path);

    let mut resolved = target.to_string_lossy().to_string();
    if let Some(stripped) = resolved.strip_prefix(r"\\?\") {
        resolved = stripped.to_string();
    }
    Ok(resolved)
}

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
    if !supports_junctions(base_dir_str) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Выбранный диск не поддерживает NTFS Junctions (укажите папку на NTFS, например C:\\bin)",
        ));
    }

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
