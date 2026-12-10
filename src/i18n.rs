/// Простая мультиязычность без внешних зависимостей.
/// Поддерживаемые языки: русский (RU) и английский (EN).

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Ru,
    En,
}

impl Lang {
    #[allow(dead_code)]
    pub fn name(self) -> &'static str {
        match self {
            Lang::Ru => "Русский",
            Lang::En => "English",
        }
    }

    #[allow(dead_code)]
    pub fn next(self) -> Self {
        match self {
            Lang::Ru => Lang::En,
            Lang::En => Lang::Ru,
        }
    }
}

/// Тексты интерфейса по ключам. Строки с `{}` предназначены для `format!`.
pub fn t(lang: Lang, key: &str) -> &str {
    match lang {
        Lang::Ru => ru(key),
        Lang::En => en(key),
    }
}

fn ru(key: &str) -> &str {
    match key {
        "status.ready" => "Готово",
        "status.admin" => "🛡 Админ",
        "status.not_admin" => "🔒 Без прав админа",
        "status.dev_mode" => "⚙ Dev Mode",
        "status.readonly_system" => "⚠ Просмотр System (HKLM) только для чтения. Для редактирования перезапустите от имени Администратора.",
        "app.title" => "Windows Environment Path Solver",
        "scope.user" => "User (HKCU)",
        "scope.machine" => "System (HKLM)",
        "btn.refresh" => "↻ Обновить",
        "label.junction_dir" => "Папка ссылок:",
        "btn.deduplicate" => "Убрать дубликаты",
        "btn.remove_cross" => "Убрать общие с System/User",
        "btn.remove_missing" => "Убрать битые",
        "btn.compress_all" => "Сжать все длинные",
        "btn.save" => "💾 Сохранить в реестр",
        "label.path_len" => "Длина PATH: {} симв.",
        "label.cross_count" => "Общих с другой веткой: {}",
        "label.status" => "{}",
        "hint.new_path" => "Вставьте новый путь...",
        "btn.add" => "+ Добавить",
        "label.filter" => "🔍 Фильтр:",
        "hint.search" => "Поиск по тексту...",
        "btn.clear_search" => "Очистить поиск",
        "filter.all" => "Все",
        "filter.issues" => "⚠ Проблемные",
        "filter.broken" => "🔴 Битые",
        "filter.duplicates" => "🟡 Дубликаты",
        "filter.long" => "📏 Длинные",
        "label.shown" => "Показано: {} из {}",
        "status.loaded" => "Загружено {} записей",
        "status.read_error" => "Ошибка чтения реестра: {}",
        "status.deduped" => "Удалено дубликатов: {}",
        "status.removed_cross" => "Удалено общих с другой веткой: {}",
        "status.removed_missing" => "Удалено битых путей: {}",
        "status.compressed" => "Сжато -> {}",
        "status.junction_error" => "Ошибка junction: {}",
        "status.mass_compressed" => "Массово сжато путей: {}",
        "status.saved" => "Сохранено в реестр! Длина: {} симв.",
        "status.saved_backup" => "Сохранено ({} симв.) | Бэкап: {}",
        "status.save_error" => "Ошибка записи (для System запустите от Админа): {}",
        "status.backup_error" => "Отмена: не удалось создать бэкап ({})",
        "status.backup_loaded" => "Загружен снимок ({} записей). Нажмите «Сохранить в реестр» для применения.",
        "status.backup_load_error" => "Ошибка восстановления: {}",
        "status.restart_admin_error" => "Не удалось запросить права админа: {}",
        "status.no_ntfs_warning" => "⚠ Диск для папки ссылок не поддерживает NTFS Junctions (FAT32/exFAT). Используйте диск с NTFS (например, C:\\bin).",
        "status.expanded" => "Разжато -> {}",
        "status.expand_error" => "Ошибка разжатия: {}",
        "btn.restart_admin" => "🛡 Перезапустить от имени Администратора",
        "tooltip.restart_admin" => "Запустить программу с правами администратора через UAC",
        "btn.expand" => "← Разжать",
        "tooltip.expand" => "Удалить junction-ссылку и вернуть исходный длинный путь",
        "btn.move_to_machine" => "→ System (HKLM)",
        "btn.move_to_user" => "← User (HKCU)",
        "tooltip.move_to_other" => "Переместить путь в другую ветку реестра (сразу записывается в реестр, с бэкапом)",
        "status.moved" => "{} перемещён в {}",
        "status.already_in_other" => "{} уже был в {} — удалён из текущей ветки",
        "status.move_error" => "Ошибка перемещения: {}",
        "btn.restore" => "↩ Откатить последний",
        "btn.backups_folder" => "📂 Бэкапы",
        "tooltip.restore" => "Загрузить состояние из последнего JSON-бэкапа",
        "tooltip.backups_folder" => "Открыть папку AppData\\Roaming\\path_solver\\backups",
        "tip.missing" => "Папка не найдена на диске",
        "tip.duplicate" => "Дубликат внутри текущего списка",
        "tip.cross_duplicate" => "Уже есть в {}",
        "tip.ok" => "OK",
        "btn.junction" => "→ Junction",
        "btn.remove" => "✕",
        "lang.label" => "Язык:",
        _ => key,
    }
}

