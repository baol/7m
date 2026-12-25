//! Car models written as GLB files (`glb`), for Blender: `7m --export-vehicle`,
//! `--export-car` and `--export-models`. No window.
//!
//! A parked vehicle is taken from its builder (`vehicles`). A driven car is spawned in an
//! app without a window (`car_view::windowless_as`), as the game spawns it, and every entity
//! of it is written, named by its marker component: the file holds what the game draws,
//! and follows it by being written again.
//!
//! The files are in the model frame: on the ground (y = 0), metres, in glTF's axes. The
//! names of nodes, materials and cameras are a contract with whoever edits the files
//! (`model_contract`), which `models` reads back.

use crate::car_view;
use crate::cars::{CarCamera, CarKind};
use crate::glb::{self, axes};
use crate::meshes::MeshBuilder;
use crate::model_contract::{self as contract, WHEELS};
use crate::model_extras as extras;
use crate::models::Pieces;
use crate::vehicles::{self, VehicleKind, PALETTE};
use bevy::math::{DQuat, DVec3};
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// How the game's material draws a part, beside the colours of its corners.
#[derive(Clone, Copy, Debug)]
struct Surface {
    /// Linear; multiplies the corners' colours.
    base: [f32; 4],
    roughness: f32,
    blend: bool,
    double_sided: bool,
    /// The car's glass.
    glass: bool,
    /// The glass' opacity in the see-through body modes, on a driven car.
    see_through: Option<f32>,
}

/// Triangles as the game's mesh has them, three corners each: game axes, linear colours.
#[derive(Clone, Default)]
struct Soup {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
}

/// One part of a model.
struct Part {
    name: String,
    /// Its place in the model frame (game axes).
    at: Transform,
    soup: Soup,
    surface: Surface,
    /// Not shown when the car is put down.
    hidden: bool,
    /// What its node says beside its shape (`model_extras`).
    says: serde_json::Map<String, Value>,
    /// For each triangle, whether its colour changes with the paint (None: not known; the
    /// colour alone decides, `paint_shade`).
    repainted: Option<Vec<bool>>,
}

/// A view from the car: where the eye is (model frame) and how the camera is turned.
struct View {
    name: &'static str,
    eye: Vec3,
    turn: Quat,
}

/// A model before it is written.
struct Model {
    name: String,
    /// The body colour (sRGB).
    paint: [f32; 4],
    parts: Vec<Part>,
    views: Vec<View>,
    /// The physics' chassis origin in the model frame.
    chassis_origin: Option<Vec3>,
    /// The rods tied to the axle: from the body (model frame) to the axle (its own frame),
    /// and their radius.
    rods: Vec<(Vec3, Vec3, f32)>,
    /// The wheels whose springs are not drawn (`extras::SPRINGS_HIDDEN`).
    springs_hidden: Vec<usize>,
    /// What the game draws and the file does not hold, and what else to say of it.
    notes: Vec<String>,
}

// ---- Colours -----------------------------------------------------------------------------

/// The share of `paint` that `colour` is (both sRGB): the shades of the body colour are the
/// colour times one factor (`vehicles`' `shade`). None: not a shade of it. The tolerance is
/// a hundred times what the way to linear and back loses, and well under the nearest pair
/// of the palette and the fixed colours that only look alike (a white 7 in 10,000 off).
fn paint_shade(colour: [f32; 3], paint: [f32; 4]) -> Option<f32> {
    let p = [paint[0], paint[1], paint[2]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let k = dot(colour, p) / dot(p, p);
    // (Black is no shade of anything.)
    let close = |i: usize| (colour[i] - k * p[i]).abs() <= 2e-5 * k;
    (k > 0.02 && (0..3).all(close)).then_some(k)
}

fn linear(c: [f32; 4]) -> [f32; 4] {
    Color::srgba(c[0], c[1], c[2], c[3])
        .to_linear()
        .to_f32_array()
}

fn srgb(c: [f32; 4]) -> [f32; 4] {
    Color::linear_rgba(c[0], c[1], c[2], c[3])
        .to_srgba()
        .to_f32_array()
}

fn bits<const N: usize>(v: [f32; N]) -> [u32; N] {
    v.map(f32::to_bits)
}

/// `c_RRGGBB`, with the opacity after it when there is one.
fn hex_name(linear: [f32; 4]) -> String {
    let b = srgb(linear).map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8);
    let mut s = format!("c_{:02X}{:02X}{:02X}", b[0], b[1], b[2]);
    if linear[3] < 1.0 {
        s += &format!("{:02X}", b[3]);
    }
    s
}

/// Names given out once each: a repeat takes `_2`, `_3`, ...
#[derive(Default)]
struct Names(HashSet<String>);

impl Names {
    fn claim(&mut self, want: &str) -> String {
        let name = std::iter::once(want.to_string())
            .chain((2..).map(|n| format!("{want}_{n}")))
            .find(|n| !self.0.contains(n))
            .expect("an endless list of names");
        self.0.insert(name.clone());
        name
    }
}

/// What a material is for, beside its colour.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Role {
    Paint,
    Glass,
    Fixed,
    /// The corners carry the colours.
    Corners,
}

/// From this roughness on a surface is dull (the cabins' black trim, 0.95; the others are
/// 0.6 and under), and its material's name says `_matt`.
const MATT: f32 = 0.9;

/// What the materials of one colour share: the colour's bits, blended, double-sided, role.
type Look = ([u32; 4], bool, bool, Role);

/// The materials of one file: one for each colour, opacity, use and roughness.
#[derive(Default)]
struct Materials {
    list: Vec<glb::Material>,
    /// By look, then by the roughness' bits.
    index: HashMap<Look, Vec<(u32, usize)>>,
    names: Names,
}

impl Materials {
    /// The material of `colour` on surface `s`. Its name is the colour's (`name`), with
    /// `_matt` on a dull surface; a colour that comes again in another roughness, not dull,
    /// takes that in hundredths (`dark`, `dark_r55`).
    fn of(
        &mut self,
        colour: [f32; 4],
        role: Role,
        name: impl Fn() -> String,
        s: &Surface,
    ) -> usize {
        let look = (bits(colour), s.blend, s.double_sided, role);
        let same = self.index.entry(look).or_default();
        if let Some(&(_, i)) = same.iter().find(|(r, _)| *r == s.roughness.to_bits()) {
            return i;
        }
        let mut name = name();
        if s.roughness >= MATT {
            name += contract::MATT_SUFFIX;
        } else if same.iter().any(|(r, _)| f32::from_bits(*r) < MATT) {
            name += &format!("_r{:02}", (s.roughness * 100.0).round() as u32);
        }
        same.push((s.roughness.to_bits(), self.list.len()));
        // (A shade lighter than the paint may pass 1, where glTF's colours end. Its name has
        // the share, which is what the game reads.)
        let colour = match role {
            Role::Paint => colour.map(|x| x.min(1.0)),
            _ => colour,
        };
        self.list.push(glb::Material {
            name: self.names.claim(&name),
            colour,
            roughness: s.roughness,
            blend: s.blend,
            double_sided: s.double_sided,
            extras: s.see_through.map(|a| json!({ extras::SEE_THROUGH: a })),
        });
        self.list.len() - 1
    }
}

/// The colour a triangle is drawn in, linear (None: its corners differ).
fn triangle_colour(part: &Part, t: usize) -> Option<[f32; 4]> {
    let c = &part.soup.col[3 * t..3 * t + 3];
    let same = bits(c[0]) == bits(c[1]) && bits(c[0]) == bits(c[2]);
    let base = part.surface.base;
    same.then(|| std::array::from_fn(|k| c[0][k] * base[k]))
}

/// The role and name of the material of a part's triangle `t`, drawn in `colour`.
fn material_role(part: &Part, t: usize, colour: [f32; 4], paint: [f32; 4]) -> (Role, String) {
    if part.surface.glass {
        return (Role::Glass, contract::GLASS.into());
    }
    let fixed = vehicles::ROLE_COLOURS
        .iter()
        .find(|(_, c)| bits(linear(*c)) == bits(colour))
        .map(|(n, _)| n.to_string());
    let [r, g, b, a] = srgb(colour);
    let shade = paint_shade([r, g, b], paint).filter(|_| a == 1.0);
    let painted = match &part.repainted {
        Some(changes) => changes[t],
        None => fixed.is_none(),
    };
    match shade {
        Some(k) if painted => {
            // (The code's own share, found again: the one that gives this very colour, or
            // for a shade of a shade, a rounding apart, the shortest that is as near as `k`.)
            let of = |k: f32| linear([paint[0] * k, paint[1] * k, paint[2] * k, 1.0]);
            let near = |x: f32| (x - k).abs() < 1e-6;
            let name = contract::paint_name(k, |x| bits(of(x)) == bits(colour))
                .or_else(|| contract::paint_name(k, near))
                .unwrap_or_else(|| panic!("a share of the paint without a name: {k}"));
            (Role::Paint, name)
        }
        _ => (Role::Fixed, fixed.unwrap_or_else(|| hex_name(colour))),
    }
}

// ---- Model to file -----------------------------------------------------------------------

/// What a file holds, for the line printed for it.
struct Summary {
    nodes: usize,
    materials: usize,
    triangles: usize,
    /// Triangles whose corners differ in colour.
    blended: usize,
    /// Model frame, game axes.
    lo: Vec3,
    hi: Vec3,
}

