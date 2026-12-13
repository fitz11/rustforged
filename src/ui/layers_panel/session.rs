//! Live Session viewport controls UI.

use bevy_egui::egui;

use bevy::math::Vec2;

use crate::session::LiveSessionState;
use crate::session::state::{MAX_VIEWPORT_WIDTH, MIN_VIEWPORT_SIZE};

/// Renders the Live Session controls (shown while a session is active). Returns true if
/// the user changed anything.
///
/// `move_while_frozen` is the setting that lets viewport moves reach players
/// while their view is frozen; `grid_size` is the map's.
pub fn render_session_controls(
    ui: &mut egui::Ui,
    session_state: &mut LiveSessionState,
    move_while_frozen: bool,
    grid_size: f32,
) -> bool {
    let mut changed = false;

    if let Some(ref monitor) = session_state.selected_monitor {
        ui.label(egui::RichText::new(format!("Monitor: {}", monitor.name)).size(13.0));
        ui.label(
            egui::RichText::new(format!(
                "{}x{}",
                monitor.physical_size.x, monitor.physical_size.y
            ))
            .size(13.0)
            .weak(),
        );
    }

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        changed |= toggle_switch(ui, &mut session_state.blackout)
            .on_hover_text("Show players a black screen (Ctrl+B)")
            .changed();
        ui.label(egui::RichText::new("Blackout").size(14.0));
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        changed |= toggle_switch(ui, &mut session_state.frozen)
            .on_hover_text("Hold the player view while you edit the map")
            .changed();
        ui.label(egui::RichText::new("Freeze player view").size(14.0));
    });
    if session_state.frozen {
        let hint = if move_while_frozen {
            "Players see the map as it was when frozen. Viewport moves still reach them."
        } else {
            "Players see the map and view as they were when frozen."
        };
        ui.label(egui::RichText::new(hint).size(12.0).weak());
    }

    ui.add_space(8.0);
    ui.label(egui::RichText::new("Position").size(14.0).strong());

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("X:").size(14.0));
        changed |= ui
            .add(
                egui::DragValue::new(&mut session_state.viewport_center.x)
                    .speed(5.0)
                    .suffix(" px"),
            )
            .changed();
    });
    ui.add_space(2.0);

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Y:").size(14.0));
        changed |= ui
            .add(
                egui::DragValue::new(&mut session_state.viewport_center.y)
                    .speed(5.0)
                    .suffix(" px"),
            )
            .changed();
    });

    ui.add_space(8.0);
    ui.label(egui::RichText::new("Size").size(14.0).strong());

    // One slider for how much of the map players see; the height follows the monitor's
    // shape. Shown in grid cells across the player screen, moving a whole cell at a time
    // unless Shift is held.
    let aspect = session_state.monitor_aspect_ratio();
    let mut width = session_state.viewport_size.x;
    let cells = move |px: f64| px / grid_size as f64;
    let fine = ui.input(|i| i.modifiers.shift);
    if ui
        .add(
            egui::Slider::new(&mut width, MIN_VIEWPORT_SIZE..=MAX_VIEWPORT_WIDTH)
                .logarithmic(true)
                .custom_formatter(move |px, _| {
                    let cells = cells(px);
                    if (cells - cells.round()).abs() < 0.05 {
                        format!("{:.0} cells", cells)
                    } else {
                        format!("{:.1} cells", cells)
                    }
                })
                .custom_parser(move |text| {
                    let text = text.trim().trim_end_matches("cells").trim();
                    text.parse::<f64>().ok().map(|c| c * grid_size as f64)
                }),
        )
        .on_hover_text(
            "How many grid cells fit across the player screen (hold Shift for finer steps)",
        )
        .changed()
    {
        if !fine {
            width = snap_to_whole_cells(width, grid_size);
        }
        session_state.viewport_size = Vec2::new(width, width / aspect);
        changed = true;
    }

    ui.add_space(8.0);
    ui.label(egui::RichText::new("Rotation").size(14.0).strong());

    ui.horizontal(|ui| {
        if ui.add_sized([28.0, 26.0], egui::Button::new("↺")).clicked() {
            session_state.rotate_ccw();
            changed = true;
        }
        ui.label(egui::RichText::new(format!("{}°", session_state.rotation_degrees)).size(14.0));
        if ui.add_sized([28.0, 26.0], egui::Button::new("↻")).clicked() {
            session_state.rotate_cw();
            changed = true;
        }
    });

    ui.add_space(12.0);

    if ui
        .add_sized([140.0, 26.0], egui::Button::new("End Session"))
        .clicked()
    {
        session_state.is_active = false;
        changed = true;
    }
    changed
}

/// An on/off switch, like a checkbox without a label
fn toggle_switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let size = ui.spacing().interact_size.y * egui::vec2(2.0, 1.0);
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, "")
    });

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let visuals = ui.style().interact_selectable(&response, *on);
        let rect = rect.expand(visuals.expansion);
        let radius = 0.5 * rect.height();
        ui.painter().rect(
            rect,
            radius,
            visuals.bg_fill,
            visuals.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        ui.painter().circle(
            egui::pos2(knob_x, rect.center().y),
            0.75 * radius,
            visuals.bg_fill,
            visuals.fg_stroke,
        );
    }

    response
}

/// `width` rounded to a whole number of grid cells, staying within the slider's range
fn snap_to_whole_cells(width: f32, grid_size: f32) -> f32 {
    if grid_size <= 0.0 {
        return width;
    }
    let min_cells = (MIN_VIEWPORT_SIZE / grid_size).ceil();
    let max_cells = (MAX_VIEWPORT_WIDTH / grid_size).floor().max(min_cells);
    (width / grid_size).round().clamp(min_cells, max_cells) * grid_size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_snap_to_whole_cells() {
        assert_eq!(snap_to_whole_cells(1430.0, 70.0), 1400.0);
        assert_eq!(snap_to_whole_cells(1470.0, 70.0), 1470.0);
        // Never below the smallest viewport: 100 px is 1.4 cells, so 2 cells
        assert_eq!(snap_to_whole_cells(100.0, 70.0), 140.0);
        // Never above the largest: 10,000 px is 142.9 cells, so 142
        assert_eq!(snap_to_whole_cells(10_000.0, 70.0), 9940.0);
    }
}
