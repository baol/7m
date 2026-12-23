# The controller interface, stage 1: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** put today's input shaping behind the game's controller interface, with every
output reproduced bit for bit.

**Architecture:** a new module group `crates/m7-app/src/controls/`. The game's side is
one trait a car is driven through each physics step (`Controller`) and one record a
player's seat gives each drawn frame (`Actions`); the car's side goes up as `CarSide`
and `CarFeel`. Today's device reading (`input::gather_input`) stays as it is and fills
the seat; today's shaping moves into `controls/shaping/`, one file per kind of device
over shared pieces.

**Tech stack:** Rust, Bevy 0.20.1; no new dependency.

**Spec:** `docs/superpowers/specs/2026-12-22-controller-interface-design.md` (branch
`controls-from-data-plan`).

## Global constraints

- Parity is proven: `controls_parity::todays_shaping_is_reproduced` (recorded from main
  6e4a144 before any change, per car and case) passes after every task, and
  `7m --selftest` prints the same lines as the copy saved before the first change,
  wall-clock times apart. The roadster's regression trace is not re-recorded.
- The order of floating-point operations in a moved law is kept. A law is moved, not
  rewritten.
- One kind changed on its own: `shaping/keyboard.rs`, `stick.rs`, `wheel.rs` import the
  shared pieces and never each other.
- Nothing under `controls/` imports `cars`, `sim`, `sim_car` or a car's parameters.
- Devices are read through the engine's layers as today; no new device access.
- Each task ends with targeted checks; the full list runs once before review. One build
  or test run at a time on the machine, announced in the room `7m`.
- Commits are local, by path, and end with the Co-Authored-By line of the model that
  wrote them. Nothing is pushed.
