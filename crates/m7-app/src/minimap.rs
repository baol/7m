//! The minimap: each player's view (`views`) from straight above their car, its heading up,
//! in flat light, in a small picture in their HUD (`hud`, which lays the car's arrow over
//! it, `instruments` the compass, `start_arrow` the starts' dots). U or the D-pad's right
//! steps it for the session: near, wide, off. It is off on the touch layer, whose buttons
//! hold its corner, and for cameras that do not go with the car, and is not built for the
//! hole detector.

use crate::camera::{shown_car, MainCamera};
use crate::views::{spawn_view, Follows, Light, Picture, Place, Profile, ViewId, Views};
use bevy::camera::visibility::RenderLayers;
use bevy::camera::ScalingMode;
use bevy::prelude::*;

/// The ground shown from edge to edge [m] (choices): near, the next bend or two of the
/// coast road; wide, the road ahead and the hills about it; off.
const SPANS: [Option<f32>; 3] = [Some(400.0), Some(1200.0), None];
/// The view's height over the car [m]: low, since the distances to which details are drawn
/// count from it. It draws 1500 m above itself too, so that a higher hill is whole, and as
/// far below the car, down to the sea from any road.
const HEIGHT: f32 = 300.0;
const REACH: f32 = 1500.0;
/// Redrawn 20 times a second (a choice: the car moves under 2 px between two at 200 km/h).
const PROFILE: Profile = Profile {
    light: Light::Flat,
    place: Place::Picture { rate: Some(20.0) },
};

/// What a player's minimap shows: a place in `SPANS`.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct MinimapMode(usize);

impl MinimapMode {
    /// On to the next: near, wide, off, and round.
    pub fn step(&mut self) {
        self.0 = (self.0 + 1) % SPANS.len();
    }
}

pub struct MinimapPlugin;

impl Plugin for MinimapPlugin {
    fn build(&self, app: &mut App) {
        if crate::world::hole_check() == 0 {
            app.add_systems(
                PreStartup,
                (spawn.after(crate::camera::spawn_views), spawn_markers).chain(),
            )
            .add_systems(
                Update,
                look.in_set(crate::Stage::Camera)
                    .before(crate::views::draw_pictures),
            )
            .add_systems(
                Update,
                (mark_dots, mark)
                    .chain()
                    .in_set(crate::Stage::Camera)
                    .after(crate::views::draw_pictures),
            );
        }
    }
}

fn spawn(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    players: Query<(&ViewId, &Follows), With<MainCamera>>,
) {
    for (id, follows) in &players {
        let (_, mut map) = spawn_view(&mut commands, &mut images, (*id, *follows), PROFILE);
        map.insert(MinimapMode::default());
    }
}

/// Every map looks down on its car, at its mode's span.
fn look(
    (sim, rewind): (Res<crate::SimRes>, Res<crate::telemetry::Rewind>),
    touch: Option<Res<crate::touch_view::TouchMode>>,
    players: Views,
    mut maps: Query<(&ViewId, &Follows, &MinimapMode, &mut Picture)>,
) {
    let touch = touch.is_some_and(|t| t.enabled);
    for (id, follows, mode, mut map) in &mut maps {
        let span = SPANS[mode.0].filter(|_| !touch && players.with_car(*id));
        map.show = span.map(|span| {
            let (car, _) = shown_car(&sim.0, &rewind, follows.car);
            (above(&car), lens(span))
        });
    }
}

/// Straight above the car `car`, its heading up.
fn above(car: &Transform) -> Transform {
    let heading = (car.rotation * Vec3::X).with_y(0.0).normalize_or(Vec3::X);
    Transform::from_translation(car.translation + Vec3::Y * HEIGHT)
        .looking_at(car.translation, heading)
}

fn lens(span: f32) -> Projection {
    Projection::Orthographic(OrthographicProjection {
        near: -REACH,
        far: HEIGHT + REACH,
        scaling_mode: ScalingMode::FixedVertical {
            viewport_height: span,
        },
        ..OrthographicProjection::default_3d()
    })
}

/// The span the marks' meshes are sized for [m]: the near one.
const NEAR: f32 = 400.0;
/// The marker's length and width as shares of the span (about 20 x 14 px at the usual
/// size), and its height above the car [m]: over the trees and roofs around the car, so
/// nothing in its footprint covers it.
const MARK_LEN: f32 = 0.09;
const MARK_WIDTH: f32 = 0.065;
const MARK_UP: f32 = 150.0;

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
                let mix = |red_c: f32, white_c: f32| {
                    ((red_c * r + white_c * w) / a * 255.0).round() as u8
                };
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

