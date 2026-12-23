//! Car models read from GLB files (`model_export` writes them, Blender edits them): the
//! file's nodes in the game's axes, checked against the names of `model_contract`, and a
//! parked kind made of it (`Parked`) that takes any paint.
//!
//! In this stage the models are built in code (`vehicles`) and a folder of files can stand
//! in for them, kind by kind: `--models DIR` or `M7_MODELS` (`install`, once at the start).
//! The driven cars' files are read here too and drawn by `model_car`.
//! `vehicles::build` and `build_body` ask here first, so whoever uses them draws the file.
//! A file with something wrong stops the run and says everything that is wrong with it.
//!
//! Read on the CPU, at once: the parked cars on `low` are merged into the buildings' mesh,
//! and the checks need the triangles.

use crate::cars::CarKind;
use crate::glb::axes;
use crate::meshes::MeshBuilder;
use crate::model_car::DrivenCar;
use crate::model_contract::{self as contract, Contract, MaterialIs};
use crate::vehicles::{self, VehicleKind, VehicleMesh, PALETTE};
use bevy::prelude::*;
use gltf::accessor::{DataType, Dimensions};
use gltf::Semantic;
use std::fmt;
use std::path::Path;
use std::sync::OnceLock;

/// Everything wrong with a file.
#[derive(Debug, PartialEq)]
pub struct ModelError {
    pub file: String,
    pub problems: Vec<String>,
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}: {}", self.file, self.problems.join("; "))
    }
}

/// A model as its file has it.
pub struct ModelFile {
    /// The file's name, for messages.
    pub file: String,
    /// Below the root.
    pub nodes: Vec<Node>,
    pub materials: Vec<Material>,
    /// The root's custom properties (glTF's `extras`), if it has any that can be read.
    pub extras: Option<serde_json::Value>,
}

/// A node below the root.
pub struct Node {
    pub name: String,
    /// In the model frame, the game's axes (its parents' places included).
    pub at: Transform,
    pub mesh: Triangles,
    /// As `ModelFile::extras`.
    pub extras: Option<serde_json::Value>,
}

/// A node's triangles, three corners each, in its own frame and the game's axes.
#[derive(Default)]
pub struct Triangles {
    pub pos: Vec<[f32; 3]>,
    pub nor: Vec<[f32; 3]>,
    /// Linear: the material's colour times the corner's own.
    pub col: Vec<[f32; 4]>,
    /// The corner's own colour alone (`COLOR_0`; white where the file has none).
    pub own: Vec<[f32; 4]>,
    /// For each triangle, its material (`ModelFile::materials`).
    pub material: Vec<usize>,
}

pub struct Material {
    pub is: MaterialIs,
    /// Linear.
    pub colour: [f32; 4],
    pub roughness: f32,
}

impl ModelFile {
    pub fn node(&self, name: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.name == name)
    }
}

/// How far from 1 a scale may be: 0.4 mm over the longest car.
const UNIT: f32 = 1e-4;

/// The file `bytes` (named `file` in messages), which must keep to `contract`.
pub fn read(file: &str, bytes: &[u8], contract: &Contract) -> Result<ModelFile, ModelError> {
    let fail = |problems| ModelError {
        file: file.into(),
        problems,
    };
    let (doc, bin) =
        parsed(bytes).map_err(|e| fail(vec![format!("not a GLB file that can be read: {e}")]))?;
    let bin = bin.as_slice();
    let mut bad: Vec<String> = Vec::new();
    let faults = data_faults(&doc, bin);
    if !faults.is_empty() {
        return Err(fail(faults));
    }
    let (images, textures) = (doc.images().count(), doc.textures().count());
    if images + textures > 0 {
        bad.push(format!(
            "{images} images and {textures} textures: a model has colours only"
        ));
    }

    let materials: Vec<Material> = doc
        .materials()
        .map(|m| {
            let name = m.name().unwrap_or_default().to_string();
            let is = contract::material(&name).unwrap_or_else(|e| {
                bad.push(e);
                MaterialIs::Fixed
            });
            Material {
                is,
                colour: m.pbr_metallic_roughness().base_color_factor(),
                roughness: m.pbr_metallic_roughness().roughness_factor(),
            }
        })
        .collect();

    // Each node's parent, own place and scale.
    let count = doc.nodes().count();
    let mut parent = vec![None; count];
    let mut shared = Vec::new();
    for n in doc.nodes() {
        for c in n.children() {
            if parent[c.index()].replace(n.index()).is_some() {
                shared.push(c.index());
            }
        }
    }
    let scene = doc.default_scene().or_else(|| doc.scenes().next());
    let top: Vec<usize> = scene
        .iter()
        .flat_map(|s| s.nodes())
        .map(|n| n.index())
        .collect();
    let names: Vec<String> = doc
        .nodes()
        .map(|n| n.name().unwrap_or_default().to_string())
        .collect();
    for i in shared {
        bad.push(format!("node \"{}\" has more than one parent", names[i]));
    }
    let own: Vec<(Transform, Vec3)> = doc
        .nodes()
        .map(|n| {
            place(&n).unwrap_or_else(|e| {
                bad.push(format!("node \"{}\" {e}", names[n.index()]));
                (Transform::IDENTITY, Vec3::ONE)
            })
        })
        .collect();
    let scaled = |i: usize| (own[i].1 - Vec3::ONE).abs().max_element() > UNIT;
    let extras = |n: &gltf::Node| {
        let text = n.extras().as_ref()?;
        serde_json::from_str(text.get()).ok()
    };
    let mut root_extras = None;
    let mut nodes = Vec::new();
    let mut corners = 0;
    for n in doc.nodes() {
        let (i, name) = (n.index(), &names[n.index()]);
        if scaled(i) {
            let s = own[i].1;
            bad.push(format!(
                "node \"{name}\" is scaled {:.3} x {:.3} x {:.3} (apply the scale to its mesh)",
                s.x, s.y, s.z
            ));
        }
        if names[..i].contains(name) {
            bad.push(format!("node \"{name}\" is there twice"));
        }
        // Its place in the model frame, up to the root.
        let mut at = own[i].0;
        let mut up = parent[i];
        let mut highest = i;
        let mut steps = 0;
        while let Some(p) = up {
            steps += 1;
            if steps > count {
                bad.push(format!("node \"{name}\" is its own parent"));
                break;
            }
            if n.mesh().is_some() && scaled(p) {
                bad.push(format!(
                    "node \"{name}\" is under the scaled node \"{}\"",
                    names[p]
                ));
            }
            at = own[p].0 * at;
            highest = p;
            up = parent[p];
        }
        let root = parent[i].is_none() && *name == contract.root;
        if up.is_none() && !top.contains(&highest) {
            bad.push(format!("node \"{name}\" is outside the file's scene"));
        }
        if root {
            root_extras = extras(&n);
            if n.mesh().is_some() {
                bad.push(format!("the root \"{name}\" has a mesh of its own"));
            }
            continue;
        }
        if !contract.knows(name) {
            bad.push(format!("unknown node \"{name}\""));
            continue;
        }
        if parent[i].is_none() {
            bad.push(format!(
                "node \"{name}\" stands beside the root (its parent must be \"{}\")",
                contract.root
            ));
        }
        nodes.push(Node {
            name: name.clone(),
            at,
            mesh: triangles(&n, bin, &materials, &mut corners, &mut bad),
            extras: extras(&n),
        });
    }
    for want in std::iter::once(&contract.root).chain(&contract.parts) {
        if !names.iter().any(|n| n == want) {
            bad.push(format!("no node \"{want}\""));
        }
    }
    if bad.is_empty() {
        Ok(ModelFile {
            file: file.into(),
            nodes,
            materials,
            extras: root_extras,
        })
    } else {
        Err(fail(bad))
    }
}

