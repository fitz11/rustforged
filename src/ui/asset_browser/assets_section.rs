//! Assets section of the asset browser: folders, the asset list and the selected asset.

use bevy::prelude::*;
use bevy_egui::egui;

use crate::assets::{
    AssetLibrary, LibraryAsset, SelectedAsset, ThumbnailCache, get_image_dimensions,
};
use crate::config::AssetView;
use crate::editor::{CurrentTool, EditorTool};

use super::helpers::{extension_color, indented};
use super::state::{AssetBrowserState, DialogStates};

/// Render the assets management buttons.
pub(super) fn render_assets_buttons(
    ui: &mut egui::Ui,
    library: &AssetLibrary,
    dialogs: &mut DialogStates,
) {
    ui.horizontal(|ui| {
        if ui
            .add_sized([80.0, 24.0], egui::Button::new("Import"))
            .clicked()
        {
            dialogs.import_dialog.is_open = true;
        }
        if ui
            .add_sized([80.0, 24.0], egui::Button::new("Open Folder"))
            .on_hover_text("Open library folder in file explorer")
            .clicked()
        {
            let path = &library.library_path;
            #[cfg(target_os = "linux")]
            {
                let _ = std::process::Command::new("xdg-open").arg(path).spawn();
            }
            #[cfg(target_os = "macos")]
            {
                let _ = std::process::Command::new("open").arg(path).spawn();
            }
            #[cfg(target_os = "windows")]
            {
                let _ = std::process::Command::new("explorer").arg(path).spawn();
            }
        }
    });
}

/// Render the folder tree view. Each folder level is indented one step. With no folder
/// selected, the asset list shows the library's top-level assets; clicking the selected
/// folder again goes back to them.
pub(super) fn render_folder_tree(ui: &mut egui::Ui, browser_state: &mut AssetBrowserState) {
    ui.label(egui::RichText::new("Folders").size(12.0).weak());
    egui::ScrollArea::vertical()
        .id_salt("folder_tree")
        .max_height(120.0)
        // Fill the panel's width, so the scroll bar sits at its edge rather than over the
        // end of the longest folder name
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for folder in &browser_state.discovered_folders.clone() {
                let is_selected = browser_state.selected_folder == *folder;
                let depth = folder.matches('/').count();
                let display_name = folder.split('/').next_back().unwrap_or(folder);

                let response = ui.selectable_label(
                    is_selected,
                    egui::RichText::new(indented(display_name, depth)).size(12.0),
                );
                let response = if is_selected {
                    response.on_hover_text("Click again to show the library's top-level assets")
                } else {
                    response
                };
                if response.clicked() {
                    browser_state.selected_folder = if is_selected {
                        String::new()
                    } else {
                        folder.clone()
                    };
                }
            }
        });
}

/// Render the List / Tiles switch. Returns the view picked this frame, if it changed.
pub(super) fn render_view_toggle(ui: &mut egui::Ui, view: AssetView) -> Option<AssetView> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("View").size(12.0).weak());
        for (option, label, hover) in [
            (AssetView::List, "List", "One row per asset"),
            (AssetView::Tiles, "Tiles", "A grid of large thumbnails"),
        ] {
            if ui
                .selectable_label(view == option, egui::RichText::new(label).size(12.0))
                .on_hover_text(hover)
                .clicked()
                && view != option
            {
                picked = Some(option);
            }
        }
    });
    picked
}

/// Shown size of a thumbnail in the list view
const LIST_THUMBNAIL_SIZE: f32 = 24.0;
/// Shown size of a thumbnail in the tile view
const TILE_THUMBNAIL_SIZE: f32 = 64.0;
/// Space around a tile's thumbnail and name
const TILE_PADDING: f32 = 4.0;

