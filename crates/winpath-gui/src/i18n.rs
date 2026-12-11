//! Interface texts. Every key is defined once with all translations next to
//! each other, so a missing translation is a compile error.
//!
//! Placeholders are `{}` and are filled in order by [`fmt`].

use std::fmt::{Display, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Ru, Lang::En];

    /// The language for an ISO 639-1 code, if it is supported.
    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim().to_ascii_lowercase().as_str() {
            "ru" => Some(Lang::Ru),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    /// The user's explicit choice, else the Windows display language,
    /// else English.
    pub fn resolve(choice: Option<&str>) -> Self {
        Self::pick(choice, winpath_core::sys::locale::ui_language().as_deref())
    }

    fn pick(choice: Option<&str>, system: Option<&str>) -> Self {
        choice
            .and_then(Self::from_code)
            .or_else(|| system.and_then(Self::from_code))
            .unwrap_or(Lang::En)
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Lang::Ru => "Русский",
            Lang::En => "English",
        }
    }

    pub fn tr(self) -> &'static Tr {
        match self {
            Lang::Ru => &RU,
            Lang::En => &EN,
        }
    }
}

/// Fills `{}` placeholders in order.
pub fn fmt(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut args = args.iter();
    let mut rest = template;
    while let Some(pos) = rest.find("{}") {
        out.push_str(&rest[..pos]);
        match args.next() {
            Some(a) => {
                let _ = write!(out, "{a}");
            }
            None => out.push_str("{}"),
        }
        rest = &rest[pos + 2..];
    }
    out.push_str(rest);
    out
}

