//! Design tokens (update.md §3) and egui style.
//!
//! bg #05080C · panel #0B141C (translucent) with a 1 px #5FE3FF border at 60 % ·
//! primary #5FE3FF · amber #FFB347 · green #7CFF9E · danger #FF4D6D ·
//! JetBrains Mono everywhere (monospaced, so every digit has the same advance:
//! numbers are tabular by construction).

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0x05, 0x08, 0x0C);
/// #0B141C at ~88 % opacity (premultiplied by egui on construction).
pub const PANEL: Color32 = Color32::from_rgba_premultiplied(0x0A, 0x12, 0x19, 0xE0);
pub const PRIMARY: Color32 = Color32::from_rgb(0x5F, 0xE3, 0xFF);
pub const AMBER: Color32 = Color32::from_rgb(0xFF, 0xB3, 0x47);
pub const GREEN: Color32 = Color32::from_rgb(0x7C, 0xFF, 0x9E);
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x4D, 0x6D);
pub const TEXT: Color32 = Color32::from_rgb(0xC8, 0xD6, 0xE0);
pub const DIM: Color32 = Color32::from_rgb(0x5A, 0x6B, 0x78);
pub const GRID: Color32 = Color32::from_rgb(0x14, 0x22, 0x2D);

/// 1 px primary at 60 % opacity.
pub fn border() -> Stroke {
    Stroke::new(1.0, PRIMARY.gamma_multiply(0.6))
}

pub fn panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(border())
        .inner_margin(egui::Margin::same(8))
        .corner_radius(egui::CornerRadius::same(2))
}

/// Colours for clusters (connected components), largest first. Amber and
/// danger are reserved for cycles and dying points, so they are not used.
pub const CLUSTER: [Color32; 8] = [
    PRIMARY,
    GREEN,
    Color32::from_rgb(0x6E, 0x8B, 0xFF),
    Color32::from_rgb(0xC0, 0x8B, 0xFF),
    Color32::from_rgb(0x3F, 0xB8, 0xA8),
    Color32::from_rgb(0xE8, 0xF4, 0xFF),
    Color32::from_rgb(0x8F, 0xD3, 0xFF),
    Color32::from_rgb(0xB8, 0xFF, 0x6E),
];

pub fn cluster_color(rank: usize) -> Color32 {
    CLUSTER[rank % CLUSTER.len()]
}

pub fn verdict_color(v: &str) -> Color32 {
    match v {
        "success" => GREEN,
        "no_signal" => DIM,
        "fail_order" => AMBER,
        _ => DANGER,
    }
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "jbm".into(),
        Arc::new(FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"))),
    );
    for fam in [FontFamily::Monospace, FontFamily::Proportional] {
        fonts.families.entry(fam).or_default().insert(0, "jbm".into());
    }
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::new(10.0, FontFamily::Monospace)),
            (TextStyle::Body, FontId::new(12.0, FontFamily::Monospace)),
            (TextStyle::Monospace, FontId::new(12.0, FontFamily::Monospace)),
            (TextStyle::Button, FontId::new(12.0, FontFamily::Monospace)),
            (TextStyle::Heading, FontId::new(13.0, FontFamily::Monospace)),
        ]
        .into();
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.window_stroke = border();
        v.extreme_bg_color = BG;
        v.faint_bg_color = GRID;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = PRIMARY;
        v.selection.bg_fill = PRIMARY.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, PRIMARY);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, GRID);
        v.widgets.inactive.bg_fill = Color32::from_rgb(0x0F, 0x1C, 0x26);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x0F, 0x1C, 0x26);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, PRIMARY.gamma_multiply(0.25));
        v.widgets.hovered.bg_fill = Color32::from_rgb(0x13, 0x26, 0x33);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x13, 0x26, 0x33);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, PRIMARY.gamma_multiply(0.8));
        v.widgets.active.bg_fill = PRIMARY.gamma_multiply(0.3);
        v.widgets.active.weak_bg_fill = PRIMARY.gamma_multiply(0.3);
        v.widgets.active.bg_stroke = Stroke::new(1.0, PRIMARY);
        v.slider_trailing_fill = true;
        s.spacing.item_spacing = egui::vec2(6.0, 4.0);
    });
}

/// Section heading: small caps-ish label in primary.
pub fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text.to_ascii_uppercase()).color(PRIMARY).strong().size(11.0));
}

/// Faint horizontal scanlines over `rect` (static: no animated noise).
pub fn scanlines(painter: &egui::Painter, rect: egui::Rect) {
    let c = Color32::from_rgba_premultiplied(0, 0, 0, 38);
    let mut y = rect.top();
    while y < rect.bottom() {
        painter.hline(rect.x_range(), y, Stroke::new(1.0, c));
        y += 3.0;
    }
}
