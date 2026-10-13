pub mod annotations;
mod brush;
mod camera;
mod clipboard;
pub mod conditions;
pub mod fog;
mod fog_overlay;
mod grid;
pub mod history;
pub mod markings;
pub mod params;
mod placement;
mod selection;
pub mod tools;

pub use annotations::{AnnotationMarker, AnnotationSettings, DrawnLine, DrawnPath, TextAnnotation};
pub use camera::{EditorCamera, PreToolInput, not_space_panning};
pub use clipboard::Clipboard;
pub use conditions::{
    command_key, no_dialog_open, no_text_input, plain_key, session_is_active, shortcuts_enabled,
    tool_is,
};
pub use grid::{GridSettings, guess_battlemap_cells, snap_to_grid};
pub use selection::SelectionEdit;
pub use tools::{CurrentTool, EditorTool, SelectedLayer};

use bevy::input::gestures::PinchGesture;
use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy_egui::EguiPrimaryContextPass;

use crate::map::{MapData, PlacedItem};

/// Update sprite visibility based on layer visibility settings. Covers every item when the
/// layer settings change, and otherwise items that were just spawned or moved to a layer.
fn update_layer_visibility(
    map_data: Res<MapData>,
    mut items_query: Query<(Ref<PlacedItem>, &mut Visibility)>,
) {
    let all = map_data.is_changed();
    for (item, mut visibility) in items_query.iter_mut() {
        if !all && !item.is_changed() {
            continue;
        }
        let layer_visible = map_data.is_layer_visible(item.layer);

        let new_visibility = if layer_visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };

        if *visibility != new_visibility {
            *visibility = new_visibility;
        }
    }
}

/// Systems that act on mouse input over the map with the current tool. They wait while
/// the player viewport has the mouse (its handles are being dragged), and run after the
/// viewport has had the chance to take a click, so one click never does both.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ToolInput;

/// Clears what the previous tool was in the middle of when the tool changes, such as the
/// first point of a line, so coming back to it starts fresh. A brush stroke in progress, and
/// a note being typed, are kept as undo steps.
#[allow(clippy::too_many_arguments)]
fn reset_tool_state_on_tool_change(
    mut drag_state: ResMut<selection::DragState>,
    mut box_select: ResMut<selection::BoxSelectState>,
    mut line_state: ResMut<annotations::LineDrawState>,
    mut draw_state: ResMut<annotations::DrawState>,
    mut fog_state: ResMut<fog::FogState>,
    mut brush_state: ResMut<brush::BrushState>,
    mut text_state: ResMut<annotations::TextEditState>,
    mut history_writer: MessageWriter<history::RecordEditorCommand>,
) {
    drag_state.is_dragging = false;
    drag_state.mode = selection::SelectionDragMode::None;
    drag_state.original_bounds = None;
    box_select.is_selecting = false;
    line_state.start_point = None;
    draw_state.is_drawing = false;
    draw_state.current_points.clear();
    fog_state.stroke = None;
    brush_state.finish_stroke(&mut history_writer);
    // A note being typed is kept
    if text_state.editing_entity.is_some() {
        text_state.finish = Some(true);
    }
}

