//! The minimap: a small square in the HUD's top-right corner, under the frame-rate block
//! (`hud`), showing the scene from straight above the car with its heading up. A second 3D
//! camera draws it into an image of its own with an orthographic projection; a flat arrow
//! on a render layer only that camera sees marks the car. Every view (`views`) has a map of
//! its own: its camera, image, frame, compass, mode and pace, and its own marker and dots
//! (`views::map_layer`), sized for its span.
//!
//! It is redrawn `RATE` times a second, not every frame: in between the camera is
//! switched off, Bevy skips its culling, shadow cascades and drawing, and the image keeps
//! the last picture. It is paced by the game's (virtual) clock, so it holds still with the
//! notes and redraws on the same frames in every screenshot run.
//!
//! The player steps it through near (400 m across), wide (1200 m) and off (`MinimapMode`:
//! U, `keymap::Action::Minimap`, or the gamepad's D-pad right; for the session, not
//! saved). Not shown on the touch layer (its
//! corner buttons hold that corner), for the fixed cameras of `--shots look` and `--eye`
//! (no car to follow), and not built at all for the hole detector (`world::hole_check`),
//! whose pictures are scanned for flag colours.

use crate::camera::{CamState, MainCamera};
use crate::views::{Follows, HudCams, ViewId};
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::prelude::*;

pub struct MinimapPlugin;

impl Plugin for MinimapPlugin {
    fn build(&self, app: &mut App) {
        if crate::world::hole_check() > 0 {
            return;
        }
        // Every mesh spawned without layers of its own is on the world's layer and the
        // map's (`MAP_LAYER`), from its spawn; layers given in the same spawn (the
        // marker's) win.
        app.register_required_components_with::<Mesh3d, RenderLayers>(|| {
            RenderLayers::from_layers(&[0, MAP_LAYER])
        });
        app.add_systems(PreStartup, setup.after(crate::camera::spawn_views))
            .add_systems(
                Update,
                (mark_dots, follow).chain().in_set(crate::Stage::Camera),
            )
            .add_systems(
                PostUpdate,
                (light_map, follow_sky)
                    .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility)
                    .before(bevy::transform::TransformSystems::Propagate),
            );
    }
}

/// Ground shown from edge to edge [m], near: a village street and the next bend or two of
/// the coast road, 1 px about 2 m at the usual size; wide: the stretch of road ahead and
/// the hills about it, 1 px about 5.5 m (choices). Wide reaches past the loaded chunks at
/// its corners on `low` (500 m), where the far field shows.
pub const SPAN: f32 = 400.0;
pub const WIDE_SPAN: f32 = 1200.0;
/// Camera height above the car [m]. An orthographic view does not change with height,
/// and the distance-based detail ranges (`road_view::layer_range`) count from it, so it
/// is kept low; the view reaches `ABOVE` m above the camera too (an orthographic near
/// plane may lie behind it), so a hill higher than the camera is drawn whole.
const HEIGHT: f32 = 300.0;
const ABOVE: f32 = 1500.0;
/// Depth of view below the camera [m]: down to the sea from any road on the scenes.
const DEPTH: f32 = HEIGHT + 1500.0;
/// Redraws per second (choice: the car moves at most about 3 m between two at 200 km/h,
/// under 2 px).
pub const RATE: f64 = 20.0;
/// The square's side: this share of the HUD's height, within `MIN_SIDE..MAX_SIDE` UI px
/// (choice: about 220 px in a 900 px window, small enough to stay clear of the clock and the inclinometer
/// with the telemetry panel open).
const SHARE: f32 = 0.25;
const MIN_SIDE: f32 = 120.0;
const MAX_SIDE: f32 = 240.0;
/// The maps' render layer: a minimap camera sees this one and its view's own
/// (`views::map_layer`: the marker, the dots, the painted sky), not the world's layer 0.
/// Every mesh without layers of its own is put on both the world's and this one (a required
/// component of `Mesh3d`, `MinimapPlugin`), so the map shows what it showed; the sun that
/// casts shadows stays on layer 0 alone, so Bevy draws no shadow maps for the minimap
/// (`bevy_pbr`'s `prepare_lights` gives a view only the directional lights whose layers
/// meet its own), and the map is lit by a twin of it without shadows on this layer
/// (`MapSun`, `light_map`). Until December 2026 the minimap's camera had cascades of its
/// own, drawn on each of its 20 redraws a second; 300 m up, they ended 140 m below it,
/// so they shaded only ground more than 160 m above the car (hilltops on the wide map)
/// and nothing else. The map has no cast shadows now. Measured with `--bench` on the coast
/// road at `high`: `docs/design.md`, "Performance".
pub const MAP_LAYER: usize = 2;
/// The marker's length and width as shares of the span (about 20 x 14 px at the usual
/// size), and its height above the car [m]: over the trees and roofs around the car, so
/// nothing in its footprint covers it.
const MARK_LEN: f32 = 0.09;
const MARK_WIDTH: f32 = 0.065;
const MARK_UP: f32 = 150.0;

