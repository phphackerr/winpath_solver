//! Colours, sizes and small styled widgets.

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Margin, RichText, Stroke, TextStyle, Visuals,
};

/// Size of square icon buttons.
pub const ICON_BUTTON: egui::Vec2 = egui::vec2(32.0, 28.0);
/// Glyph size inside icon buttons.
pub const ICON_SIZE: f32 = 16.0;

/// Semantic colours, tuned separately for dark and light themes.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub ok: Color32,
    pub missing: Color32,
    pub duplicate: Color32,
    pub shared: Color32,
    pub accent: Color32,
    pub muted: Color32,
    pub warn_fill: Color32,
    pub warn_text: Color32,
    pub error: Color32,
    pub orange: Color32,
    pub success: Color32,
    pub row_alt: Color32,
    pub drop_line: Color32,
    // Icon tints.
    pub danger: Color32,
    pub transfer: Color32,
    pub link: Color32,
    pub unlink: Color32,
    pub add: Color32,
    pub magic: Color32,
}

impl Palette {
    pub fn of(visuals: &Visuals) -> Self {
        if visuals.dark_mode {
            Self {
                ok: Color32::from_rgb(98, 196, 120),
                missing: Color32::from_rgb(235, 100, 95),
                duplicate: Color32::from_rgb(230, 190, 80),
                shared: Color32::from_rgb(110, 170, 240),
                accent: Color32::from_rgb(90, 150, 240),
                muted: Color32::from_gray(140),
                warn_fill: Color32::from_rgb(70, 55, 20),
                warn_text: Color32::from_rgb(245, 205, 120),
                error: Color32::from_rgb(240, 110, 100),
                orange: Color32::from_rgb(240, 150, 70),
                success: Color32::from_rgb(110, 205, 130),
                row_alt: Color32::from_white_alpha(6),
                drop_line: Color32::from_rgb(90, 150, 240),
                danger: Color32::from_rgb(235, 105, 100),
                transfer: Color32::from_rgb(100, 165, 245),
                link: Color32::from_rgb(190, 140, 250),
                unlink: Color32::from_rgb(245, 165, 85),
                add: Color32::from_rgb(110, 205, 130),
                magic: Color32::from_rgb(240, 200, 90),
            }
        } else {
            Self {
                ok: Color32::from_rgb(40, 150, 70),
                missing: Color32::from_rgb(200, 50, 45),
                duplicate: Color32::from_rgb(180, 130, 0),
                shared: Color32::from_rgb(30, 110, 200),
                accent: Color32::from_rgb(30, 100, 210),
                muted: Color32::from_gray(110),
                warn_fill: Color32::from_rgb(255, 243, 205),
                warn_text: Color32::from_rgb(120, 80, 0),
                error: Color32::from_rgb(190, 40, 35),
                orange: Color32::from_rgb(210, 110, 20),
                success: Color32::from_rgb(30, 130, 60),
                row_alt: Color32::from_black_alpha(8),
                drop_line: Color32::from_rgb(30, 100, 210),
                danger: Color32::from_rgb(200, 55, 50),
                transfer: Color32::from_rgb(30, 110, 210),
                link: Color32::from_rgb(125, 70, 200),
                unlink: Color32::from_rgb(200, 110, 20),
                add: Color32::from_rgb(30, 140, 60),
                magic: Color32::from_rgb(175, 125, 0),
            }
        }
    }
}

/// Global style: larger text and controls, rounder widgets, thin scroll bars.
pub fn install(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        use egui::FontFamily::{Monospace, Proportional};
        style.text_styles = [
            (TextStyle::Small, FontId::new(12.0, Proportional)),
            (TextStyle::Body, FontId::new(15.0, Proportional)),
            (TextStyle::Button, FontId::new(15.0, Proportional)),
            (TextStyle::Monospace, FontId::new(14.0, Monospace)),
            (TextStyle::Heading, FontId::new(20.0, Proportional)),
        ]
        .into();

        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = 30.0;
        style.spacing.scroll = egui::style::ScrollStyle {
            bar_width: 6.0,
            floating_width: 6.0,
            ..egui::style::ScrollStyle::floating()
        };

        let r = CornerRadius::same(6);
        let w = &mut style.visuals.widgets;
        for state in [
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
            &mut w.noninteractive,
        ] {
            state.corner_radius = r;
        }
        style.visuals.window_corner_radius = CornerRadius::same(10);
        style.visuals.menu_corner_radius = CornerRadius::same(8);
    });
}

/// Square button showing a tinted glyph.
pub fn icon_button(ui: &mut egui::Ui, enabled: bool, icon: &str, color: Color32) -> egui::Response {
    let text = RichText::new(icon).size(ICON_SIZE).color(color);
    // Exact size (not just a minimum) so empty slots of the same size line up.
    ui.add_enabled_ui(enabled, |ui| {
        ui.add_sized(ICON_BUTTON, egui::Button::new(text))
    })
    .inner
}

/// Button with a tinted glyph followed by a label.
pub fn labeled_button(icon: &str, color: Color32, label: &str) -> egui::Button<'static> {
    let mut job = egui::text::LayoutJob::default();
    let body = FontId::proportional(15.0);
    job.append(
        icon,
        0.0,
        egui::TextFormat::simple(FontId::proportional(ICON_SIZE), color),
    );
    job.append(
        label,
        8.0,
        egui::TextFormat {
            font_id: body,
            ..Default::default()
        },
    );
    egui::Button::new(job).min_size(egui::vec2(0.0, ICON_BUTTON.y))
}

/// Coloured status dot painted as a shape (independent of fonts).
pub fn status_dot(ui: &mut egui::Ui, color: Color32, hollow: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
    let painter = ui.painter();
    if hollow {
        painter.circle_stroke(rect.center(), 5.0, Stroke::new(2.0, color));
    } else {
        painter.circle_filled(rect.center(), 5.0, color);
    }
    resp
}

/// A rounded, tinted callout box.
pub fn callout(ui: &mut egui::Ui, fill: Color32, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(add);
        });
}

/// A small pill-shaped label.
pub fn chip(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.18))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| ui.label(RichText::new(text).small().color(color)))
        .response
}