pub struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Update,
            (
                camera::PreToolInput.before(ToolInput),
                ToolInput.run_if(
                    conditions::viewport_not_grabbed
                        .and_then(not_space_panning)
                        .and_then(markings::not_pinging),
                ),
            ),
        );
        app.init_resource::<camera::CameraPan>()
            .init_resource::<markings::MeasureState>()
            .init_resource::<markings::Pings>()
            .init_resource::<tools::CurrentTool>()
            .init_resource::<params::MapExtent>()
            .init_resource::<tools::SelectedLayer>()
            .init_resource::<GridSettings>()
            .init_resource::<selection::DragState>()
            .init_resource::<selection::BoxSelectState>()
            .init_resource::<annotations::DrawState>()
            .init_resource::<annotations::LineDrawState>()
            .init_resource::<annotations::TextEditState>()
            .init_resource::<annotations::AnnotationSettings>()
            .init_resource::<clipboard::Clipboard>()
            .init_resource::<history::CommandHistory>()
            .add_message::<history::RecordEditorCommand>()
            .add_message::<selection::SelectionEdit>()
            .init_resource::<fog::FogState>()
            .init_resource::<fog_overlay::FogOverlays>()
            .init_resource::<brush::BrushState>()
            // Register gizmo groups for editor-only rendering
            .init_gizmo_group::<annotations::AnnotationGizmoGroup>()
            .init_gizmo_group::<fog::FogEditorGizmoGroup>()
            .init_gizmo_group::<selection::SelectionGizmoGroup>()
            .init_gizmo_group::<grid::PlayerGridGizmoGroup>()
            .init_gizmo_group::<markings::MarkingGizmoGroup>()
            .add_systems(
                Startup,
                (
                    camera::spawn_camera,
                    annotations::configure_annotation_gizmos,
                    fog::configure_fog_gizmos,
                    selection::configure_selection_gizmos,
                    placement::spawn_placement_ghost,
                    grid::configure_grid_gizmos,
                    markings::configure_marking_gizmos,
                    markings::spawn_marking_labels,
                ),
            )
            .add_systems(
                Update,
                (
                    (
                        (camera::update_space_pan, camera::camera_pan).chain(),
                        camera::keyboard_pan.run_if(shortcuts_enabled),
                        camera::camera_zoom
                            .run_if(on_message::<MouseWheel>.or_else(on_message::<PinchGesture>)),
                        camera::frame_view
                            .run_if(plain_key(KeyCode::Home).and_then(shortcuts_enabled)),
                    )
                        .in_set(camera::PreToolInput),
                    camera::apply_camera_zoom.after(camera::PreToolInput),
                    camera::pan_cursor
                        .run_if(camera::is_panning)
                        .after(tools::update_cursor_icon)
                        .after(selection::update_selection_cursor),
                    grid::draw_grid,
                    grid::draw_player_grid
                        .run_if(session_is_active)
                        .after(crate::session::PlayerViewSync),
                    tools::handle_tool_shortcuts.run_if(shortcuts_enabled),
                    reset_tool_state_on_tool_change
                        .run_if(resource_changed::<CurrentTool>)
                        .after(tools::handle_tool_shortcuts),
                    tools::update_cursor_icon,
                    // After handle_selection: a placement can switch to Select,
                    // and the placing click mustn't also land as a Select click
                    placement::handle_placement
                        .run_if(tool_is(EditorTool::Place).and_then(no_dialog_open))
                        .after(selection::handle_selection)
                        .in_set(ToolInput),
                    placement::update_placement_ghost,
                    brush::handle_brush
                        .run_if(tool_is(EditorTool::Brush).and_then(no_dialog_open))
                        .in_set(ToolInput),
                    update_layer_visibility,
                    params::update_map_extent,
                ),
            )
            .add_systems(
                Update,
                (
                    selection::handle_selection
                        .run_if(tool_is(EditorTool::Select).and_then(no_dialog_open))
                        .in_set(ToolInput),
                    selection::handle_box_select
                        .run_if(tool_is(EditorTool::Select).and_then(no_dialog_open))
                        .in_set(ToolInput),
                    selection::handle_drag
                        .run_if(tool_is(EditorTool::Select).and_then(no_dialog_open))
                        .in_set(ToolInput),
                    selection::draw_selection_indicators,
                    selection::draw_box_select_rect,
                    selection::selection_edit_shortcuts
                        .run_if(tool_is(EditorTool::Select).and_then(shortcuts_enabled)),
                    selection::apply_selection_edits
                        .run_if(on_message::<selection::SelectionEdit>)
                        .after(selection::selection_edit_shortcuts),
                    selection::handle_deletion.run_if(
                        plain_key(KeyCode::Delete)
                            .or_else(plain_key(KeyCode::Backspace))
                            .and_then(shortcuts_enabled),
                    ),
                    selection::handle_escape_clear_selection
                        .run_if(plain_key(KeyCode::Escape).and_then(shortcuts_enabled)),
                    selection::update_selection_cursor.run_if(tool_is(EditorTool::Select)),
                    selection::deselect_on_locked_or_hidden_layers
                        .run_if(resource_changed::<MapData>),
                    clipboard::handle_copy
                        .run_if(command_key(KeyCode::KeyC).and_then(shortcuts_enabled)),
                    clipboard::handle_cut
                        .run_if(command_key(KeyCode::KeyX).and_then(shortcuts_enabled)),
                    clipboard::handle_paste
                        .run_if(command_key(KeyCode::KeyV).and_then(shortcuts_enabled)),
                    history::handle_undo_redo.run_if(shortcuts_enabled),
                    history::record_commands,
                    // After recording, so nothing about the old map slips in
                    (
                        history::clear_history_on_map_change,
                        brush::reset_brush_on_map_change,
                    )
                        .after(history::record_commands)
                        .run_if(on_message::<crate::map::MapReplaced>),
                ),
            )
            .add_systems(
                Update,
                (
                    annotations::handle_draw
                        .run_if(tool_is(EditorTool::Draw).and_then(no_dialog_open))
                        .in_set(ToolInput),
                    annotations::handle_line
                        .run_if(tool_is(EditorTool::Line).and_then(no_dialog_open))
                        .in_set(ToolInput),
                    annotations::handle_text
                        .run_if(tool_is(EditorTool::Text).and_then(no_dialog_open))
                        .in_set(ToolInput),
                    annotations::sync_text_annotations,
                    annotations::render_drawn_paths,
                    annotations::render_drawn_lines,
                    annotations::render_line_preview.run_if(tool_is(EditorTool::Line)),
                    annotations::render_draw_preview.run_if(tool_is(EditorTool::Draw)),
                ),
            )
            .add_systems(
                Update,
                (
                    fog::handle_fog
                        .run_if(tool_is(EditorTool::Fog).and_then(no_dialog_open))
                        .in_set(ToolInput),
                    fog_overlay::update_fog_overlays.after(crate::session::PlayerViewSync),
                    fog::render_fog_brush_preview.run_if(tool_is(EditorTool::Fog)),
                ),
            )
            .add_systems(
                Update,
                (
                    markings::start_ping.in_set(camera::PreToolInput),
                    markings::handle_measure
                        .run_if(tool_is(EditorTool::Measure).and_then(no_dialog_open))
                        .in_set(ToolInput),
                    markings::clear_marking
                        .run_if(plain_key(KeyCode::Escape).and_then(shortcuts_enabled)),
                    markings::clear_marks_on_map_change
                        .run_if(on_message::<crate::map::MapReplaced>),
                    markings::draw_marking,
                    markings::draw_pings,
                    markings::update_marking_labels,
                ),
            )
            .add_systems(
                EguiPrimaryContextPass,
                annotations::text_annotation_input_ui,
            );
    }
}