/// What the player wants a view's minimap to show (stepped in `input::gather_input`). On
/// the view's 3D camera.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MinimapMode {
    #[default]
    Near,
    Wide,
    Off,
}

impl MinimapMode {
    /// The next one: near, wide, off, and round.
    pub fn next(self) -> Self {
        match self {
            MinimapMode::Near => MinimapMode::Wide,
            MinimapMode::Wide => MinimapMode::Off,
            MinimapMode::Off => MinimapMode::Near,
        }
    }

    /// Ground shown from edge to edge [m]; `None`: off.
    pub fn span(self) -> Option<f32> {
        match self {
            MinimapMode::Near => Some(SPAN),
            MinimapMode::Wide => Some(WIDE_SPAN),
            MinimapMode::Off => None,
        }
    }
}

/// The minimap's sun: the shadow-casting sun's twin on `MAP_LAYER`, without shadows.
#[derive(Component)]
pub struct MapSun;

/// Keep the map's sun the shadow-casting sun's twin (direction, colour, strength), with no
/// shadows of its own; spawned with the first sun seen.
#[allow(clippy::type_complexity)]
fn light_map(
    mut commands: Commands,
    suns: Query<
        (&DirectionalLight, &Transform),
        (
            Without<MapSun>,
            Without<crate::world::SkyFill>,
            Without<RenderLayers>,
        ),
    >,
    mut twin: Query<(&mut DirectionalLight, &mut Transform), With<MapSun>>,
) {
    let Some((sun, t)) = suns.iter().next() else {
        return;
    };
    let want = DirectionalLight {
        shadow_maps_enabled: false,
        ..sun.clone()
    };
    match twin.single_mut() {
        Ok((mut l, mut tt)) => {
            if l.color != want.color || l.illuminance != want.illuminance || l.shadow_maps_enabled {
                *l = want;
            }
            if *tt != *t {
                *tt = *t;
            }
        }
        Err(_) => {
            commands.spawn((MapSun, want, *t, RenderLayers::layer(MAP_LAYER)));
        }
    }
}

/// The image a view's minimap camera draws into (shown by its HUD's `MinimapView`). On the
/// minimap camera.
#[derive(Component, Clone)]
pub struct MinimapImage(pub Handle<Image>);

/// A view's minimap camera, and when it last drew [s] (`None`: not since it was shown).
#[derive(Component, Default)]
struct MinimapCamera {
    last: Option<f64>,
}

/// The marker of a view's car on that view's map.
#[derive(Component)]
struct Marker;

/// A dot on the maps (`spawn_dot`): its place, with a disc for each view's map under it
/// (`mark_dots`).
#[derive(Component)]
struct Dot {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}
/// A dot's disc on one view's map, sized for its span.
#[derive(Component)]
struct DotMark;
/// A dot's width as a share of the map's (a choice: about 9 px at the usual size, seen
/// but smaller than the car's marker).
const DOT: f32 = 0.04;

