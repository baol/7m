//! Bit-exact regression of the roadster: scripted manoeuvres whose full trace (state
//! vector, telemetry, gear, fault, link and wheel poses, energy, derived car data) is
//! hashed as raw f64 bit patterns. Any change in the floating-point result of the
//! physics, however small, changes a hash.
//!
//! The reference was recorded from the code before the car description was made
//! multi-car, the values once on Linux; the roadster must not change (AGENTS.md), so
//! neither is ever re-recorded, and a run that differs is a change to undo. The tables
//! print with
//! `M7_REGRESSION_PRINT=1 cargo test --release -p m7-physics --test regression -- --nocapture --include-ignored`
//! (for comparing, and for the rows of a new manoeuvre).
//!
//! The hashes hold only on macOS: other systems' maths libraries (sin, atan, powf...) and
//! the matrix kernels nalgebra picks by CPU (AVX2 with FMA, AVX, NEON) round the last digits
//! differently. So the hash check runs on macOS, and a second check compares speed, x, z and
//! engine speed at the end of every second with `VALUES` on every system, within
//! `VALUE_TOL` (relative).
//!
//! Each manoeuvre stores the hash of the whole trace, a hash per simulated second (to
//! find where a difference starts) and a few final values (bit patterns) for diagnosis.

use m7_physics::engine::EngineParams;
use m7_physics::nalgebra::{Point3, UnitQuaternion, Vector3};
use m7_physics::{BumpProfile, Car, CarParams, Composite, Controls, Edge, Feature, Telemetry, Terrain};
use std::sync::Arc;

const DT: f64 = 0.001;

/// FNV-1a over 64-bit words.
#[derive(Clone, Copy)]
struct Hash(u64);