fn en(key: &str) -> &str {
    match key {
        "status.ready" => "Ready",
        "status.admin" => "🛡 Admin",
        "status.not_admin" => "🔒 Not admin",
        "status.dev_mode" => "⚙ Dev Mode",
        "status.readonly_system" => "⚠ Viewing System (HKLM) is read-only. Relaunch as Administrator to edit.",
        "app.title" => "Windows Environment Path Solver",
        "scope.user" => "User (HKCU)",
        "scope.machine" => "System (HKLM)",
        "btn.refresh" => "↻ Refresh",
        "label.junction_dir" => "Junction folder:",
        "btn.deduplicate" => "Remove duplicates",
        "btn.remove_cross" => "Remove shared with System/User",
        "btn.remove_missing" => "Remove broken",
        "btn.compress_all" => "Compress all long",
        "btn.save" => "💾 Save to registry",
        "label.path_len" => "PATH length: {} chars",
        "label.cross_count" => "Shared with other branch: {}",
        "label.status" => "{}",
        "hint.new_path" => "Paste new path...",
        "btn.add" => "+ Add",
        "label.filter" => "🔍 Filter:",
        "hint.search" => "Search by text...",
        "btn.clear_search" => "Clear search",
        "filter.all" => "All",
        "filter.issues" => "⚠ Issues",
        "filter.broken" => "🔴 Broken",
        "filter.duplicates" => "🟡 Duplicates",
        "filter.long" => "📏 Long",
        "label.shown" => "Shown: {} of {}",
        "status.loaded" => "Loaded {} entries",
        "status.read_error" => "Registry read error: {}",
        "status.deduped" => "Removed duplicates: {}",
        "status.removed_cross" => "Removed shared with other branch: {}",
        "status.removed_missing" => "Removed broken paths: {}",
        "status.compressed" => "Compressed -> {}",
        "status.junction_error" => "Junction error: {}",
        "status.mass_compressed" => "Mass compressed paths: {}",
        "status.saved" => "Saved to registry! Length: {} chars",
        "status.saved_backup" => "Saved ({} chars) | Backup: {}",
        "status.save_error" => "Write error (run as Admin for System): {}",
        "status.backup_error" => "Cancelled: failed to create backup ({})",
        "status.backup_loaded" => "Backup loaded ({} entries). Press 'Save to registry' to apply.",
        "status.backup_load_error" => "Restore error: {}",
        "status.restart_admin_error" => "Failed to request admin rights: {}",
        "status.no_ntfs_warning" => "⚠ Junction folder disk does not support NTFS Junctions (FAT32/exFAT). Use an NTFS disk (e.g. C:\\bin).",
        "status.expanded" => "Expanded -> {}",
        "status.expand_error" => "Expand error: {}",
        "btn.restart_admin" => "🛡 Restart as Administrator",
        "tooltip.restart_admin" => "Launch program with administrator rights via UAC",
        "btn.expand" => "← Expand",
        "tooltip.expand" => "Remove junction link and restore original long path",
        "btn.move_to_machine" => "→ System (HKLM)",
        "btn.move_to_user" => "← User (HKCU)",
        "tooltip.move_to_other" => "Move path to the other registry branch (written to registry immediately, with backup)",
        "status.moved" => "{} moved to {}",
        "status.already_in_other" => "{} was already in {} — removed from current branch",
        "status.move_error" => "Move error: {}",
        "btn.restore" => "↩ Restore last",
        "btn.backups_folder" => "📂 Backups",
        "tooltip.restore" => "Load state from the latest JSON backup",
        "tooltip.backups_folder" => "Open AppData\\Roaming\\path_solver\\backups folder",
        "tip.missing" => "Folder not found on disk",
        "tip.duplicate" => "Duplicate within current list",
        "tip.cross_duplicate" => "Already in {}",
        "tip.ok" => "OK",
        "btn.junction" => "→ Junction",
        "btn.remove" => "✕",
        "lang.label" => "Language:",
        _ => key,
    }
}