/// The minimap's frame in the HUD: its side and whether it shows are set here.
#[derive(Component)]
pub struct MinimapFrame;

/// The image node inside the frame: the image follows its size in pixels.
#[derive(Component)]
pub struct MinimapView;

/// The compass: a needle on a disc in the minimap's bottom-right corner, red end to the north, white
/// end to the south, as on a map app (`follow` turns it each time the map is redrawn; the
/// HUD spawns it in the frame with `needle_image`).
#[derive(Component)]
pub struct MinimapCompass;

/// The compass's disc across [px].
pub const COMPASS_SIZE: f32 = 30.0;

/// The needle's picture: a narrow diamond, its upper half red and its lower half white,
/// on a clear ground, `N` pixels square, its edges smoothed (4 x 4 samples a pixel). It
/// points up; the HUD turns it.
pub fn needle_image() -> Image {
    const N: usize = 64;
    const SUB: usize = 4;
    // The diamond's half-width and half-height over the picture's half-side.
    let (hw, hh) = (0.30_f32, 0.86_f32);
    let mut data = vec![0u8; N * N * 4];
    for py in 0..N {
        for px in 0..N {
            let (mut red, mut white) = (0u32, 0u32);
            for sy in 0..SUB {
                for sx in 0..SUB {
                    // (x right, y up, both -1..1)
                    let x = ((px * SUB + sx) as f32 + 0.5) / (N * SUB) as f32 * 2.0 - 1.0;
                    let y = 1.0 - ((py * SUB + sy) as f32 + 0.5) / (N * SUB) as f32 * 2.0;
                    if x.abs() / hw + y.abs() / hh <= 1.0 {
                        if y >= 0.0 {
                            red += 1;
                        } else {
                            white += 1;
                        }
                    }
                }
            }
            let n = (SUB * SUB) as f32;
            let (r, w) = (red as f32 / n, white as f32 / n);
            let a = r + w;
            let i = (py * N + px) * 4;
            if a > 0.0 {
                // (straight colour, the coverage as alpha)
                let mix = |red_c: f32, white_c: f32| ((red_c * r + white_c * w) / a * 255.0).round() as u8;
                data[i] = mix(0.86, 0.95);
                data[i + 1] = mix(0.12, 0.95);
                data[i + 2] = mix(0.10, 0.95);
                data[i + 3] = (a * 255.0).round() as u8;
            }
        }
    }
    Image::new(
        bevy::render::render_resource::Extent3d {
            width: N as u32,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        data,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    )
}

/// The needle's turn on the map [deg, clockwise on screen] for north at `north` (right,
/// up): 0 with north up.
pub fn needle_deg(north: Vec2) -> f32 {
    north.x.atan2(north.y).to_degrees()
}

/// Where north lies on the heading-up map for a car heading along `flat` (horizontal,
/// unit; the world's x east, z south): (right, up) on the map, unit. The map's up is
/// the heading and its right the car's right, so north is up when heading north and on
/// the left when heading east.
pub fn north_on_map(flat: Vec3) -> Vec2 {
    // The map's right in the world is the heading turned a quarter clockwise seen from
    // above, (-z, x); north is -z.
    Vec2::new(-flat.x, -flat.z).normalize_or(Vec2::Y)
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    views: Query<&ViewId, With<MainCamera>>,
) {
    let marker = (
        meshes.add(marker_mesh()),
        materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            ..default()
        }),
    );
    for id in &views {
        spawn_map(&mut commands, *id, &mut images, &marker);
    }
}

