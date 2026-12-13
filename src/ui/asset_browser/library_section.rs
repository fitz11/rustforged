//! Library section of the asset browser: open (a folder or a zip), create, refresh,
//! rename and export.

use bevy::prelude::*;
use bevy::tasks::IoTaskPool;
use bevy_egui::egui;

use crate::assets::{AssetLibrary, create_and_open_library, open_library_directory};

use super::library_ops::{export_library_to_zip, import_destination, import_library_from_zip};
use super::state::{AssetBrowserState, ZipJob, ZipJobKind};
use crate::common::poll_task;

/// Poll all pending async file dialog tasks and handle their results.
pub(super) fn poll_file_dialog_tasks(
    library: &mut AssetLibrary,
    browser_state: &mut AssetBrowserState,
) {
    // Poll: Open Library
    if let Some(ref mut task) = browser_state.pending_open_library
        && let Some(result) = poll_task(task)
    {
        browser_state.pending_open_library = None;
        if let Some(path) = result {
            if let Err(e) = open_library_directory(library, path.clone()) {
                warn!("Failed to open library: {}", e);
            } else {
                browser_state.show_set_default_dialog = true;
                browser_state.set_default_dialog_path = Some(path);
                browser_state.set_as_default_checked = false;
            }
        }
    }

    // Poll: Create Library
    if let Some(ref mut task) = browser_state.pending_create_library
        && let Some(result) = poll_task(task)
    {
        browser_state.pending_create_library = None;
        if let Some(path) = result {
            if let Err(e) = create_and_open_library(library, path.clone()) {
                warn!("Failed to create library: {}", e);
            } else {
                browser_state.show_set_default_dialog = true;
                browser_state.set_default_dialog_path = Some(path);
                browser_state.set_as_default_checked = false;
            }
        }
    }

    // Poll: Export Library (destination picked: export in the background)
    if let Some(ref mut task) = browser_state.pending_export
        && let Some(result) = poll_task(task)
    {
        browser_state.pending_export = None;
        if let Some(dest_path) = result {
            let library_path = library.library_path.clone();
            browser_state.zip_job = Some(ZipJob {
                kind: ZipJobKind::Export,
                task: IoTaskPool::get().spawn(async move {
                    export_library_to_zip(&library_path, &dest_path).map(|()| dest_path)
                }),
            });
        }
    }

    // Poll: Import Phase 1 (pick zip)
    if let Some(ref mut task) = browser_state.pending_import_zip
        && let Some(result) = poll_task(task)
    {
        browser_state.pending_import_zip = None;
        if let Some(zip_path) = result {
            // Store the zip path and spawn phase 2 dialog
            browser_state.pending_import_zip_path = Some(zip_path);
            let task_pool = IoTaskPool::get();
            browser_state.pending_import_dest = Some(task_pool.spawn(async {
                rfd::AsyncFileDialog::new()
                    .set_title("Choose a Folder to Unpack the Library Into")
                    .pick_folder()
                    .await
                    .map(|h| h.path().to_path_buf())
            }));
        }
    }

    // Poll: Import Phase 2 (destination picked: extract in the background)
    if let Some(ref mut task) = browser_state.pending_import_dest
        && let Some(result) = poll_task(task)
    {
        browser_state.pending_import_dest = None;
        let zip_path = browser_state.pending_import_zip_path.take();
        if let (Some(zip_path), Some(picked)) = (zip_path, result) {
            browser_state.zip_job = Some(ZipJob {
                kind: ZipJobKind::Import,
                task: IoTaskPool::get().spawn(async move {
                    let dest = import_destination(&zip_path, &picked)?;
                    import_library_from_zip(&zip_path, &dest)?;
                    Ok(dest)
                }),
            });
        }
    }

    // Poll: export or import finished
    if let Some(job) = browser_state.zip_job.as_mut()
        && let Some(result) = poll_task(&mut job.task)
    {
        let kind = job.kind;
        browser_state.zip_job = None;
        match (kind, result) {
            (ZipJobKind::Export, Ok(zip_path)) => {
                browser_state.library_operation_success =
                    Some(format!("Library exported to:\n{}", zip_path.display()));
            }
            (ZipJobKind::Import, Ok(dest_path)) => {
                if let Err(e) = open_library_directory(library, dest_path.clone()) {
                    browser_state.library_import_error =
                        Some(format!("Library extracted but failed to open: {}", e));
                } else {
                    browser_state.library_operation_success =
                        Some("Library unpacked and opened.".to_string());
                    browser_state.show_set_default_dialog = true;
                    browser_state.set_default_dialog_path = Some(dest_path);
                    browser_state.set_as_default_checked = false;
                }
            }
            (_, Err(e)) => browser_state.library_import_error = Some(e),
        }
    }
}

