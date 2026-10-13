use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

/// Cells along each side of a fog chunk: fog is drawn, and its changes tracked, a chunk at
/// a time
pub const FOG_CHUNK_CELLS: i32 = 64;

/// The chunk holding `cell`
pub fn cell_chunk(cell: (i32, i32)) -> IVec2 {
    IVec2::new(
        cell.0.div_euclid(FOG_CHUNK_CELLS),
        cell.1.div_euclid(FOG_CHUNK_CELLS),
    )
}

/// Revisions are unique across every `FogOfWarData`, so a chunk drawn from one (the live
/// fog, say) is known to be stale against another (a map loaded in its place).
fn next_revision() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A chunk that has had cells revealed since the fog was created or reset
#[derive(Debug, Clone, Copy)]
struct ChunkState {
    /// Changes whenever a cell in the chunk does
    revision: u64,
    /// Revealed cells in the chunk
    revealed: u32,
}

/// Runtime state for fog of war
///
/// Fog uses a "revealed cells" model:
/// - Empty set = everything is fogged (default state)
/// - Cells in the set are revealed (visible to players)
/// - Reset fog = clear the set (everything becomes fogged again)
///
/// Each chunk of cells has a revision, so whatever draws the fog redraws only the chunks
/// that changed. A clone keeps the revisions: it shows the same fog.
#[derive(Resource, Debug, Clone)]
pub struct FogOfWarData {
    /// Set of revealed cell coordinates (grid indices)
    /// Empty = fully fogged, populated = those cells are revealed
    revealed_cells: HashSet<(i32, i32)>,
    /// Chunks changed since the fog was created or reset
    chunks: HashMap<IVec2, ChunkState>,
    /// The revision of every other chunk
    base_revision: u64,
}

impl Default for FogOfWarData {
    fn default() -> Self {
        Self {
            revealed_cells: HashSet::new(),
            chunks: HashMap::new(),
            base_revision: next_revision(),
        }
    }
}

impl FogOfWarData {
    /// Reset fog (hide everything) - just clears revealed cells
    pub fn reset(&mut self) {
        self.revealed_cells.clear();
        self.chunks.clear();
        self.base_revision = next_revision();
    }

    /// Every revealed cell, in no particular order
    pub fn revealed_cells(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.revealed_cells.iter().copied()
    }

    /// Changes whenever a cell in `chunk` is revealed or covered, or the fog is replaced
    pub fn chunk_revision(&self, chunk: IVec2) -> u64 {
        self.chunks
            .get(&chunk)
            .map_or(self.base_revision, |state| state.revision)
    }

    /// Whether `chunk` has any revealed cells
    pub fn chunk_has_revealed(&self, chunk: IVec2) -> bool {
        self.chunks
            .get(&chunk)
            .is_some_and(|state| state.revealed > 0)
    }

    /// Records that a cell in `cell`'s chunk was revealed (+1) or covered (-1)
    fn touch(&mut self, cell: (i32, i32), revealed_delta: i32) {
        let state = self.chunks.entry(cell_chunk(cell)).or_insert(ChunkState {
            revision: 0,
            revealed: 0,
        });
        state.revision = next_revision();
        state.revealed = state.revealed.saturating_add_signed(revealed_delta);
    }

    /// Reveal all cells (clear all fog) within given bounds
    #[allow(dead_code)]
    pub fn reveal_all(&mut self, min_cell: (i32, i32), max_cell: (i32, i32)) {
        for x in min_cell.0..=max_cell.0 {
            for y in min_cell.1..=max_cell.1 {
                self.reveal_cell((x, y));
            }
        }
    }

    /// Check if a specific cell is fogged (not revealed)
    #[allow(dead_code)]
    pub fn is_cell_fogged(&self, cell: (i32, i32)) -> bool {
        !self.revealed_cells.contains(&cell)
    }

    /// Check if a specific cell is revealed
    pub fn is_cell_revealed(&self, cell: (i32, i32)) -> bool {
        self.revealed_cells.contains(&cell)
    }

    /// Add fog to a cell (hide it)
    pub fn fog_cell(&mut self, cell: (i32, i32)) {
        if self.revealed_cells.remove(&cell) {
            self.touch(cell, -1);
        }
    }

    /// Remove fog from a cell (reveal it)
    pub fn reveal_cell(&mut self, cell: (i32, i32)) {
        if self.revealed_cells.insert(cell) {
            self.touch(cell, 1);
        }
    }

    /// Get the number of revealed cells
    pub fn revealed_count(&self) -> usize {
        self.revealed_cells.len()
    }