/// A view's minimap: its camera with its image, and its car's marker.
fn spawn_map(
    commands: &mut Commands,
    id: ViewId,
    images: &mut Assets<Image>,
    marker: &(Handle<Mesh>, Handle<StandardMaterial>),
) {
    let image = images.add(Image::new_target_texture(
        256,
        256,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    commands.spawn((
        MinimapCamera::default(),
        id,
        MinimapImage(image.clone()),
        Camera3d::default(),
        Camera {
            // (before the 3D view, -1, and the HUD, 0, which shows the image)
            order: -2,
            is_active: false,
            ..default()
        },
        RenderTarget::Image(image.into()),
        Projection::Orthographic(OrthographicProjection {
            near: -ABOVE,
            far: DEPTH,
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: SPAN,
            },
            ..OrthographicProjection::default_3d()
        }),
        // (Its own target, so its own MSAA: 4x costs little at this size, and the roads'
        // edges would crawl as the map turns without it.)
        Msaa::Sample4,
        RenderLayers::from_layers(&[MAP_LAYER, crate::views::map_layer(id)]),
        Transform::from_xyz(0.0, HEIGHT, 0.0).looking_at(Vec3::ZERO, Vec3::X),
    ));
    commands.spawn((
        Marker,
        id,
        Mesh3d(marker.0.clone()),
        MeshMaterial3d(marker.1.clone()),
        Transform::default(),
        RenderLayers::layer(crate::views::map_layer(id)),
        bevy::light::NotShadowCaster,
        bevy::light::NotShadowReceiver,
    ));
}

/// Each minimap camera's exposure and ambient light under the real sky (`real_sky_light`),
/// on and off with it (`sky::enabled`: `low` draws the painted sky).
fn follow_sky(
    mut commands: Commands,
    mut last: Local<Option<bool>>,
    cams: Query<Entity, With<MinimapCamera>>,
) {
    let real = crate::sky::enabled();
    if *last == Some(real) {
        return;
    }
    for cam in &cams {
        *last = Some(real);
        if real {
            commands.entity(cam).insert(real_sky_light());
        } else {
            commands
                .entity(cam)
                .remove::<(bevy::camera::Exposure, bevy::light::AmbientLight)>();
        }
    }
}

fn real_sky_light() -> (bevy::camera::Exposure, bevy::light::AmbientLight) {
    // Under the real sky (`sky.rs`) the sun is the 130 000 lux above the air, the
    // atmosphere (not on this camera) dims it, and there is no ambient light: a map
    // drawn in it was white at noon and black at dusk. It keeps the painted midday's
    // look instead: the exposure and the ambient light scaled by the same ratio as the
    // sun (Bevy's default EV100 9.7, plus log2 of 130 000 / 9000, 3.85 stops). The sun's
    // direction still follows the clock; with it below the horizon only the ambient
    // light is left, the shaded side's brightness.
    let k = bevy::light::light_consts::lux::RAW_SUNLIGHT / crate::world::PAINTED_SUN_LUX;
    (
        bevy::camera::Exposure {
            ev100: bevy::camera::Exposure::EV100_BLENDER + k.log2(),
        },
        bevy::light::AmbientLight {
            color: crate::world::AMBIENT_COLOUR,
            brightness: crate::world::PAINTED_AMBIENT * k,
            ..default()
        },
    )
}

/// A dot on every view's minimap at `at` (world), in `colour` (sRGB): a flat disc only a
/// minimap's camera sees, a dark rim under it, `DOT` of the map's width across at any
/// span (`mark_dots` gives each map its own disc, `follow` sizes it). A world entity: gone
/// with the scene; its entity is returned (a road scene's dot is made `origin::Rebased`).
pub fn spawn_dot(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    at: Vec3,
    colour: [f32; 3],
) -> Entity {
    let mut b = crate::meshes::MeshBuilder::new();
    let below = Some(Vec3::new(0.0, -10.0, 0.0));
    let mut disc = |r: f32, y: f32, c: [f32; 4]| {
        b.colour = c;
        let n = 16;
        for k in 0..n {
            let p = |k: usize| {
                let a = k as f32 / n as f32 * std::f32::consts::TAU;
                Vec3::new(r * a.cos(), y, r * a.sin())
            };
            b.tri(Vec3::new(0.0, y, 0.0), p(k + 1), p(k), below);
        }
    };
    let r = 0.5 * DOT * SPAN;
    disc(1.4 * r, 0.0, [0.05, 0.06, 0.10, 1.0]);
    disc(r, 0.5, [colour[0], colour[1], colour[2], 1.0]);
    commands
        .spawn((
            crate::world::WorldEntity,
            Dot {
                mesh: meshes.add(b.build()),
                material: materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    unlit: true,
                    fog_enabled: false,
                    cull_mode: None,
                    ..default()
                }),
            },
            // (Under the car's marker, over everything on the ground.)
            Transform::from_translation(Vec3::new(at.x, at.y + 0.5 * MARK_UP, at.z)),
            Visibility::default(),
        ))
        .id()
}

