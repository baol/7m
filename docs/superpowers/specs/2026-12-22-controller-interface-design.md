# The controller module and the game's controller interface

A plan, 22 December 2026. Read from the code at main e443326, and its input code again at 6e4a144.
Built so far: stage 1's interfaces and `controls/shaping/` with today's figures (the tap model
is to come), and of stage 2 each device's shaping settings and the traction aid's in files.

## Why

Today the game reads devices itself: one function turns keys, buttons, axes and touches
into one input record, and the shaping of that record sits inside each simulated car.
A second player, a better keyboard feel, a wheel whose force and buttons belong
together and a car that tells the hands how big its wheel is all need the same thing: a
line between the devices and the game, with one small interface on each side of it.

Three aims, in this order: a clean architecture; every device behaving as it does
today, for now; and one kind of device (keys, stick, wheel) changed on its own, simply.

The files a device is described by, its bindings and the function table are the plan
`2026-12-21-controls-from-data-design.md` ("the bindings plan"); this note is the two
interfaces they sit behind.

```
 devices                 the controller module                        the game
 keyboard ─┐  Sample    ┌───────────────────────────────┐  Actions (a frame)
 gamepad  ─┤ ─────────▶ │ bindings ▶ merge ▶ shaping    │ ─────────────────▶ cards, view,
 wheel    ─┤            │ (files)   (seat)   (pieces)   │  Controls (a step)   the car
 touch    ─┤ ◀───────── │                               │ ◀─────────────────
 remote   ─┘  Feedback  └───────────────────────────────┘  CarSide, CarFeel, Situation
```

Three layers: the device drivers, the controller abstraction (the module), and the
game's physics and rendering. Two clocks run through it, as they do today: devices are read once a drawn frame; the
car is stepped every millisecond, none to fifty times a frame (`sim.rs`, `DT`), and
the shaping runs in each step.

## 1. The controller module's interface

### What a device provides

A device is an id and one system of the engine that reads the proven layer under it
and hands the module a sample each drawn frame. It knows its own controls and nothing
else.

| The device's system calls | With | Owner of the data |
|---|---|---|
| `module.connect(id: DeviceId, takes: Takes)` | kind, model (usb ids or name), instance for the session; what feedback it can take (force with its peak torque, rumble motors, a rotation range) | device |
| `module.offer(id, sample: Sample)` | its controls as they are now | device |
| `module.feedback(id) -> Feedback` | what to send to the device this frame | module |
| `module.disconnect(id)` | | device |

```rust
pub struct Sample {
    pub values: Vec<(Input, f32)>,   // every axis and button, as the layer under it reports
    pub edges: Vec<(Input, bool)>,   // downs and ups since the last sample, in order
}
pub struct Feedback { pub force: Option<f32>, pub rumble: [f32; 2], pub range_deg: Option<u16> }
```

`Input` is a key, a button, an axis or a place on the touch layer (the bindings plan's
`controls::file::Input`). The kinds, and the layer each stands on:

| Kind | Stands on | Takes |
|---|---|---|
| keyboard | the engine's keyboard input | nothing |
| gamepad | the engine's gamepad layer (gilrs under it) | rumble, through the same layer |
| wheel | the same layer for axes and buttons; `ffb::FfbDevice` for the force | force, range, rumble |
| touch | the engine's touches and `touch::TouchLayout` | nothing |
| remote | the control channel (`control.rs`), when a remote driver is wanted | nothing |

### What the module offers

| Function | Does |
|---|---|
| `assign(DeviceId, Player)` (stage 2; until then one seat, player 1's) | which player a device drives. The policy in use gives every device to player 1; split screen adds policies |
| `read(now, situation: &Situation)` | once a drawn frame: each sample becomes function values through the device's file; each player's devices are merged by the seat's rules (the bindings plan's) |
| `seat(Player) -> &mut Seat` | the game's side, section 2 |
| `name(Function, Player) -> Name` | the control's printed name for the device in that player's hands |
| `files()` | the library: the game's files, the player's own, saving one whole |

### The shared pieces

`controls/shaping/`. A piece is a pure function of its arguments, used by more than
one kind, and written once. Every argument is a figure from the device's settings, from
the car's side or, for the traction aid, from the player's own aids file.

