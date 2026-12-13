use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};

use crate::editor::fog::{FogBrushShape, FogState};
use crate::editor::markings::{MeasureShape, MeasureState};
use crate::editor::{AnnotationSettings, CurrentTool, EditorTool, SelectedLayer};
use crate::map::{DEFAULT_GRID_SIZE, GRID_SIZE_RANGE, Layer, MapData, MapDirtyState};
use crate::session::{LiveSessionState, MonitorSelectionDialog};

use super::panel_layout::DockedPanel;

/// Main toolbar showing tools and session controls
pub fn toolbar_ui(
    mut contexts: EguiContexts,
    mut current_tool: ResMut<CurrentTool>,
    mut map_data: ResMut<MapData>,
    mut dirty_state: ResMut<MapDirtyState>,
    session_state: Res<LiveSessionState>,
    mut dialog: ResMut<MonitorSelectionDialog>,
) -> Result {
    egui::Panel::top("main_toolbar")
        .frame(
            egui::Frame::side_top_panel(&contexts.ctx_mut()?.global_style())
                .inner_margin(egui::Margin::symmetric(12, 8)),
        )
        .show_docked(contexts.ctx_mut()?, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                ui.label(super::style::heading_text("Rustforged", 18.0));
                ui.add_space(10.0);

                // Tool buttons with keyboard shortcuts
                for tool in EditorTool::all() {
                    let selected = current_tool.tool == *tool;
                    let button_text = tool_button_label(tool);

                    let button =
                        egui::Button::new(egui::RichText::new(button_text).size(14.0).strong())
                            .min_size(egui::vec2(0.0, 28.0))
                            .selected(selected);

                    let response = ui.add(button);
                    if response.clicked() {
                        current_tool.tool = *tool;
                    }
                    response.on_hover_text(tool.display_name());
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(8.0);

                // Grid toggle
                let mut grid_visible = map_data.grid_visible;
                if ui
                    .checkbox(&mut grid_visible, "Grid")
                    .on_hover_text("Grid lines in the editor")
                    .changed()
                {
                    map_data.grid_visible = grid_visible;
                    dirty_state.mark_dirty();
                }
                let mut player_grid = map_data.player_grid_visible;
                if ui
                    .checkbox(&mut player_grid, "Players' grid")
                    .on_hover_text(
                        "Grid lines on the player screen. Turn off for battlemaps that have \
                         a grid drawn in.",
                    )
                    .changed()
                {
                    map_data.player_grid_visible = player_grid;
                    dirty_state.mark_dirty();
                }

                // Cell size, for lining the grid up with a battlemap drawn at another scale
                ui.add_space(8.0);
                ui.label("Cell:");
                let mut grid_size = map_data.grid_size;
                if ui
                    .add(
                        egui::DragValue::new(&mut grid_size)
                            .range(GRID_SIZE_RANGE)
                            .speed(0.1)
                            .max_decimals(2)
                            .suffix(" px"),
                    )
                    .on_hover_text(
                        "Size of a grid cell, to line the grid up with a battlemap's own. Drag \
                         or type a value; fractional sizes are allowed. Revealed fog follows \
                         the cells, so set this before revealing any.",
                    )
                    .changed()
                    && grid_size != map_data.grid_size
                {
                    map_data.grid_size = grid_size;
                    dirty_state.mark_dirty();
                }
                if map_data.grid_size != DEFAULT_GRID_SIZE
                    && ui
                        .small_button("↺")
                        .on_hover_text(format!("Reset to {DEFAULT_GRID_SIZE} px"))
                        .clicked()
                {
                    map_data.grid_size = DEFAULT_GRID_SIZE;
                    dirty_state.mark_dirty();
                }

                // Right-aligned session controls
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if session_state.is_active && session_state.blackout {
                        ui.colored_label(
                            egui::Color32::from_rgb(200, 200, 200),
                            egui::RichText::new("● LIVE · BLACKOUT").strong(),
                        )
                        .on_hover_text("Players see a black screen (Ctrl+B to show the map)");
                    } else if session_state.is_active && session_state.frozen {
                        ui.colored_label(
                            egui::Color32::from_rgb(115, 205, 255),
                            egui::RichText::new("● LIVE · FROZEN").strong(),
                        )
                        .on_hover_text("Players don't see map edits until you unfreeze");
                    } else if session_state.is_active {
                        ui.colored_label(
                            egui::Color32::from_rgb(100, 200, 100),
                            egui::RichText::new("● LIVE").strong(),
                        );
                    } else if ui
                        .add(egui::Button::new("Start Session").min_size(egui::vec2(0.0, 24.0)))
                        .clicked()
                    {
                        dialog.is_open = true;
                    }
                });
            });
        });
    Ok(())
}

