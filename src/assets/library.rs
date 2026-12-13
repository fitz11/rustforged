use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy_egui::EguiUserTextures;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::RefreshAssetLibrary;
use super::fingerprint::{FileStamp, FingerprintCache, LibraryIndex};
use super::manifest::{
    LibraryMetadata, load_library_metadata, new_library_metadata, save_library_metadata,
};
use super::source::{LibraryRoot, library_asset_path};
use crate::common::poll_task;
use crate::config::AddRecentLibraryRequest;

/// Longer side of a rendered thumbnail, in pixels: big enough for the asset browser's tile
/// view, and drawn smaller in its list view
pub const THUMBNAIL_SIZE: u32 = 96;

#[derive(Resource)]
pub struct AssetLibrary {
    /// Root directory of the open library. Change it with [`AssetLibrary::set_library_path`]
    /// so the `lib://` asset source follows.
    pub library_path: PathBuf,
    pub assets: Vec<LibraryAsset>,
    /// Error message if the last library operation failed
    pub error: Option<String>,
    /// Library metadata (name, etc.)
    pub metadata: LibraryMetadata,
    /// Root the `lib://` asset source resolves against
    root: LibraryRoot,
    /// Bumped on every scan, so systems can react to rescans without relying on
    /// change detection (the browser UI touches this resource mutably every frame).
    generation: u64,
    /// Content fingerprints of this library's files, filled lazily by save/load tasks
    pub fingerprints: FingerprintCache,
    /// Bumped when save/load tasks add fingerprints, so the cache knows to persist them
    fingerprint_revision: u64,
}

impl Default for AssetLibrary {
    fn default() -> Self {
        Self::with_root(LibraryRoot::default())
    }
}

impl AssetLibrary {
    /// Replaces the list of assets with a fresh scan.
    pub fn set_assets(&mut self, assets: Vec<LibraryAsset>) {
        self.assets = assets;
        self.error = None;
        self.generation += 1;
    }

    /// Creates the library resource around the `lib://` source's shared root.
    pub fn with_root(root: LibraryRoot) -> Self {
        let library_path = crate::paths::default_library_dir();
        root.set(library_path.clone());
        Self {
            library_path,
            assets: Vec::new(),
            error: None,
            metadata: LibraryMetadata::default(),
            root,
            generation: 0,
            fingerprints: FingerprintCache::default(),
            fingerprint_revision: 0,
        }
    }

    /// Increases every time the asset list is rescanned.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Points the library, and the `lib://` asset source, at a new directory.
    pub fn set_library_path(&mut self, path: PathBuf) {
        if path != self.library_path {
            self.fingerprints = FingerprintCache::default();
        }
        self.root.set(path.clone());
        self.library_path = path;
    }

    /// Adds fingerprints computed by a background task.
    pub fn merge_fingerprints(&mut self, computed: FingerprintCache) {
        if !computed.is_empty() {
            self.fingerprints.merge(computed);
            self.fingerprint_revision += 1;
        }
    }

    /// Adds fingerprints saved by an earlier session (they don't need saving again).
    pub fn load_saved_fingerprints(&mut self, saved: FingerprintCache) {
        let fresh = std::mem::replace(&mut self.fingerprints, saved);
        self.fingerprints.merge(fresh);
    }

    /// Increases whenever fingerprints worth saving are added.
    pub fn fingerprint_revision(&self) -> u64 {
        self.fingerprint_revision
    }

    /// Snapshot for fingerprinting and resolving references off the main thread.
    pub fn index(&self) -> LibraryIndex {
        LibraryIndex::new(
            self.library_path.clone(),
            self.assets.iter().map(|a| (a.path.clone(), a.stamp)),
            self.fingerprints.clone(),
        )
    }

    /// Returns true if the library currently contains an asset at this library-relative path.
    pub fn contains(&self, path: &str) -> bool {
        self.assets.iter().any(|a| a.path == path)
    }
}

