use bevy::prelude::*;
use bevy::window::{Monitor, PrimaryMonitor};
use bevy::winit::WinitMonitors;
use bevy_egui::{EguiContexts, egui};

use crate::config::AppConfig;
use crate::editor::params::MapExtent;
use crate::map::{Layer, MapData, MapDirtyState};
use crate::session::state::{DEFAULT_VIEWPORT_WIDTH, MAX_VIEWPORT_WIDTH, MIN_VIEWPORT_SIZE};
use crate::session::{LiveSessionState, MonitorInfo, MonitorSelectionDialog};

/// Enumerate available monitors using Bevy's Monitor entities
/// This runs every frame when the dialog is open to handle late monitor discovery
pub fn enumerate_monitors(
    winit_monitors: Option<Res<WinitMonitors>>,
    monitors_query: Query<(Entity, &Monitor)>,
    primary_query: Query<&Monitor, With<PrimaryMonitor>>,
    mut dialog: ResMut<MonitorSelectionDialog>,
) {
    // Only enumerate when dialog is open
    if !dialog.is_open {
        return;
    }

    // Re-enumerate each frame in case monitors weren't ready initially
    let mut new_monitors = Vec::new();

    // Get the primary monitor's scale factor (needed for macOS position correction)
    let primary_scale = primary_query
        .iter()
        .next()
        .map(|m| m.scale_factor)
        .unwrap_or(1.0);

    // First try to use the Monitor entities (Bevy's preferred approach)
    for (index, (entity, monitor)) in monitors_query.iter().enumerate() {
        new_monitors.push(MonitorInfo {
            name: monitor
                .name
                .clone()
                .unwrap_or_else(|| format!("Monitor {}", index + 1)),
            physical_size: UVec2::new(monitor.physical_width, monitor.physical_height),
            physical_position: monitor.physical_position,
            scale_factor: monitor.scale_factor,
            entity: Some(entity),
            primary_scale_factor: primary_scale,
        });
    }

    // Fallback: try WinitMonitors resource if no Monitor entities found
    if new_monitors.is_empty()
        && let Some(winit_monitors) = winit_monitors
    {
        let fallback_primary_scale = winit_monitors
            .nth(0)
            .map(|h| h.scale_factor())
            .unwrap_or(1.0);
        for index in 0..10 {
            if let Some(handle) = winit_monitors.nth(index) {
                let size = handle.size();
                let name = handle
                    .name()
                    .unwrap_or_else(|| format!("Monitor {}", index + 1));
                let position = handle.position();
                new_monitors.push(MonitorInfo {
                    name,
                    physical_size: UVec2::new(size.width, size.height),
                    physical_position: IVec2::new(position.x, position.y),
                    scale_factor: handle.scale_factor(),
                    entity: None,
                    primary_scale_factor: fallback_primary_scale,
                });
            } else {
                break;
            }
        }
    }

    // Only log and update if the count changed
    if new_monitors.len() != dialog.available_monitors.len() {
        if new_monitors.is_empty() {
            warn!("No monitors found");
        } else {
            info!("Found {} monitors", new_monitors.len());
        }
    }

    dialog.available_monitors = new_monitors;
}

/// Render the monitor selection dialog
pub fn monitor_selection_dialog(
    mut contexts: EguiContexts,
    mut dialog: ResMut<MonitorSelectionDialog>,
    mut session_state: ResMut<LiveSessionState>,
    mut map_data: ResMut<MapData>,
    mut dirty_state: ResMut<MapDirtyState>,
    map_extent: Res<MapExtent>,
    config: Res<AppConfig>,
) -> Result {
    if !dialog.is_open {
        return Ok(());
    }

    let mut close_dialog = false;
    let map_center = map_extent.0.map(|(min, max)| (min + max) / 2.0);

    egui::Window::new("Start Live Session")
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .show(contexts.ctx_mut()?, |ui| {
            // Players would see the whole map
            if !map_data.is_layer_visible(Layer::FogOfWar) {
                ui.colored_label(
                    egui::Color32::from_rgb(230, 170, 60),
                    "Fog of War is off: players will see the whole map.",
                );
                if ui.button("Turn on Fog of War").clicked()
                    && let Some(fog_layer) = map_data.layer_mut(Layer::FogOfWar)
                {
                    fog_layer.visible = true;
                    dirty_state.mark_dirty();
                }
                ui.separator();
            }

            ui.label("Select the monitor for the player view:");
            ui.separator();

            if dialog.available_monitors.is_empty() {
                ui.label("Scanning for monitors...");
            } else {
                for monitor in &dialog.available_monitors {
                    let text = format!(
                        "{}: {}x{}",
                        monitor.name, monitor.physical_size.x, monitor.physical_size.y
                    );

                    if ui.button(&text).clicked() {
                        // Initialize session with this monitor
                        let aspect = monitor.aspect_ratio();
                        session_state.selected_monitor = Some(monitor.clone());
                        // The size last used on this monitor
                        let width = config
                            .data
                            .player_view_widths
                            .get(&monitor.name)
                            .copied()
                            .unwrap_or(DEFAULT_VIEWPORT_WIDTH)
                            .clamp(MIN_VIEWPORT_SIZE, MAX_VIEWPORT_WIDTH);
                        session_state.viewport_size = Vec2::new(width, width / aspect);
                        // Over the middle of the map
                        session_state.viewport_center = map_center.unwrap_or(Vec2::ZERO);
                        session_state.is_active = true;
                        close_dialog = true;

                        info!("Starting live session on monitor: {}", monitor.name);
                    }
                }
            }

            ui.separator();
            if ui.button("Cancel").clicked() {
                close_dialog = true;
            }
        });

    if close_dialog {
        dialog.is_open = false;
        dialog.available_monitors.clear();
    }

    Ok(())
}
