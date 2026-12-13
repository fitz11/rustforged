//! Centralized color theme for the application.
//!
//! This module provides all colors used throughout the editor UI and rendering.
//! Modify values here to change the application's color scheme.

use bevy::prelude::Color;
use bevy_egui::egui;

// ============================================================================
// Grid Colors
// ============================================================================

/// Behind the map, in the editor: a warm dark grey to match the panels
pub const CANVAS_BACKGROUND: Color = Color::srgb(0.118, 0.110, 0.102);

/// Semi-transparent grey grid lines
pub const GRID_COLOR: Color = Color::srgba(0.5, 0.5, 0.5, 0.3);

// ============================================================================
// Selection Colors
// ============================================================================

/// Light blue for selection rectangles and indicators
pub const SELECTION_COLOR: Color = Color::srgb(0.2, 0.6, 1.0);

/// Blue outline for box selection
pub const BOX_SELECT_OUTLINE: Color = Color::srgba(0.2, 0.6, 1.0, 0.8);

/// Very light blue fill for box selection
pub const BOX_SELECT_FILL: Color = Color::srgba(0.2, 0.6, 1.0, 0.1);

// ============================================================================
// Viewport Indicator Colors
// ============================================================================

/// Orange outline for the player viewport indicator
pub const VIEWPORT_OUTLINE: Color = Color::srgba(1.0, 0.7, 0.2, 0.9);

/// Light orange fill for viewport indicator
pub const VIEWPORT_FILL: Color = Color::srgba(1.0, 0.7, 0.2, 0.1);

/// Opaque orange for the viewport move handle
pub const VIEWPORT_HANDLE: Color = Color::srgba(1.0, 0.7, 0.2, 1.0);

/// Ice blue outline for the viewport indicator while the player view is frozen
pub const VIEWPORT_FROZEN_OUTLINE: Color = Color::srgba(0.45, 0.8, 1.0, 0.9);

/// Light ice blue fill for the viewport indicator while frozen
pub const VIEWPORT_FROZEN_FILL: Color = Color::srgba(0.45, 0.8, 1.0, 0.1);

/// Opaque ice blue for the viewport move handle while frozen
pub const VIEWPORT_FROZEN_HANDLE: Color = Color::srgba(0.45, 0.8, 1.0, 1.0);

// ============================================================================
// Annotation Colors
// ============================================================================

/// Default annotation stroke color (red)
pub const ANNOTATION_DEFAULT: Color = Color::srgb(1.0, 0.0, 0.0);