/// Give a new dot its disc on each view's map: the maps' spans differ, so one disc could
/// keep its size on one of them only.
fn mark_dots(
    mut commands: Commands,
    dots: Query<(Entity, &Dot), Added<Dot>>,
    maps: Query<&ViewId, With<MinimapCamera>>,
) {
    for (e, dot) in &dots {
        commands.entity(e).with_children(|d| {
            for id in &maps {
                d.spawn((
                    DotMark,
                    *id,
                    Mesh3d(dot.mesh.clone()),
                    MeshMaterial3d(dot.material.clone()),
                    Transform::default(),
                    RenderLayers::layer(crate::views::map_layer(*id)),
                    bevy::light::NotShadowCaster,
                    bevy::light::NotShadowReceiver,
                ));
            }
        });
    }
}

/// The car marker: an arrowhead pointing along +X (the car's forward), flat in the
/// horizontal plane, a dark outline under a bright fill.
fn marker_mesh() -> Mesh {
    let mut b = crate::meshes::MeshBuilder::new();
    let below = Some(Vec3::new(0.0, -10.0, 0.0));
    let mut arrow = |k: f32, y: f32, colour: [f32; 4]| {
        let (l, w) = (MARK_LEN * SPAN * k, MARK_WIDTH * SPAN * k);
        let tip = Vec3::new(0.5 * l, y, 0.0);
        let notch = Vec3::new(-0.2 * l, y, 0.0);
        let (bl, br) = (
            Vec3::new(-0.5 * l, y, -0.5 * w),
            Vec3::new(-0.5 * l, y, 0.5 * w),
        );
        b.colour = colour;
        b.tri(tip, bl, notch, below);
        b.tri(tip, notch, br, below);
    };
    arrow(1.35, 0.0, [0.05, 0.06, 0.10, 1.0]);
    arrow(1.0, 1.0, [1.0, 0.85, 0.3, 1.0]);
    b.build()
}

/// The square's side [UI px] for a HUD `hud_h` UI px high.
pub fn side(hud_h: f32) -> f32 {
    (hud_h * SHARE).clamp(MIN_SIDE, MAX_SIDE)
}

/// Whether a redraw is due at `now` [s] after the last one at `last`.
pub fn due(last: Option<f64>, now: f64) -> bool {
    // (A thousandth of the period early: frame times jitter about a 1/RATE multiple.)
    last.is_none_or(|t| now - t >= (1.0 - 1e-3) / RATE || now < t)
}

/// The camera and the marker over the car `car` (render space), heading up, for a map
/// `span` m across (the marker scaled with it, so it keeps its size on screen).
pub fn placed(car: &Transform, span: f32) -> (Transform, Transform) {
    let fwd = car.rotation * Vec3::X;
    let flat = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or(Vec3::X);
    let p = car.translation;
    let cam = Transform::from_translation(p + Vec3::Y * HEIGHT).looking_at(p, flat);
    let mark = Transform::from_translation(p + Vec3::Y * MARK_UP)
        .with_rotation(Quat::from_rotation_y((-flat.z).atan2(flat.x)))
        .with_scale(Vec3::splat(span / SPAN));
    (cam, mark)
}

