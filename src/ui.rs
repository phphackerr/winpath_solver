use crate::junction;
use crate::registry::{self, Scope};
use eframe::egui;
use std::collections::HashSet;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterMode {
    All,
    Issues,
    Broken,
    Duplicates,
    Long,
}

#[derive(Clone)]
struct PathEntry {
    path: String,
    exists: bool,
    is_duplicate: bool,
    is_cross_duplicate: bool,
}

pub struct PathSolverApp {
    scope: Scope,
    entries: Vec<PathEntry>,
    other_scope_paths: HashSet<String>,
    new_path_input: String,
    search_query: String,
    filter_mode: FilterMode,
    junction_dir: String,
    status_msg: String,
    min_compress_len: usize,
}

impl Default for PathSolverApp {
    fn default() -> Self {
        let mut app = Self {
            scope: Scope::User,
            entries: Vec::new(),
            other_scope_paths: HashSet::new(),
            new_path_input: String::new(),
            search_query: String::new(),
            filter_mode: FilterMode::All,
            junction_dir: r"C:\bin".to_string(),
            status_msg: "Готово".to_string(),
            min_compress_len: 28,
        };
        app.reload();
        app
    }
}

impl PathSolverApp {
    fn normalize(p: &str) -> String {
        p.trim().trim_end_matches('\\').to_lowercase()
    }

    fn reload(&mut self) {
        let other_scope = match self.scope {
            Scope::User => Scope::Machine,
            Scope::Machine => Scope::User,
        };

        self.other_scope_paths = registry::read_path(other_scope)
            .unwrap_or_default()
            .into_iter()
            .map(|p| Self::normalize(&p))
            .collect();

        match registry::read_path(self.scope) {
            Ok(raw_paths) => {
                self.entries = raw_paths
                    .into_iter()
                    .map(|p| PathEntry {
                        path: p,
                        exists: false,
                        is_duplicate: false,
                        is_cross_duplicate: false,
                    })
                    .collect();
                self.recalculate_flags();
                self.status_msg = format!("Загружено {} записей", self.entries.len());
            }
            Err(e) => {
                self.entries.clear();
                self.status_msg = format!("Ошибка чтения реестра: {}", e);
            }
        }
    }

    fn total_len(&self) -> usize {
        if self.entries.is_empty() {
            0
        } else {
            self.entries.iter().map(|e| e.path.len()).sum::<usize>() + (self.entries.len() - 1)
        }
    }

    fn recalculate_flags(&mut self) {
        let mut seen = HashSet::new();
        for entry in &mut self.entries {
            let norm = Self::normalize(&entry.path);
            entry.is_duplicate = !seen.insert(norm.clone());
            entry.is_cross_duplicate = self.other_scope_paths.contains(&norm);
            entry.exists = Path::new(&entry.path).exists();
        }
    }

    fn deduplicate(&mut self) {
        let before = self.entries.len();
        self.recalculate_flags();
        self.entries.retain(|e| !e.is_duplicate);
        self.status_msg = format!("Удалено дубликатов: {}", before - self.entries.len());
    }

    fn remove_cross_duplicates(&mut self) {
        let before = self.entries.len();
        self.recalculate_flags();
        self.entries.retain(|e| !e.is_cross_duplicate);
        self.status_msg = format!(
            "Удалено общих с другой веткой: {}",
            before - self.entries.len()
        );
    }

    fn remove_missing(&mut self) {
        let before = self.entries.len();
        self.recalculate_flags();
        self.entries.retain(|e| e.exists);
        self.status_msg = format!("Удалено битых путей: {}", before - self.entries.len());
    }

    fn can_compress_entry(&self, entry: &PathEntry) -> bool {
        let base_prefix = self.junction_dir.to_lowercase();
        let lower = entry.path.to_lowercase();
        entry.exists
            && entry.path.len() >= self.min_compress_len
            && !lower.starts_with(&base_prefix)
            && !lower.starts_with(r"c:\windows")
            && !entry.path.contains('%')
    }