/// The file's JSON, checked (required members, and that every index points at something), and
/// its data.
fn parsed(bytes: &[u8]) -> Result<(gltf::Document, Vec<u8>), String> {
    let glb = gltf::Glb::from_slice(bytes).map_err(|e| e.to_string())?;
    let root = gltf::json::Root::from_slice(&glb.json).map_err(|e| e.to_string())?;
    // (The parser's own check looks the positions up before it has checked their index, and
    // panics when it is wrong: `primitive_validate_hook` in `gltf-json` 1.4.1.)
    let known = |i: usize| i < root.accessors.len();
    let mut used = root
        .meshes
        .iter()
        .flat_map(|m| &m.primitives)
        .flat_map(|p| p.attributes.values());
    if !used.all(|i| known(i.value())) {
        return Err("a mesh names data that is not in the file".into());
    }
    let doc = gltf::Document::from_json(root).map_err(|e| e.to_string())?;
    Ok((doc, glb.bin.unwrap_or_default().into_owned()))
}

/// A node's own place in the game's axes, and its scale in the file's; the error is what is
/// wrong with it.
fn place(n: &gltf::Node) -> Result<(Transform, Vec3), String> {
    let transform = n.transform();
    if let gltf::scene::Transform::Matrix { matrix } = &transform {
        let [x, y, z] = [0, 1, 2].map(|k| Vec4::from(matrix[k]).truncate());
        let (a, b, c) = (
            x.normalize_or_zero(),
            y.normalize_or_zero(),
            z.normalize_or_zero(),
        );
        // (Written so that a figure that is no number fails too.)
        let square = a.dot(b).abs().max(b.dot(c).abs()).max(c.dot(a).abs()) <= UNIT;
        let one = [a, b, c].iter().all(|v| v.length() > 0.5);
        let end = [0, 1, 2, 3].map(|k| matrix[k][3]) == [0.0, 0.0, 0.0, 1.0];
        if !(square && one && end) {
            return Err("has a matrix that is not a turn, a scale and a move (sheared)".into());
        }
    }
    let (t, r, s) = transform.decomposed();
    let (t, r, s) = (Vec3::from(t), Quat::from_array(r), Vec3::from(s));
    if !(t.is_finite() && r.is_finite() && s.is_finite()) {
        return Err("has a place that is not a number".into());
    }
    if (r.length() - 1.0).abs() > 1e-3 {
        return Err(format!(
            "has a turn that is no turn (a quaternion {:.3} long)",
            r.length()
        ));
    }
    let at = Transform::from_translation(axes::vector_back(t.into()).into())
        .with_rotation(axes::rotation_back(r.normalize()));
    Ok((at, s))
}

/// What is wrong with where the file's data is: the parser checks only the JSON.
fn data_faults(doc: &gltf::Document, bin: &[u8]) -> Vec<String> {
    let mut bad = Vec::new();
    for b in doc.buffers() {
        if let gltf::buffer::Source::Uri(uri) = b.source() {
            bad.push(if uri.starts_with("data:") {
                "its data is text in the JSON (a data: address): export it as one GLB".into()
            } else {
                format!("its data is in another file, \"{uri}\": export it as one GLB")
            });
        }
    }
    let short = |v: gltf::buffer::View| {
        v.offset()
            .checked_add(v.length())
            .is_none_or(|end| end > bin.len())
    };
    if bad.is_empty() && doc.views().any(short) {
        bad.push("its data is cut short".into());
    }
    bad
}

/// The most corners a file may ask to be read, in all its meshes: a hundred times the largest
/// kind's. (Many meshes may name the same data: the file's size does not bound them.)
const CORNERS: usize = 1_000_000;

/// Whether an accessor can be read as one of `kinds` (the parser reads it unchecked).
fn readable(
    a: &gltf::Accessor,
    kinds: &[(DataType, Dimensions)],
    wanted: &str,
) -> Result<(), String> {
    if a.sparse().is_some() {
        return Err("are sparse, which is not read".into());
    }
    let is = (a.data_type(), a.dimensions());
    if !kinds.contains(&is) {
        return Err(format!("are {:?} {:?}, not {wanted}", is.1, is.0));
    }
    if a.count() == 0 {
        return Err("are none".into());
    }
    let Some(v) = a.view() else {
        return Err("have no data".into());
    };
    let step = v.stride().unwrap_or(a.size());
    if step < a.size() {
        return Err(format!("overlap ({step} bytes apart, {} long)", a.size()));
    }
    let end = (a.count() - 1)
        .checked_mul(step)
        .and_then(|x| x.checked_add(a.size()))
        .and_then(|x| x.checked_add(a.offset()));
    if end.is_none_or(|end| end > v.length()) {
        return Err(format!("are cut short ({} said to be there)", a.count()));
    }
    Ok(())
}

/// A primitive's triangles, corner by corner; the error is what is wrong with it. `corners`
/// counts what the file has had read.
fn primitive(
    p: &gltf::Primitive,
    bin: &[u8],
    materials: &[Material],
    corners: &mut usize,
) -> Result<Triangles, String> {
    use DataType::{F32, U16, U32, U8};
    use Dimensions::{Scalar, Vec3 as V3, Vec4 as V4};
    if p.mode() != gltf::mesh::Mode::Triangles {
        return Err("a mesh that is not triangles".into());
    }
    let material = p.material().index().ok_or("faces without a material")?;
    let (Some(pos), Some(nor)) = (p.get(&Semantic::Positions), p.get(&Semantic::Normals)) else {
        return Err("a mesh without positions or normals".into());
    };
    let (col, idx) = (p.get(&Semantic::Colors(0)), p.indices());
    let said = |what: &str, r: Result<(), String>| r.map_err(|e| format!("its {what} {e}"));
    let floats = [(F32, V3)];
    said("positions", readable(&pos, &floats, "Vec3 F32"))?;
    said("normals", readable(&nor, &floats, "Vec3 F32"))?;
    if let Some(c) = &col {
        let kinds = [
            (U8, V3),
            (U16, V3),
            (F32, V3),
            (U8, V4),
            (U16, V4),
            (F32, V4),
        ];
        said(
            "corner colours",
            readable(c, &kinds, "Vec3 or Vec4 of U8, U16 or F32"),
        )?;
    }
    if let Some(i) = &idx {
        let kinds = [(U8, Scalar), (U16, Scalar), (U32, Scalar)];
        said("indices", readable(i, &kinds, "Scalar U8, U16 or U32"))?;
    }
    let count = pos.count();
    if nor.count() != count || col.as_ref().is_some_and(|c| c.count() != count) {
        return Err("a mesh whose positions, normals and colours are not as many".into());
    }
    let order = idx.as_ref().map_or(count, |i| i.count());
    *corners = corners.saturating_add(count.max(order));
    if *corners > CORNERS {
        return Err(format!("the file has more than {CORNERS} corners"));
    }

    let r = p.reader(|_| Some(bin));
    let unread = |what: &str| format!("its {what} cannot be read");
    let pos: Vec<_> = r
        .read_positions()
        .ok_or_else(|| unread("positions"))?
        .collect();
    let nor: Vec<_> = r.read_normals().ok_or_else(|| unread("normals"))?.collect();
    // (White and in a row only where the file has none, not where they cannot be read.)
    let own: Vec<[f32; 4]> = match col {
        Some(_) => r
            .read_colors(0)
            .ok_or_else(|| unread("corner colours"))?
            .into_rgba_f32()
            .collect(),
        None => vec![[1.0; 4]; count],
    };
    let order: Vec<usize> = match idx {
        Some(_) => r
            .read_indices()
            .ok_or_else(|| unread("indices"))?
            .into_u32()
            .map(|i| i as usize)
            .collect(),
        None => (0..count).collect(),
    };
    for (what, finite) in [
        ("positions", pos.iter().flatten().all(|x| x.is_finite())),
        ("normals", nor.iter().flatten().all(|x| x.is_finite())),
        (
            "corner colours",
            own.iter().flatten().all(|x| x.is_finite()),
        ),
    ] {
        if !finite {
            return Err(format!("some of its {what} are not numbers"));
        }
    }
    if !order.len().is_multiple_of(3) {
        return Err("a mesh whose last triangle is cut short".into());
    }
    if order.iter().any(|&i| i >= count) {
        return Err("a triangle on a corner that is not there".into());
    }
    let base = materials[material].colour;
    Ok(Triangles {
        pos: order.iter().map(|&i| axes::vector_back(pos[i])).collect(),
        nor: order.iter().map(|&i| axes::vector_back(nor[i])).collect(),
        col: order.iter().map(|&i| times(own[i], base)).collect(),
        own: order.iter().map(|&i| own[i]).collect(),
        material: vec![material; order.len() / 3],
    })
}