impl Hash {
    fn new() -> Hash {
        Hash(0xcbf2_9ce4_8422_2325)
    }
    fn word(&mut self, w: u64) {
        for b in w.to_le_bytes() {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn f(&mut self, v: f64) {
        self.word(v.to_bits());
    }
    fn v3(&mut self, v: &Vector3<f64>) {
        self.f(v.x);
        self.f(v.y);
        self.f(v.z);
    }
    fn p3(&mut self, p: &Point3<f64>) {
        self.v3(&p.coords);
    }
    fn bytes(&mut self, s: &[u8]) {
        for &b in s {
            self.word(b as u64);
        }
    }
}

fn hash_telemetry(h: &mut Hash, t: &Telemetry) {
    for v in [
        t.time,
        t.speed,
        t.rpm,
        t.throttle_actual,
        t.engine_torque,
        t.long_g,
        t.lat_g,
        t.vert_g,
        t.yaw_rate,
        t.rack_torque,
        t.rack,
        t.frame_twist_deg,
        t.clutch_slip,
        t.clutch_torque,
        t.underbody_force,
        t.lsd_torque,
        t.road_wheel_angle,
    ] {
        h.f(v);
    }
    h.word(t.gear as u64);
    h.word(t.n_modes as u64);
    for m in t.modal {
        h.f(m);
    }
    for c in t.coil_defl {
        h.f(c);
    }
    for w in &t.wheels {
        for v in [w.fz, w.fx, w.fy, w.kappa, w.alpha, w.camber, w.travel, w.spin_speed, w.sliding, w.terrain_height] {
            h.f(v);
        }
        h.p3(&w.contact);
        h.v3(&w.normal);
    }
}

/// One step's worth of trace.
fn hash_step(h: &mut Hash, car: &Car) {
    for &v in car.state().iter() {
        h.f(v);
    }
    h.word(car.gear() as u64);
    h.f(car.time());
    h.bytes(format!("{:?}", car.fault()).as_bytes());
    hash_telemetry(h, car.telemetry());
}

/// Geometry outputs (links, wheel poses, deformed nodes) and energy: hashed less often.
fn hash_geometry(h: &mut Hash, car: &Car) {
    let mut links = Vec::new();
    car.links(&mut links);
    for (a, b) in &links {
        h.p3(a);
        h.p3(b);
    }
    for w in 0..4 {
        let p = car.wheel_pose(w);
        h.v3(&p.translation.vector);
        let q = p.rotation.quaternion();
        for v in [q.w, q.i, q.j, q.k] {
            h.f(v);
        }
    }
    let mut nodes = Vec::new();
    car.deformed_nodes(10.0, &mut nodes);
    for n in &nodes {
        h.p3(n);
    }
    let mut strain = Vec::new();
    car.tube_strain(&mut strain);
    for s in strain {
        h.f(s);
    }
    h.f(car.energy());
    let c = car.chassis_pose();
    h.v3(&c.translation.vector);
}

fn hash_info(h: &mut Hash, car: &Car) {
    let i = car.info();
    for v in [i.total_mass, i.sprung_mass, i.unsprung_mass, i.frame_tube_mass, i.frame_panel_mass, i.torsional_stiffness, i.full_lock_deg] {
        h.f(v);
    }
    h.v3(&i.sprung_cg);
    h.v3(&i.cg);
    for v in i.sprung_inertia.iter() {
        h.f(*v);
    }
    for v in i.design_loads.iter().chain(&i.motion_ratio).chain(&i.wheel_rate).chain(&i.ride_freq_hz).chain(&i.spring_preload) {
        h.f(*v);
    }
    for v in i.front_toe_deg.iter().chain(&i.front_camber_deg).chain(&i.elastic_freqs_hz).chain(&i.retained_freqs_hz) {
        h.f(*v);
    }
    for n in [i.frame_nodes, i.frame_tubes, i.frame_elements, i.rigid_modes] {
        h.word(n as u64);
    }
}

/// Records a manoeuvre: whole-trace hash plus one hash per simulated second, and the
/// speed, x, z and engine speed at the end of every second.
struct Rec {
    all: Hash,
    second: Hash,
    seconds: Vec<u64>,
    values: Vec<[f64; 4]>,
    steps: usize,
}

/// Speed, x, z of the centre of gravity, engine speed.
fn values(car: &Car) -> [f64; 4] {
    let p = car.cg_position();
    [car.telemetry().speed, p.x, p.z, car.engine_speed()]
}

impl Rec {
    fn new(car: &Car) -> Rec {
        let mut r = Rec { all: Hash::new(), second: Hash::new(), seconds: Vec::new(), values: Vec::new(), steps: 0 };
        hash_info(&mut r.all, car);
        hash_step(&mut r.all, car);
        hash_geometry(&mut r.all, car);
        r
    }

    fn step(&mut self, car: &mut Car, c: &Controls) {
        car.step(DT, c);
        hash_step(&mut self.all, car);
        hash_step(&mut self.second, car);
        self.steps += 1;
        if self.steps % 100 == 0 {
            hash_geometry(&mut self.all, car);
        }
        if self.steps % 1000 == 0 {
            self.seconds.push(self.second.0);
            self.second = Hash::new();
            self.values.push(values(car));
        }
    }

    fn finish(mut self, car: &Car) -> Outcome {
        hash_geometry(&mut self.all, car);
        if self.steps % 1000 != 0 {
            self.seconds.push(self.second.0);
            self.values.push(values(car));
        }
        let t = car.telemetry();
        let p = car.cg_position();
        Outcome {
            hash: self.all.0,
            seconds: self.seconds,
            values: self.values,
            finals: [t.speed.to_bits(), p.x.to_bits(), p.z.to_bits(), car.engine_speed().to_bits()],
        }
    }
}

struct Outcome {
    hash: u64,
    seconds: Vec<u64>,
    values: Vec<[f64; 4]>,
    finals: [u64; 4],
}

/// Every manoeuvre's outcome, run once for both checks (about 11 s of driving each).
fn outcomes() -> &'static [(&'static str, Outcome)] {
    static ALL: std::sync::OnceLock<Vec<(&'static str, Outcome)>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let all: Vec<_> = cases().into_iter().map(|(name, cfg, run)| (name, run(Car::new(params(cfg))))).collect();
        if std::env::var_os("M7_REGRESSION_PRINT").is_some() {
            let mut hashes = String::new();
            let mut vals = String::new();
            for (name, out) in &all {
                hashes += &format!(
                    "    (\"{name}\", 0x{:016x}, &[{}], [{}]),\n",
                    out.hash,
                    out.seconds.iter().map(|h| format!("0x{h:016x}")).collect::<Vec<_>>().join(", "),
                    out.finals.iter().map(|h| format!("0x{h:016x}")).collect::<Vec<_>>().join(", ")
                );
                vals += &format!(
                    "    (\"{name}\", &[{}]),\n",
                    out.values.iter().map(|v| format!("[{:?}, {:?}, {:?}, {:?}]", v[0], v[1], v[2], v[3])).collect::<Vec<_>>().join(", ")
                );
            }
            println!("const REFERENCE: &[Ref] = &[\n{hashes}];\n\nconst VALUES: &[Values] = &[\n{vals}];");
        }
        all
    })
}

#[derive(Clone, Copy)]
enum Config {
    Base,
    Engine16,
    Rigid,
}

fn params(cfg: Config) -> CarParams {
    let mut p = CarParams::roadster();
    match cfg {
        Config::Base => {}
        Config::Engine16 => p.engine = EngineParams::i4_1600(),
        Config::Rigid => p.n_flex = 0,
    }
    p
}

/// Slip-limited full-throttle launch with red-line upshifts, then a braking run down
/// through the gears (auto-blip downshifts).
fn launch(mut car: Car) -> Outcome {
    let mut r = Rec::new(&car);
    let mut thr: f64 = 1.0;
    let mut last_shift = -1.0;
    let mut t = 0.0;
    while t < 14.0 {
        let tl = *car.telemetry();
        let k = 0.5 * (tl.wheels[2].kappa + tl.wheels[3].kappa);
        thr = (thr + 0.04 * (0.12 - k)).clamp(0.05, 1.0);
        let mut c = Controls { throttle: thr, steer: 0.02 * (t * 0.7_f64).sin(), ..Default::default() };
        if tl.rpm > car.params().engine.limiter_rpm - 250.0 && car.gear() >= 1 && car.gear() < 5 && t - last_shift > 0.4 {
            c.shift_up = true;
            last_shift = t;
        }
        r.step(&mut car, &c);
        t += DT;
    }
    // Brake and change down every 0.8 s.
    let mut next = 0.0;
    while t < 20.0 {
        let mut c = Controls { brake: 0.7, ..Default::default() };
        if t >= next + 14.0 && car.gear() > 1 {
            c.shift_down = true;
            next += 0.8;
        }
        r.step(&mut car, &c);
        t += DT;
    }
    r.finish(&car)
}