/// The model in glTF's axes, its colours as materials.
fn scene(model: &Model) -> (glb::Scene, Summary) {
    let mut out = glb::Scene::default();
    let mut names = Names::default();
    let mut root = glb::Node::new(&names.claim(&model.name), None);
    // (+ 0: no -0 in the file)
    let place = |p: Vec3| axes::vector(p.into()).map(|x| x + 0.0);
    root.extras = (model.chassis_origin).map(|o| json!({ "m7_chassis_origin": place(o) }));
    if let (Some(says), false) = (&mut root.extras, model.springs_hidden.is_empty()) {
        let wheels: Vec<&str> = model.springs_hidden.iter().map(|&i| WHEELS[i]).collect();
        says[extras::SPRINGS_HIDDEN] = json!(wheels.join(" "));
    }
    out.nodes.push(root);
    let mut materials = Materials::default();
    let mut sum = Summary {
        nodes: 0,
        materials: 0,
        triangles: 0,
        blended: 0,
        lo: Vec3::INFINITY,
        hi: Vec3::NEG_INFINITY,
    };
    for part in &model.parts {
        let s = &part.soup;
        let mut prims: Vec<glb::Primitive> = Vec::new();
        for t in 0..s.pos.len() / 3 {
            let colour = triangle_colour(part, t);
            let material = match colour {
                Some(c) => {
                    let (role, name) = material_role(part, t, c, model.paint);
                    materials.of(c, role, || name.clone(), &part.surface)
                }
                None => {
                    sum.blended += 1;
                    let name = || contract::CORNERS.to_string();
                    materials.of(part.surface.base, Role::Corners, name, &part.surface)
                }
            };
            let k = prims
                .iter()
                .position(|p| p.material == material)
                .unwrap_or_else(|| {
                    prims.push(glb::Primitive {
                        material,
                        ..default()
                    });
                    prims.len() - 1
                });
            let p = &mut prims[k];
            let corners = 3 * t..3 * t + 3;
            p.pos
                .extend(s.pos[corners.clone()].iter().map(|&v| axes::vector(v)));
            p.nor
                .extend(s.nor[corners.clone()].iter().map(|&v| axes::vector(v)));
            if colour.is_none() {
                p.col
                    .get_or_insert_default()
                    .extend_from_slice(&s.col[corners]);
            }
        }
        for p in &s.pos {
            let p = part.at.transform_point(Vec3::from(*p));
            sum.lo = sum.lo.min(p);
            sum.hi = sum.hi.max(p);
        }
        sum.triangles += s.pos.len() / 3;
        let name = names.claim(&part.name);
        let mut node = glb::Node::new(&name, Some(0));
        node.translation = axes::vector(part.at.translation.into());
        node.rotation = axes::rotation(part.at.rotation).to_array();
        node.scale = axes::scale(part.at.scale).to_array();
        node.mesh = Some(out.meshes.len());
        let mut says = part.says.clone();
        if part.hidden {
            says.insert("m7_hidden".into(), json!(true));
        }
        node.extras = (!says.is_empty()).then(|| Value::Object(says));
        out.nodes.push(node);
        out.meshes.push(glb::Mesh {
            name,
            primitives: prims,
        });
    }
    for ((body, end, r), which) in model.rods.iter().zip('a'..='z') {
        let name = names.claim(&format!("{}{which}", extras::ROD));
        let mut node = glb::Node::new(&name, Some(0));
        node.translation = place(*body);
        node.extras = Some(json!({
            extras::TIED_TO: extras::TIES[0],
            extras::TIED_AT: place(*end),
            extras::RADIUS: r,
        }));
        out.nodes.push(node);
    }
    for v in &model.views {
        let mut node = glb::Node::new(&names.claim(v.name), Some(0));
        node.translation = axes::vector(v.eye.into());
        node.rotation = axes::camera(v.turn).to_array();
        node.camera = Some(out.cameras.len());
        out.cameras.push(glb::Camera {
            name: node.name.clone(),
            yfov: COCKPIT_FOV_DEG.to_radians(),
            aspect: VIEW_ASPECT,
            znear: VIEW_NEAR,
        });
        out.nodes.push(node);
    }
    out.materials = materials.list;
    sum.nodes = out.nodes.len();
    sum.materials = out.materials.len();
    (out, sum)
}

// ---- Parked vehicles ---------------------------------------------------------------------

/// A builder's triangles, their colours linear as the game's mesh has them.
fn soup(b: &MeshBuilder) -> Soup {
    Soup {
        pos: b.pos.clone(),
        nor: b.nor.clone(),
        col: b.col.iter().map(|c| linear(*c)).collect(),
    }
}

/// For each triangle of `built` (a model in palette colour `colour`), whether its colour
/// follows the paint: whether it is another in some other palette colour that gives the
/// same shape. None: no other colour gives it.
fn repainted(
    built: &MeshBuilder,
    colour: usize,
    build: impl Fn(usize) -> MeshBuilder,
) -> Option<Vec<bool>> {
    let mut changes: Option<Vec<bool>> = None;
    for other in (0..PALETTE.len()).filter(|&c| c != colour) {
        let b = build(other);
        if b.pos != built.pos {
            continue;
        }
        let v = changes.get_or_insert_with(|| vec![false; built.pos.len() / 3]);
        for (t, x) in v.iter_mut().enumerate() {
            *x |= b.col[3 * t..3 * t + 3] != built.col[3 * t..3 * t + 3];
        }
    }
    changes
}

/// A wheel (`wheel_part`) with the normals it is drawn with: a vehicle's builder may smooth
/// the wheels it has put in the body (the city car's).
fn wheel_as_drawn(whole: &MeshBuilder, wheel: MeshBuilder, centre: Vec3) -> MeshBuilder {
    let placed: Vec<[f32; 3]> = wheel
        .pos
        .iter()
        .map(|p| (Vec3::from(*p) + centre).to_array())
        .collect();
    let at = whole.pos.windows(placed.len()).position(|w| w == placed);
    let Some(at) = at else { return wheel };
    MeshBuilder {
        nor: whole.nor[at..at + placed.len()].to_vec(),
        ..wheel
    }
}

/// A parked vehicle in palette colour `colour`.
fn parked(kind: VehicleKind, colour: usize) -> Model {
    let mut model = parked_whole(kind, colour);
    split(&mut model, &attachments(Some(kind), false));
    model
}

/// `parked`, what stands on the body still in it.
fn parked_whole(kind: VehicleKind, colour: usize) -> Model {
    let colour = colour % PALETTE.len();
    let paint = PALETTE[colour].1;
    // (As `vehicles::spawn_vehicle` and the scenes' streaming draw them: the glass of a
    // parked vehicle is opaque.)
    let surface = |glass: bool| Surface {
        base: [1.0; 4],
        roughness: if glass { 0.12 } else { 0.5 },
        blend: false,
        double_sided: false,
        glass,
        see_through: None,
    };
    let part = |name: &str, b: &MeshBuilder, glass, at, repainted| Part {
        name: name.into(),
        at: Transform::from_translation(at),
        soup: soup(b),
        surface: surface(glass),
        hidden: false,
        says: Default::default(),
        repainted,
    };
    let vm = vehicles::build_body(kind, colour);
    let body = repainted(&vm.body, colour, |c| vehicles::build_body(kind, c).body);
    let mut notes = Vec::new();
    if body.is_none() {
        notes.push("no other palette colour gives this shape: paint told by its colour".into());
    }
    let mut parts = vec![
        part("body", &vm.body, false, Vec3::ZERO, body),
        part("glass", &vm.glass, true, Vec3::ZERO, None),
    ];
    let whole = vehicles::build(kind, colour).body;
    for (name, centre) in WHEELS.iter().zip(vehicles::spec(kind).wheel_centres()) {
        let side = centre.z.signum();
        let wheel = vehicles::wheel_part(kind, paint, side);
        let follows = repainted(&wheel, colour, |c| {
            vehicles::wheel_part(kind, PALETTE[c].1, side)
        });
        let wheel = wheel_as_drawn(&whole, wheel, centre);
        parts.push(part(name, &wheel, false, centre, follows));
    }
    parts.retain(|p| !p.soup.pos.is_empty());
    Model {
        name: kind.name().into(),
        paint,
        parts,
        views: Vec::new(),
        chassis_origin: None,
        rods: Vec::new(),
        springs_hidden: Vec::new(),
        notes,
    }
}

// ---- What stands on the body -------------------------------------------------------------

/// An attachment (`contract::ATTACHMENTS`) and the box it lies in, in the body's own frame [m].
struct Cut {
    name: &'static str,
    lo: [f32; 3],
    hi: [f32; 3],
}

