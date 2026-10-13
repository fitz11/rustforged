//! Fog drawn as textures: the plane is split into chunks of `FOG_CHUNK_CELLS` × `FOG_CHUNK_CELLS`
//! cells, and each chunk in view is a sprite over the map with one texel per cell. One set
//! of chunks for the editor (see-through, its opacity set in the Fog tool) and one for the
//! player window (opaque).
//!
//! The textures are white where there's fog and clear where it's revealed; the sprites'
//! color tints them, so changing the color or opacity redraws nothing. A chunk is redrawn
//! only when its cells change (see `FogOfWarData::chunk_revision`), so painting redraws the
//! chunks under the brush and panning just adds and removes chunks at the edges. Chunks
//! with nothing revealed, usually most of them, share one plain texture.
//!
//! Before, fog was drawn with gizmo lines every frame, about 140 per fogged cell, which
//! cost a lot zoomed out and left see-through stripes between lines when the player view
//! was zoomed in on a large screen; then as one texture of the cells in view, rebuilt on
//! every pan and every brush step.

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::image::ImageSampler;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::map::{FOG_CHUNK_CELLS, FogOfWarData, Layer, MapData, cell_chunk, render_layer};
use crate::session::{LiveSessionState, PlayerMapView};
use crate::theme;

use super::fog::{FogState, is_fog_layer_visible};
use super::params::CameraWithProjection;

/// Most chunks along either side of a view; a view showing more draws no fog rather than
/// thousands of sprites (only reachable with a tiny grid at the farthest zoom)
const MAX_VIEW_CHUNKS: i32 = 128;
/// Cells of fog drawn past each edge of the view, so a camera move doesn't show a gap
/// before the chunks are updated
const PADDING_CELLS: i32 = 2;

const FOGGED: [u8; 4] = [255, 255, 255, 255];
const REVEALED: [u8; 4] = [0, 0, 0, 0];

/// Which view a set of chunks draws fog for
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FogView {
    Editor,
    Player,
}

impl FogView {
    fn render_layer(self) -> usize {
        match self {
            Self::Editor => render_layer::EDITOR,
            Self::Player => render_layer::PLAYER,
        }
    }
}

/// One chunk's sprite, and what its texture shows
struct ChunkSprite {
    entity: Entity,
    /// The chunk's own texture; None while it has nothing revealed and uses the shared one
    image: Option<Handle<Image>>,
    /// The fog's revision of the chunk when it was drawn
    revision: u64,
}

/// The fog chunks drawn for one view
struct ViewChunks {
    view: FogView,
    sprites: HashMap<IVec2, ChunkSprite>,
    /// The grid size and color the sprites are laid out and tinted with
    grid_size: f32,
    color: Color,
}

impl ViewChunks {
    fn new(view: FogView) -> Self {
        Self {
            view,
            sprites: HashMap::new(),
            grid_size: 0.0,
            color: Color::NONE,
        }
    }
}

/// The fog chunks of both views, and the texture every all-fogged chunk shares.
#[derive(Resource)]
pub struct FogOverlays {
    views: [ViewChunks; 2],
    fogged: Handle<Image>,
}

impl FromWorld for FogOverlays {
    fn from_world(world: &mut World) -> Self {
        let fogged = world
            .resource_mut::<Assets<Image>>()
            .add(fog_image(UVec2::ONE, FOGGED.to_vec()));
        Self {
            views: [
                ViewChunks::new(FogView::Editor),
                ViewChunks::new(FogView::Player),
            ],
            fogged,
        }
    }
}

/// What a view shows fog over, if it shows fog at all
struct FogSource<'a> {
    /// The world rectangle in view
    min: Vec2,
    max: Vec2,
    grid_size: f32,
    fog: &'a FogOfWarData,
    color: Color,
    /// The fog may have changed since last frame
    changed: bool,
}