    fn matches_filter(&self, entry: &PathEntry, query_lower: &str) -> bool {
        if !query_lower.is_empty() && !entry.path.to_lowercase().contains(query_lower) {
            return false;
        }

        match self.filter_mode {
            FilterMode::All => true,
            FilterMode::Issues => !entry.exists || entry.is_duplicate || entry.is_cross_duplicate,
            FilterMode::Broken => !entry.exists,
            FilterMode::Duplicates => entry.is_duplicate || entry.is_cross_duplicate,
            FilterMode::Long => self.can_compress_entry(entry),
        }
    }

    fn compress_one(&mut self, idx: usize) {
        let target = &self.entries[idx].path;
        match junction::create_short_junction(target, &self.junction_dir) {
            Ok(short_path) => {
                self.entries[idx].path = short_path.clone();
                self.recalculate_flags();
                self.status_msg = format!("Сжато -> {}", short_path);
            }
            Err(e) => {
                self.status_msg = format!("Ошибка junction: {}", e);
            }
        }
    }

    fn compress_all_long(&mut self) {
        let mut count = 0;
        for i in 0..self.entries.len() {
            if self.can_compress_entry(&self.entries[i]) {
                let p = &self.entries[i].path;
                if let Ok(short_path) = junction::create_short_junction(p, &self.junction_dir) {
                    self.entries[i].path = short_path;
                    count += 1;
                }
            }
        }
        self.recalculate_flags();
        self.status_msg = format!("Массово сжато путей: {}", count);
    }

    fn save(&mut self) {
        let paths: Vec<String> = self.entries.iter().map(|e| e.path.clone()).collect();
        match registry::write_path(self.scope, &paths) {
            Ok(()) => {
                self.status_msg = format!("Сохранено в реестр! Длина: {} симв.", self.total_len());
            }
            Err(e) => {
                self.status_msg = format!("Ошибка записи (для System запустите от Админа): {}", e);
            }
        }
    }
}

