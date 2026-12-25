//! What each car draws, held as digests: the proof that a change of the code leaves the picture
//! of a car as it was, which pictures cannot give to the last pixel.

use super::*;
use crate::cars::{options, CarKind};
use bevy::ecs::system::RunSystemOnce;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::math::DAffine3;
use bevy::mesh::VertexAttributeValues;

/// A car as it is drawn in one state: the digest of its body (all that comes from its file, its
/// wheels and tied rods with it) and of the physics shown (the suspension links, the de Dion
/// tube, the strain frame, the contact shadow).
type Row = (&'static str, &'static str, [u64; 2]);

/// Recorded from a macOS build on Apple silicon. A row of zeros is one to be recorded.
#[rustfmt::skip]
const RECORDED: [Row; 28] = [
    ("scheggia", "at rest", [0x09d7c1899197b923, 0xeb73fa3db449cdd5]),
    ("scheggia", "see-through", [0xaefe3504da6f3bb2, 0x923fc365991e859e]),
    ("scheggia", "moved", [0x93f1189997552624, 0xdce9568b87027a14]),
    ("camoscio", "at rest", [0x6351996fa81427f9, 0xe3779e6b755dee1e]),
    ("camoscio", "see-through", [0x99285a6183fb709d, 0xde6fcb98aa47a91e]),
    ("camoscio", "moved", [0xf8bf9465655281c7, 0xfc8264e19259ef22]),
    ("piera", "at rest", [0xf82f13beda512a05, 0xe769e4a49b52e9a4]),
    ("piera", "see-through", [0xbccad38dd515b04f, 0x7fac2e55a4b0b51f]),
    ("piera", "moved", [0xa30cb28cae7c35d3, 0x83ed423492c26f3d]),
    ("piera, roof open", "at rest", [0xc731bcba59e900e2, 0xe769e4a49b52e9a4]),
    ("piera, roof open", "see-through", [0x5744d89f9d90b10f, 0x7fac2e55a4b0b51f]),
    ("piera, roof open", "moved", [0x4c12c1149b94367d, 0x83ed423492c26f3d]),
    ("peperina", "at rest", [0xe34ff68d880a0a3b, 0xf3dbb53e535b096f]),
    ("peperina", "see-through", [0x2d2450ca439877bb, 0x40f52743367dcc09]),
    ("peperina", "moved", [0x0c5ce161a57d6ccd, 0x04f394bf834ad600]),
    ("peperina, road tyres", "at rest", [0x0b69dfe47e11a35c, 0xb862c60f47cf6146]),
    ("peperina, road tyres", "see-through", [0x3cf7315c8ea046cc, 0x53ec40ea976afd54]),
    ("peperina, road tyres", "moved", [0x1f1c79260422d266, 0x641e5d7d97eefb58]),
    ("paciosa", "at rest", [0xcc9079c41c760c8e, 0x858e35f84270c7b4]),
    ("paciosa", "see-through", [0x89a445ce5fe6a0cc, 0x3b7ea4f352b4a1b2]),
    ("paciosa", "moved", [0x1efbc8c8b960ad55, 0x996e837d087e7ce3]),
    ("bus", "at rest", [0xb034c8eb49b0d4a1, 0x9f742e2114220c66]),
    ("bus", "see-through", [0x76044de76823fb09, 0xd17dd923fcaae3d9]),
    ("bus", "moved", [0xdbbeb9a6efa8d800, 0xf0dca727d7e0cf78]),
    ("camoscio", "frame only", [0, 0]),
    ("piera, roof half-way", "at rest", [0, 0]),
    ("peperina, engine 1.6f", "moved, 6500 rpm", [0, 0]),
    ("paciosa, dark_green", "at rest", [0, 0]),
];

/// The steps the figures are rounded to before they are folded: places [m] and unit vectors,
/// and colours (linear). (A figure within a rounding error of the middle between two steps can
/// fall on either side: a digest that differs is looked at in the parts printed with it.)
const PLACE: f64 = 1e-5;
const COLOUR: f64 = 1e-4;

/// FNV-1a, 64 bits.
struct Fold(u64);