/// Every view's map: shown or not, its size, its camera and its car's marker placed when a
/// redraw is due.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn follow(
    time: Res<Time>,
    sim: Res<crate::SimRes>,
    rewind: Res<crate::telemetry::Rewind>,
    views: Query<(&ViewId, &Follows, &CamState, &MinimapMode), With<MainCamera>>,
    touch: Option<Res<crate::touch_view::TouchMode>>,
    ui_scale: Res<UiScale>,
    mut images: ResMut<Assets<Image>>,
    huds: HudCams,
    mut cams: Query<
        (
            &ViewId,
            &mut MinimapCamera,
            &MinimapImage,
            &mut Camera,
            &mut Transform,
            &mut Projection,
        ),
        (
            Without<Marker>,
            Without<DotMark>,
            Without<crate::camera::HudCamera>,
        ),
    >,
    mut marks: ParamSet<(
        Query<(&ViewId, &mut Transform), With<Marker>>,
        Query<(&ViewId, &mut Transform), With<DotMark>>,
    )>,
    // (The frames and the compasses' needles.)
    mut nodes: ParamSet<(
        Query<(&ViewId, &mut Node), With<MinimapFrame>>,
        Query<(&ViewId, &mut UiTransform), With<MinimapCompass>>,
    )>,
    pictures: Query<(&ViewId, &ComputedNode), With<MinimapView>>,
) {
    let on_touch = touch.is_some_and(|t| t.enabled);
    for (id, mut map, image, mut camera, mut ct, mut proj) in &mut cams {
        let Some((_, follows, cam_state, mode)) = views.iter().find(|v| v.0 == id) else {
            continue;
        };
        let span = mode
            .span()
            .filter(|_| !on_touch && cam_state.fixed.is_none() && cam_state.car_eye.is_none());
        // The frame: shown or not, its side from the HUD's height (assigned only on a
        // change, so a HUD at rest is not laid out again).
        let hud_h = crate::views::hud_camera(&huds, *id)
            .and_then(|c| c.logical_viewport_size())
            .map_or(900.0, |s| s.y / ui_scale.0.max(1e-3));
        let s = px(side(hud_h));
        let display = if span.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        for (_, mut n) in nodes.p0().iter_mut().filter(|n| n.0 == id) {
            if (n.display, n.width, n.height) != (display, s, s) {
                (n.display, n.width, n.height) = (display, s, s);
            }
        }
        let Some(span) = span else {
            if camera.is_active {
                camera.is_active = false;
            }
            map.last = None;
            continue;
        };
        // The image at the node's size in pixels (sharp at any window scale).
        let mut resized = false;
        if let Some((_, node)) = pictures.iter().find(|n| n.0 == id) {
            let want = node.size().round().as_uvec2();
            if want.min_element() >= 16 && images.get(&image.0).is_some_and(|i| i.size() != want) {
                if let Some(mut i) = images.get_mut(&image.0) {
                    i.resize(bevy::render::render_resource::Extent3d {
                        width: want.x,
                        height: want.y,
                        depth_or_array_layers: 1,
                    });
                    resized = true;
                }
            }
        }
        // A new span: set at once and drawn now (not up to a period late).
        let mut zoomed = false;
        if let Projection::Orthographic(o) = &mut *proj {
            let now_h = match o.scaling_mode {
                ScalingMode::FixedVertical { viewport_height } => Some(viewport_height),
                _ => None,
            };
            if now_h != Some(span) {
                o.scaling_mode = ScalingMode::FixedVertical {
                    viewport_height: span,
                };
                zoomed = true;
            }
        }
        let now = time.elapsed_secs_f64();
        if !(due(map.last, now) || resized || zoomed) {
            if camera.is_active {
                camera.is_active = false;
            }
            continue;
        }
        map.last = Some(now);
        let (car, _) = crate::camera::shown_car(&sim.0, &rewind, follows.car);
        let (c, m) = placed(&car, span);
        *ct = c;
        // The compass: the needle turned to north as the picture now drawn shows it.
        let fwd = car.rotation * Vec3::X;
        let flat = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or(Vec3::X);
        let turn = Rot2::degrees(needle_deg(north_on_map(flat)));
        for (_, mut t) in nodes.p1().iter_mut().filter(|n| n.0 == id) {
            if t.rotation != turn {
                t.rotation = turn;
            }
        }
        for (_, mut t) in marks.p0().iter_mut().filter(|n| n.0 == id) {
            *t = m;
        }
        // (The dots keep their size on screen, as the marker does.)
        for (_, mut t) in marks.p1().iter_mut().filter(|n| n.0 == id) {
            let s = Vec3::splat(span / SPAN);
            if t.scale != s {
                t.scale = s;
            }
        }
        camera.is_active = true;
        // (The camera's target size is recomputed only when the camera changes; switching it
        // on marks it changed.)
        if resized {
            camera.set_changed();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn north_on_the_heading_up_map() {
        // (world: x east, z south; the map: x right, y up)
        let near = |a: Vec2, b: Vec2| (a - b).length() < 1e-5;
        assert!(near(north_on_map(Vec3::NEG_Z), Vec2::Y), "heading north: north is up");
        assert!(near(north_on_map(Vec3::X), Vec2::NEG_X), "heading east: north is left");
        assert!(near(north_on_map(Vec3::Z), Vec2::NEG_Y), "heading south: north is down");
        assert!(near(north_on_map(Vec3::NEG_X), Vec2::X), "heading west: north is right");
    }

    #[test]
    fn the_needle_turns_clockwise_to_north() {
        assert!((needle_deg(Vec2::Y)).abs() < 1e-4);
        assert!((needle_deg(Vec2::X) - 90.0).abs() < 1e-4, "north to the right: a quarter turn clockwise");
        assert!((needle_deg(Vec2::NEG_X) + 90.0).abs() < 1e-4);
    }

    #[test]
    fn the_needle_is_red_up_white_down() {
        let img = needle_image();
        let d = img.data.as_ref().unwrap();
        let px = |x: usize, y: usize| &d[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        let (top, bottom, side) = (px(32, 12), px(32, 52), px(2, 32));
        assert!(top[0] > 200 && top[1] < 60 && top[3] == 255, "red tip {top:?}");
        assert!(bottom[0] > 200 && bottom[1] > 200 && bottom[3] == 255, "white tail {bottom:?}");
        assert_eq!(side[3], 0, "clear beside it");
    }

    use super::*;

    #[test]
    fn side_follows_the_hud_within_bounds() {
        assert_eq!(side(900.0), 225.0);
        assert_eq!(side(300.0), MIN_SIDE);
        assert_eq!(side(2000.0), MAX_SIDE);
    }

    #[test]
    fn redraws_at_the_rate() {
        // 60 frames a second for 10 s: one redraw in three frames, `RATE` a second.
        let mut last = None;
        let mut n = 0;
        for f in 0..600 {
            let now = f as f64 / 60.0;
            if due(last, now) {
                last = Some(now);
                n += 1;
            }
        }
        assert_eq!(n, 200);
        // A clock that went back (a new run of the virtual clock) redraws at once.
        assert!(due(Some(5.0), 1.0));
        assert!(due(None, 0.0));
    }

    #[test]
    fn heading_up_and_marker_along_the_car() {
        for deg in [0.0f32, 37.0, 90.0, 180.0, -120.0] {
            let yaw = deg.to_radians();
            let car = Transform::from_xyz(10.0, 5.0, -3.0)
                .with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_z(0.1));
            let fwd = Quat::from_rotation_y(yaw) * Vec3::X;
            let (cam, mark) = placed(&car, SPAN);
            // Straight above the car, looking down, the car's heading up the picture.
            assert!((cam.translation - (car.translation + Vec3::Y * HEIGHT)).length() < 1e-3);
            assert!((cam.forward().as_vec3() - Vec3::NEG_Y).length() < 1e-5);
            assert!((cam.up().as_vec3() - fwd).length() < 1e-4, "{deg}");
            // The car's right is the picture's right (not mirrored).
            let right = Quat::from_rotation_y(yaw) * Vec3::Z;
            assert!((cam.right().as_vec3() - right).length() < 1e-4, "{deg}");
            // The marker points along the heading, flat.
            assert!((mark.rotation * Vec3::X - fwd).length() < 1e-4, "{deg}");
            assert!((mark.translation.y - (car.translation.y + MARK_UP)).abs() < 1e-3);
        }
    }

    #[test]
    fn modes_step_round_and_the_marker_keeps_its_size() {
        let m = MinimapMode::default();
        assert_eq!(m, MinimapMode::Near);
        assert_eq!(m.next(), MinimapMode::Wide);
        assert_eq!(m.next().next(), MinimapMode::Off);
        assert_eq!(m.next().next().next(), MinimapMode::Near);
        assert_eq!(MinimapMode::Near.span(), Some(SPAN));
        assert_eq!(MinimapMode::Wide.span(), Some(WIDE_SPAN));
        assert_eq!(MinimapMode::Off.span(), None);
        // The marker grows with the span by as much as the map shrinks.
        let car = Transform::from_xyz(1.0, 2.0, 3.0);
        let (_, near) = placed(&car, SPAN);
        let (_, wide) = placed(&car, WIDE_SPAN);
        assert_eq!(near.scale, Vec3::ONE);
        assert!((wide.scale.x * SPAN / WIDE_SPAN - 1.0).abs() < 1e-6);
    }

    #[test]
    fn marker_faces_the_camera() {
        // Flat, facing up (the camera looks down; one-sided triangles would vanish).
        let m = marker_mesh();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(n)) =
            m.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("no normals");
        };
        assert!(!n.is_empty() && n.iter().all(|v| v[1] > 0.999));
    }

    /// Two views' maps at different spans: each has its own marker and its own disc of a
    /// dot, on its own layer, sized for its own span.
    #[test]
    fn each_map_has_its_own_marks_at_its_own_span() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        w.init_resource::<Assets<Image>>();
        w.init_resource::<Assets<Mesh>>();
        w.init_resource::<Assets<StandardMaterial>>();
        w.insert_resource(Time::<()>::default());
        w.insert_resource(UiScale(1.0));
        w.insert_resource(crate::SimRes(crate::sim::Sim::new()));
        w.insert_resource(crate::telemetry::Rewind::default());
        let modes = [MinimapMode::Near, MinimapMode::Wide];
        for (k, m) in modes.into_iter().enumerate() {
            w.spawn((MainCamera, ViewId(k), m));
        }
        w.run_system_once(setup).unwrap();
        w.run_system_once(
            |mut c: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut mats: ResMut<Assets<StandardMaterial>>| {
                spawn_dot(&mut c, &mut meshes, &mut mats, Vec3::X, [1.0, 1.0, 1.0]);
            },
        )
        .unwrap();
        w.run_system_once(mark_dots).unwrap();
        w.run_system_once(follow).unwrap();
        let mut dots = w.query_filtered::<(&ViewId, &Transform, &RenderLayers), With<DotMark>>();
        let mut marks = w.query_filtered::<(&ViewId, &Transform, &RenderLayers), With<Marker>>();
        let mut maps = w.query_filtered::<(&ViewId, &RenderLayers), With<MinimapCamera>>();
        assert_eq!(dots.iter(&w).count(), 2);
        assert_eq!(marks.iter(&w).count(), 2);
        let maps: Vec<(ViewId, RenderLayers)> =
            maps.iter(&w).map(|(v, l)| (*v, l.clone())).collect();
        for (v, t, layers) in dots.iter(&w).chain(marks.iter(&w)) {
            let span = modes[v.0].span().unwrap();
            assert!(
                (t.scale.x - span / SPAN).abs() < 1e-6,
                "{v:?}: {}",
                t.scale.x
            );
            for (of, sees) in &maps {
                assert_eq!(layers.intersects(sees), of == v, "{v:?} on {of:?}'s map");
            }
        }
    }
}