- Docs with the code: `docs/architecture.md` (the new module group, the data's path),
  `docs/developing.md` where a developer's tool changes. No player-visible change, so
  the manual and the help card stay.

## Review focus

- A car reset in the middle of a key press: the shaping starts from rest exactly as
  `InputShaper::reset` does today (Task 3's test `a_reset_starts_from_rest`).
- A frame with no physics step (paused): a press in `Actions::pressed` is seen once by
  the game, not once per step and not lost (Task 4's test
  `a_press_is_seen_once_with_no_steps`).
- A second car in the sim's list: it is driven by player 1's input through its own
  controller with its own state, as today (Task 3's test `every_car_has_its_own_hands`).
- The traction aid toggled while a timed run is on: the run still records it (Task 5's
  test in `course_tests`).
- A wheel in the hands: aids and the keys' law are bypassed as today (the parity cases
  on the direct path, every task).

---

### Task 0: Today's outputs recorded

Done before this plan's code: `controls_parity.rs` with `controls_parity.json`, and the
self-test's saved output. Its cases take a closure `step(&RawInput, &Profile) ->
Controls` per car, so later tasks push the same cases through the new path.

### Task 1: The shared pieces and the kinds' files

**Files:** create `controls/mod.rs`, `controls/shaping/{mod,rate,curve,keyboard,stick,wheel,pedals}.rs`;
delete `shaping.rs`, `response.rs`; modify every `use crate::shaping` and
`crate::response` (paths only).

**Produced:**

```rust
// controls/shaping/mod.rs
pub struct RawInput { /* today's fields, unchanged */ }
pub struct Hands { /* today's InputShaper state: steer, throttle, brake, handbrake,
                      throttle_cap, the flick's state; no field set from outside */ }
pub struct Aids { pub traction: bool, pub flick: bool }
impl Hands {
    pub fn step(&mut self, raw: &RawInput, aids: Aids, car: &CarSide, dt: f64) -> m7_physics::Controls;
    pub fn reset(&mut self);
}
// rate.rs
pub fn towards(x: f64, target: f64, up: f64, down: f64, dt: f64) -> f64;   // today's `approach`
// curve.rs: response.rs's power curve and its inverse, names kept
// keyboard.rs: key_steer_limit, key_rates, hand_rate_for, and the keys' branch of `update`
// stick.rs: stick_steer_limit_wb, servo_rate, slide_weight, stick_for, the flick, the stick's branch
// wheel.rs: the direct branch (steer and pedals used as they are)
// pedals.rs: the pedals' ramps and the traction aid's cap
```

`CarSide` (in `controls/mod.rs`) carries what `sim_car::shape_input` fills and passes
today: `wheel_turn_deg`, `full_lock_deg`, `wheelbase_m`, `speed`, `front_alpha`,
`rear_alpha`, `rear_slip`, `slip_rate`. The stage 3 fields of the note are not added.

`base_lock()` builds the roadster's parameters inside the shaping today. It becomes
`keyboard::BASE_LOCK_DEG`, a constant, with a test in `cars/roadster.rs` that holds it
equal to the roadster's full lock (the car names the shaping, not the reverse).

`InputShaper` stays for this task as a thin wrapper over `Hands` with today's public
fields and `update` signature, so the callers compile unchanged; Task 3 removes it.

- [ ] Move the tests of `shaping.rs` and `response.rs` with the code they test, unchanged.
- [ ] Run `cargo test --release -p m7-app -j 4 -- controls_parity shaping curve` : all pass, the parity test with the recorded file untouched.
- [ ] Commit.

### Task 2: The interface's types

**Files:** `controls/mod.rs`, `controls/actions.rs`, `controls/function.rs`.

```rust
pub trait Controller: Send {
    /// Once a physics step: the positions of this car's controls.
    fn step(&mut self, car: &CarSide, dt: f64) -> m7_physics::Controls;
    /// The car was put somewhere else: the shaping starts from rest.
    fn reset(&mut self);
}
pub struct Player(pub usize);                      // Player::FIRST, as views::ViewId
pub struct Actions {                                // a player's seat, once a drawn frame
    pub pressed: FunctionSet, pub held: FunctionSet,
    pub raw: RawInput,
    pub from: Source,                               // { steer: Option<DeviceKind>, pedals: Option<DeviceKind> }
    pub aid: bool, pub flick: bool,
}
pub struct CarFeel { steer_torque_nm, wheel_rate, steer, speed, rear_alpha, rear_kappa, resets }
pub enum Function { /* the bindings plan's Task 1 table, 68 functions */ }
pub struct FunctionSet(/* bit set over Function */);
```

The trait holds the per-step half of the note's trait; the per-frame half (`frame`,
`feel`) is the seat's, a struct, because a seat is a player's and a controller is a
car's: one player can drive several cars (the sim's list), each with its own shaping
state. The note is amended to say so.

`function.rs` is the bindings plan's Task 1 (`2026-12-21-controls-from-data-stage1.md`
on branch `controls-from-data-plan`, its table and test list), taken as written there.

- [ ] Tests: the function table's own (that plan's), `FunctionSet` set, clear, iterate.
- [ ] Commit.

### Task 3: The sim on controllers

**Files:** `controls/scripted.rs`, `sim_car.rs`, `sim.rs`, and the readers of
`SimCar::shaper` (`road_eval.rs`, `drift_eval.rs`, `drawer.rs`, `main.rs`).

```rust
pub struct Scripted { hands: Hands, raw: RawInput, aids: Aids }
impl Scripted { pub fn set(&mut self, raw: &RawInput, aids: Aids); pub fn hands(&self) -> &Hands; }
impl Controller for Scripted { .. }
// sim_car.rs
pub controller: Scripted,            // replaces `shaper`
fn car_side(&self) -> CarSide;       // what shape_input computed inline
// sim.rs
pub aids: Aids,                      // the player's, told to every car's controller each tick
pub fn tick(&mut self, raw: &RawInput)      // signature kept: sets every controller, then steps
```

`shape_input` becomes: `self.controller.set(raw, aids); self.controller.step(&self.car_side(), DT)`
followed by today's shift queue, unchanged. `after_reset` calls `Controller::reset`.
Readers of `shaper.steer`, `.throttle`, `.full_lock_deg` read `controller.hands()` or
`car_side()`; `shaper.flick = x` becomes `sim.aids.flick = x`. `InputShaper` is removed.

- [ ] Tests: `a_reset_starts_from_rest`, `every_car_has_its_own_hands`; the parity cases pushed through `Scripted` + `CarSide` (a second closure in `controls_parity.rs`, same recorded file).
- [ ] Run the parity test, `sim::`, `road_eval::` and `drift_eval::` tests; build release; run `7m --selftest` and diff with the saved copy.
- [ ] Commit.

### Task 4: The seat, and the game reading `Actions`

**Files:** `controls/seat.rs`, `input.rs`, `main.rs`, `ffb/mod.rs`.

```rust
#[derive(Resource)] pub struct Seat { actions: Actions /* player 1's */ }
impl Seat { pub fn frame(&self) -> &Actions; pub fn begin_frame(&mut self) /* clears pressed */; }
```

`gather_input` keeps its device reading and fills the seat: `actions.raw` (today's
`RawInputRes`, which becomes a view of it), `from`, and one `pressed` bit per function
where it acts on a key or button today. What a function does (`input.rs:277-359`) moves
to a system after it, `input::act`, that reads `Seat::frame().pressed` and nothing of a
device. `step_physics` passes `seat.frame().raw` to `Sim::advance`. The force feedback's
system builds a `CarFeel` from the sim and its `FfbInput` from that.

- [ ] Tests: `a_press_is_seen_once_with_no_steps`; the existing `input::tests` unchanged in what they assert.
- [ ] Run `input::`, `ffb::` tests; the self-test diff.
- [ ] Commit.

### Task 5: The traction aid and the flick as the player's

**Files:** `input.rs`, `hud.rs`, `dash.rs`, `course_run.rs`, `touch_menu.rs`,
`control.rs`, `main.rs`, the three cars' `selftest.rs`.

Every reader and writer of `cars[i].shaper.traction_aid` (20 places in 10 files) reads
or sets `sim.aids.traction`; the seat's `Actions::aid` mirrors it for the game's
readers that have no sim. With one player this is today's behaviour for player 1's
car; a second car in the list now follows the player's aid instead of keeping its own
default, said in the commit.

- [ ] Tests: `touch_menu`'s aid test, `course_tests` on a run's saved aid, the three self-test parts through the diff.
- [ ] Commit.

### Task 6: The rules' checks, docs

**Files:** `controls/mod.rs` (tests), `docs/architecture.md`, `docs/developing.md`,
`CHANGELOG.md`.

Search tests in `controls/mod.rs`, each naming every offending file and line:
`nothing_under_controls_knows_a_car`, `a_kind_imports_no_other_kind`,
`the_sim_takes_input_only_as_controllers` (`sim.rs`, `sim_car.rs` name no key, button,
axis or touch type), `one_file_uses_hidapi`, `each_piece_is_defined_once`.

- [ ] Run the search tests; `cargo build --release --workspace` without warnings.
- [ ] Docs. Commit.

### Task 7: The tap model as the keyboard's second kind

Starts when the key-feel session has committed its port on branch `keyfeel`: the port
moves into `shaping/keyboard.rs` with its recorded patterns and their test, as
`KeyKind::Taps` beside `KeyKind::Rates`, chosen by a setting whose default is `Rates`.
Until then `Rates` is the one kind and no unused path is committed.

### After the last task

The separate reviewer reads the branch; its findings are fixed with targeted runs. Then
the coordinating session is told "ready for the round" with the commit and a
two-minute demo.

## Size

Moved: 1,468 lines (`shaping.rs`, `response.rs`). New: the parity test and its file
(Task 0), the function table about 580, the interface, `Scripted`, `Seat`, `act` and
the readers' changes 900 to 1,400, the rules' tests and docs 300 to 500: 1,800 to
2,500 without the tap model, which adds its 432 when it arrives.