impl Fold {
    fn new() -> Fold {
        Fold(0xcbf2_9ce4_8422_2325)
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn numbers(&mut self, numbers: impl IntoIterator<Item = f64>, step: f64) {
        for x in numbers {
            // (No number at all is a figure of its own.)
            let n = if x.is_finite() {
                (x / step).round() as i64
            } else {
                i64::MIN
            };
            self.bytes(&n.to_le_bytes());
        }
    }
}

/// One drawn entity: whether it is the physics shown, its digest, and what to print of it.
struct One {
    physics: bool,
    digest: u64,
    says: String,
}

/// Every entity of `app` with a mesh, in the order of their digests.
fn drawn(app: &mut App) -> Vec<One> {
    let w = app.world_mut();
    let mut q = w.query_filtered::<Entity, With<Mesh3d>>();
    let all: Vec<Entity> = q.iter(w).collect();
    let mut out: Vec<One> = all.into_iter().map(|e| one(w, e)).collect();
    out.sort_by_key(|o| o.digest);
    out
}

fn one(w: &World, entity: Entity) -> One {
    let e = w.entity(entity);
    let mut fold = Fold::new();

    // Where it is in the world, and whether it or what it hangs on is hidden.
    let (mut at, mut shown, mut up) = (DAffine3::IDENTITY, true, Some(entity));
    while let Some(x) = up {
        let x = w.entity(x);
        let t = x.get::<Transform>().copied().unwrap_or_default();
        let own = DAffine3::from_scale_rotation_translation(
            t.scale.as_dvec3(),
            t.rotation.as_dquat(),
            t.translation.as_dvec3(),
        );
        at = own * at;
        shown &= x.get::<Visibility>() != Some(&Visibility::Hidden);
        up = x.get::<ChildOf>().map(|p| p.parent());
    }
    fold.numbers(at.to_cols_array(), PLACE);

    let mesh = w
        .resource::<Assets<Mesh>>()
        .get(&e.get::<Mesh3d>().unwrap().0)
        .unwrap();
    fold.bytes(format!("{:?}", mesh.primitive_topology()).as_bytes());
    for a in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL] {
        if let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute(a) {
            fold.bytes(&(v.len() as u64).to_le_bytes());
            fold.numbers(v.iter().flatten().map(|x| f64::from(*x)), PLACE);
        }
    }
    if let Some(VertexAttributeValues::Float32x4(v)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
        fold.bytes(&(v.len() as u64).to_le_bytes());
        fold.numbers(v.iter().flatten().map(|x| f64::from(*x)), COLOUR);
    }
    for i in mesh.indices().into_iter().flat_map(|i| i.iter()) {
        fold.bytes(&(i as u64).to_le_bytes());
    }

    let m = &e.get::<MeshMaterial3d<StandardMaterial>>().unwrap().0;
    let m = w.resource::<Assets<StandardMaterial>>().get(m).unwrap();
    let base = m.base_color.to_linear().to_f32_array();
    fold.numbers(base.map(f64::from), COLOUR);
    fold.numbers(
        [m.perceptual_roughness, m.reflectance].map(f64::from),
        PLACE,
    );
    let says = format!(
        "{:?} unlit {} two-sided {} cull {:?}, {}, {}, layers {:?}",
        m.alpha_mode,
        m.unlit,
        m.double_sided,
        m.cull_mode,
        if shown { "shown" } else { "hidden" },
        if e.contains::<NotShadowReceiver>() {
            "no shadow on it"
        } else {
            "shadowed"
        },
        e.get::<RenderLayers>(),
    );
    fold.bytes(says.as_bytes());
    // What else its material and its shadow are.
    fold.numbers([m.metallic, m.depth_bias].map(f64::from), PLACE);
    fold.numbers(m.emissive.to_f32_array().map(f64::from), COLOUR);
    let casts = if e.contains::<NotShadowCaster>() {
        "casts no shadow"
    } else {
        "casts a shadow"
    };
    fold.bytes(casts.as_bytes());