/// Result of validating/opening an asset library directory
#[derive(Debug)]
pub enum LibraryValidation {
    /// Directory is a valid asset library
    Valid,
    /// Directory doesn't exist
    NotFound,
    /// Other error (permissions, etc.)
    Error(String),
}

/// Validates that a directory can be used as an asset library
pub fn validate_library_directory(path: &Path) -> LibraryValidation {
    if !path.exists() {
        return LibraryValidation::NotFound;
    }

    if !path.is_dir() {
        return LibraryValidation::Error("Path is not a directory".to_string());
    }

    LibraryValidation::Valid
}

/// Creates a new asset library directory with suggested subfolders
pub fn create_library_directory(path: &Path) -> Result<(), String> {
    // Create the main directory if it doesn't exist
    if !path.exists() {
        std::fs::create_dir_all(path).map_err(|e| format!("Failed to create directory: {}", e))?;
    }

    // Create suggested asset folders (terrain, doodads, tokens)
    for folder in ["terrain", "doodads", "tokens"] {
        let subfolder = path.join(folder);
        if !subfolder.exists() {
            std::fs::create_dir_all(&subfolder)
                .map_err(|e| format!("Failed to create {} folder: {}", folder, e))?;
        }
    }

    // Create maps folder
    let maps_folder = path.join("maps");
    if !maps_folder.exists() {
        std::fs::create_dir_all(&maps_folder)
            .map_err(|e| format!("Failed to create maps folder: {}", e))?;
    }

    Ok(())
}

#[derive(Debug, Clone)]
pub struct LibraryAsset {
    pub name: String,
    /// Library-relative path with forward slashes (e.g., "terrain/stone/floor.png").
    /// This is the asset's identity at runtime and in map files.
    pub path: String,
    /// Parent folder relative path from library root (e.g., "terrain/stone" or "" for root)
    pub folder_path: String,
    /// File extension (e.g., "png", "jpg")
    pub extension: String,
    /// Full filesystem path for reading metadata
    pub full_path: PathBuf,
    /// Size and modification time when the library was scanned
    pub stamp: FileStamp,
}

impl LibraryAsset {
    /// The `lib://` asset path Bevy loads this asset from.
    pub fn asset_path(&self) -> bevy::asset::AssetPath<'static> {
        library_asset_path(&self.path)
    }
}

/// Library-relative path for a file inside the library, with forward slashes.
pub fn relative_to_library(library_path: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(library_path)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
}

/// Scans assets from a library directory into the AssetLibrary resource
fn scan_library_at_path(library: &mut AssetLibrary, library_path: &Path) {
    let assets = scan_library_files(library_path);
    library.set_assets(assets);
}

/// The image assets in the library at `library_path`. Reads only folder listings and file
/// metadata, so it's safe on a background thread.
pub fn scan_library_files(library_path: &Path) -> Vec<LibraryAsset> {
    let mut assets = Vec::new();
    scan_directory_recursive(
        &mut assets,
        library_path,
        library_path,
        &mut crate::fsutil::VisitedDirs::default(),
    );
    assets
}

/// Recursively scans a directory for image assets
fn scan_directory_recursive(
    assets: &mut Vec<LibraryAsset>,
    base_path: &Path,
    current_path: &Path,
    visited: &mut crate::fsutil::VisitedDirs,
) {
    if !visited.first_visit(current_path) {
        return;
    }
    let entries = match std::fs::read_dir(current_path) {
        Ok(e) => e,
        Err(e) => {
            warn!(
                "Cannot read directory {:?}: {}. Some assets may not be loaded.",
                current_path, e
            );
            return;
        }
    };

    for entry in entries.flatten() {
        let path = entry.path();

        // Skip hidden files/directories (starting with .)
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.starts_with('.'))
            .unwrap_or(false)
        {
            continue;
        }

        if path.is_dir() {
            // Skip the library's "maps" directory
            if current_path == base_path
                && path.file_name().and_then(|n| n.to_str()) == Some("maps")
            {
                continue;
            }
            // Recurse into subdirectories
            scan_directory_recursive(assets, base_path, &path, visited);
            continue;
        }

        if !is_image_file(&path) {
            continue;
        }

        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();

        let extension = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();

        // Calculate folder path relative to library root
        // Normalize path separators to forward slashes for cross-platform consistency
        let folder_path = relative_to_library(base_path, current_path).unwrap_or_default();
        let Some(relative_path) = relative_to_library(base_path, &path) else {
            continue;
        };
        // Metadata only: reading contents would download online-only files from sync clients
        let stamp = std::fs::metadata(&path)
            .map(|m| FileStamp::of_metadata(&m))
            .unwrap_or_default();

        assets.push(LibraryAsset {
            name,
            path: relative_path,
            folder_path,
            extension,
            full_path: path,
            stamp,
        });
    }
}