| Piece | Signature | Used by |
|---|---|---|
| curve through points | `curve::at(pts: &[[f64; 2]], x) -> f64`, `curve::inverse(pts, y, rising) -> f64`, `curve::steepest(pts) -> f64` | the tap model's press, release and level curves |
| response curve | `curve::power(x, curve, max) -> f64` and its inverse | stick, triggers, pedals |
| span and dead zone | `span::scale(raw, rest, full, deadzone, invert) -> f64` | every axis |
| towards a target by rates | `rate::towards(x, target, up, down, dt) -> f64` | today's key rates, pedals |
| towards a target by a time constant, capped | `rate::follow(x, target, tau, cap, dt) -> f64` | a tap train's level, damping |
| the steering limit | `limit::steer(x, table: &SteerLimit, ground, speed) -> f64` | every kind whose file says `"steer_limit": true`: the game's keyboard and gamepad files do, its wheel files do not (stage 3) |

A kind's shaping is one file beside them that calls the pieces and holds the laws only
that kind has: `keyboard.rs` (today's speed-scaled key rates with their limit, as *rates*; the tap
model, as *taps*), `stick.rs` (today's limit by speed and slip, its
catch in a slide, flick steering), `wheel.rs` (rotation to lock, the brake's
curve), `touch.rs`.

## 2. The game's abstract controller interface

The only thing the game sees: a seat per player, a controller per car, two records
down, three up. The two are apart because their owners are: a player has one set of
devices, and may drive several cars, each with shaping state of its own.

```rust
/// A player's devices, read once a drawn frame.
impl Seat {
    /// What was asked for, and the merged record of the positions.
    pub fn frame(&self) -> &Actions;
    /// What the car does to the hands (stage 3; until then the force feedback
    /// builds and reads its `CarFeel` itself).
    pub fn feel(&mut self, feel: &CarFeel);
}

/// One car's controls, shaped once a physics step.
pub trait Controller: Send {
    /// The positions of this car's controls.
    fn step(&mut self, car: &CarSide, dt: f64) -> m7_physics::Controls;
    /// The car was put somewhere else: the shaping starts from rest.
    fn reset(&mut self);
}
```

Each car of the simulation's list (pull request 140) holds a `Controller`. `Scripted`
is the one every car has today: it is handed a `RawInput` and the player's aids at
every tick of the simulation (`set(raw, aids)`) and shapes them. A driven car is handed its seat's
`frame().raw`; autodrive, the self-tests, the tests that build a `RawInput` and
`--replay`'s rows hand it theirs, the script itself staying the game's, since it reads
the road. While there is one player every car is handed player 1's, as today.

### Down, owned by the controller module, read by the game

`Actions`, once a drawn frame:

| Field | Type | Is |
|---|---|---|
| `pressed` `held` | `FunctionSet` | the functions given this frame (shift up, reset, camera, pause, accept …), each press once |
| `value` | `Option<(Function, f32)>` | a slider's value (the replay's position), from stage 2 |
| `choice` | `Option<(Function, usize)>` | an item of a list (a car, a scene), from stage 2 |
| `raw` | `RawInput` | the merged positions before shaping, for the recorder, the rewind's channels and the drive log, as today |
| `from` | `Source { steer: Option<DeviceKind>, pedals: Option<DeviceKind> }`, and the device's id from stage 2 | what gave them: the status line, the names, the force's gate |
| `flick` | `bool` | flick steering, the player's setting, off while a finger steers |
| `live` | `bool` | whether driving functions act this frame (not paused, not the replay), as the reading saw it |

The traction aid and the flick are one pair on the simulation, the player's
(`Sim::aids`), handed to every car's controller with the positions; the head-up
display shows the aid and a timed run saves it from there. How the traction aid acts is
the player's too, in a file of its own (`assets/controls/aids.json`, a player's own in
`controls/aids.json`); the flick's figures are the controller's (`controller.json`). A car's
controller is given both when it is built.

`m7_physics::Controls`, once a physics step: `steer` −1..1 of the wheel's lock;
`throttle`, `brake`, `clutch`, `handbrake` 0..1; `shift_up`, `shift_down`. The type
the car takes today. A separate shifter's lever joins it with the wheel plan's stage
2.