/// Full brake from 110 km/h with a little steer, lock-up included.
fn braking(mut car: Car) -> Outcome {
    car.set_motion(Vector3::new(31.0, 0.0, 0.0), Vector3::zeros());
    let mut r = Rec::new(&car);
    for i in 0..4500 {
        let t = i as f64 * DT;
        let c = Controls { brake: if t < 0.2 { t / 0.2 } else { 1.0 }, steer: 0.05 * (t * 2.0).sin(), shift_down: i == 1500 || i == 2500, ..Default::default() };
        r.step(&mut car, &c);
    }
    r.finish(&car)
}

/// Slalom at about 70 km/h: sinusoidal steer with a PI speed hold.
fn slalom(mut car: Car) -> Outcome {
    car.set_motion(Vector3::new(19.0, 0.0, 0.0), Vector3::zeros());
    let mut r = Rec::new(&car);
    let mut ie = 0.0;
    for i in 0..7000 {
        let t = i as f64 * DT;
        let e = 19.0 - car.telemetry().speed;
        ie += e * DT;
        let thr = (0.3 + 0.3 * e + 0.2 * ie).clamp(0.0, 1.0);
        let c = Controls { throttle: thr, steer: 0.55 * (t * std::f64::consts::TAU * 0.6).sin(), ..Default::default() };
        r.step(&mut car, &c);
    }
    r.finish(&car)
}

/// Turn-in, handbrake pull, power oversteer held with countersteer, then a spin.
fn drift(mut car: Car) -> Outcome {
    car.set_motion(Vector3::new(15.0, 0.0, 0.0), Vector3::zeros());
    let mut r = Rec::new(&car);
    for i in 0..8000 {
        let t = i as f64 * DT;
        let (steer, throttle, handbrake, clutch) = if t < 0.6 {
            (-0.6 * t / 0.6, 0.3, 0.0, 0.0)
        } else if t < 1.1 {
            (-0.6, 0.0, 1.0, 1.0)
        } else if t < 5.0 {
            let yaw = car.telemetry().yaw_rate;
            ((0.35 - 0.25 * yaw).clamp(-1.0, 1.0), 1.0, 0.0, 0.0)
        } else if t < 6.0 {
            (-1.0, 1.0, 0.5, 0.0)
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };
        let c = Controls { steer, throttle, handbrake, clutch, brake: if t > 7.0 { 0.5 } else { 0.0 }, ..Default::default() };
        r.step(&mut car, &c);
    }
    r.finish(&car)
}

/// Bumps, a one-sided kerb, a ramp and a platform on uneven ground.
fn rough(mut car: Car) -> Outcome {
    let feats = [
        Feature::Bump { x: 8.0, z: 0.0, half_x: 0.5, half_z: 3.0, yaw: 0.0, height: 0.08, profile: BumpProfile::Sine, side: 0.3 },
        Feature::Block { x: 20.0, z: 0.75, half_x: 3.0, half_z: 0.4, yaw: 0.05, height: 0.10, edge: Edge::Chamfer { width: 0.05 } },
        Feature::Ramp { x: 34.0, z: -0.3, half_x: 2.0, half_z: 1.5, yaw: -0.1, height: 0.18 },
        Feature::Block { x: 46.0, z: 0.0, half_x: 2.5, half_z: 3.0, yaw: 0.0, height: 0.12, edge: Edge::Square { width: 0.012 } },
        Feature::Bump { x: 58.0, z: -0.6, half_x: 0.4, half_z: 0.7, yaw: 0.3, height: 0.07, profile: BumpProfile::Trapezoid { ramp: 0.15 }, side: 0.2 },
    ];
    let t: Arc<dyn Terrain> = Arc::new(Composite::new(0.0, &feats).with_mu_scale(0.9));
    car.set_terrain(t);
    car.set_motion(Vector3::new(11.0, 0.0, 0.0), Vector3::zeros());
    let mut r = Rec::new(&car);
    let mut ie = 0.0;
    for i in 0..6500 {
        let t = i as f64 * DT;
        let e = 11.0 - car.telemetry().speed;
        ie += e * DT;
        let thr = (0.2 + 0.4 * e + 0.3 * ie).clamp(0.0, 1.0);
        let c = Controls { throttle: thr, steer: 0.04 * (t * 1.3).sin(), ..Default::default() };
        r.step(&mut car, &c);
    }
    r.finish(&car)
}