    let physics = [
        (e.contains::<LinkRod>(), "link"),
        (e.contains::<DeDionTube>(), "de Dion tube"),
        (e.contains::<FrameVis>(), "strain frame"),
        (e.contains::<ContactBlob>(), "contact shadow"),
    ];
    let body = [
        (e.contains::<WheelVis>(), "wheel"),
        (e.contains::<CycleWing>(), "wing"),
        (e.contains::<AxleVis>(), "axle"),
        (e.contains::<TiedRod>(), "tied rod"),
        (e.contains::<SteeringWheelVis>(), "steering wheel"),
        (e.contains::<DialNeedle>(), "needle"),
        (e.contains::<GearLeverVis>(), "lever"),
        (e.contains::<ShiftLamp>(), "shift lamp"),
        (e.contains::<RoofPart>(), "roof part"),
        (e.contains::<ArmVis>(), "arm"),
        (e.contains::<DriversHead>(), "driver's head"),
    ];
    // (What it is called is only printed: the digest is of what is seen.)
    let is = physics
        .iter()
        .chain(&body)
        .find(|(is, _)| *is)
        .map_or("part", |(_, name)| *name);
    let p = at.translation;
    One {
        physics: physics.iter().any(|(is, _)| *is),
        digest: fold.0,
        says: format!(
            "{is}, {} corners at ({:.5}, {:.5}, {:.5}), colour {base:.4?} rough {} reflect {} {says}, \
             {casts}, metallic {} emissive {:.4?} depth bias {}",
            mesh.count_vertices(),
            p.x,
            p.y,
            p.z,
            m.perceptual_roughness,
            m.reflectance,
            m.metallic,
            m.emissive.to_f32_array(),
            m.depth_bias,
        ),
    }
}

/// The digests of the body and of the physics shown.
fn digests(all: &[One]) -> [u64; 2] {
    [false, true].map(|physics| {
        let mut fold = Fold::new();
        for o in all.iter().filter(|o| o.physics == physics) {
            fold.bytes(&o.digest.to_le_bytes());
        }
        fold.0
    })
}

/// The car of `v` put somewhere else by hand: turned and leaning, its wheels up and down on
/// their springs, steered and rolled on, its links carried along, in third with the engine
/// `rpm` fast.
fn moved(v: &View, rpm: f32) -> View {
    let turn = Quat::from_euler(EulerRot::YXZ, 0.7, 0.04, -0.06);
    let from = v.chassis.p;
    let to = from + Vec3::new(3.0, 0.5, -2.0);
    let carried = |p: Vec3| to + turn * (p - from);
    let up = turn * v.chassis.q * Vec3::Y;
    let mut out = v.clone();
    out.chassis = Pose {
        p: to,
        q: (turn * v.chassis.q).normalize(),
    };
    out.wheels = std::array::from_fn(|i| {
        let w = &v.wheels[i];
        let steered = Quat::from_axis_angle(up, if i < 2 { -0.3 } else { 0.0 });
        let rolled = Quat::from_rotation_z(-1.1 - 0.3 * i as f32);
        Pose {
            p: carried(w.p) + up * [0.02, -0.01, 0.015, -0.02][i],
            q: (steered * turn * w.q * rolled).normalize(),
        }
    });
    out.links = v.links.map(|(a, b)| (carried(a), carried(b)));
    out.ch[ch::STEER] = 0.4;
    out.ch[ch::SPEED] = 88.0;
    out.ch[ch::GEAR] = 3.0;
    out.ch[ch::RPM] = rpm;
    out
}

/// What `app` draws now, the contact shadow put under the car (`spawn_blob` has run).
fn with_shadow(app: &mut App) -> Vec<One> {
    app.world_mut().run_system_once(place_blob).unwrap();
    drawn(app)
}

/// The car in `app` in this body mode. (Two frames: the shift lamps are put out in the second,
/// `windowless_as`.)
fn seen(app: &mut App, mode: BodyMode) {
    app.world_mut().resource_mut::<ViewSettings>().body_mode = mode;
    app.update();
    app.update();
}

