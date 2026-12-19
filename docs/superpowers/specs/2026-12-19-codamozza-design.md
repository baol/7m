# La Codamozza, drivable

The small mid-1980s three-door hatchback with the cut-off tail, parked today at the
kerbs of the villages (`VehicleKind::Hatchback`), becomes a car to drive: front engine,
front drive, the two-wheel-drive sister of the hatchback 4x4. A plan; nothing is built
from it yet.

## Decisions

| | Decision | State |
|---|---|---|
| Car | The parked cut-off-tail hatchback, not a new shape | decided (19 December 2026) |
| Name | **la Codamozza**, key `codamozza`, from the car names plan (`2026-12-19-car-names-design.md`): coda mozza, docked tail. What it is: a cut-off-tail hatchback | decided (19 December 2026) |
| Version | The base 1.0 litre first; the small turbo as a later stage of its own | decided (19 December 2026) |

## Why this car

- **The lightest front-drive road car in the game**: about 720 kg on narrow 13 inch
  tyres with about 33 kW. The cup hatchback is front-drive too, but a racing car on
  slicks at half as much mass again.
- **The tail does measurable work.** The roof runs level to a sharp edge and the body
  ends in an upright panel: the flow leaves at that edge and the wake stays as small as
  a much longer tapered tail would give. The factory published a drag coefficient of
  0.31, low for a car 3.39 m long. With a frontal area of about 1.75 m² (to be measured
  from the drawn body's silhouette, as `saloon::frontal_area` does) the drag area is
  about 0.54 m², against 0.76 m² estimated for the 4x4. Check by hand: at 145 km/h drag
  is ½ · 1.2 · 0.54 · 40.3² ≈ 530 N and rolling resistance about 120 N, so 26 kW at the
  wheels, 29 kW at the engine at 90 % driveline efficiency: the published top speed and
  the published power agree with the published drag. The car model is given the drag
  area and must reach that speed on its own; a miss is reported as a miss.
- **Lift** (`Aero::cla_front`, `cla_rear`): no published figure is expected. The values
  are taken from published wind-tunnel ranges for square-tailed hatchbacks, flagged as
  assumed, with the rear lower than a sloping-tail body's because the flow separates at
  the roof edge instead of over the rear window.
- **A rear axle the game lacks** (below), and later the first turbocharged engine.

## Figures and where they will come from

Recalled figures, each to be confirmed from a source before it enters the code:
length 3.39 m, width 1.51 m, height 1.43 m, wheelbase 2.16 m (already the parked
model's); kerb mass about 720 kg; 999 cc single-cam four, about 33 kW at 5000 rpm,
about 80 Nm at 2750 rpm; five speeds; 135 R13 tyres; discs in front, drums behind;
about 145 km/h and 16 to 17 s to 100 km/h.

| Figure | Kind of source | If missing |
|---|---|---|
| Dimensions, tracks, overhangs, tank | factory dimension sheet | the sister's sheet where the shell is shared, flagged |
| Masses, axle split | specification database, period road test | component masses as in the sister's file (estimate) |
| Engine curve | factory engine chart, digitised | power and torque peaks plus a volumetric-efficiency curve of the engine family (estimate, as the cup hatchback's road engine) |
| Gear and final-drive ratios | workshop manual, parts catalogue | database; a forum quote is marked weak |
| Springs, bars, dampers | parts catalogue (wire, coil diameter, turns), derived rates | ride frequencies typical of the class, assumed |
| Brakes (disc, drum, cylinders) | parts catalogue, derived torques | the sister's hardware where the part numbers match |
| Tyres | sizes and pressures from the handbook | the sister's period narrow radial (`road_tyre`), assumed |
| Drag coefficient | factory figure as printed in period road tests | none: it is the point of the car |
| Lift, CG height, body torsional stiffness | none expected | estimates, flagged with their basis |
| Rear axle geometry | factory cutaway drawing (layout only) | measured estimate from the cutaway and the sheet |

Sources are gathered with the owner: sheets and charts supplied as for the 4x4, or
looked up once that is agreed. Pictures and drawings are measurement references and stay
outside the repository.

## Physics

**Reused as they are**: MacPherson struts with strut friction (`MacPherson`,
`StrutFriction`), the front-drive layout with an open differential and no transfer
(`DriveLayout`), the synchromesh gearbox, the brake helpers, the frame and body builders,
the sister's shared hardware constants where the parts are the same (each one checked).

**One new kind**: the rear axle. As understood from the layout (to be confirmed from the
cutaway): a rigid tube joining the two rear wheels, bent forward in the middle to a
single joint on the body, with a trailing link each side, coil springs and separate
dampers. A dead axle located at three points: no camber change in roll, a roll centre at
the central joint's height, roll steer set by the links. It goes beside `TwistBeam` and
`FourLink` in `axle.rs` and `suspension.rs`, inert for every other car.

**Later, with the turbo version**: a turbocharger in `engine.rs` (compressor and turbine
maps reduced to boost against engine speed and load, the rotor's inertia for the lag, a
wastegate limit), inert for the other engines.

**Tests** (`tests/codamozza.rs`; bands are regression bands with the period figure
beside them): corner weights and ride height at rest; ride frequencies; top speed,
limited by power, against the period figure, and a coast-down against the drag area;
0 to 100 km/h and in-gear times against the road test; braking distance; constant-radius
limit and understeer gradient; roll per g; lift-off and trail braking; the new axle's
kinematic curves (roll centre, roll steer, track change) against its geometry; an energy
check; step cost beside the other cars.

**Second reader**: a separate reviewer checks every figure against its source before
the physics patch is committed (stage 2), and again for the turbo (stage 5). Findings
come back as one list.

## Body, cabin and game side

- **Driven body**: a builder of its own in `vehicles.rs`, shaped like the parked car,
  about 1,500 triangles, wheels as separate parts, glass apart. The parked mesh and its
  hash row stay as they are; the driven body adds its own rows.
- **Cabin** in `cars/codamozza/cabin.rs`: dashboard, wheel, lever, a speedometer
  on `DialNeedle`. Renders at 1600x900 go to the owner before the look is called done.
- **`CarDef`** in `cars/codamozza.rs`, after the saloon's: names, parameters and
  engine, contact outline, cameras, speedometer, engine voice from four cylinders, the
  wheel's turns, `setups/codamozza/`, tyre sets and pressure law, tunables. Then
  its row in `cars/mod.rs` (`CarKind`, `ALL`, `TABLE`), `selftest.rs` with its lines
  after the existing ones, and the words written by hand (`cli.rs`, `web.rs`,
  `help.rs`, the MCP server's lists, `web/index.html`).
- **Docs and pictures**: manual ("Choosing a car"), help card, README with new
  pictures, CHANGELOG, `docs/design.md` (its vehicle data and "as drawn" sections),
  `docs/architecture.md` for the new axle kind.

## Stages, each able to merge alone

1. **The rear axle kind** with its kinematic tests; no car uses it yet.
2. **The car's physics**: `cars/codamozza.rs`, its tests, its section in
   `docs/design.md`; figures read by the reviewer first.
3. **Drivable**: `CarDef`, driven body, a plain cabin, self-test lines, docs, pictures.
   This is the release increment.
4. **Cabin and look pass**: detail, renders accepted by the owner.
5. **The turbo version**: the turbocharger model, then the engine as a second engine of
   this car (the engine row appears by itself), wider tyres as a tyre set, its tests
   against its own period figures (about 63 kW, about 180 km/h, about 12 s to 100 km/h).

Each stage ends with the reviewer, then one full round of checks on the final code, and
reports the frame rate of what it draws.

## Approaches considered

- **A car of its own that borrows the sister's shared figures** (chosen): the 4x4's
  file, tests and self-test lines stay untouched, and the new car's differences (rear
  axle, drag, mass, gearing) are in one place.
- **A second trim inside the 4x4's file**, as the cup hatchback's road and race trims:
  less text, but the two cars differ in rear axle, driveline and ride height, and every
  edit would sit beside a car whose output must not move.
- **Turbo first**: the most lively car soonest, but nothing drives until the
  turbocharger model exists.

## What stays as it is

The roadster's hashed trace; every existing car's self-test lines (output saved before,
diffed after); the hashed meshes, the parked hatchback's among them; the city car; the
mix of parked cars. The 4x4 keeps its estimated drag area: whether the published figure
of the shared shell should inform it is a separate question, since it would move that
car's lines.