    /// Check if any cells have been revealed
    pub fn has_revealed_cells(&self) -> bool {
        !self.revealed_cells.is_empty()
    }
}

/// Persistence format for fog of war
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavedFogOfWar {
    /// Set of revealed cell coordinates
    /// Empty = fully fogged, populated = those cells are revealed
    /// (Ordered, so the saved file is identical when nothing changed)
    #[serde(default)]
    pub revealed_cells: BTreeSet<(i32, i32)>,
}

impl From<&FogOfWarData> for SavedFogOfWar {
    fn from(data: &FogOfWarData) -> Self {
        Self {
            revealed_cells: data.revealed_cells.iter().copied().collect(),
        }
    }
}

impl From<SavedFogOfWar> for FogOfWarData {
    fn from(saved: SavedFogOfWar) -> Self {
        // Maps from before the revealed-cells model listed fogged cells instead; that field
        // is ignored (the map bounds needed to invert it aren't known), so they open fogged.
        let mut fog = Self::default();
        for cell in saved.revealed_cells {
            fog.reveal_cell(cell);
        }
        fog
    }
}

/// Convert world position to grid cell coordinates
pub fn world_to_cell(world_pos: Vec2, grid_size: f32) -> (i32, i32) {
    (
        (world_pos.x / grid_size).floor() as i32,
        (world_pos.y / grid_size).floor() as i32,
    )
}

/// Convert grid cell coordinates to world position (cell center)
pub fn cell_to_world(cell: (i32, i32), grid_size: f32) -> Vec2 {
    Vec2::new(
        (cell.0 as f32 * grid_size) + grid_size / 2.0,
        (cell.1 as f32 * grid_size) + grid_size / 2.0,
    )
}