macro_rules! texts {
    ($($key:ident: $ru:literal, $en:literal;)*) => {
        /// All interface texts of one language.
        #[derive(Debug)]
        pub struct Tr { $(pub $key: &'static str,)* }

        pub static RU: Tr = Tr { $($key: $ru,)* };
        pub static EN: Tr = Tr { $($key: $en,)* };

        #[cfg(test)]
        fn all_pairs() -> Vec<(&'static str, &'static str, &'static str)> {
            vec![$((stringify!($key), $ru, $en),)*]
        }
    };
}

texts! {
    app_title: "WinPath Solver — переменная PATH", "WinPath Solver — PATH editor";
    scope_user: "Пользователь", "User";
    scope_system: "Система", "System";
    scope_tooltip: "Ветка реестра {}: {} записей, проблем: {}", "Registry branch {}: {} entries, {} issue(s)";

    badge_admin: "🛡 Администратор", "🛡 Administrator";
    badge_admin_tooltip: "Процесс запущен с правами администратора — системный PATH доступен для записи",
        "Running elevated — the System PATH can be edited";
    badge_user: "🔒 Обычные права", "🔒 Standard user";
    badge_user_tooltip: "Системный PATH доступен только для чтения", "The System PATH is read-only";
    settings: "Настройки", "Settings";
    backups: "Резервные копии", "Backups";
    reload_tooltip: "Перечитать PATH из реестра (F5). Несохранённые изменения будут отброшены",
        "Re-read PATH from the registry (F5). Unsaved changes are discarded";
    undo: "Отменить (Ctrl+Z)", "Undo (Ctrl+Z)";
    redo: "Повторить (Ctrl+Y)", "Redo (Ctrl+Y)";

    readonly_system: "Системный PATH открыт только для чтения. Для изменений нужны права администратора.",
        "The System PATH is read-only. Administrator rights are needed to change it.";
    restart_admin: "Перезапустить от администратора", "Restart as administrator";
    no_ntfs_banner: "Диск папки ссылок «{}» не поддерживает NTFS junction — сжатие путей недоступно.",
        "The drive of the link folder '{}' does not support NTFS junctions — shortening is unavailable.";
    too_long_banner: "Длина PATH {} символов превышает {}: часть программ обрежет переменную.",
        "PATH is {} characters, over {}: some programs will truncate it.";

    add_hint: "Добавить папку… (или перетащите папки в окно)", "Add a folder… (or drop folders onto the window)";
    add: "Добавить", "Add";
    search_hint: "Поиск (Ctrl+F)", "Search (Ctrl+F)";
    clear_search: "Очистить поиск", "Clear search";
    filter_all: "Все", "All";
    filter_issues: "Проблемы", "Issues";
    filter_missing: "Не найдены", "Missing";
    filter_duplicates: "Дубликаты", "Duplicates";
    filter_shared: "Общие", "Shared";
    filter_long: "Длинные", "Long";
    cleanup: "Очистка", "Clean up";
    cleanup_duplicates: "Удалить дубликаты ({})", "Remove duplicates ({})";
    cleanup_shared: "Удалить уже имеющиеся в «{}» ({})", "Remove entries already in {} ({})";
    cleanup_missing: "Удалить несуществующие ({})", "Remove missing folders ({})";
    compress_all: "Сжать длинные пути ({})", "Shorten long entries ({})";
    compress_all_tooltip: "Заменить длинные пути короткими junction-ссылками в {}",
        "Replace long entries with short junctions in {}";

    empty_list: "PATH пуст. Добавьте папку выше.", "PATH is empty. Add a folder above.";
    nothing_matches: "Нет записей, подходящих под фильтр.", "No entries match the filter.";
    drag_tooltip: "Перетащите, чтобы изменить порядок. Windows ищет программы сверху вниз.",
        "Drag to reorder. Windows searches PATH from top to bottom.";
    status_ok: "Папка существует", "Folder exists";
    status_missing: "Папка не найдена", "Folder not found";
    status_duplicate: "Повтор записи №{}", "Duplicate of entry #{}";
    status_shared: "Уже есть в «{}»", "Also in {}";
    badge_junction: "junction", "junction";
    badge_junction_foreign: "внешний junction", "external junction";
    chip_missing: "не найдена", "not found";
    chip_duplicate: "= №{}", "= #{}";
    badge_junction_tooltip: "Junction-ссылка на {}", "Junction to {}";
    badge_junction_foreign_tooltip:
        "{} — junction, установленный другой программой; оставлен как есть",
        "{} is a junction installed by other software; left as is";
    badge_vars_tooltip: "Содержит переменные: {}", "Contains variables: {}";
    remove: "Удалить", "Remove";
    move_to: "Перенести в «{}»", "Move to {}";
    compress: "Сжать через junction", "Shorten with a junction";
    compress_tooltip: "Создать короткую junction-ссылку в {} и подставить её", "Create a short junction in {} and use it";
    expand: "Развернуть junction", "Expand junction";
    expand_tooltip: "Заменить ссылку исходным путём (ссылка удалится после сохранения)",
        "Replace the link with its target (the link is deleted after saving)";
    open_folder: "Открыть папку", "Open folder";
    copy_path: "Копировать путь", "Copy path";
    move_top: "В начало", "Move to top";
    move_up: "Выше", "Move up";
    move_down: "Ниже", "Move down";
    move_bottom: "В конец", "Move to bottom";

    length_tooltip: "Длина PATH: {} символов. Старые программы обрезают PATH длиннее {}.",
        "PATH length: {} characters. Older programs truncate PATH beyond {}.";
    save: "Сохранить", "Save";
    save_tooltip: "Записать изменения в реестр (Ctrl+S). Перед записью создаётся резервная копия.",
        "Write changes to the registry (Ctrl+S). A backup is made first.";
    discard: "Отменить изменения", "Discard";
    discard_tooltip: "Вернуть последнее сохранённое состояние", "Go back to the last saved state";
    unsaved: "Не сохранено: {}", "Unsaved: {}";

    junction_dir: "Папка для ссылок", "Link folder";
    junction_dir_tooltip: "Сюда создаются короткие junction-ссылки, например C:\\bin",
        "Short junctions are created here, e.g. C:\\bin";
    min_len: "Минимальная длина", "Minimum length";
    min_len_tooltip: "Пути короче этого не предлагается сжимать", "Shorter entries are not offered for shortening";
    backups_keep: "Хранить копий", "Backups to keep";
    apply: "Применить", "Apply";
    close: "Закрыть", "Close";
    refresh: "Обновить", "Refresh";

    backups_hint: "Перед каждой записью сохраняется снимок обоих PATH. Восстановление загружает список в редактор — затем нажмите «Сохранить».",
        "A snapshot of both PATHs is taken before every write. Restoring loads the list into the editor — then press Save.";
    no_backups: "Резервных копий пока нет.", "No backups yet.";
    backup_before_save: "перед сохранением «{}»", "before saving {}";
    backup_counts: "пользователь: {}, система: {}", "user: {}, system: {}";
    backup_unreadable: "файл повреждён", "unreadable file";
    restore_into: "→ {}", "→ {}";
    restore_tooltip: "Загрузить этот список в редактор (без записи в реестр)", "Load this list into the editor (nothing is written yet)";

    unsaved_title: "Есть несохранённые изменения", "Unsaved changes";
    unsaved_close_text: "Сохранить изменения PATH перед выходом?", "Save PATH changes before exiting?";
    unsaved_restart_text: "Перезапуск отбросит несохранённые изменения.", "Restarting will discard unsaved changes.";
    save_and_exit: "Сохранить и выйти", "Save and exit";
    exit_without_saving: "Выйти без сохранения", "Exit without saving";
    restart_anyway: "Перезапустить", "Restart anyway";
    cancel: "Отмена", "Cancel";

    read_error: "Ошибка чтения реестра: {}", "Registry read error: {}";
    reloaded: "PATH перечитан из реестра", "PATH reloaded from the registry";
    discarded: "Изменения отменены", "Changes discarded";
    added: "Добавлено: {}", "Added: {}";
    added_missing: "Добавлено, но папка не существует: {}", "Added, but the folder does not exist: {}";
    already_present: "Эта папка уже есть в списке (№{})", "This folder is already in the list (#{})";
    removed: "Удалено: {}", "Removed: {}";
    moved: "{} → «{}». Нажмите «Сохранить», чтобы применить.", "{} → {}. Press Save to apply.";
    moved_existing: "{} уже был в «{}» — убран из текущего списка", "{} was already in {} — removed from this list";
    removed_duplicates: "Удалено дубликатов: {}", "Duplicates removed: {}";
    removed_shared: "Удалено общих записей: {}", "Shared entries removed: {}";
    removed_missing: "Удалено несуществующих: {}", "Missing folders removed: {}";
    copied: "Путь скопирован", "Path copied";
    compressed: "Сжато путей: {}", "Entries shortened: {}";
    compress_error: "Ошибка создания junction: {}", "Junction error: {}";
    no_ntfs: "Диск папки ссылок не поддерживает NTFS junction", "The link folder's drive does not support NTFS junctions";
    expanded: "Развёрнуто в {}", "Expanded to {}";
    expand_error: "Не удалось прочитать junction: {}", "Cannot read the junction: {}";
    need_admin: "Нужны права администратора", "Administrator rights are required";
    save_error: "Не удалось сохранить «{}»: {}", "Could not save {}: {}";
    saved: "Сохранено: {}", "Saved: {}";
    nothing_to_save: "Нет изменений", "Nothing to save";
    link_remove_error: "Не удалось удалить ссылку {}: {}", "Could not delete link {}: {}";
    backups_error: "Ошибка резервных копий: {}", "Backup error: {}";
    backup_loaded: "Копия загружена в «{}» ({} записей). Нажмите «Сохранить», чтобы применить.",
        "Backup loaded into {} ({} entries). Press Save to apply.";
    restart_error: "Не удалось перезапуститься: {}", "Could not restart: {}";
    config_save_error: "Не удалось сохранить настройки: {}", "Could not save settings: {}";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_fills_in_order() {
        assert_eq!(fmt("Shown {} of {}", &[&3, &10]), "Shown 3 of 10");
        assert_eq!(fmt("{} → {}", &[&"a"]), "a → {}");
        assert_eq!(fmt("no args", &[&1]), "no args");
    }

    #[test]
    fn translations_have_matching_placeholders() {
        for (key, ru, en) in all_pairs() {
            assert_eq!(
                ru.matches("{}").count(),
                en.matches("{}").count(),
                "placeholder mismatch in '{key}'"
            );
            assert!(!ru.is_empty() && !en.is_empty(), "empty text in '{key}'");
        }
    }

    #[test]
    fn lang_codes_roundtrip() {
        for lang in Lang::ALL {
            assert_eq!(Lang::from_code(lang.code()), Some(lang));
        }
        assert_eq!(Lang::from_code("de"), None);
    }

    #[test]
    fn language_resolution_order() {
        // An explicit choice wins over the system language.
        assert_eq!(Lang::pick(Some("en"), Some("ru")), Lang::En);
        // No choice: follow Windows.
        assert_eq!(Lang::pick(None, Some("ru")), Lang::Ru);
        // Unsupported system language (or an unknown saved code) falls back to English.
        assert_eq!(Lang::pick(None, Some("de")), Lang::En);
        assert_eq!(Lang::pick(Some("xx"), Some("de")), Lang::En);
        assert_eq!(Lang::pick(Some("xx"), Some("ru")), Lang::Ru);
        assert_eq!(Lang::pick(None, None), Lang::En);
    }
}