/// Dropped on its side with some motion: body contacts, rims, sidewall sliding, then a
/// reset and a reverse with the clutch pedal.
fn tumble(mut car: Car) -> Outcome {
    let rot = UnitQuaternion::from_axis_angle(&Vector3::x_axis(), 1.7) * UnitQuaternion::from_axis_angle(&Vector3::y_axis(), 0.3);
    car.set_pose(Vector3::new(0.0, 1.2, 0.0), rot);
    car.set_motion(Vector3::new(6.0, -1.0, 2.0), Vector3::new(1.5, 0.5, -0.8));
    let mut r = Rec::new(&car);
    for i in 0..3000 {
        let t = i as f64 * DT;
        let c = Controls { throttle: if t > 1.0 { 0.5 } else { 0.0 }, steer: 0.3, ..Default::default() };
        r.step(&mut car, &c);
    }
    car.reset(Vector3::new(5.0, 0.0, -3.0), 0.7);
    hash_step(&mut r.all, &car);
    for i in 0..4000 {
        let t = i as f64 * DT;
        let c = Controls {
            clutch: if t < 0.3 || (2.0..2.4).contains(&t) { 1.0 } else { 0.0 },
            throttle: if t > 0.4 { 0.4 } else { 0.0 },
            steer: -0.4,
            shift_down: i == 50 || i == 400 || i == 2100,
            shift_up: i == 2050,
            ..Default::default()
        };
        r.step(&mut car, &c);
    }
    r.finish(&car)
}

/// Set-up changes while driving: a cheap swap, a full rebuild, an engine change, and an
/// external force.
fn retune(mut car: Car) -> Outcome {
    car.set_motion(Vector3::new(14.0, 0.0, 0.0), Vector3::zeros());
    let mut r = Rec::new(&car);
    for i in 0..5000 {
        let t = i as f64 * DT;
        if i == 1000 {
            let mut p = car.params().clone();
            p.front_arb = 9000.0;
            p.driveline.lsd_preload = 80.0;
            p.tyre_rear.mux *= 0.95;
            car.apply_params(p).expect("cheap change");
        }
        if i == 2000 {
            let mut p = car.params().clone();
            p.front.static_camber_deg = -2.3;
            p.rear.static_toe_in_deg = 0.2;
            p.rear_coilover.perch_offset = 0.004;
            p.cross_weight = 0.51;
            car.apply_params(p).expect("rebuild");
            hash_info(&mut r.all, &car);
        }
        if i == 3000 {
            car.set_engine(EngineParams::i4_1600());
        }
        if (3500..3600).contains(&i) {
            car.add_external_force(Vector3::new(0.0, 0.0, 2500.0), Point3::new(car.cg_position().x + 1.0, 0.6, car.cg_position().z));
        }
        let c = Controls { throttle: 0.5 + 0.3 * (t * 1.7).sin(), steer: 0.25 * (t * 0.9).sin(), ..Default::default() };
        r.step(&mut car, &c);
    }
    r.finish(&car)
}

type Manoeuvre = fn(Car) -> Outcome;

fn cases() -> Vec<(&'static str, Config, Manoeuvre)> {
    vec![
        ("launch", Config::Base, launch as Manoeuvre),
        ("braking", Config::Base, braking),
        ("slalom", Config::Base, slalom),
        ("drift", Config::Base, drift),
        ("rough", Config::Base, rough),
        ("tumble", Config::Base, tumble),
        ("retune", Config::Base, retune),
        ("launch_1600", Config::Engine16, launch),
        ("drift_1600", Config::Engine16, drift),
        ("launch_rigid", Config::Rigid, launch),
        ("slalom_rigid", Config::Rigid, slalom),
        ("rough_rigid", Config::Rigid, rough),
        ("tumble_rigid", Config::Rigid, tumble),
    ]
}

/// (name, trace hash, per-second hashes, final speed, x, z, engine speed as bit patterns)
type Ref = (&'static str, u64, &'static [u64], [u64; 4]);

/// (name, speed / x / z / engine speed at the end of every simulated second)
type Values = (&'static str, &'static [[f64; 4]]);