/// A node's triangles; what is wrong with them goes to `bad`.
fn triangles(
    n: &gltf::Node,
    bin: &[u8],
    materials: &[Material],
    corners: &mut usize,
    bad: &mut Vec<String>,
) -> Triangles {
    let mut out = Triangles::default();
    for p in n.mesh().iter().flat_map(|m| m.primitives()) {
        match primitive(&p, bin, materials, corners) {
            Ok(t) => {
                out.pos.extend(t.pos);
                out.nor.extend(t.nor);
                out.col.extend(t.col);
                out.own.extend(t.own);
                out.material.extend(t.material);
            }
            Err(e) => bad.push(format!("node \"{}\": {e}", n.name().unwrap_or_default())),
        }
    }
    out
}

fn times(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|k| a[k] * b[k])
}

pub(crate) fn linear(c: [f32; 4]) -> [f32; 4] {
    Color::srgba(c[0], c[1], c[2], c[3])
        .to_linear()
        .to_f32_array()
}

pub(crate) fn srgb(c: [f32; 4]) -> [f32; 4] {
    Color::linear_rgba(c[0], c[1], c[2], c[3])
        .to_srgba()
        .to_f32_array()
}

// ---- Painting ----------------------------------------------------------------------------

/// Triangles ready to be painted.
#[derive(Default)]
pub struct Painted {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    /// sRGB, as `MeshBuilder` has them; the painted corners' are set by `append_to`.
    col: Vec<[f32; 4]>,
    /// The painted corners: which, the share of the paint (sRGB) and the corner's own
    /// colour (linear).
    paint: Vec<(usize, f32, [f32; 4])>,
}

impl Painted {
    /// A node's triangles, put where `at` says.
    pub fn new(mesh: &Triangles, materials: &[Material], at: Transform) -> Painted {
        let share = |t: usize| match materials[t].is {
            MaterialIs::Paint(share) => Some(share),
            MaterialIs::Glass | MaterialIs::Fixed => None,
        };
        let turned = at.rotation != Quat::IDENTITY;
        let turn = |v: &[f32; 3]| match turned {
            true => at.rotation * Vec3::from(*v),
            false => Vec3::from(*v),
        };
        Painted {
            pos: (mesh.pos.iter())
                .map(|p| (turn(p) + at.translation).to_array())
                .collect(),
            nor: mesh.nor.iter().map(|v| turn(v).to_array()).collect(),
            col: mesh.col.iter().map(|c| srgb(*c)).collect(),
            paint: (0..mesh.pos.len())
                .filter_map(|i| Some((i, share(mesh.material[i / 3])?, mesh.own[i])))
                .collect(),
        }
    }

    pub fn append_to(&self, b: &mut MeshBuilder, paint: [f32; 4]) {
        let first = b.col.len();
        b.pos.extend_from_slice(&self.pos);
        b.nor.extend_from_slice(&self.nor);
        b.col.extend_from_slice(&self.col);
        for &(i, k, own) in &self.paint {
            let c = [paint[0] * k, paint[1] * k, paint[2] * k, paint[3]];
            b.col[first + i] = if own == [1.0; 4] {
                c
            } else {
                srgb(times(linear(c), own))
            };
        }
    }
}

// ---- Parked kinds --------------------------------------------------------------------------

/// A parked kind from its file, checked, for any paint.
pub struct Parked {
    body: Painted,
    wheels: [Painted; 4],
    glass: Painted,
}

/// How far a wheel's node may stand from the kind's wheel centre [m]. An assumption, from no
/// measurement: five hundred times what a file loses on its way through Blender (1e-5 m), and
/// small beside the gap round a tyre in its arch, so a wheel moved on purpose is caught (the
/// physics and the colliders keep to the kind's centres).
pub(crate) const WHEEL_OFF: f32 = 0.005;

impl Parked {
    /// The model in a file, against the kind's figures: its size, its wheels' places and
    /// its triangles.
    pub fn new(kind: VehicleKind, f: &ModelFile) -> Result<Parked, ModelError> {
        let mut bad = Vec::new();
        for (name, want) in contract::WHEELS
            .iter()
            .zip(vehicles::spec(kind).wheel_centres())
        {
            let Some(n) = f.node(name) else { continue };
            let off = (n.at.translation - want).abs();
            for (k, axis) in ["x", "y", "z"].iter().enumerate() {
                if off[k] > WHEEL_OFF {
                    bad.push(format!(
                        "{name} at {axis} {:.3}, the kind's is {:.3}",
                        n.at.translation[k], want[k]
                    ));
                }
            }
        }
        for n in f.nodes.iter().filter(|n| n.mesh.pos.is_empty()) {
            bad.push(format!("node \"{}\" has no triangles", n.name));
        }
        let part = |name: &str| match f.node(name) {
            Some(n) => Painted::new(&n.mesh, &f.materials, n.at),
            None => Painted::default(),
        };
        let made = Parked {
            body: part("body"),
            wheels: contract::WHEELS.map(part),
            glass: part("glass"),
        };
        let whole = made.vehicle(0, true);
        let (tris, budget) = (whole.triangles(), vehicles::budget(kind));
        if tris > budget {
            bad.push(format!("{tris} triangles, the kind's budget is {budget}"));
        }
        bad.extend(vehicles::size_faults(kind, &whole));
        if bad.is_empty() {
            Ok(made)
        } else {
            Err(ModelError {
                file: f.file.clone(),
                problems: bad,
            })
        }
    }

    /// The vehicle in palette colour `colour`, with its wheels or without
    /// (`vehicles::build`, `build_body`).
    pub fn vehicle(&self, colour: usize, wheels: bool) -> VehicleMesh {
        let paint = PALETTE[colour % PALETTE.len()].1;
        let mut vm = vehicles::new_mesh(wheels);
        self.body.append_to(&mut vm.body, paint);
        if wheels {
            for w in &self.wheels {
                w.append_to(&mut vm.body, paint);
            }
        }
        self.glass.append_to(&mut vm.glass, paint);
        vm
    }
}