/// Where a model built in code has its attachments (`vehicle` None: the roadster). The
/// builders make them in one mesh with the body, so they are found by a rule: each piece of
/// the body (triangles joined by their corners, `Pieces`) that lies wholly in the box is the
/// attachment's. The boxes are measured on the models, about a centimetre round each part;
/// how much each must find is in the tests. A model that has none of these parts, or has one
/// in one piece with something else, has no row: the van parked and the sports saloon, and the
/// roadster's exhaust along its side.
fn attachments(vehicle: Option<VehicleKind>, driven: bool) -> Vec<Cut> {
    let mut out = Vec::new();
    let mut one = |name, lo: [f32; 3], hi: [f32; 3]| out.push(Cut { name, lo, hi });
    // (Given for the right side, z > 0; the left one's is its mirror image.)
    fn pair(
        one: &mut impl FnMut(&'static str, [f32; 3], [f32; 3]),
        [l, r]: [&'static str; 2],
        lo: [f32; 3],
        hi: [f32; 3],
    ) {
        one(l, [lo[0], lo[1], -hi[2]], [hi[0], hi[1], -lo[2]]);
        one(r, lo, hi);
    }
    const MIRRORS: [&str; 2] = ["mirror_l", "mirror_r"];
    const WIPERS: [&str; 2] = ["wiper_l", "wiper_r"];
    match vehicle {
        None => one("hoop", [-1.18, 0.59, -0.50], [-0.73, 1.10, 0.50]),
        Some(VehicleKind::Piera) => {
            one("mirror_l", [0.54, 0.90, -0.63], [0.58, 0.97, -0.55]);
            pair(&mut one, WIPERS, [0.65, 0.92, 0.07], [0.745, 1.03, 0.31]);
        }
        Some(VehicleKind::Berta) if driven => {
            pair(&mut one, MIRRORS, [1.82, 1.20, 0.82], [1.91, 1.45, 1.06]);
            pair(&mut one, WIPERS, [1.99, 1.25, 0.09], [2.02, 1.27, 0.55]);
            one("tailpipe", [-2.15, 0.27, 0.33], [-1.98, 0.34, 0.43]);
        }
        Some(VehicleKind::Paciosa) => {
            pair(&mut one, MIRRORS, [0.65, 0.88, 0.68], [0.75, 0.96, 0.78]);
            if driven {
                one("wiper_l", [0.74, 0.88, -0.59], [0.81, 0.98, -0.09]);
                one("wiper_r", [0.74, 0.91, 0.01], [0.81, 0.955, 0.51]);
                one("tailpipe", [-2.11, 0.21, -0.42], [-2.02, 0.29, -0.34]);
            }
        }
        Some(VehicleKind::Codamozza) => {
            pair(&mut one, MIRRORS, [0.715, 0.92, 0.55], [0.805, 1.02, 0.63]);
            pair(&mut one, WIPERS, [0.76, 0.90, 0.05], [0.82, 0.965, 0.63]);
            one("wiper_rear", [-1.70, 0.98, -0.35], [-1.67, 1.24, 0.065]);
            one("tailpipe", [-1.705, 0.185, 0.385], [-1.565, 0.255, 0.455]);
        }
        Some(VehicleKind::Camoscio) => {
            pair(&mut one, MIRRORS, [0.54, 0.94, 0.615], [0.62, 1.05, 0.815]);
            pair(&mut one, WIPERS, [0.66, 0.965, 0.04], [0.71, 1.02, 0.57]);
            one("wiper_rear", [-1.62, 1.07, 0.005], [-1.435, 1.255, 0.315]);
            one("tailpipe", [-1.69, 0.315, 0.39], [-1.30, 0.395, 0.49]);
        }
        Some(VehicleKind::Peperina) => {
            pair(
                &mut one,
                MIRRORS,
                [0.525, 0.835, 0.76],
                [0.615, 0.935, 0.93],
            );
            one("wiper_front", [0.89, 0.855, -0.06], [0.94, 0.885, 0.53]);
            one(
                "wiper_rear",
                [-1.855, 0.935, -0.035],
                [-1.755, 1.085, 0.415],
            );
            one("tailpipe", [-1.935, 0.24, -0.395], [-1.815, 0.31, -0.325]);
        }
        Some(VehicleKind::Berta | VehicleKind::Lepre) => {}
    }
    out
}

impl Part {
    /// The part with those of its triangles that `keep` says.
    fn only(&self, name: &str, keep: impl Fn(usize) -> bool) -> Part {
        let kept: Vec<usize> = (0..self.soup.pos.len() / 3).filter(|&t| keep(t)).collect();
        let corners = || kept.iter().flat_map(|t| 3 * t..3 * t + 3);
        Part {
            name: name.into(),
            at: self.at,
            soup: Soup {
                pos: corners().map(|i| self.soup.pos[i]).collect(),
                nor: corners().map(|i| self.soup.nor[i]).collect(),
                col: corners().map(|i| self.soup.col[i]).collect(),
            },
            surface: self.surface,
            hidden: self.hidden,
            says: self.says.clone(),
            repainted: (self.repainted.as_ref()).map(|v| kept.iter().map(|&t| v[t]).collect()),
        }
    }
}

/// Take the attachments out of the body, each to a part of its own after the others.
fn split(model: &mut Model, cuts: &[Cut]) {
    let Some(b) = model.parts.iter().position(|p| p.name == "body") else {
        return;
    };
    let pieces = Pieces::of(&model.parts[b].soup.pos);
    let mut taken = vec![false; model.parts[b].soup.pos.len() / 3];
    for cut in cuts {
        let inside = pieces.inside(&model.parts[b].soup.pos, cut.lo.into(), cut.hi.into());
        let part = model.parts[b].only(cut.name, |t| inside[t] && !taken[t]);
        if part.soup.pos.is_empty() {
            (model.notes).push(format!("{}: nothing where it should be", cut.name));
            continue;
        }
        taken.iter_mut().zip(inside).for_each(|(t, i)| *t |= i);
        model.parts.push(part);
    }
    model.parts[b] = model.parts[b].only("body", |t| !taken[t]);
}

// ---- Driven cars -------------------------------------------------------------------------

/// The cockpit camera's vertical field of view [deg] (`camera::view_from`, its cockpit arm)
/// and near distance [m] (`camera::spawn_views`). Copies: the camera has them as plain
/// numbers inside those functions. (Where it stands and looks is `camera::cockpit_seat`'s.)
const COCKPIT_FOV_DEG: f32 = 75.0;
const VIEW_NEAR: f32 = 0.05;
/// The game window's own shape, 1600 by 900.
const VIEW_ASPECT: f32 = 16.0 / 9.0;

/// The views from the driver's eye, in the chassis frame: ahead, and over the shoulder at
/// the end of the turn to look back.
fn views(cc: &CarCamera) -> Vec<View> {
    [("camera_forward", 0.0), ("camera_back", 1.0)]
        .map(|(name, turned)| {
            let (eye, turn) = crate::camera::cockpit_seat(cc, turned);
            View { name, eye, turn }
        })
        .into()
}

/// An entity's mesh as the game has it.
fn mesh_soup(mesh: &Mesh) -> Result<Soup, String> {
    let (Some(VertexAttributeValues::Float32x3(pos)), Some(VertexAttributeValues::Float32x3(nor))) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
    ) else {
        return Err("a mesh without positions or normals".into());
    };
    let col = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(c)) => c.clone(),
        None => vec![[1.0; 4]; pos.len()],
        Some(_) => return Err("a mesh with colours of another kind".into()),
    };
    let order: Vec<usize> = match mesh.indices() {
        Some(i) => i.iter().collect(),
        None => (0..pos.len()).collect(),
    };
    Ok(Soup {
        pos: order.iter().map(|&i| pos[i]).collect(),
        nor: order.iter().map(|&i| nor[i]).collect(),
        col: order.iter().map(|&i| col[i]).collect(),
    })
}

/// What an entity of the drawn car is.
enum Is {
    /// A part of the file, and where it rests if its marker says (chassis frame).
    Part(String, Option<Transform>),
    /// A rod between the body (chassis frame) and the axle (its own frame), and its radius: in
    /// the file as a place without faces.
    Rod(Vec3, Vec3, f32),
    /// Drawn by the game from the physics each frame: not in the file.
    Physics(&'static str),
}

fn what_is(w: &World, e: Entity, body_taken: bool) -> Is {
    use car_view::*;
    let rest = |at: Vec3, turn: Quat| Some(Transform::from_translation(at).with_rotation(turn));
    let assets = assets_of(w);
    let mat = w.get::<MeshMaterial3d<StandardMaterial>>(e).map(|m| &m.0);
    let dull = mat.is_some() && mat == assets.cabin_mat.get(1);
    if w.get::<LinkRod>(e).is_some() {
        return Is::Physics("suspension link");
    }
    if let Some(v) = w.get::<TiedRod>(e) {
        return Is::Rod(v.body, v.axle, v.r);
    }
    if w.get::<DeDionTube>(e).is_some() {
        return Is::Physics("de Dion tube");
    }
    if w.get::<FrameVis>(e).is_some() {
        return Is::Physics("strain-coloured frame");
    }
    let mut at = None;
    let name = if let Some(v) = w.get::<WheelVis>(e) {
        WHEELS[v.0].to_string()
    } else if let Some(v) = w.get::<CycleWing>(e) {
        ["wing_fl", "wing_fr"][v.0].to_string()
    } else if w.get::<AxleVis>(e).is_some() {
        "axle_rear".into()
    } else if let Some(v) = w.get::<SteeringWheelVis>(e) {
        at = rest(v.centre, v.base);
        "steering_wheel".into()
    } else if let Some(v) = w.get::<DialNeedle>(e) {
        at = rest(v.centre, v.base);
        match v.source {
            DialSource::Speed => "needle_speed".into(),
            DialSource::Revs => "needle_revs".into(),
        }
    } else if let Some(v) = w.get::<GearLeverVis>(e) {
        at = rest(v.pivot, v.base);
        "gear_lever".into()
    } else if w.get::<ShiftLamp>(e).is_some() {
        // (numbered from 1 in the order they are spawned, `number_lamps`)
        "shift_lamp".into()
    } else if let Some(v) = w.get::<RoofPart>(e) {
        let name = match v {
            RoofPart::Fabric => "roof_fabric",
            RoofPart::Lining => "roof_lining",
            RoofPart::CabinClosed => "cabin_closed",
            RoofPart::CabinOpen => "cabin_open",
        };
        format!("{name}{}", if dull { "_trim" } else { "" })
    } else if mat == Some(&assets.glass_mat) {
        "glass".into()
    } else if dull {
        "cabin_trim".into()
    } else if mat == Some(&assets.body_mat) && !body_taken {
        "body".into()
    } else if mat == Some(&assets.body_mat) || (mat.is_some() && mat == assets.cabin_mat.first()) {
        // (A cabin without materials of its own is drawn with the body's.)
        "cabin".into()
    } else {
        "part".into()
    };
    Is::Part(name, at)
}

/// What the node of an entity named `name` says beside its shape: a needle its scale, a lever
/// its gate, a cabin that no shadow of the roof falls into it.
fn says(w: &World, e: Entity, name: &str, gears: i32) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    if let Some(n) = w.get::<car_view::DialNeedle>(e) {
        out.insert(extras::DIAL_VALUES.into(), json!(n.scale.values));
        out.insert(extras::DIAL_DEG.into(), json!(n.scale.deg));
    }
    if let Some(l) = w.get::<car_view::GearLeverVis>(e) {
        // (Degrees, as the gates in code are written: to a ten-thousandth.)
        let deg = |x: f32| (x.to_degrees() * 1e4).round() / 1e4;
        let gate: Vec<f32> = (std::iter::once(-1).chain(1..=gears))
            .flat_map(|g| <[f32; 2]>::from(l.gate.at(g)).map(deg))
            .collect();
        out.insert(extras::GATE.into(), json!(gate));
    }
    if name.starts_with("cabin") && w.get::<bevy::light::NotShadowReceiver>(e).is_some() {
        out.insert(extras::UNSHADOWED.into(), json!(true));
    }
    out
}