/// Keeps both views' fog chunks covering what the views show.
#[allow(clippy::too_many_arguments)]
pub fn update_fog_overlays(
    mut commands: Commands,
    mut overlays: ResMut<FogOverlays>,
    mut sprites: Query<(&mut Sprite, &mut Transform)>,
    mut images: ResMut<Assets<Image>>,
    map_data: Res<MapData>,
    fog: Res<FogOfWarData>,
    fog_state: Res<FogState>,
    player_view: PlayerMapView,
    session_state: Res<LiveSessionState>,
    camera: CameraWithProjection,
) {
    let overlays = &mut *overlays;
    for chunks in &mut overlays.views {
        let source = match chunks.view {
            FogView::Editor => (is_fog_layer_visible(&map_data) && fog_state.show_in_editor)
                .then(|| camera.visible_world_rect())
                .flatten()
                .map(|(min, max)| {
                    let base = theme::FOG_EDITOR_BASE.to_srgba();
                    FogSource {
                        min,
                        max,
                        grid_size: map_data.grid_size,
                        fog: &fog,
                        color: Color::srgba(
                            base.red,
                            base.green,
                            base.blue,
                            fog_state.editor_opacity,
                        ),
                        changed: fog.is_changed(),
                    }
                }),
            FogView::Player => {
                // The fog players see: frozen along with the rest of the map while frozen
                let shown = player_view.map_data();
                (session_state.is_active && is_fog_layer_visible(shown)).then(|| {
                    let (min, max) = player_view.viewport.world_bounds();
                    FogSource {
                        min,
                        max,
                        grid_size: shown.grid_size,
                        fog: player_view.fog(),
                        color: theme::FOG_PLAYER,
                        changed: player_view.is_changed(),
                    }
                })
            }
        };
        let range = source
            .as_ref()
            .and_then(|s| chunk_range(s.min, s.max, s.grid_size));
        match (source, range) {
            (Some(source), Some(range)) => update_view(
                &mut commands,
                chunks,
                &overlays.fogged,
                &mut sprites,
                &mut images,
                &source,
                range,
            ),
            _ => clear_view(&mut commands, chunks),
        }
    }
}

/// Removes every chunk of a view that shows no fog.
fn clear_view(commands: &mut Commands, chunks: &mut ViewChunks) {
    for (_, sprite) in chunks.sprites.drain() {
        commands.entity(sprite.entity).despawn();
    }
}

/// Brings a view's chunks up to date: the chunks in `range` drawn, and no others.
fn update_view(
    commands: &mut Commands,
    chunks: &mut ViewChunks,
    fogged: &Handle<Image>,
    sprites: &mut Query<(&mut Sprite, &mut Transform)>,
    images: &mut Assets<Image>,
    source: &FogSource,
    (min, max): (IVec2, IVec2),
) {
    // Chunks that left the view
    chunks.sprites.retain(|chunk, sprite| {
        let keep = chunk.cmpge(min).all() && chunk.cmple(max).all();
        if !keep {
            commands.entity(sprite.entity).despawn();
        }
        keep
    });

    // A new grid size moves and resizes every chunk; a new color tints them
    let relayout = chunks.grid_size != source.grid_size;
    if relayout || chunks.color != source.color {
        chunks.grid_size = source.grid_size;
        chunks.color = source.color;
        for (chunk, chunk_sprite) in &chunks.sprites {
            if let Ok((mut sprite, mut transform)) = sprites.get_mut(chunk_sprite.entity) {
                sprite.color = source.color;
                if relayout {
                    sprite.custom_size = Some(Vec2::splat(chunk_world_size(source.grid_size)));
                    *transform = chunk_transform(*chunk, source.grid_size);
                }
            }
        }
    }

    for x in min.x..=max.x {
        for y in min.y..=max.y {
            let chunk = IVec2::new(x, y);
            let revision = source.fog.chunk_revision(chunk);
            match chunks.sprites.get_mut(&chunk) {
                Some(existing) => {
                    if !source.changed || existing.revision == revision {
                        continue;
                    }
                    existing.revision = revision;
                    let image = chunk_image(images, fogged, &mut existing.image, source.fog, chunk);
                    if let Ok((mut sprite, _)) = sprites.get_mut(existing.entity) {
                        sprite.image = image;
                    }
                }
                None => {
                    let mut own_image = None;
                    let image = chunk_image(images, fogged, &mut own_image, source.fog, chunk);
                    let entity = commands
                        .spawn((
                            Sprite {
                                image,
                                color: source.color,
                                custom_size: Some(Vec2::splat(chunk_world_size(source.grid_size))),
                                ..default()
                            },
                            chunk_transform(chunk, source.grid_size),
                            RenderLayers::layer(chunks.view.render_layer()),
                        ))
                        .id();
                    chunks.sprites.insert(
                        chunk,
                        ChunkSprite {
                            entity,
                            image: own_image,
                            revision,
                        },
                    );
                }
            }
        }
    }
}

