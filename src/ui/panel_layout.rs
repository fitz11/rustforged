//! Docked panel layout shared across egui UI systems.
//!
//! Since egui 0.34, panels must be shown inside a parent [`egui::Ui`] rather than directly
//! on the [`egui::Context`], and bevy_egui does not expose the root `Ui` of each pass. Our
//! panels are drawn by separate Bevy systems, so each one is given a parent `Ui` covering
//! the space left over by the panels shown before it in the current pass. That leftover
//! space is the map canvas.
//!
//! egui's own [`egui::Context::is_pointer_over_egui`] only knows about panels placed in its
//! root `Ui`, so it reports `false` over our panels. Use [`is_pointer_over_ui`] instead to
//! gate editor input.

use bevy_egui::egui;

/// Space left for the map canvas after the panels shown so far in a pass.
#[derive(Clone, Copy)]
struct PanelLayout {
    pass_nr: u64,
    panels_shown: usize,
    canvas: egui::Rect,
}

fn layout_id() -> egui::Id {
    egui::Id::new("rustforged_panel_layout")
}

/// Extension for showing an [`egui::Panel`] docked against the panels shown before it.
pub trait DockedPanel {
    /// Show the panel at the edge of the space not yet taken by other panels this pass.
    fn show_docked<R>(
        self,
        ctx: &egui::Context,
        add_contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<R>;
}

impl DockedPanel for egui::Panel {
    fn show_docked<R>(
        self,
        ctx: &egui::Context,
        add_contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<R> {
        let pass_nr = ctx.cumulative_pass_nr();
        let layout = ctx
            .data(|data| data.get_temp::<PanelLayout>(layout_id()))
            .filter(|layout| layout.pass_nr == pass_nr)
            .unwrap_or(PanelLayout {
                pass_nr,
                panels_shown: 0,
                canvas: ctx.content_rect(),
            });

        let mut parent = egui::Ui::new(
            ctx.clone(),
            layout_id().with(layout.panels_shown),
            egui::UiBuilder::new()
                .layer_id(egui::LayerId::background())
                .max_rect(layout.canvas),
        );
        let response = self.show(&mut parent, add_contents);

        ctx.data_mut(|data| {
            data.insert_temp(
                layout_id(),
                PanelLayout {
                    pass_nr,
                    panels_shown: layout.panels_shown + 1,
                    canvas: parent.available_rect_before_wrap(),
                },
            )
        });
        response
    }
}

/// Which edge of the window a collapsible side panel docks against.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PanelEdge {
    Left,
    Right,
}

/// Width of a collapsed side panel: just room for its expand button.
const COLLAPSED_WIDTH: f32 = 20.0;
/// Size of the collapse/expand button.
const EDGE_BUTTON_SIZE: egui::Vec2 = egui::vec2(14.0, 44.0);

/// Shows a docked side panel that the user can collapse to a thin strip. While open, a
/// small button on its inner edge (halfway down) collapses it; while collapsed, the strip
/// shows a button at the same height to open it again. `add_contents` only runs while the
/// panel is open. egui remembers which panels are collapsed, by `id`.
pub fn show_collapsible_side_panel<R>(
    ctx: &egui::Context,
    edge: PanelEdge,
    id: &str,
    default_size: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let panel_id = egui::Id::new(id);
    let collapsed_id = panel_id.with("collapsed");
    let collapsed = ctx.data(|d| d.get_temp::<bool>(collapsed_id).unwrap_or(false));
    let new_panel = |id: egui::Id| match edge {
        PanelEdge::Left => egui::Panel::left(id),
        PanelEdge::Right => egui::Panel::right(id),
    };
    // The arrow points the way the panel will move: toward its edge to collapse
    let collapse_points_left = edge == PanelEdge::Left;

    if collapsed {
        new_panel(panel_id.with("strip"))
            .exact_size(COLLAPSED_WIDTH)
            .resizable(false)
            .frame(egui::Frame::side_top_panel(&ctx.global_style()).inner_margin(3))
            .show_docked(ctx, |ui| {
                ui.add_space(((ui.available_height() - EDGE_BUTTON_SIZE.y) / 2.0).max(0.0));
                ui.vertical_centered(|ui| {
                    if edge_button(ui, !collapse_points_left)
                        .on_hover_text("Show panel")
                        .clicked()
                    {
                        ctx.data_mut(|d| d.insert_temp(collapsed_id, false));
                    }
                });
            });
        return None;
    }

    let response = new_panel(panel_id)
        .default_size(default_size)
        .show_docked(ctx, add_contents);

    // The collapse button sits just outside the panel's inner edge, over the canvas
    let rect = response.response.rect;
    let x = match edge {
        PanelEdge::Left => rect.max.x,
        PanelEdge::Right => rect.min.x - EDGE_BUTTON_SIZE.x,
    };
    egui::Area::new(panel_id.with("collapse_button"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(x, rect.center().y - EDGE_BUTTON_SIZE.y / 2.0))
        .show(ctx, |ui| {
            if edge_button(ui, collapse_points_left)
                .on_hover_text("Hide panel")
                .clicked()
            {
                ctx.data_mut(|d| d.insert_temp(collapsed_id, true));
            }
        });
    Some(response.inner)
}

/// A narrow tab-like button with an arrow pointing left or right.
fn edge_button(ui: &mut egui::Ui, points_left: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(EDGE_BUTTON_SIZE, egui::Sense::click());
    let visuals = ui.style().interact(&response);
    let painter = ui.painter();
    painter.rect(
        rect,
        3.0,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let (dx, dy) = (3.0, 5.0);
    let points = if points_left {
        vec![
            egui::pos2(c.x - dx, c.y),
            egui::pos2(c.x + dx, c.y - dy),
            egui::pos2(c.x + dx, c.y + dy),
        ]
    } else {
        vec![
            egui::pos2(c.x + dx, c.y),
            egui::pos2(c.x - dx, c.y - dy),
            egui::pos2(c.x - dx, c.y + dy),
        ]
    };
    painter.add(egui::Shape::convex_polygon(
        points,
        visuals.fg_stroke.color,
        egui::Stroke::NONE,
    ));
    response
}

/// Shows a side panel's contents: `footer` pinned to the bottom, and `body` above it in a
/// scroll area, so a panel taller than the window can still be scrolled through.
pub fn scrolling_panel_body<R>(
    ui: &mut egui::Ui,
    id: &str,
    footer: impl FnOnce(&mut egui::Ui),
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Panel::bottom(egui::Id::new(id).with("footer"))
        .frame(egui::Frame::NONE)
        .show_separator_line(false)
        .show(ui, footer);
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink(false)
        .show(ui, body)
        .inner
}

/// A collapsible section of a side panel, under a heading. It starts open; egui remembers
/// whether it was collapsed by `id`. Returns `None` while collapsed (the body isn't drawn).
pub fn panel_section<R>(
    ui: &mut egui::Ui,
    id: &str,
    title: impl Into<String>,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    ui.add_space(4.0);
    let response = egui::CollapsingHeader::new(super::style::heading_text(title, 17.0))
        .id_salt(("panel_section", id))
        .default_open(true)
        .show_unindented(ui, |ui| {
            super::style::accent_rule(ui);
            ui.add_space(4.0);
            body(ui)
        });
    ui.add_space(4.0);
    response.body_returned
}

/// The map canvas: the part of the window the panels left in the last pass, in egui
/// points (the window's logical pixels).
pub fn canvas_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|data| data.get_temp::<PanelLayout>(layout_id()))
        .map(|layout| layout.canvas)
}

/// Returns true if the pointer is over any egui UI: a docked panel, window, or area.
pub fn is_pointer_over_ui(ctx: &egui::Context) -> bool {
    if ctx.is_pointer_over_egui() {
        return true;
    }
    let Some(pointer) = ctx.pointer_interact_pos() else {
        return false;
    };
    ctx.data(|data| data.get_temp::<PanelLayout>(layout_id()))
        .is_some_and(|layout| !layout.canvas.contains(pointer))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs one egui pass the way bevy_egui does: the root `Ui` from `run_ui` is left
    /// unused and each panel is shown by separate code.
    fn run_pass(ctx: &egui::Context, pointer: egui::Pos2) -> (egui::Rect, egui::Rect) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 800.0),
            )),
            events: vec![egui::Event::PointerMoved(pointer)],
            ..Default::default()
        };
        let mut rects = (egui::Rect::NOTHING, egui::Rect::NOTHING);
        let mut output = ctx.run_ui(input, |_| {
            let left = egui::Panel::left("left").show_docked(ctx, |ui| ui.label("left"));
            let top = egui::Panel::top("top").show_docked(ctx, |ui| ui.label("top"));
            rects = (left.response.rect, top.response.rect);
        });
        output.textures_delta.clear();
        rects
    }

    #[test]
    fn test_panels_dock_against_each_other() {
        let ctx = egui::Context::default();
        let (left, top) = run_pass(&ctx, egui::pos2(500.0, 400.0));
        assert_eq!(left.min, egui::Pos2::ZERO);
        assert_eq!(top.min, egui::pos2(left.max.x, 0.0));
        assert_eq!(top.max.x, 1000.0);
    }

    #[test]
    fn test_pointer_over_docked_panel_is_over_ui() {
        let ctx = egui::Context::default();
        let (left, top) = run_pass(&ctx, egui::Pos2::ZERO);
        for pointer in [left.center(), top.center()] {
            run_pass(&ctx, pointer);
            assert!(is_pointer_over_ui(&ctx), "pointer at {pointer:?}");
        }
    }

    #[test]
    fn test_pointer_over_canvas_is_not_over_ui() {
        let ctx = egui::Context::default();
        run_pass(&ctx, egui::pos2(600.0, 500.0));
        assert!(!is_pointer_over_ui(&ctx));
    }

    #[test]
    fn test_collapsed_side_panel_leaves_a_thin_strip() {
        let ctx = egui::Context::default();
        let pass = |ctx: &egui::Context| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 800.0),
                )),
                ..Default::default()
            };
            let mut shown = false;
            let mut output = ctx.run_ui(input, |_| {
                shown = show_collapsible_side_panel(ctx, PanelEdge::Left, "side", 200.0, |ui| {
                    ui.label("contents")
                })
                .is_some();
            });
            output.textures_delta.clear();
            (shown, canvas_rect(ctx).unwrap())
        };

        let (shown, canvas) = pass(&ctx);
        assert!(shown);
        assert!(canvas.min.x > 2.0 * COLLAPSED_WIDTH, "{canvas:?}");

        ctx.data_mut(|d| d.insert_temp(egui::Id::new("side").with("collapsed"), true));
        let (shown, canvas) = pass(&ctx);
        assert!(!shown);
        assert!((canvas.min.x - COLLAPSED_WIDTH).abs() <= 1.0, "{canvas:?}");
    }
}
