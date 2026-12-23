//! The vehicles' meshes as the lot parks them (`world::spawn_lot`): one body and one glass
//! mesh per kind and colour, and their mesh layers. (The road scenes' parked vehicles are
//! taken out of the one world trial until they can be put in the world properly.)

use crate::vehicles::{self, VehicleKind, PALETTE};
use bevy::prelude::*;

/// Mesh layer of the vehicles' painted bodies (its own draw group and material).
pub(crate) const LAYER_VEHICLES: u8 = 15;
/// Mesh layer of the vehicles' glass.
pub(crate) const LAYER_VEHICLE_GLASS: u8 = 16;

/// The vehicles' meshes in their local frames, per kind and colour (built once).
fn meshes() -> &'static Vec<vehicles::VehicleMesh> {
    static M: std::sync::OnceLock<Vec<vehicles::VehicleMesh>> = std::sync::OnceLock::new();
    M.get_or_init(|| {
        VehicleKind::ALL
            .iter()
            .flat_map(|&k| (0..PALETTE.len()).map(move |c| vehicles::build(k, c)))
            .collect()
    })
}

/// The built mesh of a vehicle of `kind` in palette colour `colour` (`meshes`).
pub(crate) fn mesh(kind: VehicleKind, colour: usize) -> &'static vehicles::VehicleMesh {
    let k = VehicleKind::ALL
        .iter()
        .position(|&k| k == kind)
        .unwrap_or(0);
    &meshes()[k * PALETTE.len() + colour % PALETTE.len()]
}

/// A vehicle as `low` draws it: its body and its glass, in `vehicles::LOW_GLASS`, both into
/// one opaque mesh.
pub(crate) fn append_low(
    dst: &mut crate::meshes::MeshBuilder,
    vm: &vehicles::VehicleMesh,
    pos: Vec3,
    rot: Quat,
) {
    append(dst, &vm.body, pos, rot);
    let n = dst.col.len();
    append(dst, &vm.glass, pos, rot);
    dst.col[n..].fill(vehicles::LOW_GLASS);
}

/// `src` turned by `rot` and moved to `pos`, appended to `dst`.
pub(crate) fn append(
    dst: &mut crate::meshes::MeshBuilder,
    src: &crate::meshes::MeshBuilder,
    pos: Vec3,
    rot: Quat,
) {
    dst.pos.extend(
        src.pos
            .iter()
            .map(|p| (rot * Vec3::from(*p) + pos).to_array()),
    );
    dst.nor
        .extend(src.nor.iter().map(|n| (rot * Vec3::from(*n)).to_array()));
    dst.col.extend(src.col.iter().copied());
}