/// Names that count from 1: the shift lamps, and parts nothing else names.
fn number_repeats(parts: &mut [Part]) {
    for role in ["shift_lamp", "part"] {
        for (n, p) in parts.iter_mut().filter(|p| p.name == role).enumerate() {
            p.name = format!("{role}_{}", n + 1);
        }
    }
}

/// The city car's cabin under the open roof without the daylight it is drawn with
/// (`piera_cabin::sky_lit`, which `model_car` puts on again): each face in the one colour it
/// has, which a paint can be put on. `soup`: as drawn, for the paint `paint`.
fn without_daylight(soup: &mut Soup, paint: [f32; 4]) -> Result<(), String> {
    use crate::piera_cabin::{cabin_open, roof_frame};
    let (painted, trim) = car_view::split_trim(cabin_open(paint));
    let plain = [painted, trim, roof_frame(paint)]
        .into_iter()
        .find(|b| b.pos == soup.pos)
        .ok_or("a part of the open roof's cabin that its builder does not know")?;
    soup.col = plain.col.iter().map(|c| linear(*c)).collect();
    Ok(())
}

/// The driven car in palette colour `paint` (None: its own option's), and which of its
/// colours are paint.
fn driven(kind: CarKind, paint: Option<usize>) -> Result<Model, String> {
    let mut model = driven_whole(kind, paint)?;
    split(&mut model, &attachments(kind.def().body.vehicle(), true));
    Ok(model)
}

/// `driven`, what stands on the body still in it.
fn driven_whole(kind: CarKind, paint: Option<usize>) -> Result<Model, String> {
    let mut model = drawn(kind, paint)?;
    if matches!(kind.def().body, car_view::Body::Own(_)) {
        // (One paint only: told by its colour.)
        return Ok(model);
    }
    follow_paint(
        &mut model,
        paint.unwrap_or(kind.paint()) % PALETTE.len(),
        |c| drawn(kind, Some(c)),
    )?;
    Ok(model)
}

/// Find the triangles of `model` (in palette colour `colour`) that are paint, by the same
/// car in other colours: those that are a share of the paint, and in another colour that
/// gives the part the same shape the same share of that one. (One colour does not settle
/// it: the cup hatchback's livery gives the paint to the other end in every second one.)
fn follow_paint(
    model: &mut Model,
    colour: usize,
    drawn: impl Fn(usize) -> Result<Model, String>,
) -> Result<(), String> {
    let share = |part: &Part, t: usize, paint: [f32; 4]| {
        let [r, g, b, a] = srgb(triangle_colour(part, t)?);
        paint_shade([r, g, b], paint).filter(|_| a == 1.0)
    };
    let shares: Vec<Vec<Option<f32>>> = model
        .parts
        .iter()
        .map(|p| {
            let n = if p.surface.glass {
                0
            } else {
                p.soup.pos.len() / 3
            };
            (0..n).map(|t| share(p, t, model.paint)).collect()
        })
        .collect();
    let mut follows: Vec<Vec<bool>> = shares.iter().map(|s| vec![false; s.len()]).collect();
    // (Whether another colour gave the part this shape.)
    let mut seen: Vec<bool> = shares
        .iter()
        .map(|s| s.iter().all(Option::is_none))
        .collect();
    for other in (0..PALETTE.len()).filter(|&c| c != colour) {
        let mut each = shares.iter().zip(&follows);
        if each.all(|(s, f)| s.iter().zip(f).all(|(s, f)| s.is_none() || *f)) {
            break;
        }
        let o = drawn(other)?;
        for (((p, s), f), seen) in (model.parts.iter().zip(&shares))
            .zip(&mut follows)
            .zip(&mut seen)
        {
            // (By its shape too: a second part of one name gets its number in `scene`.)
            let same = |q: &&Part| q.name == p.name && q.soup.pos == p.soup.pos;
            let Some(q) = o.parts.iter().find(same) else {
                continue;
            };
            *seen = true;
            for (t, k) in s.iter().enumerate().filter_map(|(t, k)| Some((t, (*k)?))) {
                let there = share(q, t, o.paint);
                f[t] |= there.is_some_and(|x| (x - k).abs() < 1e-5)
                    && triangle_colour(p, t) != triangle_colour(q, t);
            }
        }
    }
    for ((p, f), seen) in model.parts.iter_mut().zip(follows).zip(seen) {
        if !seen {
            model.notes.push(format!(
                "{}: no other palette colour gives this shape: none of it is taken for paint",
                p.name
            ));
        }
        p.repainted = Some(f);
    }
    Ok(())
}

