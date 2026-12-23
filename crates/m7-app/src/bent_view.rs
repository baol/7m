//! The guard rails as the world has them: every face of the world that bends (a rail's
//! beam and posts, `m7_scene::one_world::Bend`) drawn where its nodes are, per built piece
//! near the car. A piece's rails are drawn again when a dent is made near the car, so the
//! rail is seen as it is felt.

use crate::meshes::MeshBuilder;
use crate::origin::Rebased;
use crate::world::WorldEntity;
use bevy::prelude::*;
use std::collections::HashMap;

const RAIL: [f32; 4] = [0.72, 0.74, 0.77, 1.0];
const POST: [f32; 4] = [0.45, 0.47, 0.50, 1.0];
/// The pieces round the car's whose rails are drawn (each way).
const REACH: i32 = 2;
/// Dents are drawn again at most this often [s].
const REDRAW: f32 = 0.1;

#[derive(Resource, Default)]
struct Bent {
    scene: u32,
    dents: u32,
    since: f32,
    shown: HashMap<(i32, i32), Entity>,
    mat: Option<Handle<StandardMaterial>>,
}

pub struct BentPlugin;

impl Plugin for BentPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Bent>()
            .add_systems(Update, draw.in_set(crate::Stage::View));
    }
}

fn draw(
    mut commands: Commands,
    sim: Res<crate::SimRes>,
    time: Res<Time>,
    mut st: ResMut<Bent>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let st = &mut *st;
    if st.scene != sim.0.scene_gen {
        // (the world's entities went with the scene)
        st.scene = sim.0.scene_gen;
        st.shown.clear();
        st.dents = 0;
    }
    let Some(road) = &sim.0.road else { return };
    let w = road.terrain.world();
    let c = sim.0.cars[0].car.chassis_pose().translation;
    let here = m7_scene::one_world::key_of(c.x, c.z);
    st.since += time.delta_secs();
    let dented = w.dents_made() != st.dents && st.since >= REDRAW;
    if dented {
        st.dents = w.dents_made();
        st.since = 0.0;
    }
    let mat = st
        .mat
        .get_or_insert_with(|| {
            materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.5,
                metallic: 0.3,
                ..default()
            })
        })
        .clone();
    for kz in here.1 - REACH..=here.1 + REACH {
        for kx in here.0 - REACH..=here.0 + REACH {
            let key = (kx, kz);
            let near = (kx - here.0).abs() <= 1 && (kz - here.1).abs() <= 1;
            if st.shown.contains_key(&key) && !(dented && near) {
                continue;
            }
            let Some(p) = w.built_piece(key) else {
                continue;
            };
            let o = [p.x0, p.z0];
            let mut b = MeshBuilder::new();
            w.bending(key, |m| {
                let (t, q) = (m.tri, m.corners());
                let v = |i: usize| {
                    Vec3::new(
                        (q[i][0] - o[0]) as f32,
                        q[i][1] as f32,
                        (q[i][2] - o[1]) as f32,
                    )
                };
                b.colour = if t.p.iter().all(|v| v[1] >= t.p[0][1] - 0.4)
                    && (t.p[0][1] - t.p[1][1]).abs() < 0.4
                {
                    RAIL
                } else {
                    POST
                };
                b.tri(v(0), v(1), v(2), None);
            });
            if let Some(e) = st.shown.remove(&key) {
                commands.entity(e).despawn();
            }
            if b.pos.is_empty() {
                st.shown.insert(key, commands.spawn(WorldEntity).id());
                continue;
            }
            let og = crate::origin::get();
            let e = commands
                .spawn((
                    WorldEntity,
                    Rebased,
                    Mesh3d(meshes.add(b.build())),
                    MeshMaterial3d(mat.clone()),
                    Transform::from_translation(Vec3::new(
                        (o[0] - og[0]) as f32,
                        0.0,
                        (o[1] - og[1]) as f32,
                    )),
                ))
                .id();
            st.shown.insert(key, e);
        }
    }
    // (pieces left behind)
    st.shown.retain(|k, e| {
        let keep = (k.0 - here.0).abs() <= REACH + 1 && (k.1 - here.1).abs() <= REACH + 1;
        if !keep {
            commands.entity(*e).despawn();
        }
        keep
    });
}
