//! Main layers panel UI orchestration.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};

use crate::assets::RetargetAssetRequest;
use crate::config::{AppConfig, SaveConfigRequest};
use crate::editor::SelectionEdit;
use crate::editor::fog::FogState;
use crate::editor::history::{EditorCommand, MapObject, RecordEditorCommand};
use crate::editor::params::MapExtent;
use crate::map::{FogOfWarData, MapData, MapDirtyState};
use crate::session::LiveSessionState;
use crate::ui::panel_layout::{
    PanelEdge, panel_section, scrolling_panel_body, show_collapsible_side_panel,
};

use super::HelpWindowState;
use super::fog::render_fog_controls;
use super::layers::render_layers;
use super::properties::{
    ItemEdit, PropertiesContext, PropertiesOutput, SelectedQuery, render_properties,
};
use super::session::render_session_controls;

/// Main layers panel UI system.
#[allow(clippy::too_many_arguments)]
pub fn layers_panel_ui(
    mut contexts: EguiContexts,
    mut map_data: ResMut<MapData>,
    mut fog_data: ResMut<FogOfWarData>,
    mut dirty_state: ResMut<MapDirtyState>,
    mut selected_query: SelectedQuery,
    mut session_state: ResMut<LiveSessionState>,
    mut help_state: ResMut<HelpWindowState>,
    properties_context: PropertiesContext,
    mut retarget_events: MessageWriter<RetargetAssetRequest>,
    mut config: ResMut<AppConfig>,
    mut save_config: MessageWriter<SaveConfigRequest>,
    mut edit_events: (
        MessageWriter<SelectionEdit>,
        MessageWriter<RecordEditorCommand>,
    ),
    mut unfinished_edit: Local<Option<MapObject>>,
    mut fog_state: ResMut<FogState>,
    map_extent: Res<MapExtent>,
) -> Result {
    let mut properties = PropertiesOutput::default();

    show_collapsible_side_panel(
        contexts.ctx_mut()?,
        PanelEdge::Right,
        "layers_panel",
        200.0,
        |ui| {
            scrolling_panel_body(
                ui,
                "layers_panel_scroll",
                |ui| {
                    // Help button and version, pinned to the bottom
                    ui.vertical_centered(|ui| {
                        ui.add_space(4.0);
                        if ui
                            .add_sized([120.0, 28.0], egui::Button::new("Help (H)"))
                            .clicked()
                        {
                            help_state.is_open = true;
                        }
                        ui.add_space(4.0);
                        ui.weak(format!("v{}", crate::update::CURRENT_VERSION));
                        ui.add_space(8.0);
                    });
                },
                |ui| {
                    // Edit through bypass_change_detection so these resources only count as
                    // changed (for change detection, e.g. layer visibility) when the user
                    // changed something.
                    let layers_changed = panel_section(ui, "layers", "Layers", |ui| {
                        render_layers(
                            ui,
                            map_data.bypass_change_detection(),
                            &mut fog_state.show_in_editor,
                        )
                    })
                    .unwrap_or_default();

                    let fog_change = panel_section(ui, "fog", "Fog of War", |ui| {
                        render_fog_controls(
                            ui,
                            map_data.bypass_change_detection(),
                            fog_data.bypass_change_detection(),
                            map_extent.0,
                        )
                    })
                    .unwrap_or_default();
                    if layers_changed || fog_change.map {
                        map_data.set_changed();
                        dirty_state.mark_dirty();
                    }
                    if let Some(command) = fog_change.fog {
                        fog_data.set_changed();
                        dirty_state.mark_dirty();
                        edit_events.1.write(RecordEditorCommand { command });
                    }

                    let grid_size = map_data.grid_size;
                    properties = panel_section(ui, "properties", "Properties", |ui| {
                        render_properties(ui, &mut selected_query, &properties_context, grid_size)
                    })
                    .unwrap_or_default();

                    if session_state.is_active {
                        // The player screen's width, remembered per monitor
                        let monitor = session_state
                            .selected_monitor
                            .as_ref()
                            .map(|m| m.name.clone())
                            .unwrap_or_default();
                        let mut screen_width =
                            config.data.screen_widths_inches.get(&monitor).copied();
                        let before = screen_width;
                        let changed = panel_section(ui, "live_session", "Live Session", |ui| {
                            render_session_controls(
                                ui,
                                session_state.bypass_change_detection(),
                                config.data.move_player_view_while_frozen,
                                &mut screen_width,
                                map_data.grid_size,
                            )
                        });
                        if changed == Some(true) {
                            session_state.set_changed();
                        }
                        if screen_width != before {
                            match screen_width {
                                Some(inches) => {
                                    config.data.screen_widths_inches.insert(monitor, inches)
                                }
                                None => config.data.screen_widths_inches.remove(&monitor),
                            };
                            save_config.write(SaveConfigRequest);
                        }
                    }
                },
            );
        },
    );
    if let Some(request) = properties.relink {
        retarget_events.write(request);
    }
    if let Some(edit) = properties.selection_edit {
        edit_events.0.write(edit);
    }
    if let Some(command) = finished_item_edit(properties.item_edit, &mut unfinished_edit) {
        edit_events.1.write(RecordEditorCommand { command });
    }
    Ok(())
}

/// Turns Properties panel edits into undo steps: one per finished edit, so dragging a
/// number field is one step rather than one per frame. `unfinished` holds the item's state
/// from before an edit that's still in progress.
fn finished_item_edit(
    edit: Option<ItemEdit>,
    unfinished: &mut Option<MapObject>,
) -> Option<EditorCommand> {
    let Some(ItemEdit {
        before,
        after,
        editing,
    }) = edit
    else {
        // The selection changed mid-edit; what was changed so far stays without a step
        *unfinished = None;
        return None;
    };
    if unfinished
        .as_ref()
        .is_some_and(|start| start.id() != after.id())
    {
        *unfinished = None;
    }
    if before != after && unfinished.is_none() {
        *unfinished = Some(before);
    }
    if editing {
        return None;
    }
    EditorCommand::change([(unfinished.take()?, after)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{Layer, PlacedItem};

    fn token_at(object: &MapObject, x: f32) -> MapObject {
        let MapObject::Item { id, item, .. } = object else {
            unreachable!()
        };
        MapObject::item(*id, item.clone(), Transform::from_xyz(x, 0.0, 0.0))
    }

    #[test]
    fn test_dragging_a_field_is_one_undo_step() {
        let start = MapObject::new_item(
            PlacedItem {
                asset_path: "token.png".to_string(),
                layer: Layer::Token,
                z_index: 0,
            },
            Transform::default(),
        );
        let mut unfinished = None;
        let frame = |before: f32, after: f32, editing| {
            Some(ItemEdit {
                before: token_at(&start, before),
                after: token_at(&start, after),
                editing,
            })
        };

        assert_eq!(
            finished_item_edit(frame(0.0, 5.0, true), &mut unfinished),
            None
        );
        assert_eq!(
            finished_item_edit(frame(5.0, 9.0, true), &mut unfinished),
            None
        );
        let command = finished_item_edit(frame(9.0, 9.0, false), &mut unfinished);
        assert_eq!(
            command,
            Some(EditorCommand::Change(vec![(
                token_at(&start, 0.0),
                token_at(&start, 9.0)
            )]))
        );
        assert!(unfinished.is_none());

        // Nothing changed: no step
        assert_eq!(
            finished_item_edit(frame(9.0, 9.0, false), &mut unfinished),
            None
        );
    }
}
