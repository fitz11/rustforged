//! Main asset browser panel UI.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};

use crate::assets::{
    AssetLibrary, MapFilesChanged, RefreshAssetLibrary, RetargetAssetRequest, SelectedAsset,
    ThumbnailCache, UpdateLibraryMetadataRequest,
};
use crate::config::{AppConfig, SaveConfigRequest, SetDefaultLibraryRequest};
use crate::editor::CurrentTool;
use crate::ui::panel_layout::{
    PanelEdge, panel_section, scrolling_panel_body, show_collapsible_side_panel,
};

use super::assets_section::{
    render_asset_list, render_assets_buttons, render_folder_tree, render_selected_asset_info,
    render_view_toggle,
};
use super::dialogs::{
    handle_rename_shortcuts, render_import_error_dialog, render_move_asset_dialog,
    render_rename_asset_dialog, render_rename_library_dialog, render_rename_map_dialog,
    render_set_default_dialog, render_success_dialog, render_zip_job_dialog,
};
use super::helpers::discover_folders;
use super::library_section::{poll_file_dialog_tasks, render_library_section};
use super::maps_section::render_maps_section;
use super::state::{AssetBrowserState, DialogStates, MapResources};

/// Main asset browser UI system.
#[allow(clippy::too_many_arguments)]
pub fn asset_browser_ui(
    mut contexts: EguiContexts,
    mut library: ResMut<AssetLibrary>,
    mut selected_asset: ResMut<SelectedAsset>,
    mut browser_state: ResMut<AssetBrowserState>,
    mut current_tool: ResMut<CurrentTool>,
    mut thumbnail_cache: ResMut<ThumbnailCache>,
    mut config: ResMut<AppConfig>,
    mut save_config_events: MessageWriter<SaveConfigRequest>,
    mut set_default_events: MessageWriter<SetDefaultLibraryRequest>,
    mut rename_events: MessageWriter<RetargetAssetRequest>,
    mut library_metadata_events: MessageWriter<UpdateLibraryMetadataRequest>,
    mut refresh_events: MessageWriter<RefreshAssetLibrary>,
    mut map_file_events: MessageReader<MapFilesChanged>,
    mut map_res: MapResources,
    mut dialogs: DialogStates,
) -> Result {
    // Clear thumbnail cache and update folders if library path changed
    let current_path = library.library_path.clone();
    if browser_state.last_library_path.as_ref() != Some(&current_path) {
        thumbnail_cache.clear();
        browser_state.discovered_folders = discover_folders(&library);
        browser_state.last_library_path = Some(current_path);
    }
    // Folders may have appeared or gone after a rescan (e.g. synced in from elsewhere)
    if browser_state.last_library_generation != library.generation() {
        browser_state.last_library_generation = library.generation();
        browser_state.discovered_folders = discover_folders(&library);
    }
    // Map files changed on disk: rescan the map list
    if map_file_events.read().count() > 0 {
        browser_state.last_maps_scan_path = None;
    }

    // Handle keyboard shortcuts for rename dialogs
    handle_rename_shortcuts(
        &mut contexts,
        &mut browser_state,
        &selected_asset,
        &map_res,
        &library,
    );

    // Before the panel, so file dialogs finish even while the Library section is collapsed
    poll_file_dialog_tasks(&mut library, &mut browser_state);

    let mut open_settings = false;
    show_collapsible_side_panel(
        contexts.ctx_mut()?,
        PanelEdge::Left,
        "asset_browser",
        220.0,
        |ui| {
            scrolling_panel_body(
                ui,
                "asset_browser_scroll",
                |ui| {
                    // Settings button, pinned to the bottom
                    ui.vertical_centered(|ui| {
                        ui.separator();
                        ui.add_space(4.0);
                        if ui
                            .add_sized([100.0, 24.0], egui::Button::new("Settings"))
                            .clicked()
                        {
                            open_settings = true;
                        }
                        ui.add_space(4.0);
                    });
                },
                |ui| {
                    let library_name = library.metadata.name.clone();
                    panel_section(ui, "library", library_name, |ui| {
                        render_library_section(ui, &mut library, &mut browser_state);
                    });
                    // Shown even while the section is collapsed
                    if let Some(ref error) = library.error {
                        ui.colored_label(egui::Color32::RED, egui::RichText::new(error).small());
                    }

                    panel_section(ui, "maps", "Maps", |ui| {
                        render_maps_section(ui, &library, &mut browser_state, &mut map_res);
                    });

                    panel_section(ui, "assets", "Assets", |ui| {
                        render_assets_buttons(ui, &library, &mut dialogs);
                        ui.add_space(4.0);
                        render_folder_tree(ui, &mut browser_state);
                        ui.add_space(4.0);
                        ui.separator();
                        if let Some(view) = render_view_toggle(ui, config.data.asset_view) {
                            config.data.asset_view = view;
                            config.dirty = true;
                            save_config_events.write(SaveConfigRequest);
                        }

                        let tool_before = current_tool.tool;
                        render_asset_list(
                            ui,
                            &library,
                            config.data.asset_view,
                            &mut selected_asset,
                            current_tool.bypass_change_detection(),
                            &mut browser_state,
                            &thumbnail_cache,
                        );
                        // A new tool only counts as a change when it is one: a change
                        // resets what the tool was in the middle of, so a stroke would be
                        // cut off every frame
                        if current_tool.tool != tool_before {
                            current_tool.set_changed();
                        }
                    });

                    if selected_asset.asset.is_some() {
                        panel_section(ui, "selected_asset", "Selected Asset", |ui| {
                            render_selected_asset_info(ui, &selected_asset, &mut browser_state);
                        });
                    }
                },
            );
        },
    );

    if open_settings {
        dialogs.settings_state.load_from_config(&config);
        dialogs.settings_state.load_library_info(&library);
        dialogs.settings_state.is_open = true;
    }

    // Render all dialogs
    let ctx = contexts.ctx_mut()?;
    render_set_default_dialog(ctx, &mut browser_state, &mut set_default_events);
    render_import_error_dialog(ctx, &mut browser_state);
    render_success_dialog(ctx, &mut browser_state);
    render_zip_job_dialog(ctx, &browser_state);
    render_rename_asset_dialog(
        ctx,
        &mut browser_state,
        &mut selected_asset,
        &mut library,
        &mut thumbnail_cache,
        &mut rename_events,
    );
    render_rename_map_dialog(ctx, &mut browser_state, &mut map_res);
    render_rename_library_dialog(ctx, &mut browser_state, &mut library_metadata_events);
    render_move_asset_dialog(
        ctx,
        &mut browser_state,
        &mut selected_asset,
        &mut library,
        &mut thumbnail_cache,
        &mut rename_events,
    );

    // Handle library refresh request
    if browser_state.refresh_requested {
        browser_state.refresh_requested = false;
        thumbnail_cache.clear();
        browser_state.discovered_folders = discover_folders(&library);
        refresh_events.write(RefreshAssetLibrary);
    }

    Ok(())
}