/// A dot on every view's minimap at `at` (world), in `colour` (sRGB): a flat disc only a
/// minimap's camera sees, a dark rim under it, `DOT` of the map's width across at any
/// span (`mark_dots` gives each map its own disc, `mark` sizes it). A world entity: gone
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
    let r = 0.5 * DOT * NEAR;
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
    maps: Query<&ViewId, With<MinimapMode>>,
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
                    RenderLayers::layer(crate::views::picture_layer(*id)),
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
        let (l, w) = (MARK_LEN * NEAR * k, MARK_WIDTH * NEAR * k);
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

/// Mark the maps drawn on this frame: the car's marker over the car, it and the dots sized
/// for the map's span, the compass's needle turned to north.
#[allow(clippy::type_complexity)]
fn mark(
    (sim, rewind): (Res<crate::SimRes>, Res<crate::telemetry::Rewind>),
    maps: Query<(&ViewId, &Follows, &MinimapMode, &Picture)>,
    mut marks: Query<(&ViewId, &mut Transform, Has<Marker>), Or<(With<Marker>, With<DotMark>)>>,
    mut needles: Query<(&ViewId, &mut UiTransform), With<MinimapCompass>>,
) {
    for (id, follows, mode, map) in &maps {
        let (Some(drawn), Some(span)) = (map.drawn(), SPANS[mode.0]) else {
            continue;
        };
        for (_, mut t) in needles.iter_mut().filter(|n| n.0 == id) {
            t.rotation = Rot2::degrees(drawn.turn(Vec3::NEG_Z));
        }
        let (car, _) = shown_car(&sim.0, &rewind, follows.car);
        for (_, mut t, marker) in marks.iter_mut().filter(|m| m.0 == id) {
            if marker {
                let fwd = car.rotation * Vec3::X;
                *t = Transform::from_translation(car.translation + Vec3::Y * MARK_UP)
                    .with_rotation(Quat::from_rotation_y((-fwd.z).atan2(fwd.x)));
            }
            t.scale = Vec3::splat(span / NEAR);
        }
    }
}