/// Annotation color palette for the toolbar picker
pub fn annotation_colors() -> [(Color, &'static str, egui::Color32); 8] {
    [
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
    ]
}

// ============================================================================
// Fog of War Colors
// ============================================================================

/// Base fog color (dark blue-black) for editor view
/// Alpha is controlled by FogState.editor_opacity
pub const FOG_EDITOR_BASE: Color = Color::srgb(0.05, 0.05, 0.12);

/// Yellow highlight for fog brush preview (single cell mode)
pub const FOG_BRUSH_CELL_HIGHLIGHT: Color = Color::srgba(1.0, 1.0, 0.0, 0.5);

/// Yellow circle for fog brush preview (circular mode)
pub const FOG_BRUSH_CIRCLE: Color = Color::srgba(1.0, 1.0, 0.0, 0.8);

/// Opaque black fog for player view
pub const FOG_PLAYER: Color = Color::BLACK;

// ============================================================================
// Asset Validation Colors
// ============================================================================

/// Red border indicator for missing/broken assets
pub const MISSING_ASSET_BORDER: Color = Color::srgba(1.0, 0.3, 0.3, 0.9);

// ============================================================================
// Player Window
// ============================================================================

/// Background color for player window
pub const PLAYER_BACKGROUND: Color = Color::BLACK;

// ============================================================================
// UI Colors (egui)
// ============================================================================

pub mod ui {
    use bevy_egui::egui;

    /// The editor's palette: warm greys, with orange and amber accents
    pub mod palette {
        use bevy_egui::egui::Color32;

        /// Deepest grey: text fields, slider tracks
        pub const DEEP: Color32 = Color32::from_rgb(0x14, 0x13, 0x12);
        /// Side and top panels
        pub const PANEL: Color32 = Color32::from_rgb(0x1d, 0x1b, 0x19);
        /// Stripes and faint backgrounds
        pub const FAINT: Color32 = Color32::from_rgb(0x23, 0x21, 0x1e);
        /// Dialog windows and the tool settings bar
        pub const WINDOW: Color32 = Color32::from_rgb(0x26, 0x23, 0x20);
        /// Buttons at rest
        pub const SURFACE: Color32 = Color32::from_rgb(0x30, 0x2c, 0x28);
        /// Buttons under the pointer
        pub const SURFACE_HOVER: Color32 = Color32::from_rgb(0x3d, 0x37, 0x31);
        /// Edges and separators
        pub const BORDER: Color32 = Color32::from_rgb(0x41, 0x3a, 0x33);
        /// Body text
        pub const TEXT: Color32 = Color32::from_rgb(0xe4, 0xdc, 0xd1);
        /// Text under the pointer
        pub const TEXT_BRIGHT: Color32 = Color32::from_rgb(0xff, 0xf6, 0xea);
        /// Main accent: the current tool, slider fills, window edges
        pub const ORANGE: Color32 = Color32::from_rgb(0xe8, 0x74, 0x2c);
        /// Pressed buttons
        pub const ORANGE_DEEP: Color32 = Color32::from_rgb(0xb3, 0x52, 0x18);
        /// Headings, hover edges, notices
        pub const AMBER: Color32 = Color32::from_rgb(0xf3, 0xb2, 0x3c);
        /// Text on an orange fill
        pub const ON_ACCENT: Color32 = Color32::from_rgb(0x1e, 0x14, 0x0c);
        /// Errors
        pub const ERROR: Color32 = Color32::from_rgb(0xe5, 0x5b, 0x4b);
    }

    /// Green "LIVE" session indicator
    pub const SESSION_ACTIVE: egui::Color32 = egui::Color32::from_rgb(100, 200, 100);

    /// Tool settings bar background
    pub const PANEL_BACKGROUND: egui::Color32 = palette::WINDOW;

    /// Light grey for label text
    pub const LABEL_TEXT: egui::Color32 = egui::Color32::LIGHT_GRAY;

    /// Grey for help/hint text
    pub const HINT_TEXT: egui::Color32 = egui::Color32::GRAY;

    /// White for selected button borders
    pub const SELECTED_BORDER: egui::Color32 = egui::Color32::WHITE;

    /// Dark grey for unselected button borders
    pub const UNSELECTED_BORDER: egui::Color32 = egui::Color32::DARK_GRAY;

    /// Red for error messages
    pub const ERROR_TEXT: egui::Color32 = egui::Color32::RED;

    /// Pinkish-red for missing asset text
    pub const MISSING_ASSET_TEXT: egui::Color32 = egui::Color32::from_rgb(200, 100, 100);

    /// Semi-transparent black overlay for modal dialogs
    pub const MODAL_OVERLAY: egui::Color32 = egui::Color32::from_black_alpha(100);

    /// Dark background for asset browser panels
    pub const ASSET_BROWSER_BACKGROUND: egui::Color32 = egui::Color32::from_rgb(60, 60, 60);

    /// File extension badge colors
    pub mod file_ext {
        use bevy_egui::egui;

        pub const PNG: egui::Color32 = egui::Color32::from_rgb(80, 140, 200);
        pub const JPG: egui::Color32 = egui::Color32::from_rgb(200, 140, 80);
        pub const WEBP: egui::Color32 = egui::Color32::from_rgb(140, 200, 80);
        pub const GIF: egui::Color32 = egui::Color32::from_rgb(200, 80, 140);
        pub const BMP: egui::Color32 = egui::Color32::from_rgb(140, 80, 200);
        pub const TIFF: egui::Color32 = egui::Color32::from_rgb(80, 200, 140);
        pub const DEFAULT: egui::Color32 = egui::Color32::from_rgb(128, 128, 128);

        /// Get color for file extension
        pub fn color_for(ext: &str) -> egui::Color32 {
            match ext.to_lowercase().as_str() {
                "png" => PNG,
                "jpg" | "jpeg" => JPG,
                "webp" => WEBP,
                "gif" => GIF,
                "bmp" => BMP,
                "tiff" | "tif" => TIFF,
                _ => DEFAULT,
            }
        }
    }
}

// ============================================================================
// Color Conversion Utilities
// ============================================================================

/// Convert a Bevy Color to egui Color32 (fully opaque)
pub fn bevy_to_egui_opaque(color: Color) -> egui::Color32 {
    let srgba = color.to_srgba();
    egui::Color32::from_rgba_unmultiplied(
        (srgba.red * 255.0) as u8,
        (srgba.green * 255.0) as u8,
        (srgba.blue * 255.0) as u8,
        255,
    )
}

/// Convert a Bevy Color to egui Color32 (preserving alpha)
pub fn bevy_to_egui(color: Color) -> egui::Color32 {
    let srgba = color.to_srgba();
    egui::Color32::from_rgba_unmultiplied(
        (srgba.red * 255.0) as u8,
        (srgba.green * 255.0) as u8,
        (srgba.blue * 255.0) as u8,
        (srgba.alpha * 255.0) as u8,
    )
}

/// Convert an egui Color32 to Bevy Color
pub fn egui_to_bevy(color: egui::Color32) -> Color {
    Color::srgba(
        color.r() as f32 / 255.0,
        color.g() as f32 / 255.0,
        color.b() as f32 / 255.0,
        color.a() as f32 / 255.0,
    )
}
