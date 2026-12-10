//! Icon glyphs. All of them exist in egui's bundled fonts — the test below
//! checks every non-text character used anywhere in the GUI sources.

pub const ADD: &str = "➕";
pub const CLEANUP: &str = "✨";
pub const SEARCH: &str = "🔍";
pub const CLEAR: &str = "✖";
pub const UNDO: &str = "↩";
pub const REDO: &str = "↪";
pub const SETTINGS: &str = "⚙";
pub const BACKUPS: &str = "🗄";
pub const RELOAD: &str = "🔄";
pub const USER: &str = "👤";
pub const SYSTEM: &str = "🖥";
pub const SAVE: &str = "💾";
pub const ADMIN: &str = "🛡";
pub const LOCK: &str = "🔒";
pub const WARN: &str = "⚠";
pub const DRAG: &str = "☰";
pub const DELETE: &str = "🗑";
pub const TO_SYSTEM: &str = "➡";
pub const TO_USER: &str = "⬅";
pub const TRANSFER: &str = "↔";
pub const COMPRESS: &str = "🔗";
pub const EXPAND: &str = "✂";
pub const FOLDER: &str = "📂";
pub const COPY: &str = "📋";
pub const TOP: &str = "⏫";
pub const UP: &str = "⬆";
pub const DOWN: &str = "⬇";
pub const BOTTOM: &str = "⏬";
pub const DIRTY: &str = "•";

#[cfg(test)]
mod tests {
    use eframe::egui;

    /// Every source file of the GUI, so new glyphs are checked automatically.
    const SOURCES: &[&str] = &[
        include_str!("app.rs"),
        include_str!("i18n.rs"),
        include_str!("icons.rs"),
        include_str!("main.rs"),
        include_str!("theme.rs"),
        include_str!("views/mod.rs"),
        include_str!("views/dialogs.rs"),
        include_str!("views/footer.rs"),
        include_str!("views/header.rs"),
        include_str!("views/list.rs"),
        include_str!("views/toolbar.rs"),
    ];

    fn is_text(c: char) -> bool {
        c.is_ascii() || c.is_alphabetic() || matches!(c, '—' | '«' | '»' | '…' | '№' | '→' | '·')
    }

    #[test]
    fn all_glyphs_are_in_bundled_fonts() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |_| {});
        out.textures_delta.clear();
        let font = egui::FontId::proportional(14.0);
        let mut missing: Vec<String> = Vec::new();
        ctx.fonts_mut(|f| {
            for c in SOURCES
                .iter()
                .flat_map(|s| s.chars())
                .filter(|&c| !is_text(c))
            {
                if !f.has_glyph(&font, c) {
                    let entry = format!("{c} (U+{:04X})", c as u32);
                    if !missing.contains(&entry) {
                        missing.push(entry);
                    }
                }
            }
        });
        assert!(
            missing.is_empty(),
            "glyphs missing from fonts: {}",
            missing.join(", ")
        );
    }
}