/// Render the assets of the selected folder, as a list or as tiles.
pub(super) fn render_asset_list(
    ui: &mut egui::Ui,
    library: &AssetLibrary,
    view: AssetView,
    selected_asset: &mut SelectedAsset,
    current_tool: &mut CurrentTool,
    browser_state: &mut AssetBrowserState,
    thumbnail_cache: &ThumbnailCache,
) {
    let filtered_assets: Vec<&LibraryAsset> = library
        .assets
        .iter()
        .filter(|a| a.folder_path == browser_state.selected_folder)
        .collect();

    if filtered_assets.is_empty() {
        ui.label("No assets in this folder.");
        let folder_display = if browser_state.selected_folder.is_empty() {
            library.library_path.display().to_string()
        } else {
            library
                .library_path
                .join(&browser_state.selected_folder)
                .display()
                .to_string()
        };
        ui.label(format!("Add images to {}/", folder_display));
        return;
    }

    // Only the rows in view are laid out, and only they get thumbnails
    browser_state.visible_assets.clear();
    // The side panel scrolls too: keep enough room for the list to be usable
    let max_height = ui.available_height().max(240.0);
    match view {
        AssetView::List => {
            let row_height =
                LIST_THUMBNAIL_SIZE.max(ui.spacing().interact_size.y) + ui.spacing().item_spacing.y;
            egui::ScrollArea::vertical()
                .id_salt("asset_list")
                .max_height(max_height)
                .show_rows(ui, row_height, filtered_assets.len(), |ui, rows| {
                    for asset in &filtered_assets[rows] {
                        browser_state.visible_assets.push(asset.full_path.clone());
                        render_asset_row(
                            ui,
                            asset,
                            selected_asset,
                            current_tool,
                            browser_state,
                            thumbnail_cache,
                        );
                    }
                });
        }
        AssetView::Tiles => {
            let label_height = ui.text_style_height(&egui::TextStyle::Small);
            let tile = egui::vec2(
                TILE_THUMBNAIL_SIZE + 2.0 * TILE_PADDING,
                TILE_THUMBNAIL_SIZE + label_height + 3.0 * TILE_PADDING,
            );
            let gap = ui.spacing().item_spacing;
            let width = ui.available_width() - ui.spacing().scroll.allocated_width();
            let columns = (((width + gap.x) / (tile.x + gap.x)).floor() as usize).max(1);
            let rows = filtered_assets.len().div_ceil(columns);
            egui::ScrollArea::vertical()
                .id_salt("asset_tiles")
                .max_height(max_height)
                .auto_shrink([false, true])
                .show_rows(ui, tile.y, rows, |ui, rows| {
                    for row in rows {
                        ui.horizontal(|ui| {
                            for asset in filtered_assets.iter().skip(row * columns).take(columns) {
                                browser_state.visible_assets.push(asset.full_path.clone());
                                render_asset_tile(
                                    ui,
                                    asset,
                                    tile,
                                    selected_asset,
                                    current_tool,
                                    browser_state,
                                    thumbnail_cache,
                                );
                            }
                        });
                    }
                });
        }
    }
}

/// Draw an asset's thumbnail as large as fits in `rect`, keeping its shape, or a grey
/// square while it loads.
fn paint_thumbnail(
    ui: &egui::Ui,
    rect: egui::Rect,
    asset: &LibraryAsset,
    thumbnail_cache: &ThumbnailCache,
) {
    match thumbnail_cache.get_texture(&asset.full_path) {
        Some(texture) if texture.size.x > 0.0 && texture.size.y > 0.0 => {
            let scale = (rect.width() / texture.size.x).min(rect.height() / texture.size.y);
            let shown = egui::Rect::from_center_size(rect.center(), texture.size * scale);
            egui::Image::new(texture)
                .corner_radius(2.0)
                .paint_at(ui, shown);
        }
        _ => {
            ui.painter()
                .rect_filled(rect, 2.0, egui::Color32::from_rgb(60, 60, 60));
        }
    }
}

/// Make the clicked asset the one to place, and switch to the Place tool.
fn select_asset(
    asset: &LibraryAsset,
    selected_asset: &mut SelectedAsset,
    current_tool: &mut CurrentTool,
    browser_state: &mut AssetBrowserState,
) {
    if !asset.full_path.exists() {
        warn!("Selected asset no longer exists: {:?}", asset.full_path);
    } else {
        browser_state.selected_dimensions = None;
        browser_state.cached_dimensions_path = None;
        selected_asset.asset = Some(asset.clone());
        current_tool.tool = EditorTool::Place;
    }
}

fn is_selected(selected_asset: &SelectedAsset, asset: &LibraryAsset) -> bool {
    selected_asset
        .asset
        .as_ref()
        .is_some_and(|a| a.path == asset.path)
}

/// Text color for an asset's name: red when its file can't be read (the library scan and
/// watcher keep the list current, so such a file shows up as a failed thumbnail)
const MISSING_COLOR: egui::Color32 = egui::Color32::from_rgb(200, 100, 100);