/// Recorded once on Linux x86-64 (18 Dec 2026, from the physics of main at 1782b0d) for
/// `roadster_trace_matches_recorded_values`; checked on every system within `VALUE_TOL`.
#[rustfmt::skip]
const VALUES: &[Values] = &[
    ("launch", &[[5.541565968971587, 1.7426340902860684, 0.057862781693100857, 250.63530886257854], [12.560107214404344, 10.473218613447697, 0.23666826264234964, 620.7994620275864], [18.413426317263824, 26.11639895022493, 1.2214882407403447, 533.2658120953769], [24.32505680184099, 47.35840322437223, 3.686946376927174, 704.462776994992], [28.10942844833274, 73.49948870258392, 7.545973997087696, 566.5333369892497], [32.124830191177544, 103.36509141989065, 11.544007089220155, 648.3301020238105], [35.86625370679363, 137.29385171281933, 14.21667832427631, 723.222242704726], [38.144523021612834, 174.67118816055557, 14.520832846917012, 599.770289397038], [40.67210667192721, 214.07597267267454, 12.79031246081022, 612.411707765709], [43.02555018102213, 255.89503853174506, 10.768136437387938, 648.1676125735286], [45.168182878479264, 300.01117761137925, 10.681633935154556, 680.8971240197726], [47.083967986927725, 346.0270119941902, 14.087176480358005, 709.3462001902724], [48.8068939599261, 393.48578789655517, 21.01508764665623, 734.2490049584809], [50.33653768069924, 442.29117580449855, 29.838658332687423, 756.7867721904832], [36.303195547922385, 485.0142887415488, 37.30003546519939, 607.5102579724912], [23.255024724435767, 514.2497750184813, 42.431979145107526, 418.546383583068], [10.849227761051269, 531.0282514851336, 45.31565188123976, 179.9316050381566], [-0.10370092572142986, 535.7704734836699, 46.091549007094386, 94.44309655764691], [2.2783485807864787e-5, 535.7639860399817, 46.09085067609515, 94.43818153444167], [-1.803681349023162e-5, 535.7639751488902, 46.090845190696655, 94.43818148673441]]),
    ("braking", &[[18.983283126637954, 25.2839488210321, 0.06660934923162141, 733.463187712759], [6.523873294635638, 37.959929597903724, 0.06950533268805693, 386.96309701353425], [-0.000314769665418501, 39.69161007588642, 0.05053080043477458, 161.03051821776384], [-1.8748993505715167e-5, 39.691221734491, 0.05111919056899107, 94.49649379670983], [-0.000100253726999635, 39.691187842942924, 0.051089403413000285, 94.43746108979833]]),
    ("slalom", &[[17.1080370262398, 16.840300733248284, 4.138768063341242, 801.9605169976522], [16.75513996163428, 32.74905759288987, 7.810030191857536, 800.9477843546846], [16.640153250241234, 48.47521885042731, 12.228602786765423, 803.9943911286501], [14.70000426895168, 63.88967265398676, 12.006713254328096, 802.5134439986615], [16.562782279251966, 75.73533107999731, 1.6255212926382234, 802.96309978975], [16.962836945413176, 86.06864117827415, -11.26814629956801, 801.1144281352599], [16.772194468503447, 95.97293504466204, -24.214584649470652, 801.1998206433287]]),
    ("drift", &[[10.7530033933216, 13.80263830546614, -2.778290466355655, 629.710321134097], [-5.762792498412375, 19.842085590762018, -9.009041430639716, 798.4481613768392], [2.2724330399407653, 20.518639691718953, -10.6315157808259, 798.2697658528633], [4.958751708042508, 18.42618492776876, -6.002959789212972, 800.0536171356194], [-1.8988385383321749, 13.985139842764161, -5.679891026928633, 798.0510521651523], [4.109297193894519, 15.256852288686341, -5.357464335599467, 704.3468960803306], [6.8655723819444505, 16.19677496489763, 1.0296270154932297, 313.32770692849823], [-0.009767994726653581, 16.266446918115232, 3.918410118263789, 94.78913359724639]]),
    ("rough", &[[10.733362901810509, 10.843598989653737, 0.17114464491882972, 554.1431545585058], [10.920798703423538, 21.843606073289862, 0.8479542295048098, 520.9078972570551], [11.015884459778588, 32.80730024566349, 2.079675040766596, 507.5284385160831], [10.888141529870163, 43.76591850098814, 2.818506901327723, 515.9674332440906], [11.022432309132109, 54.77823797368889, 2.818506760081239, 506.99935221614305], [11.007439568895105, 65.7881071560067, 2.8354700517131968, 507.2380333214002], [11.005323222768189, 71.28457898179013, 3.101998358796212, 507.1111020370518]]),
    ("tumble", &[[1.0957485950685955, 4.112985175651316, 0.046656224184128174, 156.97973554154848], [0.8773600413565668, 5.37962849362609, 0.5565710888469485, 773.0837787259246], [7.5111270412716955, 7.350980973762359, -2.9183364446534426, 678.4460806115304], [-2.0009912464476587, 4.679794572363641, -2.637178066764068, 304.01391011325035], [-7.491057663784956, 0.7746106794154107, 0.0551457615444521, 411.4190323414328], [-10.102200066122922, -7.391766169863542, 1.393436233369998, 609.2252095214724], [-12.360874999739558, -17.37174177667437, -3.7744863947224365, 736.1214874918893]]),
    ("retune", &[[17.29341748830025, 15.741711174513746, 1.2761940898656396, 803.190042249336], [17.12772606431762, 30.80833399528748, 9.15803518951909, 800.5437505948103], [16.471799348518434, 39.76089534137506, 23.333853406455244, 756.1844589603652], [16.250424855512563, 44.18982797492805, 38.981206820345264, 750.361682234177], [16.105824799101214, 51.67613357229132, 53.19822475801678, 750.6394944097092]]),
    ("launch_1600", &[[5.797665040488687, 1.8751333271956336, 0.05861241703983101, 277.68347752437995], [13.381108888140789, 11.45353635256438, 0.2712268207415799, 651.3418066270468], [18.111014154406597, 27.098012698118843, 1.2759014666154842, 521.5715852660343], [23.091320378329314, 47.62493108144282, 3.6010320083889376, 662.5306960170457], [26.246277581897882, 72.21104082741903, 7.074018575232112, 526.4590197463789], [29.58401185242221, 99.93305561271688, 10.590649094190953, 593.1201919179389], [32.60951551178741, 130.9720790075227, 12.888596108334257, 653.3610187101186], [35.31776552808904, 164.96136720323892, 13.119623373693459, 706.5941575418199], [36.83248044117255, 200.939727419245, 11.606238255851522, 552.0915039461946], [38.75502909438326, 238.71187729095917, 9.85696855104585, 580.8617080243155], [40.489065778689856, 278.34798033888825, 9.806956329105459, 607.0394059331848], [42.054909115734105, 319.51832752644975, 12.807885656693559, 630.3122029263708], [43.489802249331355, 361.86696663180936, 18.882841837663875, 651.1997567024817], [44.797415324800696, 405.34664707907234, 26.601724182374014, 670.6010414050269], [31.0851421293587, 442.780089360414, 33.03971510472596, 504.57723737172097], [18.28335522297544, 467.0064793341714, 37.266974443016096, 249.88573293441283], [6.051604936126312, 478.97295577957993, 39.309893148534094, 94.31226262383778], [-0.008126516516737589, 480.44029354699234, 39.546496785918585, 94.4117322859673], [-2.3231365262113834e-5, 480.4398700651113, 39.54674721573488, 94.41173754704373], [-1.790540278099052e-5, 480.4398524539131, 39.54674414059281, 94.41173754732172]]),
    ("drift_1600", &[[10.622578961159704, 13.685777656869826, -2.7855886932607676, 591.599346661995], [-5.545699484376492, 19.490890557484335, -8.97737528977037, 744.5683735627284], [2.2116421595330755, 19.907727570933094, -10.638962124941697, 744.3525962838982], [6.264228005651157, 18.15889606229571, -5.577609059590092, 747.4756056560233], [-2.6078244732828746, 13.138895126690892, -4.2667892946973245, 744.1953668081668], [2.8463194328407737, 13.431634687263246, -4.807796631875531, 408.59843310693674], [3.870189295918726, 14.916268108439274, -0.984716041517241, 177.036863283427], [-0.0028047214368643178, 15.180388446254366, -0.21145959459675, 94.41284223898896]]),
    ("launch_rigid", &[[5.537248719837544, 1.747468416543214, 0.057198367050372456, 250.44788775779028], [12.557546750356844, 10.47545987333904, 0.22580180039536377, 620.6354741846924], [18.4134132609864, 26.1222951184001, 1.1540709469792567, 533.2538737324238], [24.325463274468817, 47.380546070556775, 3.479652259109579, 704.4454666933299], [28.109733684033785, 73.55648589361853, 7.097773060470416, 566.5552463900723], [32.12554483253145, 103.45911650782593, 10.81303597971522, 648.3508127192069], [35.868718677223164, 137.40985320163531, 13.218479830350827, 723.2384778770252], [38.149742975519686, 174.79256324669427, 13.339802282378244, 599.8018630264628], [40.677701579862976, 214.20135518030588, 11.568903194300468, 612.4970680413281], [43.03161930533649, 256.0258300224414, 9.540393838118034, 648.2195291761868], [45.17856494692915, 300.15020182226357, 9.324656370557438, 680.905862043068], [47.1003918268587, 346.2074633531564, 12.349949876192367, 709.4328089085838], [48.82500115293116, 393.7763055327557, 18.62025286608492, 734.4737864615702], [50.35237861509363, 442.7420684162888, 26.611659114502842, 757.0177901933878], [36.32476438556791, 485.60043223345826, 33.36237258090661, 607.202352632641], [23.266114409754177, 514.9328940085932, 38.001889015126046, 417.7355014713178], [10.86058255627107, 531.7678807878036, 40.60823311156644, 179.19463247275868], [-0.10289787081677258, 536.5328469379707, 41.30704831611323, 94.44253259299082], [2.7651758304329746e-5, 536.5262456262315, 41.30644606156782, 94.43818155299076], [-1.8995436703186203e-5, 536.526233550453, 41.306441731694655, 94.43818148673395]]),
    ("slalom_rigid", &[[17.10945548962133, 16.839538956053982, 4.144121512135926, 801.9525115342958], [16.802793340035723, 32.76263349449369, 7.841844938353641, 801.35887727524], [16.647017048039405, 48.48350193691226, 12.391060130958301, 803.994043441142], [15.798401037255605, 64.0396794370768, 12.204570416090382, 799.7047619822265], [16.321318039763987, 79.09716777093632, 5.205922927125014, 803.137277977501], [16.650558657428032, 92.13097356803767, -4.711652186193241, 801.0957669275032], [16.098083925474054, 105.14421208375038, -14.234947937911308, 800.6330586815525]]),
    ("rough_rigid", &[[10.733733107314762, 10.843589131607411, 0.1726420633426353, 554.05992359631], [10.930853215466588, 21.84203112870033, 0.8737770738412233, 519.0165838474766], [11.016046275698203, 32.81301170979971, 2.029993053230369, 507.54096217604234], [10.876975740789197, 43.77400655877017, 2.7182106679156015, 518.6333297226564], [11.023652794755321, 54.78882709428718, 2.6834224810146656, 506.9467506927128], [11.00748328594524, 65.79857061040703, 2.727789357149753, 507.2448473602466], [11.005348865812117, 71.29425185150427, 3.010364509528663, 507.1173462119101]]),
    ("tumble_rigid", &[[0.7701748170868782, 4.173367436899339, 0.14275494416562265, 155.51238989148442], [0.20080567221338308, 5.687404835990514, 2.434924890931163, 782.5076899690463], [7.433066147343176, 9.775582062811132, 3.33893020825468, 694.3715751251849], [-1.9991968568566187, 4.680691055204893, -2.6365940764307902, 303.98439343514804], [-7.515607084147298, 0.7888995416688617, 0.07269932006478917, 408.41755444851344], [-10.225072026103906, -7.4127717126520665, 1.517498352083334, 599.522827152132], [-12.505713809504762, -17.617666857899167, -3.5060727416425364, 730.8831820374514]]),
];