/// The car as the game draws it when it is put down, in palette colour `paint` (None: its
/// own option's).
fn drawn(kind: CarKind, paint: Option<usize>) -> Result<Model, String> {
    let as_said = car_view::DrawnAs { paint, ..default() };
    let mut app = car_view::windowless_as(kind, as_said);
    let paint = match kind.def().body {
        car_view::Body::Own(_) => car_view::GREEN,
        _ => PALETTE[paint.unwrap_or(kind.paint()) % PALETTE.len()].1,
    };
    let w = app.world_mut();
    let mut q = w.query_filtered::<(Entity, &Transform), With<car_view::CarRoot>>();
    let (root, chassis) = q
        .single(w)
        .map(|(e, t)| (e, *t))
        .map_err(|e| format!("the drawn car: {e}"))?;
    // Every entity with its place in the chassis frame and whether it is hidden, in the
    // order they were spawned: the body's children first, then the parts on their own.
    let mut found: Vec<(Entity, Transform, bool)> = Vec::new();
    let hidden = |w: &World, e: Entity| w.get::<Visibility>(e) == Some(&Visibility::Hidden);
    let mut open: Vec<(Entity, Transform, bool)> = vec![(root, Transform::IDENTITY, false)];
    while let Some((e, at, hid)) = open.pop() {
        found.push((e, at, hid));
        let kids = w.get::<Children>(e).map(|c| c.to_vec()).unwrap_or_default();
        for k in kids.into_iter().rev() {
            let own = w.get::<Transform>(k).copied().unwrap_or_default();
            open.push((k, at * own, hid || hidden(w, k)));
        }
    }
    // (Those stand in the world, tens of metres from its origin: taken back to the chassis
    // in f64.)
    let back = chassis.rotation.as_dquat().normalize().inverse();
    let mut q = w.query_filtered::<(Entity, &Transform), (
        With<car_view::CarVisual>,
        Without<car_view::CarRoot>,
        Without<ChildOf>,
    )>();
    let mut alone: Vec<(Entity, Transform)> = q.iter(w).map(|(e, t)| (e, *t)).collect();
    alone.sort_by_key(|(e, _)| e.index_u32());
    for (e, t) in alone {
        let p: DVec3 = back * (t.translation.as_dvec3() - chassis.translation.as_dvec3());
        let r: DQuat = back * t.rotation.as_dquat();
        let at = Transform {
            translation: p.as_vec3(),
            rotation: r.normalize().as_quat(),
            scale: t.scale,
        };
        // (A wheel straight from the physics: its place is what the file is put on the
        // physics by, and the way through the world in f32 loses some micrometres.)
        let at = match w.get::<car_view::WheelVis>(e) {
            Some(v) => {
                crate::model_car::wheel_at_rest(&w.resource::<crate::SimRes>().0.cars[0].car, v.0)
            }
            None => at,
        };
        found.push((e, at, hidden(w, e)));
    }

    let mut parts: Vec<Part> = Vec::new();
    let mut left: Vec<(&'static str, usize)> = Vec::new();
    let mut rods = Vec::new();
    for (e, at, hidden) in found {
        let (Some(mesh), Some(mat)) = (
            w.get::<Mesh3d>(e),
            w.get::<MeshMaterial3d<StandardMaterial>>(e),
        ) else {
            continue;
        };
        let body_taken = parts.iter().any(|p| p.name == "body");
        let (name, rest) = match what_is(w, e, body_taken) {
            Is::Part(name, rest) => (name, rest),
            Is::Rod(body, end, r) => {
                rods.push((body, end, r));
                continue;
            }
            Is::Physics(what) => {
                match left.iter_mut().find(|l| l.0 == what) {
                    Some(l) => l.1 += 1,
                    None => left.push((what, 1)),
                }
                continue;
            }
        };
        let mesh = w.resource::<Assets<Mesh>>().get(&mesh.0);
        let m = w.resource::<Assets<StandardMaterial>>().get(&mat.0);
        let (Some(mesh), Some(m)) = (mesh, m) else {
            return Err(format!("{name}: no mesh or material"));
        };
        let mut soup = mesh_soup(mesh).map_err(|e| format!("{name}: {e}"))?;
        if name.starts_with("cabin_open") && !soup.pos.is_empty() {
            without_daylight(&mut soup, paint).map_err(|e| format!("{name}: {e}"))?;
        }
        if soup.pos.is_empty() {
            continue;
        }
        parts.push(Part {
            surface: Surface {
                base: m.base_color.to_linear().to_f32_array(),
                roughness: m.perceptual_roughness,
                blend: m.alpha_mode != AlphaMode::Opaque,
                double_sided: m.double_sided,
                glass: name == "glass",
                see_through: (name == "glass")
                    .then(|| car_view::assets_of(w).glass.see_through.alpha()),
            },
            says: says(w, e, &name, kind.dials().gears),
            name,
            at: rest.unwrap_or(at),
            soup,
            hidden,
            repainted: None,
        });
    }
    number_repeats(&mut parts);

    // The model frame in the chassis frame: where the vehicle model's body was put, or for
    // a body in the chassis frame itself (the roadster's) the lowest point of its tyres.
    let own = matches!(kind.def().body, car_view::Body::Own(_));
    let frame = if own {
        let low = parts
            .iter()
            .filter(|p| WHEELS.contains(&p.name.as_str()))
            .flat_map(|p| {
                p.soup
                    .pos
                    .iter()
                    .map(|v| p.at.transform_point((*v).into()).y)
            })
            .fold(f32::INFINITY, f32::min);
        Vec3::new(0.0, low, 0.0)
    } else {
        let body = parts.iter().find(|p| p.name == "body");
        body.ok_or("a car with no body")?.at.translation
    };
    // The springs it has no rods for. (The roadster's links are drawn a way of their own.)
    let mut q = w.query::<&car_view::LinkRod>();
    let links: HashSet<usize> = q.iter(w).map(|l| l.0).collect();
    let car = &w.resource::<crate::SimRes>().0.cars[0].car;
    let hidden = |i: &usize| !own && !links.contains(&car.spring_link(*i));
    let springs_hidden = (0..4).filter(hidden).collect();
    let mut views = views(&kind.camera());
    for at in parts
        .iter_mut()
        .map(|p| &mut p.at.translation)
        .chain(views.iter_mut().map(|v| &mut v.eye))
        .chain(rods.iter_mut().map(|(body, ..)| body))
    {
        *at -= frame;
    }
    let notes = vec![format!(
        "left out, drawn from the physics: {}, contact shadow",
        left.iter()
            .map(|(what, n)| if *n == 1 {
                what.to_string()
            } else {
                format!("{n} x {what}")
            })
            .collect::<Vec<_>>()
            .join(", ")
    )];
    Ok(Model {
        name: kind.key().into(),
        paint,
        parts,
        views,
        chassis_origin: Some(-frame),
        rods,
        springs_hidden,
        notes,
    })
}

// ---- Commands ----------------------------------------------------------------------------

/// Write a file, its folder made if needed.
fn put(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    std::fs::write(path, bytes).map_err(fail)
}

/// Write `model` to `path` and print its line.
fn save(model: &Model, path: &Path) -> Result<(), String> {
    let (scene, s) = scene(model);
    let bytes = glb::write(&scene);
    put(path, &bytes)?;
    let mut notes = model.notes.clone();
    if s.blended > 0 {
        notes.insert(
            0,
            format!("{} triangles with a colour per corner", s.blended),
        );
    }
    println!(
        "{}: {} nodes, {} materials, {} triangles, {} bytes; forward {:.3}..{:.3}, up {:.3}..{:.3}, \
         right {:.3}..{:.3} m{}",
        path.display(),
        s.nodes,
        s.materials,
        s.triangles,
        bytes.len(),
        s.lo.x,
        s.hi.x,
        s.lo.y,
        s.hi.y,
        s.lo.z,
        s.hi.z,
        notes.iter().map(|n| format!("; {n}")).collect::<String>()
    );
    Ok(())
}

/// Write the file of `kind`: the car as the game's code builds it, or the game's own file, byte
/// for byte, of a car that is nowhere else (`car_view::Body::File`).
fn save_car(kind: CarKind, path: &Path) -> Result<(), String> {
    if !kind.def().body.is_a_file() {
        return save(&driven(kind, None)?, path);
    }
    let bytes = crate::model_files::car(kind);
    put(path, bytes)?;
    println!(
        "{}: {} bytes, the game's own file",
        path.display(),
        bytes.len()
    );
    Ok(())
}

/// The file's content of a parked kind and of a driven car, for the tests that read it back.
#[cfg(test)]
pub(crate) fn parked_scene(kind: VehicleKind, colour: usize) -> glb::Scene {
    scene(&parked(kind, colour)).0
}

/// A driven car's file content, made once for all the tests of a run and handed out as a
/// copy: making one draws the car in several paints, each a car put down and settled, and
/// most tests of the files start from one. What is made depends on the car and the paint
/// alone (`car_view::windowless_as` starts every car from its options' defaults). A car that
/// only its file has is the game's own file, whatever the paint.
#[cfg(test)]
fn kept(whole: bool, kind: CarKind, paint: Option<usize>) -> glb::Scene {
    if kind.def().body.is_a_file() {
        return glb::read(crate::model_files::car(kind));
    }
    type Key = (bool, &'static str, Option<usize>);
    static KEPT: std::sync::Mutex<Vec<(Key, glb::Scene)>> = std::sync::Mutex::new(Vec::new());
    let key = (whole, kind.key(), paint);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, s)) = kept.iter().find(|(k, _)| *k == key) {
        return s.clone();
    }
    let model = match whole {
        true => driven_whole(kind, paint),
        false => driven(kind, paint),
    };
    let s = scene(&model.unwrap()).0;
    kept.push((key, s.clone()));
    s
}

#[cfg(test)]
pub(crate) fn driven_scene(kind: CarKind) -> glb::Scene {
    kept(false, kind, None)
}

/// A driven car's file as it was before the attachments had nodes: all of it in the body.
#[cfg(test)]
pub(crate) fn driven_scene_whole(kind: CarKind) -> glb::Scene {
    kept(true, kind, None)
}

#[cfg(test)]
pub(crate) fn driven_scene_in(kind: CarKind, paint: usize) -> glb::Scene {
    kept(false, kind, Some(paint))
}

/// Every model: `DIR/parked/KIND.glb` in the first palette colour, `DIR/cars/NAME.glb`.
fn save_all(dir: &Path) -> Result<(), String> {
    for k in VehicleKind::ALL {
        save(
            &parked(k, 0),
            &dir.join("parked").join(format!("{}.glb", k.name())),
        )?;
    }
    for k in CarKind::ALL {
        save_car(k, &dir.join("cars").join(format!("{}.glb", k.key())))?;
    }
    Ok(())
}