/// Render the library management section: the library's path and its buttons.
pub(super) fn render_library_section(
    ui: &mut egui::Ui,
    library: &mut AssetLibrary,
    browser_state: &mut AssetBrowserState,
) {
    // Show current library path (truncated if too long)
    let path_str = library.library_path.to_string_lossy();
    let display_path = if path_str.len() > 30 {
        format!("...{}", &path_str[path_str.len() - 27..])
    } else {
        path_str.to_string()
    };
    ui.label(egui::RichText::new(display_path).small().weak())
        .on_hover_text(&*path_str);
    ui.add_space(6.0);
    render_library_buttons(ui, library, browser_state);
}

/// Render library management buttons: Open (a library folder, or a library zip to unpack),
/// New and Refresh on the first row, then Rename and Export for the open library.
pub(super) fn render_library_buttons(
    ui: &mut egui::Ui,
    library: &mut AssetLibrary,
    browser_state: &mut AssetBrowserState,
) {
    ui.horizontal(|ui| {
        let open_button = egui::Button::new("Open \u{23f7}").min_size(egui::vec2(50.0, 24.0));
        let (response, _) =
            egui::containers::menu::MenuButton::from_button(open_button).ui(ui, |ui| {
                if ui
                    .button("Library folder...")
                    .on_hover_text("Open an existing library folder")
                    .clicked()
                {
                    ui.close();
                    start_open_library_folder(browser_state);
                }
                if ui
                    .button("Library zip...")
                    .on_hover_text(
                        "Unpack a library exported as a zip into a folder you choose, and open it",
                    )
                    .clicked()
                {
                    ui.close();
                    start_open_library_zip(browser_state);
                }
            });
        response.on_hover_text("Open a library folder or zip");

        if ui
            .add_sized([50.0, 24.0], egui::Button::new("New"))
            .on_hover_text("Create new library folder")
            .clicked()
            && browser_state.pending_create_library.is_none()
        {
            let task_pool = IoTaskPool::get();
            browser_state.pending_create_library = Some(task_pool.spawn(async {
                rfd::AsyncFileDialog::new()
                    .set_title("Create New Asset Library")
                    .pick_folder()
                    .await
                    .map(|h| h.path().to_path_buf())
            }));
        }

        if ui
            .add_sized([24.0, 24.0], egui::Button::new("\u{21bb}"))
            .on_hover_text("Refresh library")
            .clicked()
        {
            browser_state.refresh_requested = true;
        }
    });

    ui.horizontal(|ui| {
        if ui
            .add_sized([65.0, 24.0], egui::Button::new("Rename"))
            .on_hover_text("Rename library (F4)")
            .clicked()
        {
            browser_state.rename_library_new_name = library.metadata.name.clone();
            browser_state.rename_library_dialog_open = true;
        }

        if ui
            .add_sized([65.0, 24.0], egui::Button::new("Export"))
            .on_hover_text("Save this library as a zip, to share or back up")
            .clicked()
            && browser_state.pending_export.is_none()
        {
            let file_name = format!("{}.zip", library.metadata.name);
            let task_pool = IoTaskPool::get();
            browser_state.pending_export = Some(task_pool.spawn(async move {
                rfd::AsyncFileDialog::new()
                    .set_title("Export Library as Zip")
                    .set_file_name(file_name)
                    .add_filter("Zip Archive", &["zip"])
                    .save_file()
                    .await
                    .map(|h| h.path().to_path_buf())
            }));
        }
    });
}

/// Ask for a library folder to open
fn start_open_library_folder(browser_state: &mut AssetBrowserState) {
    if browser_state.pending_open_library.is_some() {
        return;
    }
    browser_state.pending_open_library = Some(IoTaskPool::get().spawn(async {
        rfd::AsyncFileDialog::new()
            .set_title("Open Asset Library")
            .pick_folder()
            .await
            .map(|h| h.path().to_path_buf())
    }));
}

/// Ask for a library zip to open; once picked, a folder to unpack it into follows
fn start_open_library_zip(browser_state: &mut AssetBrowserState) {
    if browser_state.pending_import_zip.is_some() || browser_state.pending_import_dest.is_some() {
        return;
    }
    browser_state.pending_import_zip = Some(IoTaskPool::get().spawn(async {
        rfd::AsyncFileDialog::new()
            .set_title("Open Library Zip")
            .add_filter("Zip Archive", &["zip"])
            .pick_file()
            .await
            .map(|h| h.path().to_path_buf())
    }));
}