// ---- The folder of files -------------------------------------------------------------------

/// The models read from files.
#[derive(Default)]
pub struct Registry {
    parked: Vec<(VehicleKind, Parked)>,
    cars: Vec<DrivenCar>,
}

impl Registry {
    #[cfg(test)]
    pub(crate) fn of(car: DrivenCar) -> Registry {
        Registry {
            cars: vec![car],
            ..Default::default()
        }
    }

    /// The vehicle from its file, if there is one for the kind.
    pub fn vehicle(&self, kind: VehicleKind, colour: usize, wheels: bool) -> Option<VehicleMesh> {
        let (_, p) = self.parked.iter().find(|(k, _)| *k == kind)?;
        Some(p.vehicle(colour, wheels))
    }

    /// The driven car from its file, if there is one for it (`car_view`).
    pub fn car(&self, kind: CarKind) -> Option<&DrivenCar> {
        self.cars.iter().find(|c| c.kind == kind)
    }
}

/// This run's. Set once, before anything is drawn; a run (or a test) that does not set it
/// builds every kind in code.
static FROM_FILES: OnceLock<Registry> = OnceLock::new();

/// This run's models from files, if it has any (`vehicles::assemble`, `car_view::DrawnAs`).
pub fn in_use() -> Option<&'static Registry> {
    FROM_FILES.get()
}

/// The folder of models for this run: `--models DIR`, else `M7_MODELS`.
pub fn folder(args: &[String]) -> Option<String> {
    crate::cli::value(args, "--models")
        .or_else(|| std::env::var("M7_MODELS").ok())
        .filter(|d| !d.is_empty())
}