/// Render a single asset row with thumbnail.
pub(super) fn render_asset_row(
    ui: &mut egui::Ui,
    asset: &LibraryAsset,
    selected_asset: &mut SelectedAsset,
    current_tool: &mut CurrentTool,
    browser_state: &mut AssetBrowserState,
    thumbnail_cache: &ThumbnailCache,
) {
    let is_selected = is_selected(selected_asset, asset);

    ui.horizontal(|ui| {
        let (rect, _) =
            ui.allocate_exact_size(egui::Vec2::splat(LIST_THUMBNAIL_SIZE), egui::Sense::hover());
        paint_thumbnail(ui, rect, asset, thumbnail_cache);

        let is_missing = thumbnail_cache.has_failed(&asset.full_path);
        let label_text = if is_missing {
            egui::RichText::new(&asset.name).color(MISSING_COLOR)
        } else {
            egui::RichText::new(&asset.name)
        };

        let response = ui.selectable_label(is_selected, label_text);
        let response = if is_missing {
            response.on_hover_text("Asset file can't be read")
        } else {
            response
        };

        if response.clicked() {
            select_asset(asset, selected_asset, current_tool, browser_state);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let ext_short = asset
                .extension
                .chars()
                .take(3)
                .collect::<String>()
                .to_uppercase();
            ui.label(
                egui::RichText::new(ext_short)
                    .small()
                    .color(extension_color(&asset.extension)),
            );
        });
    });
}

/// Render one asset as a tile: a large thumbnail with its name underneath, cut short with
/// "…" when it doesn't fit (the full name shows on hover).
fn render_asset_tile(
    ui: &mut egui::Ui,
    asset: &LibraryAsset,
    tile: egui::Vec2,
    selected_asset: &mut SelectedAsset,
    current_tool: &mut CurrentTool,
    browser_state: &mut AssetBrowserState,
    thumbnail_cache: &ThumbnailCache,
) {
    let is_selected = is_selected(selected_asset, asset);
    let is_missing = thumbnail_cache.has_failed(&asset.full_path);

    let (rect, response) = ui.allocate_exact_size(tile, egui::Sense::click());
    let visuals = ui.style().interact_selectable(&response, is_selected);
    if is_selected || response.hovered() {
        ui.painter().rect(
            rect,
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            egui::StrokeKind::Inside,
        );
    }

    let thumb = egui::Rect::from_min_size(
        rect.min + egui::Vec2::splat(TILE_PADDING),
        egui::Vec2::splat(TILE_THUMBNAIL_SIZE),
    );
    paint_thumbnail(ui, thumb, asset, thumbnail_cache);

    let color = if is_missing {
        MISSING_COLOR
    } else {
        visuals.text_color()
    };
    let font = egui::TextStyle::Small.resolve(ui.style());
    let mut job = egui::text::LayoutJob::simple_singleline(asset.name.clone(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 2.0 * TILE_PADDING);
    let galley = ui.painter().layout_job(job);
    let name_pos = egui::pos2(
        rect.center().x - galley.size().x / 2.0,
        thumb.bottom() + TILE_PADDING,
    );
    ui.painter().galley(name_pos, galley, color);

    let response = if is_missing {
        response.on_hover_text(format!("{} (file can't be read)", asset.name))
    } else {
        response.on_hover_text(&asset.name)
    };
    if response.clicked() {
        select_asset(asset, selected_asset, current_tool, browser_state);
    }
}

/// Render the selected asset information panel.
pub(super) fn render_selected_asset_info(
    ui: &mut egui::Ui,
    selected_asset: &SelectedAsset,
    browser_state: &mut AssetBrowserState,
) {
    if let Some(ref asset) = selected_asset.asset {
        ui.horizontal(|ui| {
            if ui
                .small_button("Rename")
                .on_hover_text("Rename asset (F2)")
                .clicked()
            {
                browser_state.rename_new_name = asset.name.clone();
                browser_state.rename_error = None;
                browser_state.rename_dialog_open = true;
            }
            if ui
                .small_button("Move")
                .on_hover_text("Move to another category")
                .clicked()
            {
                browser_state.move_error = None;
                browser_state.move_dialog_open = true;
            }
        });
        ui.add_space(6.0);

        ui.label(egui::RichText::new(&asset.name).size(13.0));
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Type:").size(13.0).weak());
            ui.label(
                egui::RichText::new(asset.extension.to_uppercase())
                    .size(13.0)
                    .strong(),
            );
        });

        let needs_dimension_load = browser_state
            .cached_dimensions_path
            .as_ref()
            .map(|p| p != &asset.full_path)
            .unwrap_or(true);

        if needs_dimension_load {
            browser_state.selected_dimensions = get_image_dimensions(&asset.full_path);
            browser_state.cached_dimensions_path = Some(asset.full_path.clone());
        }

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Size:").size(13.0).weak());
            if let Some((width, height)) = browser_state.selected_dimensions {
                ui.label(
                    egui::RichText::new(format!("{}x{}", width, height))
                        .size(13.0)
                        .strong(),
                );
            } else {
                ui.label(egui::RichText::new("Unknown").size(13.0).weak());
            }
        });
    } else {
        ui.label(egui::RichText::new("No asset selected").size(13.0).weak());
    }
}