/// Secondary toolbar showing settings for the active tool
pub fn tool_settings_ui(
    mut contexts: EguiContexts,
    current_tool: Res<CurrentTool>,
    mut annotation_settings: ResMut<AnnotationSettings>,
    mut selected_layer: ResMut<SelectedLayer>,
    mut fog_state: ResMut<FogState>,
    mut measure: ResMut<MeasureState>,
    map_data: Res<MapData>,
) -> Result {
    // Only show settings bar for tools that have settings
    let has_settings = current_tool.tool.is_annotation_tool()
        || current_tool.tool == EditorTool::Place
        || current_tool.tool == EditorTool::Brush
        || current_tool.tool == EditorTool::Fog
        || current_tool.tool == EditorTool::Measure;
    if !has_settings {
        return Ok(());
    }

    egui::Panel::top("tool_settings")
        .frame(
            egui::Frame::side_top_panel(&contexts.ctx_mut()?.global_style())
                .inner_margin(egui::Margin::symmetric(12, 6))
                .fill(crate::theme::ui::PANEL_BACKGROUND),
        )
        .show_docked(contexts.ctx_mut()?, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                match current_tool.tool {
                    EditorTool::Place | EditorTool::Brush => {
                        // Place/Brush tool settings
                        let tool_name = if current_tool.tool == EditorTool::Place {
                            "Place"
                        } else {
                            "Brush"
                        };
                        ui.label(
                            egui::RichText::new(format!("{} Settings:", tool_name))
                                .color(egui::Color32::LIGHT_GRAY),
                        );

                        ui.add_space(8.0);

                        // Layer selector
                        ui.label("Layer:");
                        let combo_id = if current_tool.tool == EditorTool::Place {
                            "place_layer_select"
                        } else {
                            "brush_layer_select"
                        };
                        egui::ComboBox::from_id_salt(combo_id)
                            .selected_text(selected_layer.layer.display_name())
                            .width(100.0)
                            .show_ui(ui, |ui| {
                                for layer in Layer::placeable() {
                                    let is_selected = selected_layer.layer == *layer;
                                    if ui
                                        .selectable_label(is_selected, layer.display_name())
                                        .clicked()
                                    {
                                        selected_layer.layer = *layer;
                                    }
                                }
                            });

                        if !map_data.is_layer_editable(selected_layer.layer) {
                            ui.add_space(8.0);
                            ui.colored_label(
                                crate::theme::ui::palette::AMBER,
                                "Layer is locked or hidden",
                            );
                        }

                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new("C/Shift+C: Cycle layers")
                                .color(egui::Color32::GRAY)
                                .size(11.0),
                        );

                        if current_tool.tool == EditorTool::Place {
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new(
                                    "Shift+Click: Keep placing  ·  Ctrl+Click: Free placement",
                                )
                                .color(egui::Color32::GRAY)
                                .size(11.0),
                            );
                        }
                    }
                    EditorTool::Draw | EditorTool::Line | EditorTool::Text => {
                        // Annotation tool settings
                        let tool_name = match current_tool.tool {
                            EditorTool::Draw => "Draw",
                            EditorTool::Line => "Line",
                            EditorTool::Text => "Text",
                            _ => "",
                        };
                        ui.label(
                            egui::RichText::new(format!("{} Settings:", tool_name))
                                .color(egui::Color32::LIGHT_GRAY),
                        );

                        ui.add_space(8.0);

                        // Color selection
                        ui.label("Color:");

                        let colors = [
                            (Color::srgb(1.0, 0.0, 0.0), "Red", egui::Color32::RED),
                            (Color::srgb(0.0, 0.0, 1.0), "Blue", egui::Color32::BLUE),
                            (
                                Color::srgb(0.0, 0.8, 0.0),
                                "Green",
                                egui::Color32::from_rgb(0, 200, 0),
                            ),
                            (Color::srgb(1.0, 1.0, 0.0), "Yellow", egui::Color32::YELLOW),
                            (Color::srgb(0.0, 0.0, 0.0), "Black", egui::Color32::BLACK),
                            (Color::srgb(1.0, 1.0, 1.0), "White", egui::Color32::WHITE),
                            (
                                Color::srgb(1.0, 0.5, 0.0),
                                "Orange",
                                egui::Color32::from_rgb(255, 128, 0),
                            ),
                            (
                                Color::srgb(0.5, 0.0, 0.5),
                                "Purple",
                                egui::Color32::from_rgb(128, 0, 128),
                            ),
                        ];

                        for (color, name, egui_color) in colors {
                            let current_srgba = annotation_settings.stroke_color.to_srgba();
                            let srgba = color.to_srgba();
                            let is_selected = (current_srgba.red - srgba.red).abs() < 0.01
                                && (current_srgba.green - srgba.green).abs() < 0.01
                                && (current_srgba.blue - srgba.blue).abs() < 0.01;

                            let button = egui::Button::new("")
                                .fill(egui_color)
                                .min_size(egui::vec2(18.0, 18.0))
                                .stroke(if is_selected {
                                    egui::Stroke::new(2.0, egui::Color32::WHITE)
                                } else {
                                    egui::Stroke::new(1.0, egui::Color32::DARK_GRAY)
                                });

                            let response = ui.add(button);
                            if response.clicked() {
                                annotation_settings.stroke_color = color;
                            }
                            response.on_hover_text(name);
                        }

                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(12.0);

                        // Tool-specific settings
                        match current_tool.tool {
                            EditorTool::Draw | EditorTool::Line => {
                                ui.label("Width:");
                                ui.add(
                                    egui::DragValue::new(&mut annotation_settings.stroke_width)
                                        .range(1.0..=20.0)
                                        .speed(0.5)
                                        .suffix(" px"),
                                );
                            }
                            EditorTool::Text => {
                                ui.label("Font Size:");
                                ui.add(
                                    egui::DragValue::new(&mut annotation_settings.font_size)
                                        .range(8.0..=72.0)
                                        .speed(1.0)
                                        .suffix(" pt"),
                                );
                            }
                            _ => {}
                        }
                    }
                    EditorTool::Fog => {
                        // Fog tool settings
                        ui.label(
                            egui::RichText::new("Fog Settings:").color(egui::Color32::LIGHT_GRAY),
                        );

                        if !map_data.is_layer_visible(Layer::FogOfWar) {
                            ui.add_space(8.0);
                            ui.colored_label(
                                crate::theme::ui::palette::AMBER,
                                "Fog is off: players see the whole map",
                            )
                            .on_hover_text("Turn on Enable Fog of War in the Layers panel");
                        }

                        ui.add_space(8.0);

                        ui.label("Brush:");
                        for shape in FogBrushShape::ALL {
                            if ui
                                .selectable_label(fog_state.brush_shape == shape, shape.name())
                                .clicked()
                            {
                                fog_state.brush_shape = shape;
                            }
                        }

                        ui.add_space(8.0);

                        match fog_state.brush_shape {
                            FogBrushShape::Square => {
                                ui.label("Size:");
                                ui.add(
                                    egui::DragValue::new(&mut fog_state.square_size)
                                        .range(1..=20)
                                        .speed(0.1)
                                        .suffix(" cells"),
                                )
                                .on_hover_text("Width and height of the square, in cells");
                            }
                            FogBrushShape::Circle => {
                                ui.label("Radius:");
                                ui.add(
                                    egui::DragValue::new(&mut fog_state.brush_size)
                                        .range(0.5..=5.0)
                                        .speed(0.1)
                                        .suffix(" cells"),
                                );
                            }
                        }

                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(12.0);

                        // Editor opacity slider
                        ui.label("Editor Opacity:");
                        ui.add(
                            egui::Slider::new(&mut fog_state.editor_opacity, 0.0..=1.0)
                                .fixed_decimals(2),
                        );

                        ui.add_space(8.0);

                        ui.label(
                            egui::RichText::new(
                                "Drag: reveal  ·  Right-drag: cover  ·  Shift+Drag: rectangle",
                            )
                            .color(egui::Color32::GRAY)
                            .size(11.0),
                        );
                    }
                    EditorTool::Measure => {
                        ui.label(egui::RichText::new("Measure:").color(egui::Color32::LIGHT_GRAY));
                        ui.add_space(8.0);
                        for shape in MeasureShape::ALL {
                            if ui
                                .selectable_label(measure.shape == shape, shape.name())
                                .clicked()
                            {
                                measure.shape = shape;
                            }
                        }

                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(12.0);

                        ui.checkbox(&mut measure.show_players, "Players see it")
                            .on_hover_text("Show the ruler or template on the player screen too");
                        if ui
                            .add_enabled(measure.marking.is_some(), egui::Button::new("Clear"))
                            .clicked()
                        {
                            measure.marking = None;
                        }

                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(
                                "Drag to measure  ·  Ctrl: no snapping  ·  Alt+Click: ping",
                            )
                            .color(egui::Color32::GRAY)
                            .size(11.0),
                        );
                    }
                    _ => {}
                }
            });
        });
    Ok(())
}

/// Get the button label for a tool (with keyboard shortcut)
fn tool_button_label(tool: &EditorTool) -> &'static str {
    match tool {
        EditorTool::Select => "Select [V]",
        EditorTool::Place => "Place [P]",
        EditorTool::Brush => "Brush [B]",
        EditorTool::Draw => "Draw [D]",
        EditorTool::Line => "Line [L]",
        EditorTool::Text => "Text [T]",
        EditorTool::Fog => "Fog [F]",
        EditorTool::Measure => "Measure [M]",
    }
}
