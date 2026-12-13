//! The editor's look: a warm grey, orange and amber theme, with Alegreya Sans for text
//! and Cinzel for headings. Applied to the editor's egui context once, before its first
//! pass begins: fonts only take effect when a pass begins, and the heading font must be
//! there before anything is drawn with it.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};

use crate::theme::ui::palette;

/// egui font family for headings and the wordmark
pub const HEADING_FAMILY: &str = "heading";

/// Body text: Alegreya Sans, a humanist sans with a calligraphic touch
const BODY_FONT: &[u8] = include_bytes!("../../assets/fonts/AlegreyaSans-Medium.ttf");
/// Headings: Cinzel, Roman inscriptional capitals (a variable font, set bold below)
const HEADING_FONT: &[u8] = include_bytes!("../../assets/fonts/Cinzel-Variable.ttf");

/// Applies the theme to the editor's egui context, once it exists
pub fn apply_editor_style(mut contexts: EguiContexts, mut applied: Local<bool>) {
    if *applied {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    ctx.set_fonts(fonts());
    ctx.all_styles_mut(style);
    *applied = true;
}

fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();

    // Alegreya Sans has a small x-height: a little larger keeps it as readable as before
    let body_tweak = egui::FontTweak {
        scale: 1.1,
        ..Default::default()
    };
    fonts.font_data.insert(
        "alegreya_sans".into(),
        egui::FontData::from_static(BODY_FONT)
            .tweak(body_tweak)
            .into(),
    );
    let heading_tweak = egui::FontTweak {
        coords: egui::epaint::text::VariationCoords::new([(b"wght", 700.0)]),
        ..Default::default()
    };
    fonts.font_data.insert(
        "cinzel".into(),
        egui::FontData::from_static(HEADING_FONT)
            .tweak(heading_tweak)
            .into(),
    );

    // Ours first; egui's own fonts stay behind them for symbols (arrows, ● and so on)
    let proportional = fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    proportional.insert(0, "alegreya_sans".into());
    let fallbacks = proportional.clone();
    let mut heading = vec!["cinzel".to_string()];
    heading.extend(fallbacks);
    fonts
        .families
        .insert(egui::FontFamily::Name(HEADING_FAMILY.into()), heading);
    fonts
}

fn style(style: &mut egui::Style) {
    use egui::{Color32, CornerRadius, FontFamily, FontId, Shadow, Stroke, TextStyle};

    style.text_styles = [
        (
            TextStyle::Small,
            FontId::new(11.5, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(14.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Heading,
            FontId::new(19.0, FontFamily::Name(HEADING_FAMILY.into())),
        ),
        (
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        ),
    ]
    .into();

    let spacing = &mut style.spacing;
    spacing.item_spacing = egui::vec2(6.0, 5.0);
    spacing.button_padding = egui::vec2(9.0, 4.0);
    spacing.menu_margin = egui::Margin::same(6);
    spacing.window_margin = egui::Margin::same(12);

    let v = &mut style.visuals;
    *v = egui::Visuals::dark();
    // Small enough that checkboxes stay square
    let radius = CornerRadius::same(4);

    v.panel_fill = palette::PANEL;
    v.window_fill = palette::WINDOW;
    v.window_stroke = Stroke::new(1.0, palette::ORANGE_DEEP.gamma_multiply(0.6));
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    v.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 10,
        spread: 0,
        color: Color32::from_black_alpha(90),
    };
    v.extreme_bg_color = palette::DEEP;
    v.faint_bg_color = palette::FAINT;
    v.code_bg_color = palette::DEEP;
    v.hyperlink_color = palette::AMBER;
    v.warn_fg_color = palette::AMBER;
    v.error_fg_color = palette::ERROR;
    v.slider_trailing_fill = true;
    v.text_cursor.stroke = Stroke::new(2.0, palette::AMBER);

    // Selected buttons (the current tool, say) and the filled part of sliders: orange,
    // with dark text on it
    v.selection.bg_fill = palette::ORANGE;
    v.selection.stroke = Stroke::new(1.0, palette::ON_ACCENT);

    let w = &mut v.widgets;
    // Labels, separators, frames
    w.noninteractive.bg_fill = palette::PANEL;
    w.noninteractive.weak_bg_fill = palette::PANEL;
    w.noninteractive.bg_stroke = Stroke::new(1.0, palette::BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, palette::TEXT);
    w.noninteractive.corner_radius = radius;

    // Buttons at rest: raised warm grey with a faint edge
    w.inactive.bg_fill = palette::SURFACE;
    w.inactive.weak_bg_fill = palette::SURFACE;
    w.inactive.bg_stroke = Stroke::new(1.0, palette::BORDER);
    w.inactive.fg_stroke = Stroke::new(1.0, palette::TEXT);
    w.inactive.corner_radius = radius;

    // Hovered: lighter, with an amber edge
    w.hovered.bg_fill = palette::SURFACE_HOVER;
    w.hovered.weak_bg_fill = palette::SURFACE_HOVER;
    w.hovered.bg_stroke = Stroke::new(1.0, palette::AMBER.gamma_multiply(0.8));
    w.hovered.fg_stroke = Stroke::new(1.5, palette::TEXT_BRIGHT);
    w.hovered.corner_radius = radius;
    w.hovered.expansion = 1.0;

    // Pressed: deep orange
    w.active.bg_fill = palette::ORANGE_DEEP;
    w.active.weak_bg_fill = palette::ORANGE_DEEP;
    w.active.bg_stroke = Stroke::new(1.0, palette::AMBER);
    w.active.fg_stroke = Stroke::new(2.0, palette::TEXT_BRIGHT);
    w.active.corner_radius = radius;
    w.active.expansion = 1.0;

    // Open menus and combo boxes
    w.open.bg_fill = palette::SURFACE_HOVER;
    w.open.weak_bg_fill = palette::SURFACE_HOVER;
    w.open.bg_stroke = Stroke::new(1.0, palette::ORANGE);
    w.open.fg_stroke = Stroke::new(1.0, palette::TEXT_BRIGHT);
    w.open.corner_radius = radius;
}

/// A section or window title: Cinzel, in amber
pub fn heading_text(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text)
        .family(egui::FontFamily::Name(HEADING_FAMILY.into()))
        .size(size)
        .color(palette::AMBER)
}

/// A thin rule under a heading: orange, fading out to the right
pub fn accent_rule(ui: &mut egui::Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 2.0), egui::Sense::hover());
    let mut mesh = egui::Mesh::default();
    let left = palette::ORANGE;
    let right = palette::ORANGE.gamma_multiply(0.0);
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
}