/// Get all cells within a circular radius of a center point
pub fn cells_in_radius(center: Vec2, radius: f32, grid_size: f32) -> Vec<(i32, i32)> {
    let center_cell = world_to_cell(center, grid_size);
    let cell_radius = (radius / grid_size).ceil() as i32;

    let mut cells = Vec::new();
    for dx in -cell_radius..=cell_radius {
        for dy in -cell_radius..=cell_radius {
            let cell = (center_cell.0 + dx, center_cell.1 + dy);
            let cell_center = cell_to_world(cell, grid_size);
            if center.distance(cell_center) <= radius {
                cells.push(cell);
            }
        }
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fog_of_war_data_default() {
        let fog = FogOfWarData::default();
        // Default is fully fogged (no revealed cells)
        assert!(!fog.has_revealed_cells());
    }

    #[test]
    fn test_reveal_and_fog_cell() {
        let mut fog = FogOfWarData::default();

        // Everything starts fogged
        assert!(fog.is_cell_fogged((0, 0)));
        assert!(fog.is_cell_fogged((1, 0)));

        // Reveal a cell
        fog.reveal_cell((0, 0));
        assert!(!fog.is_cell_fogged((0, 0)));
        assert!(fog.is_cell_revealed((0, 0)));
        assert!(fog.is_cell_fogged((1, 0))); // Other cells still fogged

        // Fog it again
        fog.fog_cell((0, 0));
        assert!(fog.is_cell_fogged((0, 0)));
    }

    #[test]
    fn test_reset_fog() {
        let mut fog = FogOfWarData::default();
        fog.reveal_cell((0, 0));
        fog.reveal_cell((1, 1));
        fog.reveal_cell((2, 2));
        assert_eq!(fog.revealed_count(), 3);

        // Reset clears all revealed cells
        fog.reset();
        assert!(!fog.has_revealed_cells());
    }

    #[test]
    fn test_reveal_all() {
        let mut fog = FogOfWarData::default();
        fog.reveal_all((0, 0), (2, 2));

        // Should have 9 cells (3x3) revealed
        assert_eq!(fog.revealed_count(), 9);
        assert!(!fog.is_cell_fogged((0, 0)));
        assert!(!fog.is_cell_fogged((1, 1)));
        assert!(!fog.is_cell_fogged((2, 2)));
        assert!(fog.is_cell_fogged((3, 3))); // Outside the area
    }

    #[test]
    fn test_cell_chunk_rounds_down() {
        assert_eq!(cell_chunk((0, 63)), IVec2::new(0, 0));
        assert_eq!(cell_chunk((64, -1)), IVec2::new(1, -1));
        assert_eq!(cell_chunk((-64, -65)), IVec2::new(-1, -2));
    }

    #[test]
    fn test_chunk_revisions_track_changes() {
        let mut fog = FogOfWarData::default();
        let chunk = IVec2::ZERO;
        let other = IVec2::new(1, 0);
        let start = fog.chunk_revision(chunk);
        assert!(!fog.chunk_has_revealed(chunk));

        fog.reveal_cell((3, 3));
        let revealed = fog.chunk_revision(chunk);
        assert_ne!(revealed, start);
        assert!(fog.chunk_has_revealed(chunk));
        assert_eq!(fog.chunk_revision(other), start);

        // Revealing it again changes nothing
        fog.reveal_cell((3, 3));
        assert_eq!(fog.chunk_revision(chunk), revealed);

        fog.fog_cell((3, 3));
        assert_ne!(fog.chunk_revision(chunk), revealed);
        assert!(!fog.chunk_has_revealed(chunk));

        // A reset changes every chunk; a clone and the original agree until one changes
        let before_reset = fog.chunk_revision(other);
        fog.reset();
        assert_ne!(fog.chunk_revision(other), before_reset);
        let mut copy = fog.clone();
        assert_eq!(copy.chunk_revision(chunk), fog.chunk_revision(chunk));
        copy.reveal_cell((1, 1));
        assert_ne!(copy.chunk_revision(chunk), fog.chunk_revision(chunk));

        // Separate fogs never share a revision
        assert_ne!(
            FogOfWarData::default().chunk_revision(chunk),
            FogOfWarData::default().chunk_revision(chunk)
        );
    }

    #[test]
    fn test_world_to_cell() {
        let grid_size = 70.0;

        // Cell (0, 0) should cover world positions [0, 70) x [0, 70)
        assert_eq!(world_to_cell(Vec2::new(0.0, 0.0), grid_size), (0, 0));
        assert_eq!(world_to_cell(Vec2::new(35.0, 35.0), grid_size), (0, 0));
        assert_eq!(world_to_cell(Vec2::new(69.9, 69.9), grid_size), (0, 0));

        // Cell (1, 0) starts at x=70
        assert_eq!(world_to_cell(Vec2::new(70.0, 0.0), grid_size), (1, 0));

        // Negative coordinates
        assert_eq!(world_to_cell(Vec2::new(-1.0, -1.0), grid_size), (-1, -1));
        assert_eq!(world_to_cell(Vec2::new(-70.0, 0.0), grid_size), (-1, 0));
    }

    #[test]
    fn test_cell_to_world() {
        let grid_size = 70.0;

        // Cell center should be at grid_size/2 offset
        assert_eq!(cell_to_world((0, 0), grid_size), Vec2::new(35.0, 35.0));
        assert_eq!(cell_to_world((1, 0), grid_size), Vec2::new(105.0, 35.0));
        assert_eq!(cell_to_world((0, 1), grid_size), Vec2::new(35.0, 105.0));
        assert_eq!(cell_to_world((-1, -1), grid_size), Vec2::new(-35.0, -35.0));
    }

    #[test]
    fn test_cells_in_radius() {
        let grid_size = 70.0;
        let center = Vec2::new(35.0, 35.0); // Center of cell (0, 0)

        // Radius of 0 should only include the center cell
        let cells = cells_in_radius(center, 0.0, grid_size);
        assert_eq!(cells.len(), 1);
        assert!(cells.contains(&(0, 0)));

        // Radius equal to grid_size should include center + 4 neighbors (roughly circular)
        let cells = cells_in_radius(center, grid_size, grid_size);
        assert!(cells.contains(&(0, 0)));
        assert!(cells.contains(&(1, 0)));
        assert!(cells.contains(&(-1, 0)));
        assert!(cells.contains(&(0, 1)));
        assert!(cells.contains(&(0, -1)));
    }

    #[test]
    fn test_saved_fog_of_war_roundtrip() {
        let mut fog = FogOfWarData::default();
        fog.reveal_cell((0, 0));
        fog.reveal_cell((5, -3));
        fog.reveal_cell((-10, 20));

        let saved = SavedFogOfWar::from(&fog);
        let json = serde_json::to_string(&saved).unwrap();
        let deserialized: SavedFogOfWar = serde_json::from_str(&json).unwrap();
        let restored = FogOfWarData::from(deserialized);

        assert_eq!(fog.revealed_count(), restored.revealed_count());
        assert!(restored.is_cell_revealed((0, 0)));
        assert!(restored.is_cell_revealed((5, -3)));
        assert!(restored.is_cell_revealed((-10, 20)));
    }
}