### Up, owned by the game, read by the controller module

`CarSide`, once a physics step, what the shaping needs:

| Field | Type | From | Changes |
|---|---|---|---|
| `wheel_turn_deg` | `f64` | the car's descriptor (`CarDef::wheel_turn`) | per car |
| `wheel_diameter_m` | `f64` | the car's descriptor, a new figure measured on the cabin's drawn wheel (stage 3) | per car |
| `steer_limit` | `&SteerLimit`: for each kind of ground, points of speed against the share of lock | the car's own data: `cars/<car>/steer_limit.json`, named by its descriptor (stage 3) | per car |
| `ground` | `GroundClass`: paved, loose or soft, from the surface the sim finds under the wheels (`m7_scene::terrain::Surface`) | the sim (stage 3) | per step |
| `full_lock_deg` `wheelbase_m` | `f64` | the car's parameters | per car, per setup |
| `clutch_pedal` `own_control` | `bool`, `Option<&'static str>` | the car's descriptor | per car |
| `pedals` | `Option<PedalFeel>`: travel and force at full | the car's parameters where a car has them; none has today | per car |
| `speed` | `f64` m/s | the sim | per step |
| `front_alpha` `rear_alpha` `rear_slip` `slip_rate` | `f64` | the sim (`sim_car::shape_input` computes them today) | per step |