/// The car in `app` moved by hand (`moved`), without the simulation, its engine `rpm` fast (None:
/// 900 under its limiter, between the shift lamps' speeds, `ShiftLamp`, so that some are lit).
fn moved_by_hand(app: &mut App, rpm: Option<f32>) -> Vec<One> {
    // As a ghost is: not the simulation's car, so what is put in `Shown` stays there.
    let w = app.world_mut();
    let limiter = w.resource::<SimRes>().0.cars[0]
        .car
        .params()
        .engine
        .limiter_rpm as f32;
    let mut q = w.query_filtered::<(Entity, &mut Shown), With<CarRoot>>();
    let (root, mut shown) = q.single_mut(w).unwrap();
    shown.view = moved(&shown.view, rpm.unwrap_or(limiter - 900.0));
    shown.live = false;
    w.entity_mut(root).remove::<SimCarOf>();
    app.update();
    app.world_mut().entity_mut(root).insert(SimCarOf(0));
    with_shadow(app)
}

/// The car in `app` in its three states: just put down; seen through, with the strain frame;
/// and moved by hand.
fn states(app: &mut App) -> [(&'static str, Vec<One>); 3] {
    app.world_mut().run_system_once(spawn_blob).unwrap();
    let rest = with_shadow(app);
    seen(app, BodyMode::Translucent);
    let through = with_shadow(app);
    seen(app, BodyMode::Solid);
    [
        ("at rest", rest),
        ("see-through", through),
        ("moved", moved_by_hand(app, None)),
    ]
}

/// Every car as a game run draws it, from the game's own files, in its default paint and
/// options: with the city car's roof open too, and the cup hatchback on its other tyres, which
/// its wheels are drawn as. And one row each of what those do not show: a car with the body
/// hidden, the cloth roof on its way, the cup hatchback with its other engine, whose shift lamps
/// light at other speeds, and a car in a second paint. What is folded of each entity: its place
/// in the world, its mesh's places, normals, colours and indices, its material, whether it is
/// shown, whether it casts a shadow and shadows fall on it, and its render layers. The order of
/// the entities does not count.
///
/// A row changes with a deliberate change to what it is drawn from: that car's file; its physics
/// at rest, which say where the wheels, the links and the body on them stand; the lot's start
/// point, where it is put down; and, in its second digest, how the physics is shown. It never
/// changes because code is moved or taken away.
///
/// To record: put zeros in the row, run it, and copy the table it prints. It prints the parts
/// of every row that is not as recorded, one to a line: those of two builds, side by side, show
/// which part is another. Compared only where it was recorded, on a macOS build on Apple
/// silicon: another platform's mathematics may differ in the last bits of the car at rest.
#[test]
fn what_each_car_draws() {
    // (It opens the roof and fits tyres.)
    let _lock = crate::cars::SUNROOF_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let files = crate::models::built_in().unwrap_or_else(|e| panic!("{e}"));
    let files: &'static crate::models::Registry = Box::leak(Box::new(files));
    let painted = |kind, paint| {
        windowless_as(
            kind,
            DrawnAs {
                files: Some(files),
                paint,
            },
        )
    };
    let put_down = |kind| painted(kind, None);

    let mut got: Vec<(String, &'static str, Vec<One>)> = Vec::new();
    let mut look = |car: String, mut app: App| {
        got.extend(states(&mut app).map(|(state, all)| (car.clone(), state, all)));
    };
    for kind in CarKind::ALL {
        let n = kind.key();
        look(n.into(), put_down(kind));
        if options::roof_open(kind).is_some() {
            // (Put down closed, as a tool run has it, and folded back.)
            let mut app = put_down(kind);
            options::toggle_roof(kind);
            for _ in 0..60 {
                app.update();
            }
            look(format!("{n}, roof open"), app);
            options::toggle_roof(kind);
        }
        let tyres = options::find(kind, options::Role::Tyres);
        if let (Some(i), Some(_)) = (tyres, kind.def().drawn_tyre) {
            let mut app = put_down(kind);
            let sim = &mut app.world_mut().resource_mut::<SimRes>().0;
            let car = &mut sim.cars[0];
            let other = 1 - options::current(car, i).unwrap();
            options::choose(car, i, other).unwrap();
            app.update();
            app.update();
            look(
                format!("{n}, {} tyres", options::tyre_set_keys(kind)[other]),
                app,
            );
        }
    }

    let mut row =
        |car: String, state: &'static str, app: &mut App, see: fn(&mut App) -> Vec<One>| {
            app.world_mut().run_system_once(spawn_blob).unwrap();
            got.push((car, state, see(app)));
        };
    let mut app = put_down(CarKind::Camoscio);
    row("camoscio".into(), "frame only", &mut app, |app| {
        seen(app, BodyMode::FrameOnly);
        with_shadow(app)
    });

    // (Half open, and one frame of `windowless_as` further: 0.528 of the way.)
    let mut app = put_down(CarKind::Piera);
    options::toggle_roof(CarKind::Piera);
    let w = app.world_mut();
    let mut q = w.query::<&mut Sunroof>();
    q.single_mut(w).unwrap().open = 0.5;
    app.update();
    options::toggle_roof(CarKind::Piera);
    row(
        "piera, roof half-way".into(),
        "at rest",
        &mut app,
        with_shadow,
    );

    // (Another engine alone does not draw the car again, and the lamps' speeds are taken when it is
    // drawn: it is asked for here. At 6500 rpm two are lit, three with the default engine.)
    let kind = CarKind::Peperina;
    let mut app = put_down(kind);
    let sim = &mut app.world_mut().resource_mut::<SimRes>().0;
    let car = &mut sim.cars[0];
    let i = options::find(kind, options::Role::Engine).unwrap();
    let other = 1 - options::current(car, i).unwrap();
    options::choose(car, i, other).unwrap();
    car.car_gen = car.car_gen.wrapping_add(1);
    app.update();
    app.update();
    let w = app.world_mut();
    let mut q = w.query::<&ShiftLamp>();
    let lit = q.iter(w).filter(|l| l.rpm <= 6500.0).count();
    assert_eq!(lit, 2, "the lamps are the other engine's");
    let engine = &options::engine_codes(kind)[other];
    row(
        format!("{}, engine {engine}", kind.key()),
        "moved, 6500 rpm",
        &mut app,
        |app| moved_by_hand(app, Some(6500.0)),
    );

    let (kind, name) = (CarKind::Paciosa, "dark_green");
    let paint = crate::vehicles::palette_index(name).unwrap();
    assert_ne!(kind.paint(), paint, "a second paint");
    let mut app = painted(kind, Some(paint));
    row(
        format!("{}, {name}", kind.key()),
        "at rest",
        &mut app,
        with_shadow,
    );

    let recorded = |car: &str, state: &str| {
        let row = RECORDED.iter().find(|r| r.0 == car && r.1 == state);
        row.map_or([0; 2], |r| r.2)
    };
    println!("const RECORDED: [Row; {}] = [", got.len());
    for (car, state, all) in &got {
        let [body, physics] = digests(all);
        println!("    ({car:?}, {state:?}, [{body:#018x}, {physics:#018x}]),");
    }
    println!("];");
    let (mut missing, mut wrong) = (Vec::new(), Vec::new());
    for (car, state, all) in &got {
        let (now, was) = (digests(all), recorded(car, state));
        for (k, what) in ["body", "physics shown"].into_iter().enumerate() {
            if now[k] == was[k] {
                continue;
            }
            let of = || all.iter().filter(|o| o.physics == (k == 1));
            println!("{car}, {state}, {what}: {} entities", of().count());
            for o in of() {
                println!("  {:016x} {}", o.digest, o.says);
            }
            let line = format!(
                "{car}, {state}, {what}: {:#018x}, recorded {:#018x}",
                now[k], was[k]
            );
            let list = if was[k] == 0 {
                &mut missing
            } else {
                &mut wrong
            };
            list.push(line);
        }
    }
    let gone = |r: &&Row| {
        !got.iter()
            .any(|(car, state, _)| r.0 == car && r.1 == *state)
    };
    let gone: Vec<&Row> = RECORDED.iter().filter(gone).collect();
    assert!(gone.is_empty(), "rows of no car: {gone:?}");
    let here = cfg!(all(target_os = "macos", target_arch = "aarch64"));
    if !here {
        println!(
            "NOT COMPARED: the table is recorded on macOS arm64 and this is another platform, so \
             nothing was checked here; what is printed above is this build's own"
        );
        return;
    }
    assert!(
        wrong.is_empty(),
        "drawn otherwise than recorded: {wrong:#?}"
    );
    assert!(
        missing.is_empty(),
        "to be recorded (the table is printed above): {missing:#?}"
    );
}