#[rustfmt::skip]
const REFERENCE: &[Ref] = &[
    ("launch", 0x7c74e67d277a9bd4, &[0x91dc8a2ec3bc7003, 0x06521b5448e19055, 0xa7c27885ae95558b, 0x3f24776520f0af8b, 0xdaf002017c6878f6, 0x7fa749d0dc44b44f, 0x4a9c35c50ef7dbc0, 0x1e1ea1cc97e2aea4, 0x4e8feabc0b7e7b28, 0x030ad6a805f92a9b, 0xaeffe61dd6b13f76, 0xdc7ad9d14b507c1f, 0x4461e1f307d6340b, 0x0f4ede4a89060a7e, 0x786fd1df98696144, 0xc2ecf40530c5187d, 0x93c47311ecf13336, 0x654c25201f728c10, 0x5f91973290544d43, 0xf0a30896b18ec64c], [0xbef2e9b8628ea378, 0x4080be1c9f00bb84, 0x40470ba0d0b18547, 0x40579c0b2a5ccf2a]),
    ("braking", 0xc7b7a6d89957ba8f, &[0x64aab5f8bfe7c19f, 0x0a85a18cdd751088, 0x055eb00d8c442dde, 0xdc4b32e4ed6b8a6e, 0xf88f32fca310c35d], [0xbf1a47e9ea415be2, 0x4043d878d7de6a92, 0x3faa2863e9a97788, 0x40579bff5ccc7d35]),
    ("slalom", 0x04823e4463ca3feb, &[0x06222becdf734b7e, 0x6ec41d7f3eea6fd8, 0xb9dafe6951d3736e, 0xe0791aa42945aac7, 0x81692b74cd2a09e8, 0x0b236ba9f277a030, 0x6707431221de8966], [0x4030c5ae89645f8d, 0x4057fe4491597d5e, 0xc03836ef0503b27d, 0x408909993b90c134]),
    ("drift", 0x45c48b79db889da1, &[0x203b2040c6e7c33f, 0xd171f513fc49e58a, 0x6e08fee102a8ab4c, 0xf90adc4de30e01f2, 0xc3b9894da239ef54, 0x3844d691f8a8aad8, 0x05ad3c41a5a2da42, 0xd29dfffb459d3df4], [0xbf84013e0f3013b3, 0x40304435dd7f6cb9, 0x400f58e767721146, 0x4057b2812a341647]),
    ("rough", 0x482a31b9d672495f, &[0x3fd18fdeb4a4f12a, 0xe38d4ef1ed79adb9, 0xf6b30cb6094d19a4, 0x5dcdedf9ea3f468a, 0xdace14804fa082b6, 0xa4c59f837f32368a, 0x08aa56575af41de5], [0x402602b9b9b765bc, 0x4051d2368ac2faba, 0x4008d0e483fa33ef, 0x407fb1c712edfa82]),
    ("tumble", 0x20db68ea1d028b9d, &[0x0d8b214bd770f828, 0x3503bb45c5f84b8a, 0x69f6be124e156b45, 0x1b7d670aba120918, 0x6b664ebd35cca063, 0x5ab916044becd395, 0x7bc2b2a8528a09dd], [0xc028b8c49ba3a69c, 0xc0315f2a78155f94, 0xc00e3225ec443d3d, 0x408700f8ce6f244a]),
    ("retune", 0x8782dfac92e743eb, &[0x7725dd52a1436a23, 0x905f716ac26c4335, 0xfb3861dabddf48bf, 0x9e13e6581ae51cb3, 0x5a8ffb3b13c4853b], [0x40301b1755833ed8, 0x4049d68b8b7e5c04, 0x404a995f6dca7843, 0x4087751daf3ebd68]),
    ("launch_1600", 0xf4023ef708f6418c, &[0x013538debab7c554, 0x890e2e2368dc408a, 0x353dc1a3ad0b87db, 0x3b969d1168087ed4, 0x433dd03f86673d72, 0x8fc6829c58219c90, 0xb3aca096eecae660, 0xe0fb6add747e4901, 0x94618dd1446c45c0, 0xb42d6305efe848dd, 0xc6d8f0e73a9f487a, 0xb56db7faa33ce193, 0xa569a5bae593214c, 0x85105e16a54e7539, 0x868823d103e061af, 0xb24c2415f6360be3, 0x74508cefb0cd24a7, 0xbd73fc393a5ba14f, 0x34d21a96cc6c9b5f, 0x39882cb55c2fd688], [0xbef2c671e8eaf385, 0x407e0709a2ba09f1, 0x4043c5fbb6459031, 0x40579a59e871120d]),
    ("drift_1600", 0xf121a42bd5a7b23e, &[0x26c01ebfa43c14b5, 0x9a9d5800e68055c5, 0x7b8ed256a5021364, 0x4fc38196a7f20907, 0x2662c6b9fda49b06, 0x5aa1074acd0cfe3a, 0xd79cdd13babd8ffa, 0x369fb96aa495342c], [0xbf66f9ed5b102769, 0x402e5c5bdfda7a39, 0xbfcb111ba59bf862, 0x40579a6c01dab75c]),
    ("launch_rigid", 0x9090e54445d88b68, &[0x22cb880590aa188c, 0xc7fc289b3505966a, 0xec11d9c96a47d11a, 0xc77240b785690dc4, 0xc5e2d19c60b79756, 0xe411a201373b79a3, 0x09b42fa773211f2c, 0x7aca3f106caac550, 0xde05b20ca8aa30e6, 0x720b9bb7ceaf1dba, 0x65b7996c299b4bf1, 0xee30386a2936221f, 0xeb899e7ad72a6625, 0x671de3afba19dfd5, 0x5f93c3a4f126fc16, 0xd7065f8540862680, 0x907cdf679e56f9d5, 0xb4763bdf352d001a, 0xa2eb6d31c6ba7cab, 0x912fc1149fa7eca3], [0xbef3eb0c7871367c, 0x4080c435b9ef8a0b, 0x4044a7397b8fe130, 0x40579c0b2a5ccf0a]),
    ("slalom_rigid", 0x1244bff63601514a, &[0xbf017fcc0c393d6c, 0x2a370b9ce76d9225, 0xcb79bd00f2f0cb51, 0x26f33d298bfab698, 0x5423f563567eadeb, 0x39b61df0fa680ea6, 0x45b2c29458c3e4c8], [0x4030191c07342cc0, 0x405a493ac551d884, 0xc02c784b189b38b6, 0x408905108111edb9]),
    ("rough_rigid", 0xefd06156fa9316a5, &[0x893062e56ee943d0, 0x46d41beacf159f77, 0x56e6604b7b1aa54f, 0xeb2d8cba50dc4d27, 0x8857a3262f5c6540, 0xf55dd1c24a740c68, 0xf107d132037d2bfe], [0x402602bd162777ac, 0x4051d2d505b7bfe4, 0x40081539fcebb7b0, 0x407fb1e0a66be76b]),
    ("tumble_rigid", 0x15ad8ee7ed2bd7ac, &[0x6cd237e414f757c6, 0xd170fed3046ebac1, 0xb1533da4d6825043, 0xf2e5012bdc272903, 0x13583cfa563aee52, 0x3a0b5dcff85b8249, 0x3378541387efe490], [0xc02902eceba1eac6, 0xc0319e1f6a4a8000, 0xc00c0c6fdd96039a, 0x4086d710c1be7a28]),
];

