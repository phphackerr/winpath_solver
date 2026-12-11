//! The list of PATH entries.

use crate::app::{Action, Filter, Model, UiState};
use crate::i18n::fmt;
use crate::icons;
use crate::theme::{self, Palette, chip};
use eframe::egui::{self, RichText, Sense};
use winpath_core::{EntryInfo, Scope, Status};

fn matches(filter: Filter, query: &str, raw: &str, info: &EntryInfo) -> bool {
    if !query.is_empty()
        && !raw.to_lowercase().contains(query)
        && !info.expanded.to_lowercase().contains(query)
    {
        return false;
    }
    match filter {
        Filter::All => true,
        Filter::Issues => info.status().is_issue(),
        Filter::Missing => !info.exists,
        Filter::Duplicates => info.duplicate_of.is_some(),
        Filter::Shared => info.in_other_scope,
        Filter::Long => info.compressible,
    }
}

pub fn show(ui: &mut egui::Ui, model: &Model, state: &mut UiState, out: &mut Vec<Action>) {
    let tr = model.tr;
    let pal = Palette::of(ui.visuals());
    let scope = model.scope;
    let entries = model.ws.entries(scope);
    let analysis = model.analysis(scope);
    let writable = model.writable(scope);
    let query = state.search.trim().to_lowercase();

    let visible: Vec<usize> = (0..entries.len())
        .filter(|&i| {
            analysis
                .entries
                .get(i)
                .is_some_and(|info| matches(state.filter, &query, &entries[i], info))
        })
        .collect();

    if visible.is_empty() {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            let text = if entries.is_empty() {
                tr.empty_list
            } else {
                tr.nothing_matches
            };
            ui.label(RichText::new(text).color(pal.muted).size(15.0));
        });
        return;
    }

    let other_name = model.scope_name(scope.other());
    let number_width = entries.len().to_string().len();

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (n, &i) in visible.iter().enumerate() {
                let raw = &entries[i];
                let info = &analysis.entries[i];
                let row_rect_start = ui.cursor().min;
                // Reserve a slot so the zebra stripe is painted *behind* the row.
                let background = ui.painter().add(egui::Shape::Noop);

                let inner = ui.horizontal(|ui| {
                    // Drag handle (reordering matters: Windows searches PATH front to back).
                    if writable {
                        let handle_id = egui::Id::unique(("path-row", scope, i));
                        ui.dnd_drag_source(handle_id, i, |ui| {
                            ui.label(RichText::new(icons::DRAG).size(16.0).color(pal.muted));
                        })
                        .response
                        .on_hover_text(tr.drag_tooltip);
                    }
                    let number = ui.label(
                        RichText::new(format!("{:>number_width$}", i + 1))
                            .monospace()
                            .color(pal.muted),
                    );

                    let (color, hollow, tip) = match info.status() {
                        Status::Ok => (pal.ok, false, tr.status_ok.to_string()),
                        Status::Missing => (pal.missing, true, tr.status_missing.to_string()),
                        Status::Duplicate => (
                            pal.duplicate,
                            false,
                            fmt(
                                tr.status_duplicate,
                                &[&(info.duplicate_of.unwrap_or(0) + 1)],
                            ),
                        ),
                        Status::Shared => {
                            (pal.shared, false, fmt(tr.status_shared, &[&other_name]))
                        }
                    };
                    theme::status_dot(ui, color, hollow).on_hover_text(tip);

                    // Right-to-left: buttons claim their room first, the text field fills the rest.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::icon_button(ui, writable, icons::DELETE, pal.danger)
                            .on_hover_text(tr.remove)
                            .clicked()
                        {
                            out.push(Action::Remove(i));
                        }
                        let arrow = if scope == Scope::User {
                            icons::TO_SYSTEM
                        } else {
                            icons::TO_USER
                        };
                        if theme::icon_button(
                            ui,
                            writable && model.writable(scope.other()),
                            arrow,
                            pal.transfer,
                        )
                        .on_hover_text(fmt(tr.move_to, &[&other_name]))
                        .on_disabled_hover_text(tr.need_admin)
                        .clicked()
                        {
                            out.push(Action::Transfer(i));
                        }
                        // Fixed slot so the columns line up on every row: the same
                        // button is always laid out, just hidden when it has no use.
                        let (icon, color, enabled, tip, action) = if info.expandable {
                            (
                                icons::EXPAND,
                                pal.unlink,
                                writable,
                                tr.expand_tooltip.to_string(),
                                Action::Expand(i),
                            )
                        } else {
                            (
                                icons::COMPRESS,
                                pal.link,
                                writable && model.junctions_supported,
                                fmt(tr.compress_tooltip, &[&model.config.junction_dir]),
                                Action::Compress(i),
                            )
                        };
                        let visible = info.compressible || info.expandable;
                        let clicked = ui
                            .scope(|ui| {
                                if !visible {
                                    ui.set_invisible();
                                }
                                theme::icon_button(ui, enabled, icon, color).on_hover_text(tip)
                            })
                            .inner
                            .clicked();
                        if visible && clicked {
                            out.push(action);
                        }

                        // Labels, so problems are readable without hovering. Laid out
                        // right-to-left; on screen: not found · = #N · scope · % · junction.
                        if info.is_junction {
                            if info.expandable {
                                chip(ui, tr.badge_junction, pal.link).on_hover_text(fmt(
                                    tr.badge_junction_tooltip,
                                    &[&info.expanded],
                                ));
                            } else {
                                // Installed by other software: grey and locked, so it
                                // reads as "not ours, left alone" without hovering.
                                let text = format!("{} {}", icons::LOCK, tr.badge_junction_foreign);
                                chip(ui, &text, pal.muted).on_hover_text(fmt(
                                    tr.badge_junction_foreign_tooltip,
                                    &[&info.expanded],
                                ));
                            }
                        }
                        if info.has_vars {
                            chip(ui, "%", pal.muted)
                                .on_hover_text(fmt(tr.badge_vars_tooltip, &[&info.expanded]));
                        }
                        if info.in_other_scope {
                            chip(ui, other_name, pal.shared)
                                .on_hover_text(fmt(tr.status_shared, &[&other_name]));
                        }
                        if let Some(first) = info.duplicate_of {
                            chip(ui, &fmt(tr.chip_duplicate, &[&(first + 1)]), pal.duplicate)
                                .on_hover_text(fmt(tr.status_duplicate, &[&(first + 1)]));
                        }
                        if !info.exists {
                            chip(ui, tr.chip_missing, pal.missing).on_hover_text(tr.status_missing);
                        }

                        let mut text = raw.clone();
                        let edit = ui.add_enabled(
                            writable,
                            egui::TextEdit::singleline(&mut text)
                                .desired_width(ui.available_width())
                                .margin(egui::vec2(8.0, 5.0))
                                .text_color_opt((!info.exists).then_some(pal.missing)),
                        );
                        if edit.changed() {
                            out.push(Action::Edit(i, text));
                        }
                        if edit.lost_focus() {
                            out.push(Action::EndEdit);
                        }
                        [number, edit]
                    })
                    .inner
                });

                // Whole-row interactions: drop target and zebra stripes.
                let row_rect = egui::Rect::from_min_max(
                    row_rect_start,
                    egui::pos2(ui.max_rect().right(), inner.response.rect.bottom()),
                );
                let row = ui.interact(
                    row_rect,
                    egui::Id::unique(("path-row-bg", scope, i)),
                    Sense::hover(),
                );
                if n % 2 == 1 {
                    let stripe = egui::Shape::rect_filled(
                        row_rect.expand2(egui::vec2(4.0, 2.0)),
                        4.0,
                        pal.row_alt,
                    );
                    ui.painter().set(background, stripe);
                }
                if writable {
                    if let Some(from) = row.dnd_hover_payload::<usize>() {
                        let y = if *from < i {
                            row_rect.bottom() + 2.0
                        } else {
                            row_rect.top() - 2.0
                        };
                        ui.painter().hline(
                            row_rect.x_range(),
                            y,
                            egui::Stroke::new(2.0, pal.drop_line),
                        );
                    }
                    if let Some(from) = row.dnd_release_payload::<usize>() {
                        out.push(Action::Reorder { from: *from, to: i });
                    }
                }
                for target in &inner.inner {
                    target.context_menu(|ui| context_menu(ui, model, i, info, entries.len(), out));
                }
            }
        });
}