`CarFeel`, once a drawn frame, what the feedback needs (`ffb::FfbInput` and the
rumble's inputs of today): `steer_torque_nm`, `wheel_rate`, `steer`, `speed`,
`ground_speed` (over the ground in any direction: the slide's rumble reads it, where
`speed` is forward), `rear_alpha`, `rear_kappa`, `hit`, and `resets`, the count of
times the car was put somewhere else (the force fades in after one). `wheel_rate` is
at the player's wheel, so the seat scales it by that wheel's lock setting.

`Situation`, once a drawn frame, an argument of `read`: driving, the replay or the
globe; the card that is up; paused; whether the window has the focus. It decides which
functions act (the bindings plan's "When") and stops the force.

Nothing else crosses. The game never asks which device; the module never asks which
car.

### One example per device

Figures after an arrow follow today's formulas where one is named; the tap's level,
the stick's limit and the torque are for illustration.

```
A KEY, the up arrow, tapped for about 95 ms
 keyboard    → Sample { edges: [(ArrowUp, down)] }, two frames on: [(ArrowUp, up)]
 file        → ArrowUp is `throttle`
 merge       → the seat's pedals come from the keys; raw.throttle 1, then 0
 step ×95    → taps::Channel(throttle).step(feel.throttle, down, 1 ms, pace 1.0) rises to 0.18,
               min(0.18, the traction aid's ceiling)
 Controls    → throttle 0.18;  Actions.from.pedals keyboard
```

```
A STICK, pushed half left at 90 km/h
 gamepad     → Sample { values: [(LeftStickX, −0.50), …] }
 file        → `left_x` is `steer`; settings: deadzone 0.08, curve 0.5, flick on
 merge       → raw.steer −0.50, raw.analog_steer
 step        → span::scale(−0.50, 0, 1, 0.08) = −0.457 → curve::power(−0.457, 0.5, 1.0) = −0.21
               × the stick's limit of today (25 m/s, car.rear_alpha, car.full_lock_deg, car.wheelbase_m) ≈ 0.25
 Controls    → steer −0.05;  Actions.from.steer gamepad
```

```
A WHEEL WITH FEEDBACK, a G29 turned a quarter right, the car pushing back
 wheel       → Sample { values: [(LeftStickX, 0.20), (RightStickX, 0.31), …] }
 file        → `rim` is `steer`; settings: rotation 900°, rotation for full lock 612°
 step        → 0.20 × 900 / 612 = 0.294 (`wheel::wheel_to_steer`); the hands are the shaping
 Controls    → steer 0.294;  Actions.from.steer wheel
 CarFeel     → steer_torque_nm 3.1, speed 21, rear_alpha 0.01, resets 4
 feedback    → Feedback { force: ffb::feel(…, the file's settings, takes.peak_nm).target, range_deg: 900 }
```

```
A REMOTE DRIVER through the control channel       A SCRIPT (autodrive, a self-test)
 remote  → Sample { values: [(steer, 0.2), (throttle, 0.5)] }   game → scripted.set(RawInput { steer: 0.2, … })
 file    → `remote.json`: each value is its function           step → the same shaping → Controls
```

## The rules that keep it clean, each with its check

Each check is a test in `controls/rules.rs` that searches the sources, unless said, and
holds from the stage named.

| Rule | Check | From stage |
|---|---|---|
| A kind's base law drives alone; every aid is a layer on top. | Each kind's shaping has one base law (keys or stick to the wheel) and its aids (the steering limit, the catch in a slide, flick steering, the traction aid) as separate steps, each switched by a setting: in the device's file, and the traction aid by the player's own, with its figures in `aids.json`. A test per kind drives its recorded patterns with every aid off and with each one on alone. | 1 |
| One kind is changed on its own. | A change to how keys, a stick or a wheel behaves touches that kind's shaping file and its device file, nothing else: no kind's shaping file imports another's, and each kind's recorded patterns are a test of their own, so a change to the keys leaves the stick's and the wheel's tests untouched. One test stands between two kinds while their figures are equal: `the_flick_starts_from_the_keys_rates` records that the stick's flick starts from the keys' rates, and is deleted with the first retune of either. | 1 |
| The game never reads a device. | `sim.rs`, `sim_car.rs`, `main.rs`'s `step_physics`, the recorder and the rewind take input only as `Controller`, `Actions`, `m7_physics::Controls`. | 1 |
| | No key, button, axis or touch type is named outside `controls/`, `keymap.rs` (key names) and `ios_pad.rs`. | 2 |
| No device knows a car. | Nothing under `controls/` imports `cars`, `sim`, `sim_car`, or a car's parameters; the roadster's lock, on which the keys' and the stick's rates are calibrated, is computed by the game from the car's geometry at load (`cars::keys_base_lock_deg`) and handed to each car's controller. | 1 |
| Shaping is written once. | `shaping.rs`, `response.rs` and the key-feel trial module are gone; each piece's name is defined once in the sources. That a kind's file holds only its own laws is the reviewer's read. | 1 |
| Every parameter is in a file, with a default. | For each kind, the settings its shaping reads equal the keys of `settings` in the game's file for it, both ways. | 2 |
| A saved file is complete. | A player's file written by the game parses and passes its check with the game's files taken away. | 2 |
| Proven layers underneath, a device's own protocol last. | The table of kinds is the list; `hidapi` is used by one file, `ffb/classic_hid.rs`. | 1 |
| Same input, same drive. | The self-test prints the same lines (it goes through `Scripted` and the same shaping: the keyboard's *rates* and the stick). The *taps* kind gives the key-feel page's figures on its recorded patterns (`tools/keyfeel/port-vectors.json`). | 1 |

## The keyboard's shaping: the key-feel model

Agreed on 22 December 2026 with the session that wrote it (`tools/keyfeel/`, its port
`keyfeel.rs` on branch `keyfeel`):

- The port moves to `controls/shaping/` with its recorded patterns and their test:
  `Channel`, `Params`, `Keys` into `keyboard.rs`'s *taps*; its `interp`, `inverse`,
  `steepest` become `curve.rs`; its `follow` becomes `rate::follow` with the cap as an
  argument. `Channel::step(params, down, dt, pace)` is called once a physics step, as
  the page calls it once a millisecond.
- Its parameters are the object the page saves, as it is: top level `version`,
  `wheel_full_deg`; per control `full`, `press`, `release`, `level`, `train`,
  `follow_up`, `follow_down`, `train_gap`, `stamp_after`, `average`, `hold_wait`,
  `hold_gain`. The page's own fields (`fast_rate`, `slow_rate`, `heavy_tap`,
  `measured_taps`) are kept in the file and not read by the game.
- The lab's finding, 22 December 2026: the base steering law must be drivable alone,
  with the aids as layers on top; the game is driven with the aids off. It is the rule
  above, for every kind.
- The keyboard has two kinds: *rates* (today's speed-scaled rates with the free-wheel
  return, its figures unchanged) and *taps*.
- From the car's side the model takes three separate inputs: the steering limit at
  this speed and ground, where the keyboard's file asks for it; a pace that scales how
  fast the control moves without touching tap timing (2 × `wheel_full_deg` / the car's `wheel_turn_deg`, and from
  stage 3 the wheel's diameter); and the traction aid's ceiling on the throttle.
- A key's edge reaches the model at the first step of the frame it was read in. The
  engine's keyboard input carries no time, so a tap's length is known to the drawn
  frame (17 ms at 60 frames a second; the measured light taps are 55 ms ± 20). A tap
  that starts and ends between two reads counts as down for half that frame's steps:
  an assumption, to be tried at the keyboard.

## What exists today and where it goes

| Today | Lines | Becomes |
|---|---|---|
| `input::gather_input`, device reading (`input.rs:98-265`) | 168 | the device kinds' systems and the seat's merge (stage 1: as it is, behind `Seat`; stage 2: from files) |
| `input::gather_input`, what a function does (`input.rs:277-359`) | 83 | stays the game's, reading `Actions::pressed`; a player's camera and map functions act on that player's view (`views::ViewId`, the first for player 1) |
| `input::autodrive` (`input.rs:478-830`) | 350 | stays the game's script; its `RawInput` goes to a `Scripted` controller |
| `shaping.rs`: `RawInput`, `InputShaper` | 1,062 with tests | `RawInput` stays, the merged record; the shaper's paths become `shaping/keyboard.rs` (*rates*) and `stick.rs` on the shared pieces |
| `InputShaper::traction_aid`, read in ten files outside the shaper (head-up display, timed runs, the dash, the control channel, the touch menu, three self-tests) | | `Sim::aids`, the player's pair; set through the function `input_aids`, and handed to each car's `Controller` with the positions |
| `response.rs` | 406 with tests | `curve::power`; the curves' figures stay in `controls.json` until stage 2 puts them in each device's `settings` |
| `sim_car::shape_input` and `SimCar::shaper` (`sim_car.rs:23, 194-230`) | | fills `CarSide` and calls the car's controller; a reset calls `Controller::reset` |
| `Sim::tick`, `advance`: every car takes the one `raw` | | take the controllers; one player: every car takes player 1's |
| the recorder's rows, the rewind's raw channels, the drive log, the force's gate on `direct_steer` | | read `Actions::raw` and `Actions::from` |
| `wheel.rs`: devices, raw values, capture; `wheel_to_steer` | 1,072, and 483 of tests | the gamepad's and the wheel's systems; `shaping/wheel.rs` |
| `ffb/`: `FfbDevice`, `feel`, the writer, the first supported wheel on USB | | reads `CarFeel`; from stage 3 the force device is the seat's wheel's, through `feedback` |
| `touch.rs`, `touch_view.rs` | 606 and 664, without tests | the touch kind's system; the layout and drawing stay |
| the in-game replay: recorded poses, shown | | unchanged: it shows, it does not drive |
| `control.rs`, the MCP server's channel: reads the car, sets tunables | | gains a remote device when a remote driver is wanted |
| the key-feel trial (`keyfeel.rs`, branch `keyfeel`) | 432 | `shaping/keyboard.rs`, `curve.rs`, `rate.rs` |
| code that builds a `RawInput` by hand (self-tests, course, rail and loop tests) | 30 files | unchanged, through `Scripted` |

## Size and stages (each merges and can ship alone)

Each stage ends with its own targeted checks; the full list runs once before review.

| Stage | Delivers | The player sees | Size |
|---|---|---|---|
| 1 | The two interfaces with today's reading behind them: `Controller`, `Actions`, `CarSide`, `CarFeel`; `Seat` and `Scripted`; the sim takes controllers; the aid as the player's; `controls/shaping/` with today's figures; the tap model as the keyboard's second kind, read from the page's saved file in the player's folder (`keyfeel.json`) and chosen by a setting. The function table comes with it (the bindings plan's Task 1) | the keyboard's feel can be switched to *taps* and tuned with the page; everything else as it is, the wheel included | moved, about 1,900 lines (`shaping.rs`, `response.rs`, the trial). New, 2,800 to 3,900: the function table 580 (that plan's estimate); the interfaces, the seat and the controller, the car's side, the reset path, the aid's 12 readers and the raw record's readers 1,500 to 2,200 with tests, estimated from the places counted in the table above; the pieces' seams and the rules' tests 700 to 1,100 |
| 2 | Every binding and every setting in a file: the bindings plan's stage 1, each device written once as a system that offers samples; `keyfeel.json` becomes the keyboard file's `settings.feel` | a G29 works its buttons when plugged in; saved bindings and settings are files | 6,400 to 7,800 added, from that plan's count less its Task 1; its Tasks 6, 7 and the devices' tasks are rewritten for this interface before it starts |
| 3 | The way up: a wheel's force through its own device, a gamepad's rumble, the steering wheel's diameter in each car's descriptor and the hands' pace from it, a wheel that follows the car's own turns | force on the wheel that is steered; rumble on a controller; a big wheel turns slower | not estimated; counted by its plan (`ffb/mod.rs` is 511 lines of code today) |
| 4 | Names in the player's hands (the bindings plan's stage) | "L3 to start" | that plan's |
| 5 | The controller, rebindable (the bindings plan's stage) | a controller can be rebound | that plan's |

What each stage takes out of today's input code, and the net:

| Stage | Added | Leaves today's code | Net |
|---|---|---|---|
| 1 | 2,800 to 3,900 new | 1,468 lines move as they are (`shaping.rs` 1,062, `response.rs` 406, both files gone; the trial's 432 arrive from its branch); 100 to 200 are removed (the shaper's wiring in `sim_car.rs` and `sim.rs`, the aid's readers) | 3,000 to 4,200 more |
| 2 | 6,400 to 7,800: code 3,700 to 4,400, tests 2,200 to 2,800, data 350, docs 250 | 1,500 to 2,000 removed: 811 counted (the reading in `input.rs`, `keymap.rs`'s `Action` and saved forms, `wheel.rs`'s `Func` and reading, the fixed keys, the cards' own reading), the rest test setup and call sites, estimated | 4,400 to 6,300 more |
| 3 | counted by its plan | the force's own search for its device in `ffb/mod.rs` | counted by its plan |

The game grows because today's code reads one keyboard, one controller and one wheel in
code; after stage 2 it reads any number of each from files, checks every file, keeps the
player's own whole, and tests each of those. A third of stage 2 is tests.

Every file of these stages (a device's, a car's steering limit) is read through
`data_file.rs`, the game's one reader of data files since main 6e4a144: a mistake is
named with the file, the line and the field.

Stage 1 comes before the bindings because each device is then written once, against
this interface, and the keyboard's feel gets its place first.

Not known: whether the gamepad layer's rumble reaches every controller; how short a
tap the engine's keyboard input delivers at all on each system.

## Open

- **A wheel and the car's own turns.** Today every car reaches full lock at the same
  rotation (612°, a setting). With the car's side a wheel can follow each car: the
  bus's four turns on a 900° wheel then reach five eighths of its lock. Recommended:
  follow the car where the wheel has the rotation, the setting otherwise, in stage 3.
- **The steering limit: by speed and kind of ground, as data.** Each car has its own
  table, `cars/<car>/steer_limit.json`, handed up on the car's side; the module
  applies it where the device's file asks for it. Stage 1 keeps today's two laws and
  figures, so no feel and no self-test line changes. Stage 3 brings the table and the
  ground with today's behaviour: the limit on for keys and stick, the stick keeping
  the tail's angle as its allowance, loose and soft ground given the paved figures
  until they are driven. Every car's first table is sampled from today's keys' law at
  its own lock, which changes the self-test's lines once.
- **Which kind the game's keyboard ships.** *Rates*, today's, until *taps* has been
  driven in the game; *taps* is one setting away and takes the limit as *rates* does.
- **The hands' pace from the wheel's diameter** changes how fast keys and stick turn
  the wheel on every car but the one the rim speed is fixed on, so those cars'
  self-test lines change once. Recommended: fix it on the roadster's wheel at today's
  800 degrees a second and show the other cars' new figures.
- **Two paces for the steering keys**, turning in and coming back, and whether coming
  back is the hands or the front wheels' own return: to be settled at the keyboard,
  with the key-feel page.

## Non-goals

Split screen itself and how players join; a second keyboard layout; network play;
pedal feel for a car, until a car has the figures; a recording of input fine enough to
replay a drive step for step.