/// Initial scan from default asset library location
pub fn scan_asset_library(mut library: ResMut<AssetLibrary>) {
    let library_path = library.library_path.clone();

    if library_path.exists() {
        library.metadata = load_library_metadata(&library_path);
    } else {
        // First run: create the default library (the only time startup writes to one)
        match create_library_directory(&library_path) {
            Ok(()) => {
                let mut metadata = new_library_metadata(&library_path);
                if let Err(e) = save_library_metadata(&library_path, &mut metadata) {
                    warn!("Failed to write default library manifest: {}", e);
                }
                library.metadata = metadata;
            }
            Err(e) => warn!("Failed to create default library: {}", e),
        }
    }

    scan_library_at_path(&mut library, &library_path);
    info!(
        "Loaded {} assets from library '{}'",
        library.assets.len(),
        library.metadata.name
    );
}

fn is_image_file(path: &Path) -> bool {
    let extensions = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "tiff", "tif"];

    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| extensions.contains(&ext.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Get the dimensions of an image file (width, height)
pub fn get_image_dimensions(path: &Path) -> Option<(u32, u32)> {
    // Use the image crate to read just the header for dimensions
    image::image_dimensions(path).ok()
}

/// Cache for asset thumbnail textures
#[derive(Resource, Default)]
pub struct ThumbnailCache {
    /// Maps asset full_path to the loaded Bevy image handle
    pub thumbnails: HashMap<PathBuf, Handle<Image>>,
    /// Maps asset full_path to the egui texture and its size (set after registration)
    pub texture_ids: HashMap<PathBuf, bevy_egui::egui::load::SizedTexture>,
    /// Tracks paths that failed to load (so we don't retry until the file changes)
    pub failed: HashMap<PathBuf, ()>,
    /// Size and modification time of the file each thumbnail (or failure) came from
    pub stamps: HashMap<PathBuf, FileStamp>,
    /// Thumbnails being read or rendered in the background
    pub pending: HashMap<PathBuf, bevy::tasks::Task<Option<Image>>>,
}

impl ThumbnailCache {
    /// The thumbnail's egui texture and its size in pixels, once registered
    pub fn get_texture(&self, path: &Path) -> Option<bevy_egui::egui::load::SizedTexture> {
        self.texture_ids.get(path).copied()
    }

    /// Check if loading this thumbnail previously failed
    pub fn has_failed(&self, path: &Path) -> bool {
        self.failed.contains_key(path)
    }

    /// Forget one asset's thumbnail so it's regenerated (its file changed on disk).
    pub fn invalidate(&mut self, path: &Path, egui_textures: &mut EguiUserTextures) {
        if let Some(handle) = self.thumbnails.remove(path) {
            egui_textures.remove_image(&handle);
        }
        self.texture_ids.remove(path);
        self.failed.remove(path);
        self.stamps.remove(path);
        self.pending.remove(path);
    }

    /// Returns true if this asset's file changed since its thumbnail (or failure) was made.
    pub fn is_stale(&self, asset: &LibraryAsset) -> bool {
        self.stamps
            .get(&asset.full_path)
            .is_some_and(|stamp| *stamp != asset.stamp)
    }

    /// Clear the cache (call when switching libraries)
    pub fn clear(&mut self) {
        self.thumbnails.clear();
        self.texture_ids.clear();
        self.failed.clear();
        self.stamps.clear();
        self.pending.clear();
    }
}

/// Renders a thumbnail from an image file, at most THUMBNAIL_SIZE on its longer side.
/// For animated formats (GIF), only the first frame is used.
pub fn render_thumbnail(path: &Path) -> Option<image::RgbaImage> {
    use image::imageops::FilterType;
    use image::{GenericImageView, ImageReader};

    // Open and decode the image (for GIFs, this gets the first frame)
    let img = ImageReader::open(path).ok()?.decode().ok()?;

    // Calculate aspect-preserving resize dimensions
    let (orig_w, orig_h) = img.dimensions();
    let (thumb_w, thumb_h) = if orig_w > orig_h {
        (
            THUMBNAIL_SIZE,
            (THUMBNAIL_SIZE as f32 * orig_h as f32 / orig_w as f32).max(1.0) as u32,
        )
    } else {
        (
            (THUMBNAIL_SIZE as f32 * orig_w as f32 / orig_h as f32).max(1.0) as u32,
            THUMBNAIL_SIZE,
        )
    };

    Some(
        img.resize(thumb_w, thumb_h, FilterType::Triangle)
            .to_rgba8(),
    )
}

/// Wraps thumbnail pixels in a Bevy Image.
pub fn thumbnail_to_image(rgba: image::RgbaImage) -> Image {
    let (width, height) = rgba.dimensions();
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba.into_raw(),
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

/// A rescan running in the background
#[derive(Resource, Default)]
pub struct LibraryRescan {
    task: Option<(PathBuf, bevy::tasks::Task<Vec<LibraryAsset>>)>,
    /// Another refresh came in while scanning; scan again when this one is done
    again: bool,
}

/// Library-relative paths of assets in both scans whose file changed in between.
fn changed_files(old: &[LibraryAsset], new: &[LibraryAsset]) -> Vec<String> {
    let old: HashMap<&str, FileStamp> = old.iter().map(|a| (a.path.as_str(), a.stamp)).collect();
    new.iter()
        .filter(|a| {
            old.get(a.path.as_str())
                .is_some_and(|stamp| *stamp != a.stamp)
        })
        .map(|a| a.path.clone())
        .collect()
}

/// Whether two scans found the same files, unchanged.
fn same_files(old: &[LibraryAsset], new: &[LibraryAsset]) -> bool {
    old.len() == new.len()
        && old
            .iter()
            .zip(new)
            .all(|(a, b)| a.path == b.path && a.stamp == b.stamp)
}

/// Rescans the library on the IoTaskPool when asked (the Refresh button, the watcher seeing
/// files change, or the window coming to the front), so a big or slow synced library
/// doesn't stall the editor. Images whose files changed are reloaded, so placed items show
/// the new version.
pub fn refresh_asset_library(
    mut events: MessageReader<RefreshAssetLibrary>,
    mut library: ResMut<AssetLibrary>,
    mut rescan: ResMut<LibraryRescan>,
    asset_server: Res<AssetServer>,
) {
    let requested = events.read().count() > 0;

    if let Some((path, task)) = rescan.task.as_mut()
        && let Some(assets) = poll_task(task)
    {
        // A scan of a library that's no longer open is dropped. One that found nothing new
        // leaves the library alone, so the panels don't rebuild for nothing.
        if *path == library.library_path && !same_files(&library.assets, &assets) {
            // Reloads only images that are loaded
            for changed in changed_files(&library.assets, &assets) {
                asset_server.reload(library_asset_path(&changed));
            }
            library.set_assets(assets);
            info!("Refreshed asset library: {} assets", library.assets.len());
        }
        rescan.task = None;
    }

    if requested {
        rescan.again = true;
    }
    if rescan.again && rescan.task.is_none() {
        rescan.again = false;
        let path = library.library_path.clone();
        let scan_path = path.clone();
        let task =
            bevy::tasks::IoTaskPool::get().spawn(async move { scan_library_files(&scan_path) });
        rescan.task = Some((path, task));
    }
}

/// Opens an existing asset library directory
pub fn open_library_directory(library: &mut AssetLibrary, path: PathBuf) -> Result<(), String> {
    match validate_library_directory(&path) {
        LibraryValidation::Valid => {
            // Read only: opening a synced library must not write to it
            library.set_library_path(path.clone());
            library.metadata = load_library_metadata(&path);
            scan_library_at_path(library, &path);
            library.error = None;
            info!(
                "Opened asset library '{}' at {:?} with {} assets",
                library.metadata.name,
                path,
                library.assets.len()
            );
            Ok(())
        }
        LibraryValidation::NotFound => {
            let err = "Directory not found".to_string();
            library.error = Some(err.clone());
            Err(err)
        }
        LibraryValidation::Error(e) => {
            library.error = Some(e.clone());
            Err(e)
        }
    }
}

/// Creates a new asset library directory with required subfolders and opens it
pub fn create_and_open_library(library: &mut AssetLibrary, path: PathBuf) -> Result<(), String> {
    create_library_directory(&path)?;

    // A library that already has a manifest keeps its name and id
    let mut metadata = load_library_metadata(&path);
    if metadata.id.is_none() {
        metadata = new_library_metadata(&path);
        save_library_metadata(&path, &mut metadata)?;
    }
    library.metadata = metadata;

    library.set_library_path(path.clone());
    scan_library_at_path(library, &path);
    library.error = None;
    info!(
        "Created and opened new asset library '{}' at {:?}",
        library.metadata.name, path
    );
    Ok(())
}

/// Track library changes and add to recent libraries list
pub fn track_library_changes(
    library: Res<AssetLibrary>,
    mut last_path: Local<Option<PathBuf>>,
    mut recent_events: MessageWriter<AddRecentLibraryRequest>,
) {
    // Skip if library path hasn't changed
    if last_path.as_ref() == Some(&library.library_path) {
        return;
    }

    // Only add to recent if the library opened successfully (no error)
    if library.error.is_none() {
        recent_events.write(AddRecentLibraryRequest {
            path: library.library_path.clone(),
        });
    }

    *last_path = Some(library.library_path.clone());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_refresh_rescans_in_the_background() {
        use bevy::tasks::{IoTaskPool, TaskPool};
        IoTaskPool::get_or_init(TaskPool::new);

        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        let mut library = AssetLibrary::default();
        library.set_library_path(dir.path().to_path_buf());
        app.insert_resource(library)
            .init_resource::<LibraryRescan>()
            .add_message::<RefreshAssetLibrary>()
            .add_systems(Update, refresh_asset_library);

        std::fs::write(dir.path().join("orc.png"), "orc").unwrap();
        app.world_mut().write_message(RefreshAssetLibrary);
        for _ in 0..200 {
            app.update();
            if !app.world().resource::<AssetLibrary>().assets.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        let library = app.world().resource::<AssetLibrary>();
        assert_eq!(library.assets.len(), 1);
        assert_eq!(library.assets[0].path, "orc.png");
    }

    fn asset(path: &str, size: u64) -> LibraryAsset {
        LibraryAsset {
            name: path.to_string(),
            path: path.to_string(),
            folder_path: String::new(),
            extension: "png".to_string(),
            full_path: PathBuf::from(path),
            stamp: FileStamp {
                size,
                modified_ns: Some(1),
            },
        }
    }

    #[test]
    fn test_rescan_finds_changed_files() {
        let old = [asset("orc.png", 1), asset("elf.png", 1)];
        let new = [
            asset("orc.png", 2),
            asset("elf.png", 1),
            asset("new.png", 1),
        ];

        assert_eq!(changed_files(&old, &new), ["orc.png"]);
        assert!(!same_files(&old, &new));
        assert!(same_files(&old, &old.clone()));
    }
}