fn context_menu(
    ui: &mut egui::Ui,
    model: &Model,
    i: usize,
    info: &EntryInfo,
    len: usize,
    out: &mut Vec<Action>,
) {
    let tr = model.tr;
    let writable = model.writable(model.scope);
    let mut item = |ui: &mut egui::Ui, enabled: bool, label: String, action: Action| {
        if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
            out.push(action);
            ui.close();
        }
    };
    item(
        ui,
        info.exists,
        format!("{}  {}", icons::FOLDER, tr.open_folder),
        Action::OpenInExplorer(i),
    );
    item(
        ui,
        true,
        format!("{}  {}", icons::COPY, tr.copy_path),
        Action::CopyPath(i),
    );
    ui.separator();
    item(
        ui,
        writable && i > 0,
        format!("{}  {}", icons::TOP, tr.move_top),
        Action::Reorder { from: i, to: 0 },
    );
    item(
        ui,
        writable && i > 0,
        format!("{}  {}", icons::UP, tr.move_up),
        Action::Reorder { from: i, to: i - 1 },
    );
    item(
        ui,
        writable && i + 1 < len,
        format!("{}  {}", icons::DOWN, tr.move_down),
        Action::Reorder { from: i, to: i + 1 },
    );
    item(
        ui,
        writable && i + 1 < len,
        format!("{}  {}", icons::BOTTOM, tr.move_bottom),
        Action::Reorder {
            from: i,
            to: len - 1,
        },
    );
    ui.separator();
    let other = model.scope_name(model.scope.other());
    item(
        ui,
        writable && model.writable(model.scope.other()),
        format!("{}  {}", icons::TRANSFER, fmt(tr.move_to, &[&other])),
        Action::Transfer(i),
    );
    if info.compressible {
        item(
            ui,
            writable && model.junctions_supported,
            format!("{}  {}", icons::COMPRESS, tr.compress),
            Action::Compress(i),
        );
    }
    if info.expandable {
        item(
            ui,
            writable,
            format!("{}  {}", icons::EXPAND, tr.expand),
            Action::Expand(i),
        );
    }
    ui.separator();
    item(
        ui,
        writable,
        format!("{}  {}", icons::DELETE, tr.remove),
        Action::Remove(i),
    );
}