/// Draws `chunk` and returns the texture its sprite shows: the shared all-fogged one if
/// nothing in it is revealed, otherwise its own (`own`, made or redrawn here).
fn chunk_image(
    images: &mut Assets<Image>,
    fogged: &Handle<Image>,
    own: &mut Option<Handle<Image>>,
    fog: &FogOfWarData,
    chunk: IVec2,
) -> Handle<Image> {
    if !fog.chunk_has_revealed(chunk) {
        // Dropping the handle frees the texture
        *own = None;
        return fogged.clone();
    }
    let pixels = chunk_pixels(fog, chunk);
    if let Some(handle) = own.as_ref()
        && let Some(mut image) = images.get_mut(handle)
    {
        image.data = Some(pixels);
        return handle.clone();
    }
    let size = UVec2::splat(FOG_CHUNK_CELLS as u32);
    let handle = images.add(fog_image(size, pixels));
    *own = Some(handle.clone());
    handle
}

/// The chunks to draw for a view of the world rectangle from `min` to `max`, or None if
/// there are too many.
fn chunk_range(min: Vec2, max: Vec2, grid_size: f32) -> Option<(IVec2, IVec2)> {
    let to_cell = |p: Vec2| IVec2::from(crate::map::world_to_cell(p, grid_size));
    let min = cell_chunk((to_cell(min) - IVec2::splat(PADDING_CELLS)).into());
    let max = cell_chunk((to_cell(max) + IVec2::splat(PADDING_CELLS)).into());
    let size = max - min + IVec2::ONE;
    (size.x <= MAX_VIEW_CHUNKS && size.y <= MAX_VIEW_CHUNKS).then_some((min, max))
}

fn chunk_world_size(grid_size: f32) -> f32 {
    FOG_CHUNK_CELLS as f32 * grid_size
}

/// Where a chunk's sprite goes: centered on the chunk, at the fog layer's depth
fn chunk_transform(chunk: IVec2, grid_size: f32) -> Transform {
    let size = chunk_world_size(grid_size);
    let center = (chunk.as_vec2() + Vec2::splat(0.5)) * size;
    Transform::from_translation(center.extend(Layer::FogOfWar.z_base()))
}

/// RGBA texels for a chunk's cells: white where there's fog, clear where it's revealed.
/// The first row is the top (highest y) of the chunk.
fn chunk_pixels(fog: &FogOfWarData, chunk: IVec2) -> Vec<u8> {
    let first = chunk * FOG_CHUNK_CELLS;
    let mut pixels = Vec::with_capacity((FOG_CHUNK_CELLS * FOG_CHUNK_CELLS * 4) as usize);
    for y in (first.y..first.y + FOG_CHUNK_CELLS).rev() {
        for x in first.x..first.x + FOG_CHUNK_CELLS {
            let texel = if fog.is_cell_revealed((x, y)) {
                REVEALED
            } else {
                FOGGED
            };
            pixels.extend_from_slice(&texel);
        }
    }
    pixels
}