/// The names in a folder that end in `.glb`, sorted (a broken link's too; none if there is no
/// such folder).
fn glb_names(dir: &Path) -> Result<Vec<String>, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let mut names = Vec::new();
    for e in entries {
        let e = e.map_err(|e| format!("{}: {e}", dir.display()))?;
        let name = e.file_name().to_string_lossy().into_owned();
        // (macOS leaves `._NAME` files beside others on some disks.)
        if name.to_lowercase().ends_with(".glb") && !name.starts_with('.') {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// The models of a folder, each named in `names`, read and checked by `make`: it is given the
/// index in `names`, the file's name and its bytes, and says what to print of it. (Each on a
/// thread of its own: a car's file is checked against the car's physics, built for it.)
fn load_each<T: Send>(
    dir: &Path,
    names: &[&str],
    wrong: &mut Vec<String>,
    make: impl Fn(usize, &str, &[u8]) -> Result<(T, String), ModelError> + Sync,
) -> Vec<T> {
    let (mut out, mut found) = (Vec::new(), Vec::new());
    let files = glb_names(dir).unwrap_or_else(|e| {
        wrong.push(e);
        Vec::new()
    });
    for file in files {
        let path = dir.join(&file);
        let name = path.display().to_string();
        // (Compared as listed: a disk that takes `Saloon.glb` for `saloon.glb` is not asked.)
        let Some(i) = names.iter().position(|n| file == format!("{n}.glb")) else {
            wrong.push(format!(
                "{name}: not a name of a model here (NAME.glb, NAME one of {})",
                names.join(", ")
            ));
            continue;
        };
        found.push((i, path, name));
    }
    let one = |i: usize, path: &Path, name: &str| {
        let start = std::time::Instant::now();
        let bytes = std::fs::read(path).map_err(|e| format!("{name}: cannot be read: {e}"))?;
        let (made, said) = make(i, name, &bytes).map_err(|e| e.to_string())?;
        let ms = start.elapsed().as_secs_f64() * 1e3;
        Ok((
            made,
            format!("{name}: {said}, read and checked in {ms:.2} ms"),
        ))
    };
    let all: Vec<Result<(T, String), String>> = std::thread::scope(|s| {
        let each: Vec<_> = (found.iter())
            .map(|(i, path, name)| s.spawn(|| one(*i, path, name)))
            .collect();
        each.into_iter()
            .map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    for made in all {
        match made {
            Ok((made, line)) => {
                println!("{line}");
                out.push(made);
            }
            Err(e) => wrong.push(e),
        }
    }
    out
}

/// Read `DIR/parked/KIND.glb` and `DIR/cars/CAR.glb` for every kind and every car that has
/// one, a line printed for each. Any other `.glb` there, or in `DIR` itself, is an error: it
/// would be left out unnoticed.
pub fn load(dir: &Path) -> Result<Registry, String> {
    let (parked, cars) = (dir.join("parked"), dir.join("cars"));
    let folders = format!("{} and {}", parked.display(), cars.display());
    let mut wrong: Vec<String> = glb_names(dir)?
        .iter()
        .map(|n| format!("{}: models are read from {folders}", dir.join(n).display()))
        .collect();
    let kinds = VehicleKind::ALL.map(|k| k.name());
    let keys = CarKind::ALL.map(|k| k.key());
    let out = Registry {
        parked: load_each(&parked, &kinds, &mut wrong, |i, name, bytes| {
            let kind = VehicleKind::ALL[i];
            let f = read(name, bytes, &contract::parked(kind))?;
            let p = Parked::new(kind, &f)?;
            let said = format!("{} triangles", p.vehicle(0, true).triangles());
            Ok(((kind, p), said))
        }),
        cars: load_each(&cars, &keys, &mut wrong, |i, name, bytes| {
            let kind = CarKind::ALL[i];
            let f = read(name, bytes, &contract::driven(kind))?;
            DrivenCar::new(kind, &f)
        }),
    };
    if !wrong.is_empty() {
        return Err(wrong.join("\n"));
    }
    if out.parked.is_empty() && out.cars.is_empty() {
        return Err(format!(
            "no model in {folders} (parked: {}; cars: {})",
            kinds.join(", "),
            keys.join(", ")
        ));
    }
    if !out.cars.is_empty() {
        println!("{}", crate::model_car::STAYS_CODE);
    }
    Ok(out)
}

/// Take the models of `dir` for the rest of the run.
pub fn install(dir: &Path) -> Result<(), String> {
    let models = load(dir)?;
    FROM_FILES
        .set(models)
        .map_err(|_| "the models are already read".to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::glb;
    use crate::model_export::{driven_scene, parked_scene};
    use serde_json::{json, Value};

    /// How far a colour may be from the code's [sRGB]: the file keeps the linear colour in
    /// f32, and going there and back (and a shade found as a share of the paint) loses some
    /// of the last bits. A 2000th of a step of an 8-bit picture.
    const COLOUR: f32 = 2e-6;

    fn parked_file(kind: VehicleKind, colour: usize) -> Parked {
        let bytes = glb::write(&parked_scene(kind, colour));
        let f = read("test.glb", &bytes, &contract::parked(kind)).unwrap_or_else(|e| panic!("{e}"));
        Parked::new(kind, &f).unwrap_or_else(|e| panic!("{e}"))
    }

    /// The same triangles in any order: places and normals to the bit, colours within
    /// `COLOUR`. The largest difference in colour.
    pub(crate) fn same(a: &MeshBuilder, b: &MeshBuilder, what: &str) -> f32 {
        type Key = Vec<(u32, u32, u32)>;
        let sorted = |m: &MeshBuilder| {
            let mut v: Vec<(Key, Vec<i32>, usize)> = (0..m.pos.len() / 3)
                .map(|t| {
                    let r = 3 * t..3 * t + 3;
                    // (+ 0: a -0 is a 0.)
                    let bits = |v: &[f32; 3]| {
                        let [x, y, z] = v.map(|x| (x + 0.0).to_bits());
                        (x, y, z)
                    };
                    let key = m.pos[r.clone()].iter().chain(&m.nor[r.clone()]).map(bits);
                    // (Two triangles in one place: told apart by their colours.)
                    let col = m.col[r].iter().flatten().map(|c| (c * 1e3).round() as i32);
                    (key.collect(), col.collect(), t)
                })
                .collect();
            v.sort_unstable();
            v
        };
        let (x, y) = (sorted(a), sorted(b));
        assert_eq!(x.len(), y.len(), "{what}: triangles");
        let mut most = 0.0f32;
        for ((k, _, s), (l, _, t)) in x.iter().zip(&y) {
            assert!(k == l, "{what}: a triangle at {:?}", &a.pos[3 * s]);
            for i in 0..3 {
                let d = Vec4::from(a.col[3 * s + i]) - Vec4::from(b.col[3 * t + i]);
                most = most.max(d.abs().max_element());
            }
        }
        assert!(most <= COLOUR, "{what}: a colour {most} off");
        most
    }

    fn same_vehicle(a: &VehicleMesh, b: &VehicleMesh, what: &str) -> f32 {
        assert_eq!(a.wheels, b.wheels);
        same(&a.body, &b.body, &format!("{what} body")).max(same(
            &a.glass,
            &b.glass,
            &format!("{what} glass"),
        ))
    }

    /// Written and read, every kind in every paint is the one built in code, with its
    /// wheels and without.
    #[test]
    fn files_are_the_vehicles_built_in_code() {
        let mut most = 0.0f32;
        for kind in VehicleKind::ALL {
            for colour in 0..PALETTE.len() {
                let p = parked_file(kind, colour);
                let n = format!("{} {}", kind.name(), PALETTE[colour].0);
                most = most
                    .max(same_vehicle(
                        &p.vehicle(colour, true),
                        &vehicles::build(kind, colour),
                        &n,
                    ))
                    .max(same_vehicle(
                        &p.vehicle(colour, false),
                        &vehicles::build_body(kind, colour),
                        &n,
                    ));
            }
        }
        println!("largest difference in colour {most:e} (sRGB)");
    }

    /// What of a kind follows the colour's number in code, beside the paint: a file has the
    /// one it was written with.
    pub(crate) fn variant(kind: VehicleKind, colour: usize) -> Vec<bool> {
        match kind {
            VehicleKind::CityCar => {
                let (a, b, c) = vehicles::city_variant(colour);
                vec![a, b, c]
            }
            VehicleKind::Saloon => vec![vehicles::vinyl_roof(kind, colour)],
            VehicleKind::Hatchback | VehicleKind::Hatchback4x4 => {
                let (a, b, c) = vehicles::hatch_variant(colour);
                vec![a, b, c]
            }
            VehicleKind::CupHatchback => {
                let (front, first, _) = vehicles::cup_livery(colour);
                vec![front, first == PALETTE[colour].1]
            }
            VehicleKind::Van | VehicleKind::SportSaloon => Vec::new(),
        }
    }

    /// One file in every paint: written in one colour and painted in another of the same
    /// variant, it is the vehicle built in that one.
    #[test]
    fn one_file_takes_every_paint() {
        let mut most = 0.0f32;
        for kind in VehicleKind::ALL {
            let mut pairs = 0;
            for a in 0..PALETTE.len() {
                let p = parked_file(kind, a);
                for b in (0..PALETTE.len()).filter(|&b| b != a) {
                    if variant(kind, a) != variant(kind, b) {
                        continue;
                    }
                    let n = format!("{} {} as {}", kind.name(), PALETTE[a].0, PALETTE[b].0);
                    most = most.max(same_vehicle(
                        &p.vehicle(b, true),
                        &vehicles::build(kind, b),
                        &n,
                    ));
                    pairs += 1;
                }
            }
            println!("{}: {pairs} pairs of paints", kind.name());
            assert!(pairs > 0, "{}", kind.name());
        }
        println!("largest difference in colour {most:e} (sRGB)");
    }

    /// The colours of the paint materials in the file are a preview: another colour on any
    /// of them, or on all, changes nothing in the game.
    #[test]
    fn paint_colours_in_the_file_change_nothing() {
        let kind = VehicleKind::Saloon;
        let mut s = parked_scene(kind, 0);
        let painted = |m: &glb::Material| m.name.starts_with("paint");
        assert!(s.materials.iter().filter(|m| painted(m)).count() > 1);
        for only in ["paint", ""] {
            for m in s.materials.iter_mut().filter(|m| painted(m)) {
                if only.is_empty() || m.name == only {
                    m.colour = [0.9, 0.01, 0.4, 1.0];
                }
            }
            let f = read("t.glb", &glb::write(&s), &contract::parked(kind)).unwrap();
            let p = Parked::new(kind, &f).unwrap();
            same_vehicle(&p.vehicle(6, true), &vehicles::build(kind, 6), "recoloured");
        }
    }

    /// The shares the models built in code use, and that every colour of every file is
    /// within glTF's range.
    #[test]
    fn shares_of_the_paint() {
        let mut names = std::collections::BTreeSet::new();
        for kind in VehicleKind::ALL {
            for colour in 0..PALETTE.len() {
                for m in parked_scene(kind, colour).materials {
                    let n = format!("{} {}: {}", kind.name(), PALETTE[colour].0, m.name);
                    assert!(m.colour.iter().all(|x| (0.0..=1.0).contains(x)), "{n}");
                    if m.name.starts_with("paint") {
                        names.insert(m.name);
                    }
                }
            }
        }
        println!("parked: {names:?}");
        let longest = names.iter().map(|n| n.len()).max();
        assert_eq!(longest, Some("paint_000".len()), "{names:?}");
    }

    /// The driven cars' files keep to the contract too.
    #[test]
    fn driven_files_keep_to_the_contract() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for kind in CarKind::ALL {
            let bytes = glb::write(&driven_scene(kind));
            if let Err(e) = read(kind.key(), &bytes, &contract::driven(kind)) {
                panic!("{e}");
            }
        }
    }

    /// What reading and checking `s` as `kind` says.
    fn refused(kind: VehicleKind, bytes: &[u8]) -> String {
        read("saloon.glb", bytes, &contract::parked(kind))
            .and_then(|f| Parked::new(kind, &f))
            .err()
            .expect("refused")
            .to_string()
    }

    /// The file with its JSON changed.
    fn with_json(bytes: &[u8], edit: impl FnOnce(&mut Value)) -> Vec<u8> {
        let size = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let mut v: Value = serde_json::from_slice(&bytes[20..20 + size]).unwrap();
        edit(&mut v);
        let mut text = serde_json::to_vec(&v).unwrap();
        text.resize(text.len().next_multiple_of(4), b' ');
        let rest = &bytes[20 + size..];
        let mut out = b"glTF\x02\0\0\0".to_vec();
        out.extend(((20 + text.len() + rest.len()) as u32).to_le_bytes());
        out.extend((text.len() as u32).to_le_bytes());
        out.extend(b"JSON");
        out.extend(&text);
        out.extend(rest);
        out
    }

    /// Each refusal and its message.
    #[test]
    fn wrong_files_say_what_is_wrong() {
        let kind = VehicleKind::Saloon;
        type Edit = fn(&mut glb::Scene);
        fn node(s: &mut glb::Scene, n: &str) -> usize {
            s.nodes.iter().position(|x| x.name == n).unwrap()
        }
        let cases: [(&str, Edit, &[&str]); 12] = [
            (
                "a wheel renamed",
                |s| {
                    let i = node(s, "wheel_rl");
                    s.nodes[i].name = "Cube.001".into();
                },
                &[
                    "saloon.glb: ",
                    "no node \"wheel_rl\"",
                    "unknown node \"Cube.001\"",
                ],
            ),
            (
                "a wheel moved 15 mm back and 6 mm up",
                |s| {
                    // (glTF's axes: up is Y and forward is Z)
                    let i = node(s, "wheel_fl");
                    s.nodes[i].translation[2] -= 0.015;
                    s.nodes[i].translation[1] += 0.006;
                },
                &[
                    "wheel_fl at x 1.360, the kind's is 1.375",
                    "wheel_fl at y 0.301, the kind's is 0.295",
                ],
            ),
            (
                "too long",
                |s| {
                    for p in &mut s.meshes[0].primitives {
                        p.pos.iter_mut().for_each(|v| v[2] *= 1.02);
                    }
                },
                &["length 4.358, the kind's is 4.270"],
            ),
            (
                "too many triangles",
                |s| {
                    let p = &mut s.meshes[0].primitives[0];
                    for _ in 0..20 {
                        p.pos.extend_from_within(..30);
                        p.nor.extend_from_within(..30);
                    }
                },
                &["1602 triangles, the kind's budget is 1500"],
            ),
            (
                "a material of Blender's",
                |s| s.materials[1].name = "Material".into(),
                &["material \"Material\" is not in the contract"],
            ),
            (
                "a scaled part",
                |s| {
                    let i = node(s, "body");
                    s.nodes[i].scale = [1.0, 1.1, 1.0];
                },
                &["node \"body\" is scaled 1.000 x 1.100 x 1.000"],
            ),
            (
                "a scaled root",
                |s| s.nodes[0].scale = [2.0; 3],
                &[
                    "node \"saloon\" is scaled 2.000",
                    "node \"glass\" is under the scaled node \"saloon\"",
                ],
            ),
            (
                "another root",
                |s| s.nodes[0].name = "Scene".into(),
                &["unknown node \"Scene\"", "no node \"saloon\""],
            ),
            (
                "a part twice",
                |s| {
                    let i = node(s, "wheel_rr");
                    s.nodes[i].name = "wheel_rl".into();
                },
                &["node \"wheel_rl\" is there twice", "no node \"wheel_rr\""],
            ),
            (
                "a part without a mesh",
                |s| {
                    let i = node(s, "glass");
                    s.nodes[i].mesh = None;
                },
                &["node \"glass\" has no triangles"],
            ),
            (
                "raised",
                |s| s.nodes[0].translation[1] = 0.004,
                // (Under the limits of the ground and the wheels.)
                &[],
            ),
            (
                "raised more",
                |s| s.nodes[0].translation[1] = 0.03,
                &["wheel_rr at y 0.325", "stands 0.030 m from the ground"],
            ),
        ];
        for (what, edit, want) in cases {
            let mut s = parked_scene(kind, 0);
            edit(&mut s);
            let bytes = glb::write(&s);
            if want.is_empty() {
                let f = read("saloon.glb", &bytes, &contract::parked(kind)).unwrap();
                assert!(Parked::new(kind, &f).is_ok(), "{what}");
                continue;
            }
            let said = refused(kind, &bytes);
            println!("{what}: {said}");
            for w in want {
                assert!(said.contains(w), "{what}: no '{w}' in: {said}");
            }
        }
        let good = glb::write(&parked_scene(kind, 0));
        let picture = with_json(&good, |v| {
            v["images"] = json!([{ "mimeType": "image/png", "bufferView": 0 }]);
            v["textures"] = json!([{ "source": 0 }]);
        });
        let said = refused(kind, &picture);
        assert!(said.contains("1 images and 1 textures"), "{said}");
    }

    /// Every number of a file's JSON replaced by awkward ones in turn, and the file cut at
    /// many places: read or refused, never a panic.
    #[test]
    fn spoilt_files_are_refused_not_a_panic() {
        let kind = VehicleKind::Van;
        let good = glb::write(&parked_scene(kind, 0));
        fn numbers(v: &Value, at: String, out: &mut Vec<String>) {
            match v {
                Value::Number(_) => out.push(at),
                Value::Array(a) => {
                    // (The first few of a long list are like the rest.)
                    for (i, x) in a.iter().enumerate().take(8) {
                        numbers(x, format!("{at}/{i}"), out);
                    }
                }
                Value::Object(o) => o
                    .iter()
                    .for_each(|(k, x)| numbers(x, format!("{at}/{k}"), out)),
                _ => {}
            }
        }
        let mut places = Vec::new();
        with_json(&good, |v| numbers(v, String::new(), &mut places));
        let mut tried = 0;
        for at in &places {
            for x in [
                json!(0),
                json!(1),
                json!(3),
                json!(5120),
                json!(5123),
                json!(5125),
                json!(5126),
                json!(1_000_000_000u64),
                json!(u64::MAX),
                json!(-1),
                json!(1e38),
            ] {
                let bytes = with_json(&good, |v| *v.pointer_mut(at).unwrap() = x.clone());
                let _ =
                    read("t.glb", &bytes, &contract::parked(kind)).map(|f| Parked::new(kind, &f));
                tried += 1;
            }
        }
        for n in (0..good.len()).step_by(997) {
            assert!(
                read("t.glb", &good[..n], &contract::parked(kind)).is_err(),
                "{n}"
            );
        }
        println!("{} numbers, {tried} files", places.len());
        assert!(places.len() > 100);
    }

    /// Data that cannot be read as what it stands for: each its message.
    #[test]
    fn wrong_data_says_what_is_wrong() {
        let kind = VehicleKind::Saloon;
        let mut s = parked_scene(kind, 0);
        // (Colours on the first mesh, for the cases about them.)
        for p in &mut s.meshes[0].primitives {
            p.col = Some(vec![[1.0; 4]; p.pos.len()]);
        }
        let good = glb::write(&s);
        assert!(read("t.glb", &good, &contract::parked(kind)).is_ok());
        // The accessor of the first mesh's first primitive.
        fn acc<'a>(v: &'a mut Value, what: &str) -> &'a mut Value {
            let p = &v["meshes"][0]["primitives"][0];
            let i = match what {
                "indices" => &p["indices"],
                _ => &p["attributes"][what],
            };
            let i = i.as_u64().unwrap() as usize;
            &mut v["accessors"][i]
        }
        fn view<'a>(v: &'a mut Value, what: &str) -> &'a mut Value {
            let i = acc(v, what)["bufferView"].as_u64().unwrap() as usize;
            &mut v["bufferViews"][i]
        }
        type Edit = fn(&mut Value);
        let cases: [(&str, Edit); 21] = [
            ("its positions overlap (4 bytes apart, 12 long)", |v| {
                view(v, "POSITION")["byteStride"] = json!(4)
            }),
            (
                "its corner colours are Vec2 F32, not Vec3 or Vec4 of U8, U16 or F32",
                |v| acc(v, "COLOR_0")["type"] = json!("VEC2"),
            ),
            (
                "its indices are Scalar F32, not Scalar U8, U16 or U32",
                |v| acc(v, "indices")["componentType"] = json!(5126),
            ),
            ("its positions are Vec3 I16, not Vec3 F32", |v| {
                acc(v, "POSITION")["componentType"] = json!(5122)
            }),
            ("its normals are Vec4 F32, not Vec3 F32", |v| {
                acc(v, "NORMAL")["type"] = json!("VEC4")
            }),
            ("its positions are none", |v| {
                acc(v, "POSITION")["count"] = json!(0)
            }),
            ("its indices are none", |v| {
                acc(v, "indices")["count"] = json!(0)
            }),
            ("its positions are sparse, which is not read", |v| {
                let a = acc(v, "POSITION").as_object_mut().unwrap();
                a.remove("bufferView");
                a.insert("count".into(), json!(4_000_000_000u64));
                a.insert(
                    "sparse".into(),
                    json!({
                        "count": 1,
                        "indices": { "bufferView": 0, "componentType": 5125 },
                        "values": { "bufferView": 0 },
                    }),
                );
            }),
            ("bufferView: Missing data", |v| {
                acc(v, "NORMAL")
                    .as_object_mut()
                    .unwrap()
                    .remove("bufferView");
            }),
            ("bufferView: Missing data", |v| {
                acc(v, "COLOR_0")
                    .as_object_mut()
                    .unwrap()
                    .remove("bufferView");
            }),
            ("bufferView: Missing data", |v| {
                acc(v, "indices")
                    .as_object_mut()
                    .unwrap()
                    .remove("bufferView");
            }),
            (
                "its positions are cut short (4000000000 said to be there)",
                |v| acc(v, "POSITION")["count"] = json!(4_000_000_000u64),
            ),
            (
                "a mesh whose positions, normals and colours are not as many",
                |v| acc(v, "NORMAL")["count"] = json!(3),
            ),
            ("a mesh names data that is not in the file", |v| {
                v["meshes"][0]["primitives"][0]["attributes"]["POSITION"] = json!(5120)
            }),
            ("a mesh whose last triangle is cut short", |v| {
                acc(v, "indices")["count"] = json!(4)
            }),
            ("a triangle on a corner that is not there", |v| {
                for what in ["POSITION", "NORMAL", "COLOR_0"] {
                    acc(v, what)["count"] = json!(3);
                }
            }),
            ("a mesh that is not triangles", |v| {
                v["meshes"][0]["primitives"][0]["mode"] = json!(1)
            }),
            ("a mesh without positions or normals", |v| {
                let a = v["meshes"][0]["primitives"][0]["attributes"].as_object_mut();
                a.unwrap().remove("NORMAL");
            }),
            ("faces without a material", |v| {
                let p = v["meshes"][0]["primitives"][0].as_object_mut();
                p.unwrap().remove("material");
            }),
            ("its data is in another file, \"saloon.bin\"", |v| {
                v["buffers"][0]["uri"] = json!("saloon.bin")
            }),
            ("its data is text in the JSON (a data: address)", |v| {
                v["buffers"][0]["uri"] = json!("data:application/octet-stream;base64,AAAA")
            }),
        ];
        for (want, edit) in cases {
            let said = refused(kind, &with_json(&good, edit));
            assert!(said.contains(want), "no '{want}' in: {said}");
        }
        let short = with_json(&good, |v| {
            v["bufferViews"][0]["byteLength"] = json!(99_999_999)
        });
        let said = refused(kind, &short);
        assert!(said.contains("its data is cut short"), "{said}");
        let said = refused(kind, b"solid saloon");
        assert!(said.contains("not a GLB file that can be read"), "{said}");

        // Many primitives on the same data: the count is bounded, whatever the file's size.
        let many = with_json(&good, |v| {
            let p = v["meshes"][0]["primitives"][0].clone();
            v["meshes"][0]["primitives"] = json!(vec![p; 20_000]);
        });
        let said = refused(kind, &many);
        assert!(
            said.contains("the file has more than 1000000 corners"),
            "{:.300}",
            said
        );

        // Figures that are no numbers.
        type Spoil = fn(&mut glb::Primitive);
        let cases: [(&str, Spoil); 3] = [
            ("some of its positions are not numbers", |p| {
                p.pos[1][2] = f32::NAN
            }),
            ("some of its normals are not numbers", |p| {
                p.nor[0][0] = f32::INFINITY
            }),
            ("some of its corner colours are not numbers", |p| {
                p.col.as_mut().unwrap()[2][1] = f32::NAN
            }),
        ];
        for (want, spoil) in cases {
            let mut s = parked_scene(kind, 0);
            let p = &mut s.meshes[0].primitives[0];
            p.col = Some(vec![[1.0; 4]; p.pos.len()]);
            spoil(p);
            let said = refused(kind, &glb::write(&s));
            assert!(said.contains(want), "no '{want}' in: {said}");
        }
    }

    /// Nodes that do not stand as they must: each its message.
    #[test]
    fn wrong_nodes_say_what_is_wrong() {
        let kind = VehicleKind::Saloon;
        let good = glb::write(&parked_scene(kind, 0));
        type Edit = fn(&mut Value);
        // (Node 0 is the root, 1 the body, 2 the glass.)
        let cases: [(&str, Edit); 9] = [
            ("node \"body\" is its own parent", |v| {
                v["nodes"][1]["children"] = json!([1])
            }),
            ("node \"glass\" has more than one parent", |v| {
                v["nodes"][1]["children"] = json!([2])
            }),
            ("the root \"saloon\" has a mesh of its own", |v| {
                v["nodes"][0]["mesh"] = json!(0)
            }),
            (
                "node \"body\" stands beside the root (its parent must be \"saloon\")",
                |v| {
                    v["nodes"][0]["children"]
                        .as_array_mut()
                        .unwrap()
                        .retain(|c| *c != 1);
                    v["scenes"][0]["nodes"] = json!([0, 1]);
                },
            ),
            ("node \"wheel_rr\" is outside the file's scene", |v| {
                v["nodes"][0]["children"].as_array_mut().unwrap().pop();
            }),
            ("node \"saloon\" is outside the file's scene", |v| {
                v.as_object_mut().unwrap().remove("scenes");
                v.as_object_mut().unwrap().remove("scene");
            }),
            (
                "node \"body\" has a turn that is no turn (a quaternion 2.000 long)",
                |v| v["nodes"][1]["rotation"] = json!([0.0, 0.0, 0.0, 2.0]),
            ),
            (
                "node \"body\" has a matrix that is not a turn, a scale and a move",
                |v| {
                    let n = v["nodes"][1].as_object_mut().unwrap();
                    n.retain(|k, _| !["translation", "rotation", "scale"].contains(&k.as_str()));
                    n.insert(
                        "matrix".into(),
                        json!([1, 0, 0, 0, 0.2, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]),
                    );
                },
            ),
            ("node \"body\" is scaled", |v| {
                let n = v["nodes"][1].as_object_mut().unwrap();
                n.retain(|k, _| !["translation", "rotation", "scale"].contains(&k.as_str()));
                n.insert(
                    "matrix".into(),
                    json!([-1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]),
                );
            }),
        ];
        for (want, edit) in cases {
            let said = refused(kind, &with_json(&good, edit));
            assert!(said.contains(want), "no '{want}' in: {said}");
        }
    }

    /// Nodes that stand turned and moved, their meshes the other way: the same vehicle.
    #[test]
    fn turned_nodes_with_turned_meshes_are_the_same_vehicle() {
        let kind = VehicleKind::Saloon;
        let made = |s: &glb::Scene| {
            let f = read("t.glb", &glb::write(s), &contract::parked(kind));
            let f = f.unwrap_or_else(|e| panic!("{e}"));
            Parked::new(kind, &f).unwrap_or_else(|e| panic!("{e}"))
        };
        let index = |s: &glb::Scene, n: &str| s.nodes.iter().position(|x| x.name == n).unwrap();
        // Turns a node's mesh and moves it, in the file's axes.
        let carry = |s: &mut glb::Scene, node: usize, q: Quat, t: Vec3| {
            let m = s.nodes[node].mesh.unwrap();
            for p in &mut s.meshes[m].primitives {
                for v in &mut p.pos {
                    *v = (q * Vec3::from(*v) + t).to_array();
                }
                for v in &mut p.nor {
                    *v = (q * Vec3::from(*v)).to_array();
                }
            }
        };
        // (The plain file is the code's vehicle to the bit, `files_are_the_vehicles_...`; the
        // triangles keep their order in the file, so corner is held against corner.)
        let plain = made(&parked_scene(kind, 0)).vehicle(3, true);
        let near = |s: &glb::Scene, what: &str| {
            let vm = made(s).vehicle(3, true);
            for (a, b) in [(&vm.body, &plain.body), (&vm.glass, &plain.glass)] {
                assert_eq!(a.pos.len(), b.pos.len(), "{what}");
                assert_eq!(a.col, b.col, "{what}");
                for i in 0..a.pos.len() {
                    let p = Vec3::from(a.pos[i]).distance(b.pos[i].into());
                    let n = Vec3::from(a.nor[i]).distance(b.nor[i].into());
                    assert!(p < 2e-6 && n < 2e-6, "{what}: {p} {n}");
                }
            }
        };
        // A wheel about its axle (the file's X).
        let mut s = parked_scene(kind, 0);
        let i = index(&s, "wheel_fr");
        let q = Quat::from_rotation_x(0.7);
        carry(&mut s, i, q.inverse(), Vec3::ZERO);
        s.nodes[i].rotation = q.to_array();
        near(&s, "a turned wheel");
        // The glass under the body, the body turned and moved, both meshes brought back.
        let mut s = parked_scene(kind, 0);
        let (body, glass) = (index(&s, "body"), index(&s, "glass"));
        let (q, t) = (
            Quat::from_euler(EulerRot::YXZ, 0.4, -0.2, 0.9),
            Vec3::new(0.3, -0.5, 0.8),
        );
        s.nodes[body].rotation = q.to_array();
        s.nodes[body].translation = t.to_array();
        s.nodes[glass].parent = Some(body);
        for i in [body, glass] {
            carry(&mut s, i, q.inverse(), q.inverse() * -t);
        }
        near(&s, "a part under a turned and moved one");
    }

    /// The folder: the kinds that have a file, how `vehicles` takes them, and what is said of
    /// a wrong file, a wrong name or none.
    #[test]
    fn a_folder_of_models() {
        let dir = std::env::temp_dir().join(format!("7m-models-{}", std::process::id()));
        let parked = dir.join("parked");
        let none = load(&dir).err().unwrap();
        assert!(none.contains("no model in"), "{none}");
        std::fs::create_dir_all(&parked).unwrap();
        // (A van a little higher than the code's, to be told from it.)
        let mut van = parked_scene(VehicleKind::Van, 1);
        van.nodes[0].translation[1] = 0.004;
        let van = glb::write(&van);
        std::fs::write(parked.join("van.glb"), &van).unwrap();
        std::fs::write(parked.join("notes.txt"), "not a model").unwrap();
        let got = load(&dir).unwrap();
        for wheels in [true, false] {
            let with = |kind| vehicles::assemble_with(Some(&got), kind, 4, wheels);
            let code = |kind| vehicles::assemble_with(None, kind, 4, wheels);
            let (a, b) = (with(VehicleKind::Van), code(VehicleKind::Van));
            assert_eq!(a.wheels, wheels);
            assert_eq!(a.body.pos.len(), b.body.pos.len());
            let low = |vm: &VehicleMesh| vm.body.pos.iter().fold(9.0f32, |l, p| l.min(p[1]));
            assert!((low(&a) - low(&b) - 0.004).abs() < 1e-6, "the file's");
            let kind = VehicleKind::Saloon;
            assert!(
                with(kind).body.pos == code(kind).body.pos,
                "no file: built in code"
            );
        }
        let says = |file: &Path, want: &[&str]| {
            let wrong = load(&dir).err().unwrap();
            for w in want {
                assert!(wrong.contains(w), "no '{w}' in: {wrong}");
            }
            assert!(wrong.contains(&file.display().to_string()), "{wrong}");
            if file.is_dir() {
                std::fs::remove_dir(file).unwrap();
            } else {
                std::fs::remove_file(file).unwrap();
            }
        };
        let put = |file: &Path| std::fs::write(file, &van).unwrap();
        let file = parked.join("saloon.glb");
        put(&file);
        says(&file, &["no node \"saloon\""]);
        for name in ["salon.glb", "Hatchback.glb", "city_car.GLB"] {
            let file = parked.join(name);
            put(&file);
            says(&file, &["not a name of a model here"]);
        }
        let file = dir.join("saloon.glb");
        put(&file);
        says(&file, &["models are read from"]);
        // (A folder of that name, and on Unix a link to nothing: files that cannot be read.)
        let file = parked.join("saloon.glb");
        std::fs::create_dir(&file).unwrap();
        says(&file, &["cannot be read"]);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("gone.glb"), &file).unwrap();
            says(&file, &["cannot be read"]);
        }
        assert!(load(&dir).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(in_use().is_none(), "tests build in code");
    }

    /// The driven cars' side of the folder: a car's file is found by its name, any other name
    /// is refused, and a file with something wrong stops the run beside the good ones.
    #[test]
    fn a_folder_of_cars() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("7m-cars-{}", std::process::id()));
        let cars = dir.join("cars");
        std::fs::create_dir_all(&cars).unwrap();
        let good = glb::write(&driven_scene(CarKind::Saloon));
        std::fs::write(cars.join("saloon.glb"), &good).unwrap();
        let got = load(&dir).unwrap();
        for kind in CarKind::ALL {
            assert_eq!(got.car(kind).is_some(), kind == CarKind::Saloon, "{kind:?}");
        }
        assert!(got.parked.is_empty());
        for (name, want) in [
            ("salon.glb", "not a name of a model here"),
            ("Saloon.glb", "not a name of a model here"),
            // (A good file of another car.)
            ("bus.glb", "no node \"bus\""),
        ] {
            let file = cars.join(name);
            if file.exists() {
                // (A disk that takes both spellings for one file.)
                continue;
            }
            std::fs::write(&file, &good).unwrap();
            let wrong = load(&dir).err().unwrap();
            assert!(wrong.contains(want), "{wrong}");
            assert!(wrong.contains(&file.display().to_string()), "{wrong}");
            assert!(!wrong.contains("cars/saloon.glb"), "{wrong}");
            std::fs::remove_file(&file).unwrap();
        }
        assert!(load(&dir).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(in_use().is_none(), "tests build in code");
    }
}