impl eframe::App for PathSolverApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            // Верхняя панель выбора ветки реестра
            ui.horizontal(|ui| {
                ui.heading("Path Solver");
                ui.separator();
                if ui
                    .selectable_value(&mut self.scope, Scope::User, "User (HKCU)")
                    .changed()
                {
                    self.reload();
                }
                if ui
                    .selectable_value(&mut self.scope, Scope::Machine, "System (HKLM)")
                    .changed()
                {
                    self.reload();
                }
                if ui.button("↻ Обновить").clicked() {
                    self.reload();
                }
            });

            ui.separator();

            // Панель инструментов
            ui.horizontal_wrapped(|ui| {
                ui.label("Папка ссылок:");
                ui.add(egui::TextEdit::singleline(&mut self.junction_dir).desired_width(100.0));

                if ui.button("Убрать дубликаты").clicked() {
                    self.deduplicate();
                }
                if ui.button("Убрать общие с System/User").clicked() {
                    self.remove_cross_duplicates();
                }
                if ui.button("Убрать битые").clicked() {
                    self.remove_missing();
                }
                if ui.button("Сжать все длинные").clicked() {
                    self.compress_all_long();
                }
                if ui.button("💾 Сохранить в реестр").clicked() {
                    self.save();
                }
            });

            // Индикатор длины и статус
            let len = self.total_len();
            let len_color = if len > 2047 {
                egui::Color32::LIGHT_RED
            } else {
                egui::Color32::LIGHT_GREEN
            };
            let cross_count = self.entries.iter().filter(|e| e.is_cross_duplicate).count();
            ui.horizontal(|ui| {
                ui.colored_label(len_color, format!("Длина PATH: {} симв.", len));
                if cross_count > 0 {
                    ui.separator();
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 165, 0),
                        format!("Общих с другой веткой: {}", cross_count),
                    );
                }
                ui.separator();
                ui.label(&self.status_msg);
            });

            ui.separator();

            // Резиновое поле добавления нового пути
            ui.horizontal(|ui| {
                let btn_width = 95.0;
                let input_width = (ui.available_width() - btn_width - 8.0).max(150.0);

                ui.add(
                    egui::TextEdit::singleline(&mut self.new_path_input)
                        .hint_text("Вставьте новый путь...")
                        .desired_width(input_width),
                );
                if ui
                    .add_sized([btn_width, 20.0], egui::Button::new("+ Добавить"))
                    .clicked()
                    && !self.new_path_input.trim().is_empty()
                {
                    self.entries.push(PathEntry {
                        path: self.new_path_input.trim().to_string(),
                        exists: false,
                        is_duplicate: false,
                        is_cross_duplicate: false,
                    });
                    self.new_path_input.clear();
                    self.recalculate_flags();
                }
            });

            // Панель поиска и фильтрации
            ui.horizontal_wrapped(|ui| {
                ui.label("🔍 Фильтр:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.search_query)
                        .hint_text("Поиск по тексту...")
                        .desired_width(200.0),
                );
                if !self.search_query.is_empty()
                    && ui.button("✕").on_hover_text("Очистить поиск").clicked()
                {
                    self.search_query.clear();
                }
                ui.separator();
                ui.selectable_value(&mut self.filter_mode, FilterMode::All, "Все");
                ui.selectable_value(&mut self.filter_mode, FilterMode::Issues, "⚠ Проблемные");
                ui.selectable_value(&mut self.filter_mode, FilterMode::Broken, "🔴 Битые");
                ui.selectable_value(
                    &mut self.filter_mode,
                    FilterMode::Duplicates,
                    "🟡 Дубликаты",
                );
                ui.selectable_value(&mut self.filter_mode, FilterMode::Long, "📏 Длинные");
            });
            ui.separator();
            // Резиновый список путей с учетом фильтра
            let mut to_remove = None;
            let mut to_compress = None;
            let mut needs_recalc = false;
            let query_lower = self.search_query.trim().to_lowercase();
            let other_name = match self.scope {
                Scope::User => "System (HKLM)",
                Scope::Machine => "User (HKCU)",
            };
            // Предварительно собираем индексы подходящих строк, чтобы сохранить оригинальный индекс в self.entries
            let visible_indices: Vec<usize> = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, e)| self.matches_filter(e, &query_lower))
                .map(|(i, _)| i)
                .collect();
            ui.label(
                egui::RichText::new(format!(
                    "Показано: {} из {}",
                    visible_indices.len(),
                    self.entries.len()
                ))
                .small()
                .weak(),
            );
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for i in visible_indices {
                        let can_compress = self.can_compress_entry(&self.entries[i]);
                        let entry = &mut self.entries[i];
                        ui.horizontal(|ui| {
                            let (color, tip) = if !entry.exists {
                                (egui::Color32::RED, "Папка не найдена на диске".to_string())
                            } else if entry.is_duplicate {
                                (
                                    egui::Color32::YELLOW,
                                    "Дубликат внутри текущего списка".to_string(),
                                )
                            } else if entry.is_cross_duplicate {
                                (
                                    egui::Color32::from_rgb(255, 165, 0),
                                    format!("Уже есть в {}", other_name),
                                )
                            } else {
                                (egui::Color32::GREEN, "OK".to_string())
                            };
                            ui.colored_label(color, "●").on_hover_text(tip);
                            let right_controls_width = 135.0;
                            let text_width =
                                (ui.available_width() - right_controls_width).max(150.0);
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut entry.path)
                                        .desired_width(text_width),
                                )
                                .changed()
                            {
                                needs_recalc = true;
                            }
                            if can_compress {
                                if ui
                                    .add_sized([82.0, 20.0], egui::Button::new("→ Junction"))
                                    .clicked()
                                {
                                    to_compress = Some(i);
                                }
                            } else {
                                ui.add_space(86.0);
                            }
                            if ui.add_sized([24.0, 20.0], egui::Button::new("✕")).clicked() {
                                to_remove = Some(i);
                            }
                        });
                    }
                });
            if let Some(idx) = to_compress {
                self.compress_one(idx);
            }
            if let Some(idx) = to_remove {
                self.entries.remove(idx);
                needs_recalc = true;
            }
            if needs_recalc {
                self.recalculate_flags();
            }
        });
    }
}