/// A texture of `size` cells, sampled without smoothing so each cell has a hard edge.
fn fog_image(size: UVec2, pixels: Vec<u8>) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = FOG_CHUNK_CELLS as usize;

    /// The texel for the cell `(x, y)` within its chunk
    fn texel(pixels: &[u8], x: usize, y: usize) -> &[u8] {
        let row = N - 1 - y;
        let start = (row * N + x) * 4;
        &pixels[start..start + 4]
    }

    #[test]
    fn test_chunk_pixels_rows_run_top_down() {
        let mut fog = FogOfWarData::default();
        // The chunk's bottom-left cell, and one in the chunk to its left
        fog.reveal_cell((64, 0));
        fog.reveal_cell((63, 0));

        let pixels = chunk_pixels(&fog, IVec2::new(1, 0));

        assert_eq!(pixels.len(), N * N * 4);
        assert_eq!(texel(&pixels, 0, 0), &REVEALED);
        assert_eq!(texel(&pixels, 1, 0), &FOGGED);
        assert_eq!(texel(&pixels, 0, 1), &FOGGED);
        // The very first texel is the top-left cell
        assert_eq!(&pixels[0..4], &FOGGED);
    }

    #[test]
    fn test_chunk_range_covers_the_view_with_padding() {
        // Cells 0..=1 wide, padded by two cells each way: from cell -2 (chunk -1) to cell 3
        let (min, max) = chunk_range(Vec2::ZERO, Vec2::new(139.0, 69.0), 70.0).unwrap();
        assert_eq!(min, IVec2::splat(-1));
        assert_eq!(max, IVec2::ZERO);
    }

    #[test]
    fn test_chunk_range_too_big_draws_nothing() {
        let huge = (MAX_VIEW_CHUNKS * FOG_CHUNK_CELLS) as f32 * 10.0;
        assert!(chunk_range(Vec2::ZERO, Vec2::splat(huge * 2.0), 10.0).is_none());
    }

    #[test]
    fn test_chunks_tile_the_plane() {
        let grid = 70.0;
        let size = chunk_world_size(grid);
        let left = chunk_transform(IVec2::new(-1, 0), grid).translation;
        let right = chunk_transform(IVec2::new(0, 0), grid).translation;
        // Chunk 0 spans cells 0..64, so it starts at world 0
        assert_eq!(right.x - size / 2.0, 0.0);
        assert_eq!(left.x + size / 2.0, 0.0);
    }

    fn overlay_app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_resource::<FogOverlays>();
        app
    }

    /// Runs `update_view` for the editor's chunks over the given chunk range.
    fn run_update(app: &mut App, fog: &FogOfWarData, range: (IVec2, IVec2), changed: bool) {
        let fog = fog.clone();
        app.world_mut()
            .run_system_once(
                move |mut commands: Commands,
                      mut overlays: ResMut<FogOverlays>,
                      mut sprites: Query<(&mut Sprite, &mut Transform)>,
                      mut images: ResMut<Assets<Image>>| {
                    let overlays = &mut *overlays;
                    let source = FogSource {
                        min: Vec2::ZERO,
                        max: Vec2::ZERO,
                        grid_size: 70.0,
                        fog: &fog,
                        color: Color::BLACK,
                        changed,
                    };
                    update_view(
                        &mut commands,
                        &mut overlays.views[0],
                        &overlays.fogged,
                        &mut sprites,
                        &mut images,
                        &source,
                        range,
                    );
                },
            )
            .unwrap();
    }

    fn sprite_image(app: &App, chunk: IVec2) -> Handle<Image> {
        let overlays = app.world().resource::<FogOverlays>();
        let entity = overlays.views[0].sprites[&chunk].entity;
        app.world().get::<Sprite>(entity).unwrap().image.clone()
    }

    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn test_only_chunks_with_reveals_get_their_own_texture() {
        let mut app = overlay_app();
        let mut fog = FogOfWarData::default();
        fog.reveal_cell((1, 1));
        run_update(&mut app, &fog, (IVec2::ZERO, IVec2::new(1, 0)), true);

        let fogged = app.world().resource::<FogOverlays>().fogged.clone();
        assert_ne!(sprite_image(&app, IVec2::ZERO), fogged);
        assert_eq!(sprite_image(&app, IVec2::new(1, 0)), fogged);

        // Covering the cell again puts the chunk back on the shared texture
        fog.fog_cell((1, 1));
        run_update(&mut app, &fog, (IVec2::ZERO, IVec2::new(1, 0)), true);
        assert_eq!(sprite_image(&app, IVec2::ZERO), fogged);
    }

    #[test]
    fn test_chunks_out_of_view_are_removed() {
        let mut app = overlay_app();
        let fog = FogOfWarData::default();
        run_update(&mut app, &fog, (IVec2::ZERO, IVec2::new(2, 2)), true);
        assert_eq!(
            app.world().resource::<FogOverlays>().views[0].sprites.len(),
            9
        );

        run_update(&mut app, &fog, (IVec2::new(2, 2), IVec2::new(3, 2)), false);
        let overlays = app.world().resource::<FogOverlays>();
        assert_eq!(overlays.views[0].sprites.len(), 2);
        assert!(overlays.views[0].sprites.contains_key(&IVec2::new(2, 2)));
        assert_eq!(
            app.world_mut().query::<&Sprite>().iter(app.world()).count(),
            2
        );
    }

    #[test]
    fn test_only_changed_chunks_are_redrawn() {
        let mut app = overlay_app();
        let mut fog = FogOfWarData::default();
        fog.reveal_cell((1, 1));
        fog.reveal_cell((65, 1));
        let range = (IVec2::ZERO, IVec2::new(1, 0));
        run_update(&mut app, &fog, range, true);
        let revision = |app: &App, chunk| {
            app.world().resource::<FogOverlays>().views[0].sprites[&chunk].revision
        };
        let untouched = revision(&app, IVec2::new(1, 0));

        fog.reveal_cell((2, 2));
        run_update(&mut app, &fog, range, true);
        assert_eq!(revision(&app, IVec2::ZERO), fog.chunk_revision(IVec2::ZERO));
        assert_eq!(revision(&app, IVec2::new(1, 0)), untouched);
    }
}