/// Relative tolerance of the value check [-]: |now - recorded| <= VALUE_TOL * max(|recorded|, 1).
/// The worst difference measured (18 Dec 2026) was 3.6e-13 between the macOS reference
/// and Linux x86-64, and 4.5e-14 between two matrix kernels on one Linux machine; 1e-10
/// leaves almost 300 times that, while any real change to the roadster moves these values
/// far more.
const VALUE_TOL: f64 = 1e-10;

/// The roadster's speed, x, z and engine speed at the end of every simulated second agree
/// with `VALUES` on every system (the bit-exact hash check runs on macOS only).
#[test]
fn roadster_trace_matches_recorded_values() {
    let mut failures = Vec::new();
    for (name, out) in outcomes() {
        let Some(&(_, want)) = VALUES.iter().find(|r| r.0 == *name) else {
            failures.push(format!("{name}: no recorded values"));
            continue;
        };
        if want.len() != out.values.len() {
            failures.push(format!("{name}: {} seconds recorded, {} now", want.len(), out.values.len()));
            continue;
        }
        let off = |a: f64, b: f64| (a - b).abs() > VALUE_TOL * b.abs().max(1.0);
        if let Some(sec) = want.iter().zip(&out.values).position(|(w, n)| w.iter().zip(n).any(|(&w, &n)| off(n, w))) {
            failures.push(format!(
                "{name}: speed/x/z/engine differ from second {} on: recorded {:?} now {:?}",
                sec + 1,
                want[sec],
                out.values[sec]
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "bit-exact against a macOS build: other systems' maths libraries and matrix \
              kernels differ in the last digits (roadster_trace_matches_recorded_values \
              checks every system)"
)]
fn roadster_trace_is_bit_identical_to_reference() {
    let mut failures = Vec::new();
    for (name, out) in outcomes() {
        let Some(&(_, hash, seconds, finals)) = REFERENCE.iter().find(|r| r.0 == *name) else {
            failures.push(format!("{name}: no reference"));
            continue;
        };
        if hash != out.hash {
            let first = seconds.iter().zip(&out.seconds).position(|(a, b)| a != b);
            let f = |b: &[u64; 4]| b.map(f64::from_bits);
            failures.push(format!(
                "{name}: trace differs (first differing second: {first:?}); final speed/x/z/engine reference {:?} now {:?}",
                f(&finals),
                f(&out.finals)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