/// The export options of a checked command line, carried out (None: none given).
pub fn from_args(args: &[String]) -> Option<Result<(), String>> {
    let vehicle = crate::cli::value_and_file(args, "--export-vehicle");
    let car = crate::cli::value_and_file(args, "--export-car");
    let all = crate::cli::value(args, "--export-models");
    if vehicle.is_none() && car.is_none() && all.is_none() {
        return None;
    }
    let run = || {
        if let Some((what, out)) = vehicle {
            let (kind, colour) = vehicles::parse_show(&what)?;
            save(&parked(kind, colour), &PathBuf::from(out))?;
        }
        if let Some((what, out)) = car {
            let kind = CarKind::parse(&what).ok_or_else(|| format!("unknown car '{what}'"))?;
            save_car(kind, &PathBuf::from(out))?;
        }
        if let Some(dir) = all {
            save_all(&PathBuf::from(dir))?;
        }
        Ok(())
    };
    Some(run())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::options;
    use bevy::math::Affine3A;

    /// A corner to the bit: position, normal, linear colour (game axes, the part's frame).
    type Corner = ([u32; 3], [u32; 3], [u32; 4]);
    type Triangle = [Corner; 3];

    fn triangles(s: &Soup, base: [f32; 4]) -> Vec<Triangle> {
        let col = |i: usize| bits(std::array::from_fn(|k| s.col[i][k] * base[k]));
        let mut v: Vec<Triangle> = (0..s.pos.len())
            .step_by(3)
            .map(|t| std::array::from_fn(|k| (bits(s.pos[t + k]), bits(s.nor[t + k]), col(t + k))))
            .collect();
        v.sort_unstable();
        v
    }

    /// A node read back from a file.
    struct Read {
        name: String,
        at: Transform,
        triangles: Vec<Triangle>,
        materials: Vec<String>,
        /// The materials' roughness, in their order.
        roughness: Vec<f32>,
        extras: Option<serde_json::Value>,
        camera: Option<f32>,
    }

    /// The file read by the `gltf` crate, axes converted back.
    fn read(bytes: &[u8]) -> (gltf::Gltf, Vec<Read>) {
        let g = gltf::Gltf::from_slice(bytes).expect("a valid file");
        let bin = g.blob.clone().expect("a binary chunk");
        let nodes = g
            .nodes()
            .map(|n| {
                let (t, r, s) = n.transform().decomposed();
                let mut tris = Vec::new();
                let mut materials = Vec::new();
                let mut roughness = Vec::new();
                for p in n.mesh().iter().flat_map(|m| m.primitives()) {
                    let r = p.reader(|_| Some(&bin));
                    let pos: Vec<_> = r.read_positions().unwrap().map(axes::vector_back).collect();
                    let nor: Vec<_> = r.read_normals().unwrap().map(axes::vector_back).collect();
                    let base = p.material().pbr_metallic_roughness().base_color_factor();
                    let col: Option<Vec<_>> = r.read_colors(0).map(|c| c.into_rgba_f32().collect());
                    materials.push(p.material().name().unwrap().to_string());
                    roughness.push(p.material().pbr_metallic_roughness().roughness_factor());
                    let idx: Vec<u32> = r.read_indices().unwrap().into_u32().collect();
                    assert_eq!(idx.len() % 3, 0);
                    tris.extend(idx.chunks(3).map(|t| -> Triangle {
                        std::array::from_fn(|k| {
                            let i = t[k] as usize;
                            let c = col.as_ref().map_or([1.0; 4], |c| c[i]);
                            let c = std::array::from_fn(|k| c[k] * base[k]);
                            (bits(pos[i]), bits(nor[i]), bits(c))
                        })
                    }));
                }
                tris.sort_unstable();
                Read {
                    name: n.name().unwrap().to_string(),
                    at: Transform {
                        translation: axes::vector_back(t).into(),
                        rotation: axes::rotation_back(Quat::from_array(r)),
                        scale: axes::scale(s.into()),
                    },
                    triangles: tris,
                    materials,
                    roughness,
                    extras: n
                        .extras()
                        .as_ref()
                        .map(|e| serde_json::from_str(e.get()).unwrap()),
                    camera: n.camera().map(|c| match c.projection() {
                        gltf::camera::Projection::Perspective(p) => p.yfov(),
                        _ => panic!("a camera of another kind"),
                    }),
                }
            })
            .collect();
        (g, nodes)
    }

    fn named<'a>(nodes: &'a [Read], name: &str) -> &'a Read {
        nodes
            .iter()
            .find(|n| n.name == name)
            .unwrap_or_else(|| panic!("no node {name}"))
    }

    /// What holds for every file: names given once, one root, the bounds and counts as
    /// said, no image or texture.
    fn check_file(model: &Model) -> Vec<Read> {
        let (s, sum) = scene(model);
        let bytes = glb::write(&s);
        let (g, nodes) = read(&bytes);
        let n = &model.name;
        let unique = |v: Vec<&str>, what: &str| {
            let set: HashSet<&&str> = v.iter().collect();
            assert_eq!(set.len(), v.len(), "{n}: {what} named twice in {v:?}");
        };
        unique(nodes.iter().map(|n| n.name.as_str()).collect(), "nodes");
        unique(
            g.materials().map(|m| m.name().unwrap()).collect(),
            "materials",
        );
        assert_eq!(g.images().count() + g.textures().count(), 0);
        assert_eq!(g.scenes().next().unwrap().nodes().count(), 1);
        assert_eq!(nodes[0].name, *n);
        assert_eq!(nodes[0].at, Transform::IDENTITY);
        assert_eq!(nodes.len(), sum.nodes);
        assert_eq!(
            nodes.iter().map(|n| n.triangles.len()).sum::<usize>(),
            sum.triangles
        );
        for m in g.materials() {
            let (c, name) = (m.pbr_metallic_roughness(), m.name().unwrap());
            let matt = c.roughness_factor() >= MATT;
            assert_eq!(name.contains("_matt"), matt, "{n}: {name}");
            let c = c.base_color_factor();
            assert!(c.iter().all(|x| (0.0..=1.0).contains(x)), "{n}: {c:?}");
        }
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for r in &nodes {
            for c in r.triangles.iter().flatten() {
                let p = r.at.transform_point(c.0.map(f32::from_bits).into());
                (lo, hi) = (lo.min(p), hi.max(p));
            }
        }
        assert!(
            (lo - sum.lo).length() < 1e-5 && (hi - sum.hi).length() < 1e-5,
            "{n}: {lo} {hi}"
        );
        for p in &model.parts {
            // (Glass alone is glass, and vertex colours are where corners differ.)
            let r = nodes.iter().find(|r| r.name == p.name);
            for m in r.iter().flat_map(|r| &r.materials) {
                assert_eq!(
                    m.starts_with("glass"),
                    p.surface.glass,
                    "{n}: {} {m}",
                    p.name
                );
            }
        }
        nodes
    }

    /// Every parked kind: the names of the contract, and the file's triangles put in their
    /// places are the vehicle the game draws, to the bit.
    #[test]
    fn parked_files_hold_the_games_triangles() {
        for kind in VehicleKind::ALL {
            let colour = 0;
            let nodes = check_file(&parked(kind, colour));
            let bytes = || glb::write(&scene(&parked(kind, colour)).0);
            assert!(bytes() == bytes(), "{}: other bytes", kind.name());
            let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
            let want = [
                "body", "glass", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr",
            ];
            assert_eq!(names[1..7], want, "{}", kind.name());
            let more = &names[7..];
            assert!(more.iter().all(|n| contract::attachment(n)), "{more:?}");
            for (n, c) in WHEELS.iter().zip(vehicles::spec(kind).wheel_centres()) {
                assert_eq!(named(&nodes, n).at.translation, c, "{n}");
            }
            let mut body: Vec<Triangle> = nodes
                .iter()
                .filter(|n| n.name != "glass")
                .flat_map(|n| {
                    n.triangles.iter().map(|t| {
                        t.map(|(p, nor, c)| {
                            let p = Vec3::from(p.map(f32::from_bits)) + n.at.translation;
                            (bits(p.to_array()), nor, c)
                        })
                    })
                })
                .collect();
            // (-0 + 0 is 0: the game's own place for the body adds nothing.)
            let plain = |v: &mut Vec<Triangle>| {
                for c in v.iter_mut().flatten() {
                    c.0 = c.0.map(|b| (f32::from_bits(b) + 0.0).to_bits());
                }
                v.sort_unstable();
            };
            plain(&mut body);
            let vm = vehicles::build(kind, colour);
            let mut game = triangles(&soup(&vm.body), [1.0; 4]);
            plain(&mut game);
            assert!(body == game, "{}: body and wheels differ", kind.name());
            let glass = triangles(&soup(&vm.glass), [1.0; 4]);
            assert!(named(&nodes, "glass").triangles == glass, "{}", kind.name());
            assert!(names.iter().all(|n| !n.contains("part")));
            let paint = nodes
                .iter()
                .flat_map(|n| &n.materials)
                .any(|m| m == "paint");
            assert!(paint, "{}: no paint", kind.name());
        }
    }

    /// For each triangle of `b` (palette colour `colour`), whether its colour is another in
    /// the partner: the palette colour that gives the same shape and changes least (one
    /// that swaps a two-tone livery round changes the fixed colour too). None: no partner.
    fn against_partner(
        b: &MeshBuilder,
        colour: usize,
        build: impl Fn(usize) -> MeshBuilder,
    ) -> Option<Vec<bool>> {
        (0..PALETTE.len())
            .filter(|&o| o != colour)
            .map(build)
            .filter(|o| o.pos == b.pos)
            .map(|o| -> Vec<bool> {
                o.col
                    .chunks(3)
                    .zip(b.col.chunks(3))
                    .map(|(a, b)| a != b)
                    .collect()
            })
            .min_by_key(|v| v.iter().filter(|x| **x).count())
    }

    /// The colours (sRGB) that the rule (`paint_shade`) and the two builds do not agree on:
    /// paint by the rule alone, and by the two builds alone.
    fn disagreements(b: &MeshBuilder, colour: usize, diff: &[bool]) -> [Vec<[f32; 4]>; 2] {
        let s = soup(b);
        let mut out = [Vec::new(), Vec::new()];
        for (t, &d) in diff.iter().enumerate() {
            let [r, g, bl, _] = srgb(s.col[3 * t]);
            let rule = paint_shade([r, g, bl], PALETTE[colour].1).is_some();
            let c = b.col[3 * t];
            if rule != d && !out[d as usize].contains(&c) {
                out[d as usize].push(c);
            }
        }
        out
    }

    /// Paint told by its colour (`paint_shade`) against paint told by building the kind in
    /// two colours: the same triangles, in the colour every kind is exported in by
    /// default. In the others the colour alone can be wrong (the satin black of the trim is
    /// exactly half the anthracite paint): the export asks both, and calls paint only what
    /// is a shade of it and changes with it.
    #[test]
    fn paint_is_what_changes_with_the_paint() {
        let mut alone = Vec::new();
        for kind in VehicleKind::ALL {
            for colour in 0..PALETTE.len() {
                let build = |c: usize| vehicles::build_body(kind, c).body;
                let b = build(colour);
                let n = format!("{} {}", kind.name(), PALETTE[colour].0);
                let Some(diff) = against_partner(&b, colour, build) else {
                    alone.push(n);
                    continue;
                };
                let [rule_only, diff_only] = disagreements(&b, colour, &diff);
                if colour == 0 {
                    assert!(
                        rule_only.is_empty(),
                        "{n}: paint by its colour only: {rule_only:?}"
                    );
                    assert!(
                        diff_only.is_empty(),
                        "{n}: paint by two builds only: {diff_only:?}"
                    );
                }
                let model = parked_whole(kind, colour);
                let body = &model.parts[0];
                for (t, &d) in diff.iter().enumerate() {
                    let c = triangle_colour(body, t).expect("one colour");
                    let shade = paint_shade(srgb(c)[..3].try_into().unwrap(), model.paint);
                    let (role, name) = material_role(body, t, c, model.paint);
                    assert_eq!(role == Role::Paint, d && shade.is_some(), "{n}: {name}");
                }
            }
        }
        // (The city car's variants meet in these two paints only.)
        assert_eq!(alone, ["piera mustard", "piera dark_green"]);
    }

    /// What each model has on its body, in triangles, in every colour: a builder that moves a
    /// mirror out of its box, or puts something else in it, is found here. And the split loses
    /// nothing: the body and the parts taken out of it are the body that was, in their paint.
    #[test]
    fn attachments_of_the_models() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let found = |m: &Model| -> String {
            let on = m.parts.iter().filter(|p| contract::attachment(&p.name));
            on.map(|p| format!("{} {}", p.name, p.soup.pos.len() / 3))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let whole = |split: &Model, before: &Model, n: &str| {
            let all = |m: &Model| {
                let on = |p: &&Part| p.name == "body" || contract::attachment(&p.name);
                let mut v: Vec<(Triangle, Option<bool>)> = Vec::new();
                for p in m.parts.iter().filter(on) {
                    for t in 0..p.soup.pos.len() / 3 {
                        let s = p.only("one", |k| k == t).soup;
                        let paint = p.repainted.as_ref().map(|r| r[t]);
                        v.push((triangles(&s, p.surface.base)[0], paint));
                    }
                }
                v.sort_unstable();
                v
            };
            assert!(all(split) == all(before), "{n}: lost in the split");
        };
        for (kind, want) in [
            (VehicleKind::Piera, "mirror_l 12, wiper_l 2, wiper_r 2"),
            (VehicleKind::Berta, ""),
            (VehicleKind::Paciosa, "mirror_l 12, mirror_r 12"),
            (
                VehicleKind::Codamozza,
                "mirror_l 12, mirror_r 12, wiper_l 2, wiper_r 2, wiper_rear 2, tailpipe 12",
            ),
            (VehicleKind::Lepre, ""),
            (
                VehicleKind::Camoscio,
                "mirror_l 14, mirror_r 14, wiper_l 2, wiper_r 2, wiper_rear 2, tailpipe 8",
            ),
            (
                VehicleKind::Peperina,
                "mirror_l 14, mirror_r 14, wiper_front 2, wiper_rear 2, tailpipe 12",
            ),
        ] {
            for colour in 0..PALETTE.len() {
                let m = parked(kind, colour);
                assert_eq!(found(&m), want, "{} {}", kind.name(), PALETTE[colour].0);
            }
            whole(&parked(kind, 0), &parked_whole(kind, 0), kind.name());
        }
        for (kind, want) in [
            (CarKind::Scheggia, "hoop 40"),
            (CarKind::Piera, "mirror_l 12, wiper_l 2, wiper_r 2"),
            (
                CarKind::Peperina,
                "mirror_l 14, mirror_r 14, wiper_front 2, wiper_rear 2, tailpipe 12",
            ),
            (
                CarKind::Paciosa,
                "mirror_l 12, mirror_r 12, wiper_l 8, wiper_r 8, tailpipe 8",
            ),
            (
                CarKind::Bus,
                "mirror_l 32, mirror_r 32, wiper_l 8, wiper_r 8, tailpipe 8",
            ),
        ] {
            let m = driven(kind, None).unwrap();
            assert_eq!(found(&m), want, "{}", kind.key());
            whole(&m, &driven_whole(kind, None).unwrap(), kind.key());
        }
    }

    /// The mesh of an entity of the drawn car.
    fn entity_soup(w: &World, e: Entity) -> Soup {
        let mesh = w.get::<Mesh3d>(e).unwrap();
        mesh_soup(w.resource::<Assets<Mesh>>().get(&mesh.0).unwrap()).unwrap()
    }

    /// An entity's place in the car root's frame, from its own transform and its parents'.
    fn in_chassis(w: &World, root: Entity, mut e: Entity) -> Affine3A {
        let own = |e: Entity| w.get::<Transform>(e).unwrap().compute_affine();
        let mut at = own(e);
        while let Some(up) = w.get::<ChildOf>(e) {
            e = up.parent();
            if e == root {
                return at;
            }
            at = own(e) * at;
        }
        own(root).inverse() * at
    }

    fn root_of(w: &mut World) -> Entity {
        let mut q = w.query_filtered::<Entity, With<car_view::CarRoot>>();
        q.single(w).unwrap()
    }

    /// Every part the file must hold, asked of the drawn car and not of the exporter: its
    /// node's name, its entity, and its place in the chassis frame as drawn. (The needles
    /// are drawn at their reading and the lever leans to its gear: their place is the pivot
    /// they are drawn on, turned as at rest: straight up the dial, in neutral.)
    fn drawn_parts(w: &mut World) -> Vec<(String, Entity, Affine3A)> {
        use car_view::*;
        let root = root_of(w);
        let mut q = w.query_filtered::<Entity, (
            With<Mesh3d>,
            Without<LinkRod>,
            Without<TiedRod>,
            Without<DeDionTube>,
            Without<FrameVis>,
        )>();
        let mut all: Vec<Entity> = q.iter(w).collect();
        all.sort_by_key(|e| e.index_u32());
        let mut lamps: Vec<f32> = w.query::<&ShiftLamp>().iter(w).map(|l| l.rpm).collect();
        lamps.sort_by(f32::total_cmp);
        let assets = assets_of(w);
        let mut used: Vec<String> = Vec::new();
        let mut out = Vec::new();
        for e in all {
            let mat = &w.get::<MeshMaterial3d<StandardMaterial>>(e).unwrap().0;
            let trim = assets.cabin_mat.get(1) == Some(mat);
            let mut place = in_chassis(w, root, e);
            let mut rest = |centre: Vec3, base: Quat| {
                let at = Vec3::from(place.translation);
                assert!(at.distance(centre) < 1e-6, "off its pivot");
                place = Affine3A::from_rotation_translation(base, centre);
            };
            let name = if let Some(v) = w.get::<WheelVis>(e) {
                format!("wheel_{}", ["fl", "fr", "rl", "rr"][v.0])
            } else if let Some(v) = w.get::<CycleWing>(e) {
                format!("wing_{}", ["fl", "fr"][v.0])
            } else if let Some(v) = w.get::<DialNeedle>(e) {
                rest(v.centre, v.base);
                let speed = v.source == DialSource::Speed;
                if speed { "needle_speed" } else { "needle_revs" }.into()
            } else if let Some(v) = w.get::<ShiftLamp>(e) {
                let k = lamps.iter().position(|r| *r == v.rpm).unwrap();
                format!("shift_lamp_{}", k + 1)
            } else if w.get::<AxleVis>(e).is_some() {
                "axle_rear".into()
            } else if w.get::<SteeringWheelVis>(e).is_some() {
                "steering_wheel".into()
            } else if let Some(v) = w.get::<GearLeverVis>(e) {
                rest(v.pivot, v.base);
                "gear_lever".into()
            } else if let Some(v) = w.get::<RoofPart>(e) {
                let name = match v {
                    RoofPart::Fabric => "roof_fabric",
                    RoofPart::Lining => "roof_lining",
                    RoofPart::CabinClosed => "cabin_closed",
                    RoofPart::CabinOpen => "cabin_open",
                };
                format!("{name}{}", if trim { "_trim" } else { "" })
            } else if *mat == assets.glass_mat {
                "glass".into()
            } else if *mat == assets.body_mat && used.iter().all(|n| n != "body") {
                "body".into()
            } else {
                format!("cabin{}", if trim { "_trim" } else { "" })
            };
            if entity_soup(w, e).pos.is_empty() {
                continue;
            }
            used.push(name.clone());
            let name = match used.iter().filter(|n| **n == name).count() {
                1 => name,
                k => format!("{name}_{k}"),
            };
            out.push((name, e, place));
        }
        out
    }

    /// The model frame in the chassis frame, worked out from the physics and the vehicle's
    /// dimensions: the model's wheel centres on the physics' as they stand, or for the
    /// roadster the lowest point of its tyres.
    fn model_frame(w: &mut World, kind: CarKind) -> Vec3 {
        let root = root_of(w);
        if let Some(vehicle) = kind.def().body.vehicle() {
            let car = &w.resource::<crate::SimRes>().0.cars[0].car;
            let chassis = car.chassis_pose();
            let centre = |i: usize| {
                let c = (chassis.inverse() * car.wheel_pose(i)).translation.vector;
                Vec3::new(c.x as f32, c.y as f32, c.z as f32)
            };
            let stand = (0..4).map(centre).sum::<Vec3>() / 4.0;
            let model = vehicles::spec(vehicle).wheel_centres();
            let model = model.iter().sum::<Vec3>() / 4.0;
            return (stand - model) * Vec3::new(1.0, 1.0, 0.0);
        }
        let mut q = w.query_filtered::<Entity, With<car_view::WheelVis>>();
        let wheels: Vec<Entity> = q.iter(w).collect();
        let mut low = f32::INFINITY;
        for e in wheels {
            let at = in_chassis(w, root, e);
            for p in entity_soup(w, e).pos {
                low = low.min(at.transform_point3(p.into()).y);
            }
        }
        Vec3::new(0.0, low, 0.0)
    }

    /// The files' cars are those of a tool run (`--screenshot --car NAME`), as the docs
    /// say: the options, the car's parameters and where it stands.
    #[test]
    fn driven_cars_are_a_tool_runs() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for (kind, paint, engine, tyres) in [
            (CarKind::Scheggia, None, "", None),
            (CarKind::Piera, Some("red"), "", None),
            (CarKind::Peperina, Some("red"), "1.6c", Some("slick")),
            (CarKind::Paciosa, Some("mustard"), "", None),
            (CarKind::Bus, Some("sea_blue"), "", None),
        ] {
            let n = kind.key();
            let app = car_view::windowless(kind);
            let car = &app.world().resource::<crate::SimRes>().0.cars[0];
            // (What `main` does with the command line of a tool run.)
            let args: Vec<String> = ["7m", "--car", n].map(String::from).into();
            assert_eq!(crate::cars::from_args(&args, true), kind);
            let values = options::all_from_args(&args, true, kind);
            let mut run = crate::sim::Sim::new();
            options::start(&mut run, kind, &values);
            let run = &run.cars[0];
            assert_eq!(options::now(kind, car), values[kind as usize], "{n}");
            assert_eq!(
                format!("{:?}", car.car.params()),
                format!("{:?}", run.car.params()),
                "{n}"
            );
            assert_eq!(car.car.chassis_pose(), run.car.chassis_pose(), "{n}");
            let (p, model) = (car.car.params(), driven(kind, None).unwrap());
            println!(
                "{n}: paint {}, engine {}, tyres {:?}, roof open {:?}",
                PALETTE[kind.paint()].0,
                crate::control::engine_code(&p.engine),
                crate::tuning::tyres_of(kind, p).map(|s| s.key()),
                options::roof_open(kind)
            );
            if let Some(paint) = paint {
                let want = PALETTE.iter().find(|(name, _)| *name == paint).unwrap().1;
                assert_eq!(model.paint, want, "{n}");
            }
            if !engine.is_empty() {
                assert_eq!(crate::control::engine_code(&p.engine), engine, "{n}");
            }
            if tyres.is_some() {
                assert_eq!(
                    crate::tuning::tyres_of(kind, p).map(|s| s.key()),
                    tyres,
                    "{n}"
                );
            }
            assert_ne!(options::roof_open(kind), Some(true), "{n}");
        }
    }

    /// Every driven car: the names of the contract; each node holds the triangles
    /// of the entity it is named for, to the bit, and puts them where the game draws them,
    /// for every entity but those drawn from the physics; the camera at the driver's eyes;
    /// and the same bytes when written again.
    #[test]
    fn driven_files_hold_the_drawn_car() {
        use car_view::*;
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::cars::set_piera_sunroof(false);
        for kind in (CarKind::ALL.into_iter()).filter(|k| !k.def().body.is_a_file()) {
            let n = kind.key();
            let model = driven(kind, None).unwrap();
            let nodes = check_file(&model);
            for want in contract::driven(kind)
                .parts
                .into_iter()
                .chain(["camera_back"])
            {
                named(&nodes, want);
            }
            let stray: Vec<&str> = nodes
                .iter()
                .map(|n| n.name.as_str())
                .filter(|x| x.starts_with("part"))
                .collect();
            let order: Vec<&str> = nodes
                .iter()
                .map(|n| n.name.as_str())
                .filter(|x| x.starts_with("wheel_"))
                .collect();
            assert_eq!(order, WHEELS, "{n}: in the order they are spawned");
            assert!(
                stray.is_empty(),
                "{n}: parts with no name of their own: {stray:?}"
            );

            // The drawn car, asked anew: node by node, the entity it is, to the bit in its
            // own frame, and where the game puts it.
            let mut app = windowless(kind);
            let w = app.world_mut();
            let frame = model_frame(w, kind);
            let drawn = drawn_parts(w);
            // (What stands on the body is drawn in one mesh with it.)
            let on_body: Vec<&Read> = (nodes.iter())
                .filter(|n| contract::attachment(&n.name))
                .collect();
            assert!(!on_body.is_empty(), "{n}");
            assert_eq!(
                nodes.iter().filter(|n| !n.triangles.is_empty()).count() - on_body.len(),
                drawn.len(),
                "{n}: a node for each drawn part"
            );
            let mut low = f32::INFINITY;
            for (name, e, place) in drawn {
                let node = named(&nodes, &name);
                let mat = w.get::<MeshMaterial3d<StandardMaterial>>(e).unwrap();
                let mat = w
                    .resource::<Assets<StandardMaterial>>()
                    .get(&mat.0)
                    .unwrap();
                let mut soup = entity_soup(w, e);
                if name.starts_with("cabin_open") {
                    // (The daylight is the game's: the file has the faces' own colours.)
                    let lit = soup.clone();
                    without_daylight(&mut soup, PALETTE[kind.paint()].1).unwrap();
                    assert!(lit.col != soup.col, "{n} {name}: no daylight");
                }
                let game = triangles(&soup, mat.base_color.to_linear().to_f32_array());
                let mut held = node.triangles.clone();
                if name == "body" {
                    for on in &on_body {
                        assert_eq!(on.at, node.at, "{n} {}", on.name);
                        held.extend(&on.triangles);
                    }
                    held.sort_unstable();
                }
                assert!(held == game, "{n} {name}: the triangles differ");
                for (m, r) in node.materials.iter().zip(&node.roughness) {
                    assert_eq!(*r, mat.perceptual_roughness, "{n} {name}: {m}");
                }
                let place = Affine3A::from_translation(-frame) * place;
                let at = node.at.compute_affine();
                for (p, nor, _) in game.iter().flatten() {
                    let p = Vec3::from(p.map(f32::from_bits));
                    let nor = Vec3::from(nor.map(f32::from_bits));
                    let (here, there) = (at.transform_point3(p), place.transform_point3(p));
                    let turned = at.transform_vector3(nor) - place.transform_vector3(nor);
                    // (A part on its own stands tens of metres from the world's origin in
                    // f32: some hundredths of a millimetre.)
                    assert!(
                        here.distance(there) < 1e-4 && turned.length() < 1e-3,
                        "{n} {name}: a corner at {here}, drawn at {there}"
                    );
                    if name.starts_with("wheel_") {
                        low = low.min(here.y);
                    }
                }
            }
            // (Measured: 8 mm under the ground to 1 mm over it.)
            assert!(low.abs() < 0.01, "{n}: stands on the ground ({low})");
            let origin = &nodes[0].extras.as_ref().unwrap()["m7_chassis_origin"];
            let origin: Vec3 =
                axes::vector_back(std::array::from_fn(|k| origin[k].as_f64().unwrap() as f32))
                    .into();
            assert!((origin + frame).length() < 1e-4, "{n}: {origin}, {frame}");

            // The camera is at the driver's eyes and looks along the car, a little down.
            // (The field of view is this module's copy of `camera.rs`'s: this does not tie it
            // to it.)
            let eye = Vec3::from_array(kind.camera().eye) - frame;
            let g = named(&nodes, "camera_forward");
            let at = g.at.translation;
            assert!((at - eye).length() < 1e-4, "{n}: {at}, {eye}");
            assert_eq!(g.camera, Some(COCKPIT_FOV_DEG.to_radians()));
            let (s, _) = scene(&model);
            let c = s.nodes.iter().find(|n| n.name == "camera_forward").unwrap();
            let q = Quat::from_array(c.rotation);
            let (sin, cos) = crate::camera::COCKPIT_DOWN.sin_cos();
            let ahead = Vec3::from(axes::vector([cos, -sin, 0.0]));
            assert!((q * Vec3::NEG_Z - ahead).length() < 1e-6, "{n}: ahead");
            let right = Vec3::from(axes::vector([0.0, 0.0, 1.0]));
            assert!((q * Vec3::X - right).length() < 1e-6, "{n}: level");

            // Looking back it is where the cockpit camera ends its turn: behind the forward
            // one and nearer the middle, looking backwards as far under level.
            let cc = kind.camera();
            let (eye, look) = crate::camera::cockpit_seat(&cc, 1.0);
            let g = named(&nodes, "camera_back");
            let at = g.at.translation;
            assert!((at - (eye - frame)).length() < 1e-4, "{n}: {at}, {eye}");
            assert_eq!(g.camera, Some(COCKPIT_FOV_DEG.to_radians()));
            let c = s.nodes.iter().find(|n| n.name == "camera_back").unwrap();
            let q = Quat::from_array(c.rotation);
            for (own, what) in [(Vec3::NEG_Z, "back"), (Vec3::Y, "upright")] {
                let want = Vec3::from(axes::vector((look * own).to_array()));
                assert!((q * own - want).length() < 1e-6, "{n}: {what}");
            }
            // (The file's axes: the nose towards +Z, up +Y.)
            let gaze = q * Vec3::NEG_Z;
            assert!(gaze.z < -0.7 && (gaze.y + sin).abs() < 1e-5, "{n}: {gaze}");
            let ahead = named(&nodes, "camera_forward").at.translation;
            assert!(at.x < ahead.x && at.z.abs() < ahead.z.abs(), "{n}: {at}");

            for node in &nodes {
                let hide = node.name.starts_with("shift_lamp")
                    || node.name.starts_with("cabin_open")
                    || node.name == "roof_lining";
                let says = node.extras.as_ref().and_then(|e| e.get("m7_hidden"));
                let said = says == Some(&json!(true));
                assert_eq!(said, hide, "{n} {}", node.name);
            }

            let again = driven(kind, None).unwrap();
            assert!(
                glb::write(&scene(&again).0) == glb::write(&s),
                "{n}: other bytes the second time"
            );
        }
    }

    /// The driven cars' paint, told by its colour, against the body and the cabin part
    /// built with it in other palette colours.
    #[test]
    fn driven_paint_is_what_changes_with_the_paint() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for kind in CarKind::ALL {
            let car_view::Body::Vehicle(model, cabin) = &kind.def().body else {
                continue;
            };
            // (Its real place: some cabins keep it for the rest of the run, `eye` among its
            // readers.)
            let offset = model_frame(car_view::windowless(kind).world_mut(), kind);
            let colour = kind.paint();
            for part in ["body", "cabin"] {
                let build = |c: usize| {
                    let (vm, extra) = (cabin.build)(*model, c, offset);
                    if part == "body" {
                        vm.body
                    } else {
                        extra.unwrap_or_default()
                    }
                };
                let b = build(colour);
                if b.pos.is_empty() {
                    continue;
                }
                let n = format!("{} {part}", kind.key());
                let diff = against_partner(&b, colour, build).expect("a partner colour");
                let d = disagreements(&b, colour, &diff);
                assert_eq!(
                    d,
                    [Vec::<[f32; 4]>::new(), Vec::new()],
                    "{n}: by its colour, by two builds"
                );
            }
        }
    }
}