/// Every map's marker of its car.
fn spawn_markers(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    maps: Query<&ViewId, With<MinimapMode>>,
) {
    for id in &maps {
        commands.spawn((
            Marker,
            *id,
            Mesh3d(meshes.add(marker_mesh())),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::WHITE,
                unlit: true,
                fog_enabled: false,
                cull_mode: None,
                ..default()
            })),
            Transform::default(),
            RenderLayers::layer(crate::views::picture_layer(*id)),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Straight above the car, its heading up the picture and its right to the right.
    #[test]
    fn the_map_is_heading_up_over_the_car() {
        for deg in [0.0f32, 37.0, 90.0, 180.0, -120.0] {
            let yaw = Quat::from_rotation_y(deg.to_radians());
            let car = Transform::from_xyz(10.0, 5.0, -3.0)
                .with_rotation(yaw * Quat::from_rotation_z(0.1));
            let at = above(&car);
            assert!((at.translation - (car.translation + Vec3::Y * HEIGHT)).length() < 1e-3);
            assert!((at.forward().as_vec3() - Vec3::NEG_Y).length() < 1e-5);
            assert!((at.up().as_vec3() - yaw * Vec3::X).length() < 1e-4, "{deg}");
            assert!(
                (at.right().as_vec3() - yaw * Vec3::Z).length() < 1e-4,
                "{deg}"
            );
        }
    }

    /// Every player's map looks from above their car at its own mode's span, and the third
    /// step is off.
    #[test]
    fn every_player_has_a_map_with_a_mode_of_its_own() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        w.init_resource::<Assets<Image>>();
        w.insert_resource(crate::SimRes(crate::sim::Sim::new()));
        w.insert_resource(crate::telemetry::Rewind::default());
        let n = crate::views::MAX;
        for k in 0..n {
            w.spawn((MainCamera, ViewId(k)));
        }
        w.run_system_once(spawn).unwrap();
        for (v, mut m) in w.query::<(&ViewId, &mut MinimapMode)>().iter_mut(&mut w) {
            (0..v.0).for_each(|_| m.step());
        }
        w.run_system_once(look).unwrap();
        let mut maps = w.query::<(&ViewId, &Picture)>();
        assert_eq!(maps.iter(&w).count(), n);
        for (v, map) in maps.iter(&w) {
            let across = map.show.as_ref().map(|(_, lens)| match lens {
                Projection::Orthographic(OrthographicProjection {
                    scaling_mode: ScalingMode::FixedVertical { viewport_height },
                    ..
                }) => *viewport_height,
                other => panic!("{other:?}"),
            });
            assert_eq!(across, [Some(400.0), Some(1200.0), None][v.0 % 3], "{v:?}");
        }
        // Not with a camera that stands still, nor on the touch layer.
        for mut cam in w.query::<&mut crate::camera::CamState>().iter_mut(&mut w) {
            cam.car_eye = Some((Vec3::ZERO, Vec3::X, 60.0));
        }
        w.run_system_once(look).unwrap();
        assert!(maps.iter(&w).all(|(_, map)| map.show.is_none()));
    }

    #[test]
    fn the_needle_is_red_up_white_down() {
        let img = needle_image();
        let d = img.data.as_ref().unwrap();
        let px = |x: usize, y: usize| &d[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        let (top, bottom, side) = (px(32, 12), px(32, 52), px(2, 32));
        assert!(
            top[0] > 200 && top[1] < 60 && top[3] == 255,
            "red tip {top:?}"
        );
        assert!(
            bottom[0] > 200 && bottom[1] > 200 && bottom[3] == 255,
            "white tail {bottom:?}"
        );
        assert_eq!(side[3], 0, "clear beside it");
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

    /// Each map has its own marker and its own disc of a dot, on a layer no other map
    /// sees, sized for its own span; north is to the left of a car that starts east.
    #[test]
    fn each_map_has_its_own_marks_at_its_own_span() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        w.init_resource::<Assets<Image>>();
        w.init_resource::<Assets<Mesh>>();
        w.init_resource::<Assets<StandardMaterial>>();
        w.insert_resource(Time::<()>::default());
        w.insert_resource(crate::SimRes(crate::sim::Sim::new()));
        w.insert_resource(crate::telemetry::Rewind::default());
        for k in 0..2 {
            w.spawn((MainCamera, ViewId(k)));
            w.spawn((MinimapCompass, ViewId(k), UiTransform::default()));
        }
        w.run_system_once(spawn).unwrap();
        w.run_system_once(spawn_markers).unwrap();
        for (v, mut m) in w.query::<(&ViewId, &mut MinimapMode)>().iter_mut(&mut w) {
            m.0 = v.0;
        }
        w.run_system_once(
            |mut c: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut mats: ResMut<Assets<StandardMaterial>>| {
                spawn_dot(&mut c, &mut meshes, &mut mats, Vec3::X, [1.0, 1.0, 1.0]);
            },
        )
        .unwrap();
        w.run_system_once(mark_dots).unwrap();
        w.run_system_once(look).unwrap();
        w.run_system_once(crate::views::draw_pictures).unwrap();
        w.run_system_once(mark).unwrap();
        let mut maps = w.query_filtered::<(&ViewId, &RenderLayers), With<MinimapMode>>();
        let maps: Vec<(ViewId, RenderLayers)> =
            maps.iter(&w).map(|(v, l)| (*v, l.clone())).collect();
        let mut marks = w.query_filtered::<(&ViewId, &Transform, &RenderLayers), With<Mesh3d>>();
        assert_eq!(marks.iter(&w).count(), 4);
        for (v, t, layers) in marks.iter(&w) {
            assert_eq!(t.scale.x, SPANS[v.0].unwrap() / NEAR, "{v:?}");
            for (of, sees) in &maps {
                assert_eq!(layers.intersects(sees), of == v, "{v:?} on {of:?}'s map");
            }
        }
        for (_, t) in w.query::<(&MinimapCompass, &UiTransform)>().iter(&w) {
            let (car, _) = shown_car(
                &w.resource::<crate::SimRes>().0,
                w.resource::<crate::telemetry::Rewind>(),
                0,
            );
            // (world: x east, north -z; the map's up is the heading, its right the car's)
            let (up, right) = (car.rotation * Vec3::X, car.rotation * Vec3::Z);
            let want = Rot2::radians((-right.z).atan2(-up.z));
            assert!(t.rotation.angle_to(want).abs() < 1e-3);
        }
    }
}
