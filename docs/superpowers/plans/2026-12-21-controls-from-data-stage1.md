# Controls from data, stage 1: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every binding of the keyboard, the controller, the wheel and the touch layer is
read from a device file, the game's or the player's own, through one function table and
one reading path.

**Architecture:** A module group `crates/m7-app/src/controls/` holds the function table,
the file form with its check, the game's files (built in), the player's own files, one
reader per device and one merge per seat. `input::gather_input` keeps what a function
does and loses how a device is read. `keymap.rs` keeps the keyboard's names, modifiers
and rules; `wheel.rs` keeps devices, raw values and capture; `touch.rs` keeps the
layout.

**Tech stack:** Rust, Bevy 0.20.1, bevy_gilrs, bevy_egui 0.43, `serde_json` read by hand
from `Value` as everywhere in `m7-app`. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-21-controls-from-data-design.md` (the design
note; "the note" below). The counted places this plan rests on are in the note's "Sizes"
and in the survey of 21 December 2026, whose figures are repeated here where used.

## Global constraints

- No key, button, axis or on-screen control is named in code outside the input layer:
  `keymap.rs` (key names and modifiers), `ios_pad.rs`, `controls/` (parsing a source),
  text editing (`egui_copy.rs`, a text field's own Enter). Task 12 keeps this as a test.
- A function's key is saved in files and never renamed. The 24 keyboard keys and the 12
  wheel keys of today (26 between them) keep theirs.
- A player's file is whole and is never deleted: moved aside, or left as it is.
- At the keyboard, a controller and the touch layer the game behaves as on main
  fec0d50. The only changes a player can notice are the G29's, listed in the note's
  stage 1, and where saved bindings live.
- The existing tests of `input.rs`, `keymap.rs`, `touch.rs`, `touch_menu.rs`,
  `touch_view.rs`, `name_prompt.rs` keep every case and every expected value; only the
  way a case sets up its devices changes.
- `7m --selftest` prints the same lines for every car; the roadster's regression trace
  is not re-recorded. Save the self-test's output before Task 6 and diff it after Tasks
  7 and 12.
- Tests and runs use a scratch `M7_HOME`, `M7_SCENES=$PWD/assets/scenes`, and open no
  window. One build or test run at a time on the machine (room `7m`).
- Each task ends with its own targeted runs. The project's full list runs once, on the
  final code, after the reviewer; nothing is pushed without the owner's word.
- Docs go with the code (Task 12): manual, developing, architecture, CHANGELOG.
- `cargo fmt` only on files changed; no warnings.

## Review focus

Conditions the note does not spell out and a player will meet. Each has its test in the
task named.

1. **A player's file that does not load** (cut-off JSON, an unknown function, a binding
   on a reserved key, edited by hand). The game starts with the game's file for that
   device, the tab's message names the file and the key, and the player's file is left
   untouched on disk. (Task 5, `a_broken_own_file_is_left_and_named`)
2. **The one-time read met twice or halfway** (`controls-v1.json` already there, a
   player's file already there, the folder not writable). Nothing existing is
   overwritten, the game starts with what it could read, and the next start tries
   again only what is missing. (Task 5, `the_read_is_safe_to_repeat`)
3. **A control held across a change of mode or card.** Space held as the handbrake when
   the replay starts does not play; A pressed to confirm a card does not shift down
   when the card closes; a held arrow entering the globe pans only after it is seen
   released or stays as a held function. (Task 4, `a_press_belongs_to_one_situation`)
4. **A device unplugged while it gives a value.** A held throttle or handbrake drops to
   rest in the same frame, a capture waiting on it ends, and plugging it back gives the
   same file. (Task 7, `an_unplugged_device_lets_go`)
5. **A file from a later game** (`format` above 1, or a function key this build does
   not know). It is not rewritten and not used; the game's file is used and the message
   says the file is newer. Unknown top-level keys of a `format` 1 file survive a
   rewrite. (Task 2, `a_newer_format_is_refused_whole`,
   `unknown_keys_survive_a_rewrite`)

## Sizes

Counted where code exists, estimated where it does not, and said which.

| | Count | Basis |
|---|---|---|
| Tasks | 12, each with a reviewer's gate; one pull request | this plan |
| New files | 9 Rust modules, 7 JSON files | below |
| Existing files changed | 21 Rust, 4 docs | the survey: every file naming `Action`, `Func`, a key, a button or an axis |
| Call sites rewritten | 64 `Action::` and 17 `Func::` in code, 33 and 8 in tests; 23 lines reading a fixed key; 28 places naming a controller button or axis (input 17, name_prompt 6, touch_menu 5) | counted |
| Tests in the files whose setup is adapted | 159 in 9 files (input 19, keymap 12, wheel 13, touch 29, touch_menu 39, touch_view 16, name_prompt 15, help 6, drawer 10), and 3 in `hud.rs` and `run_hud.rs` that build a `KeyMap`; about 70 of them name a device type and change | counted; the 70 from the survey's per-type counts |
| Lines removed | 1,500 to 2,000 | counted: 811 in the note's table (reading, `Action`, saved forms, `Func`, fixed keys, card reading); the rest is test setup and call sites, estimated |
| Lines added | 7,000 to 8,400 (the frame's fields for stage 2 add 100 to 200): code 4,100 to 4,800, tests 2,400 to 3,000, data 350, docs 250 | estimated per task below; raised after the plan's review, which found Tasks 7, 8, 10 and 11 low and five pieces of work without lines |

What the estimate rests on: `keymap.rs` (1,162 lines of code, 470 of tests) and
`wheel.rs` (1,072 and 483) do this job for one device each; stage 1 does it once for
four, with the merge and the one-time read, and keeps about half of each of those two
modules. The data is counted from the files written out in the note. My last estimate
on this subject (the rim names) was a third of the result; this one is made from
counted modules instead of from the idea, and its upper end is the figure to plan on.

Per task, estimated lines added (code / tests / data or docs) and counted lines removed:

| Task | Adds | Removes |
|---|---|---|
| 1 Function table | 420 / 160 | 0 |
| 2 File form and check | 520 / 380 | 0 |
| 3 The game's files | 260 / 320 / 330 | 0 |
| 4 Modes and cards | 160 / 220 | 0 |
| 5 The player's files, the one-time read | 380 / 420 | 0 |
| 6 Reading one device | 380 / 300 | 0 |
| 7 The seat, and `gather_input` on it | 520 / 280 | 170, and 23 call sites |
| 8 Keyboard | 400 / 200 | 420, and 74 call sites |
| 9 Controller | 60 / 60 | 80 |
| 10 Wheel | 450 / 220 | 330, and 25 call sites |
| 11 Touch | 500 / 220 | 200 |
| 12 The search test, docs | 40 / 60 / 250 | what is left |

### One pull request

Stage 1 merges as one pull request, Tasks 1 to 12, as the note has it: main never
holds a binding twice, once in code and once in a file. Inside the branch every commit
builds without warnings and passes its targeted tests. Until Task 12 the group carries
`#![cfg_attr(not(test), allow(dead_code))]` at the top of `controls/mod.rs`, because
Tasks 1 to 6 are used only by their tests; Task 12 removes it. Between Tasks 8 and 10
a build reads no saved wheel bindings (the one-time read has run, the wheel still
reads the old form); the branch is handed out for a try only from Task 10 on.

## File structure

New, in `crates/m7-app/src/controls/`:

| File | Holds |
|---|---|
| `mod.rs` | the group's `mod` lines, `ControlsPlugin`, the resources `Controls` (the library and a reader per device) and `ControlsFrame` |
| `functions.rs` | `Function`, `FunctionDef`, `TABLE`, `FunctionSet`, the keyboard tab's groups |
| `file.rs` | `DeviceFile` and its parts, `parse`, `to_json`, `check`, `resolved` |
| `library.rs` | the game's files built in, the player's loaded, which file a device gets |
| `own.rs` | writing a player's file whole, moving it aside, what differs from the game's |
| `v1.rs` | today's `controls.json` read once |
| `situation.rs` | `Mode`, `Card`, `Situation`: which functions act and which a card takes |
| `read.rs` | `Raw`, `Reader`, `Reading`: one device's values from its file |
| `seat.rs` | `merge`: one seat's devices into `SeatInput` |

New data: `assets/controls/keyboard.json`, `controller.json`, `touch.json`;
`assets/wheels/wheel.json`, `g29-mac.json`, `g29-linux.json`, `demo-wheel.json`.

Changed: `main.rs` (the `mod` line, the plugin, the `--touch-menu` hook), `paths.rs`,
`store.rs` (a `rename`, on disk and for the web's local storage), `input.rs`, `keymap.rs`,
`wheel.rs`, `name_prompt.rs`, `touch.rs`, `touch_view.rs`, `touch_menu.rs`,
`telemetry.rs`, `globe.rs`, `drawer.rs`, `snapshot.rs`, `notes.rs`, `help.rs`, `hud.rs`,
`course_run.rs`, `run_hud.rs`, `ffb/mod.rs`, `minimap.rs` (a comment);
`docs/manual.md`, `docs/developing.md`, `docs/architecture.md`, `CHANGELOG.md`.

Test commands are of the form
`cargo test --release -p m7-app -- controls::functions::` (the module's path); each
task names its own.

---

### Task 1: The function table

**Files:** create `controls/mod.rs`, `controls/functions.rs`; modify `main.rs` (`mod controls;`).

**Interfaces, produced:**

```rust
pub const NFUNCTION: usize = 68;
pub enum Function { Steer, SteerLeft, SteerRight, Throttle, Brake, Clutch, Handbrake,
    ShiftUp, ShiftDown, Neutral, Gear1, Gear2, Gear3, Gear4, Gear5, Gear6, GearReverse,
    CarControl, Engine, InputAids, Reset, BackToStart, StartRun, RestartRun, Car,
    ChooseCar, Camera, Minimap, FrameFlex, Body, NextScene, ChooseScene, EngineSound,
    Pause, Screenshot, Help, Drawer, ControllerTab, Telemetry, Quit, Menu, Accept, Back,
    Resume, Replay, Up, Down, Left, Right, ReplayPlay, ReplayBack, ReplayForward,
    ReplayPrevSlide, ReplayNextSlide, ReplayFaster, ReplaySlower, ReplayFirst,
    ReplayLast, ReplaySeek, ReplaySpeed, GlobePanWest, GlobePanEast, GlobePanNorth,
    GlobePanSouth, GlobeIn, GlobeOut, GlobeNextArea, GlobeDrive }
pub enum Kind { Axis, Value, Held, Press, Choice }
pub enum Scope { Player, Shared, Card }
pub struct When { pub driving: bool, pub replay: bool, pub globe: bool, pub card: bool }
pub struct FunctionDef { pub function: Function, pub key: &'static str, pub kind: Kind,
    pub scope: Scope, pub when: When, pub repeats: bool,
    pub title: &'static str, pub help: &'static str }
pub const TABLE: [FunctionDef; NFUNCTION];
impl Function { pub const ALL: [Function; NFUNCTION]; pub fn idx(self) -> usize;
    pub fn def(self) -> &'static FunctionDef; pub fn from_key(k: &str) -> Option<Function>;
    pub fn shares_a_control_with(self, other: Function) -> bool; }
pub struct FunctionSet(u128);   // insert, remove, contains, union, minus, iter, is_empty
pub const KEYBOARD_GROUPS: [(&str, &[Function]); 4];   // keymap::GROUPS, by Function
```

Rows, kinds, scopes and modes are the note's table, in its order. `title` is today's
`Action::title` or `Func::title` where one exists (the keyboard's where both do), and
`help` today's help-card words for the row (`help.rs:153-262`); the rest are written
new and short. `shares_a_control_with` is true when no mode holds both, or one of the
two is a card's, or one is a replay function and the other acts always: in the replay
the replay's function comes first (today a player may put the camera on an arrow key,
and while paused the arrow steps the replay; `keymap::skip_while_paused`).

- [ ] **Step 1: the failing tests**, `controls/functions.rs`:

```rust
#[test] fn sixty_eight_rows_each_its_variants() {
    assert_eq!(TABLE.len(), 68);
    for (i, d) in TABLE.iter().enumerate() { assert_eq!(d.function.idx(), i); }
}
#[test] fn keys_are_unique_and_todays_stay() {
    // the 24 of keymap::Action::key and the 12 of wheel::Func::key, written out here
    for k in ["steer_left","steer_right","throttle","brake","handbrake","shift_up",
        "shift_down","neutral","car_control","engine","input_aids","reset",
        "back_to_start","start_run","restart_run","car","camera","minimap","frame_flex",
        "body","next_scene","engine_sound","pause","screenshot","steer","clutch"] {
        assert!(Function::from_key(k).is_some(), "{k}");
    }
    // and no key twice
}
#[test] fn groups_counts() {
    assert_eq!(count(|d| d.scope == Scope::Player), 30);
    assert_eq!(count(|d| d.scope == Scope::Card), 8);
    assert_eq!(count(|d| d.scope == Scope::Shared && d.key.starts_with("replay_")), 11);
    assert_eq!(count(|d| d.scope == Scope::Shared && d.key.starts_with("globe_")), 8);
    assert_eq!(count(|d| d.scope == Scope::Shared), 30);
}
#[test] fn every_row_has_words() { /* title and help non-empty */ }
#[test] fn a_and_accept_share_shift_up_and_camera_do_not() {
    assert!(Function::ShiftDown.shares_a_control_with(Function::Accept));
    assert!(!Function::ShiftUp.shares_a_control_with(Function::Camera));
    assert!(Function::Camera.shares_a_control_with(Function::ReplayFaster));
    // Space: the handbrake driving, play in the replay
    assert!(Function::Handbrake.shares_a_control_with(Function::ReplayPlay));
}
```

- [ ] **Step 2:** run `-- controls::functions::`; expect a compile failure.
- [ ] **Step 3:** write the table and the impls. While `keymap::Action` and
  `wheel::Func` exist, add `impl From<Action> for Function` and
  `impl From<Func> for Function` (removed in Tasks 8 and 10) and a test that each maps
  to the row of the same key.
- [ ] **Step 4:** run; expect all pass. **Step 5:** commit.

### Task 2: The file form and its check

**Files:** create `controls/file.rs`.

The file is read through `data_file.rs` (`parse`, `Reader`, `FileError`; on main since
6e4a144, the game's one reader of data files): a refusal names the file, the line and the
field's path, so the check here adds the rules of a device file and no error type of its
own.

**Interfaces, consumed:** `Function`, `FunctionSet`; `keymap::{Bind, parse_bind,
bind_name}`; `wheel::Source` (its `key` and `parse`: `axis:LeftStickX`,
`button:Other(589827)`).

**Produced:**

```rust
pub enum DeviceKind { Keyboard, Controller, Wheel, Touch }
pub enum Os { Macos, Linux, Windows }                  // Os::here()
pub enum Variant { Web, Ios, Touch }
pub enum Input { Key(Bind), Pad(wheel::Source), Steer, Place(String) }
pub enum Rest { At(f32), Auto }
pub struct Control { pub id: String, pub input: Input, pub name: String, pub rest: Rest,
    pub full: f32, pub deadzone: f32, pub invert: bool, pub press: Option<(f32, f32)> }
pub enum Target { Control(String), Follows(Function) }
pub struct Match { pub ids: Vec<(u16, u16)>, pub names: Vec<String>,
    pub names_contain: Vec<String> }
pub struct MenuRow { pub function: Option<Function>, pub title: Option<String>,
    pub word: Option<String>, pub state: bool, pub cars: Option<String> }
pub struct MadeFrom { pub file: String, pub revision: u32 }
pub struct DeviceFile { pub format: u32, pub revision: u32, pub kind: DeviceKind,
    pub name: String, pub on: Option<Os>, pub matches: Match, pub controls: Vec<Control>,
    pub bindings: BTreeMap<Function, Vec<Target>>,
    pub fixed: BTreeMap<Function, Vec<Target>>, pub reserved: Vec<Bind>,
    pub variants: BTreeMap<Variant, Overlay>, pub settings: Value,
    pub menu: Vec<MenuRow>, pub tried: Value, pub made_from: Option<MadeFrom>,
    /* private: unknown top-level keys, kept */ }
pub struct Refusal { pub file: String, pub key: String, pub why: String }
pub fn parse(text: &str, file: &str) -> Result<DeviceFile, Refusal>;
impl DeviceFile {
    pub fn to_json(&self) -> Value;
    pub fn check(&self) -> Result<(), Refusal>;
    pub fn resolved(&self, v: &[Variant]) -> DeviceFile;     // variants applied
    pub fn control(&self, id: &str) -> Option<&Control>;
    pub fn controls_of(&self, f: Function) -> Vec<&Control>; // bound and fixed, `=f` followed
    pub fn binds(&self, f: Function) -> bool;
}
```

A keyboard's targets are key names (`"Mod+KeyR"`); `control()` makes the `Control` for
one. `reserved` reads a run (`"F4-F35"`). The check, in this order: `format` is 1
(otherwise "made by a later version"); every binding and fixed entry names a function
of the table (parse) and a control of the file or `=function`; `=function` does not
lead back to itself; no control carries two functions unless
`shares_a_control_with`; no binding on a reserved control or on a control fixed for a
function that acts always (a `fixed` entry itself may lie in a reserved run: F12); a `press` has a `release` nearer rest. A refusal names the
file and the key.

- [ ] **Step 1: the failing tests.** One per rule, each a small inline file and the
  refusal's `key`: `an_unknown_function_is_refused` (`"bindings": {"warp": ["a"]}` →
  key `warp`), `an_unknown_control_is_refused`, `a_follow_of_itself_is_refused`,
  `two_functions_of_one_mode_on_one_control_are_refused` (`shift_up` and `camera` on
  `y`), `a_card_function_may_share` (`shift_down` and `accept` on `a` passes),
  `a_reserved_key_is_refused` (`"camera": ["F5"]` with `"reserved": ["F4-F35"]`),
  `a_fixed_key_may_be_reserved` (F12), `the_camera_on_a_replay_key_is_allowed`
  (`"camera": ["ArrowUp"]` beside the fixed `replay_faster`),
  `a_newer_format_is_refused_whole` (`"format": 2` → why contains "later version"),
  `unknown_keys_survive_a_rewrite` (`"my_note": 3` is in
  `parse(..).to_json()`), `a_variant_stands_in_place` (the note's `web` block:
  resolved with `[Variant::Web]`, `back_to_start` is `[Mod+KeyR, Backspace]`;
  without, `[Mod+KeyR]`), `to_json_parses_back_equal` for each of the note's five
  files pasted as test text.
- [ ] **Step 2:** run `-- controls::file::`; expect failures. **Step 3:** implement.
  **Step 4:** run; pass. **Step 5:** commit.

### Task 3: The game's files

**Files:** create the six JSON files and `controls/library.rs`.

The five files of the note are copied as written there. `demo-wheel.json` is the
wheel `--demo-wheel` makes today (`wheel.rs:1015-1040`), as a file matched by its
name, so the demo is read like any wheel. `g29-linux.json` is the G29's
file with the same control ids and names, `"on": "linux"`,
`"match": {"names_contain": ["g29", "driving force"]}`, and:

- axes: rim `axis:LeftStickX` rest 0; throttle `axis:LeftZ`, brake `axis:RightZ`,
  clutch `axis:LeftStickY`, each `"rest": "auto"`, deadzone 0.02 (`wheel.rs:337-367`);
- buttons `button:Other(N)` with N = 65536 + code: cross 0x120, square 0x121, circle
  0x122, triangle 0x123, right paddle 0x124, left paddle 0x125, R2 0x126, L2 0x127,
  share 0x128, options 0x129, R3 0x12a, L3 0x12b. Five of these are in today's code
  (0x120, 0x124, 0x125, 0x128, 0x129); the other seven are the kernel's button order,
  not pressed, and `tried.assumed` says so;
- no `plus`, `minus`, dial or `enter` control: their codes are not known. `minimap` is
  bound to nothing, and the file says where it differs from the Mac's:
  `"differs": ["minimap"]`.

**Interfaces, produced:**

```rust
pub struct Pick { pub file: DeviceFile, pub file_name: String, pub own: bool }
pub struct Library { /* game's files, the player's, */ pub messages: Vec<String> }
impl Library {
    pub fn game_only() -> Library;                       // include_str! of the six
    pub fn load(controls_dir: &Path, wheels_dir: &Path) -> Library;   // Task 5 fills the player's
    pub fn game(&self, file_name: &str) -> Option<&DeviceFile>;
    pub fn keyboard(&self) -> Pick;
    pub fn touch(&self) -> Pick;
    pub fn for_device(&self, name: &str, ids: Option<(u16, u16)>, os: Os) -> Pick;
}
```

`for_device`: the player's before the game's; of those for this system, the closest
match wins: ids, then the whole name, then a part of the name, `wheel.json` last; a
device no wheel file fits gets `controller.json`. Where two still fit, the first by
file name is taken and a message names both (the choice by Load profile is the wheel
plan's stage 2).

- [ ] **Step 1: the failing tests**, `controls/library.rs`:
  - `every_game_file_loads_and_passes_its_check`;
  - `the_keyboard_file_is_todays_defaults`: for every `Action`, the file's bound keys
    equal `Action::defaults()` in order; every key `keymap::is_fixed` holds is fixed or
    reserved in the file and no other is; the replay keys equal `REPLAY_KEYS` plus
    Space; with `Variant::Web`, `back_to_start` and `restart_run` carry Backspace and
    Enter as `Action::defaults` does on wasm (these comparisons use `Action` while it
    exists; Task 8 replaces the right-hand side with the literal list);
  - `the_controller_file_is_todays_buttons`: a literal table of the 15 lines of
    `input.rs:145-200`, the 6 of `name_prompt.rs:324-339` and the 5 of
    `touch_menu.rs:283-295` (function, `GamepadButton` or axis, threshold) against
    `controls_of`; deadzone 0.08, right stick 0.6 and 0.3, `pedal_wake` 0.02;
  - `the_linux_g29_is_todays_guess_and_more`: of the nine of
    `wheel::default_profile`, seven have the same sources, ends and `auto` rest;
    handbrake and camera are now on `square` (0x121) and `triangle` (0x123);
  - `one_wheels_files_agree`: `g29-mac` and `g29-linux` have equal names for equal
    ids and equal bindings, except the functions in `differs`;
  - `the_touch_file_is_todays_layer`: its controls' names equal the literal list of
    `touch_view.rs:412-428`, its menu rows' words those of `touch_menu.rs:561-576`
    in order;
  - `which_file_a_device_gets`: ("G29 Driving Force Racing Wheel", `046d:c24f`,
    Macos) → `g29-mac`; the same name on Linux with no ids → `g29-linux`; "T300RS
    Racing wheel" → `wheel`; "Xbox Wireless Controller" → `controller`; a G29 on
    Windows → `wheel`.
- [ ] **Step 2:** run `-- controls::library::`; fail. **Step 3:** write the files and
  the module. **Step 4:** pass. **Step 5:** commit (the six JSON files by path).

### Task 4: Modes and cards

**Files:** create `controls/situation.rs`.

**Produced:**

```rust
pub enum Mode { Driving, Replay, Globe }
pub enum Card { Name, Note, TouchHelp, TouchMenu }     // topmost first
pub struct Situation { pub mode: Mode, pub card: Option<Card>, pub touch_layer: bool,
    pub roof_car: bool, pub text_field: bool }
impl Situation {
    pub fn takes(&self, f: Function) -> bool;       // the card's own
    pub fn acts(&self, f: Function) -> bool;        // taken, or its mode holds and no card takes its control's all
    pub fn sift(&self, file: &DeviceFile, down: &[String]) -> FunctionSet; // controls → functions, taken first
}
pub struct Carried { /* controls seen down when the situation changed */ }
impl Carried { pub fn update(&mut self, changed: bool, down: &[String]); pub fn holds(&self, id: &str) -> bool; }
```

Rules, from the note's "When" and today's code: Name and Note take every
control (only `accept`, `back`, `up`, `down`, `left`, `right` and, in note mode,
`screenshot` act); a key being captured in the Keyboard tab is a `text_field` whose
Esc is `back` (the controller and the wheel go on driving, as today), and a wheel's
capture is the seat's `capture_waits` of Task 7 (the keyboard goes on driving); TouchMenu takes `up`, `down`, `accept`, `back`, `menu`, `pause`;
TouchHelp `accept`, `back`, `menu`; in the globe only its eight, `back`,
`telemetry` and `screenshot` (`snapshot.rs:247-254` has no gate there today); in the replay `shift_up`, `shift_down`, `neutral`, `reset` and the
driving values rest, and `car_control` acts only when `roof_car`
(`input.rs:264-273`); `drawer` and `controller_tab` not on the touch layer; `help`
from a controller's Start is `menu` on the touch layer (the file's variant, not a
rule here); `text_field` stops the keyboard's functions except a card's
(`UiCapture.keyboard`). A press of a control counts for one function: the taken one
before any other. A control that is down when the mode or card changes gives no
*press* until it has been seen up (`Carried`); *held* functions follow at once.

- [ ] **Step 1: the failing tests:** `the_name_card_takes_everything`,
  `the_menu_takes_six_and_leaves_camera`, `the_globe_has_its_own_and_back`,
  `paused_shifts_rest_and_a_roof_still_moves`,
  `a_taken_function_comes_first` (controller file, `a` down, card Name → `{Accept}`
  and not `ShiftDown`), `a_press_belongs_to_one_situation` (`a` down on the card, the
  card closes with `a` still down → no `ShiftDown` until released and pressed again;
  Space held driving, mode becomes Replay → no `ReplayPlay`; ArrowLeft held into the
  globe → `GlobePanWest` held at once), `a_text_field_keeps_the_keyboard_but_not_a_card`,
  `another_controls_press_in_the_frame_of_a_change_counts` (the card closes on `a`;
  `y` pressed in that same frame still gives `Camera`),
  `in_the_replay_its_keys_come_first_and_pause_pauses` (camera on ArrowUp: paused,
  ArrowUp gives `ReplayFaster` only; pause on Space: paused, Space gives `Pause`),
  `the_files_mode_by_mode`: a literal table of (file, control, situation) → function
  for every control of `keyboard.json`, `controller.json` and `g29-mac.json` that
  carries more than one function, and one row per mode for the rest.
- [ ] **Steps 2 to 5:** run `-- controls::situation::`, implement, pass, commit.

### Task 5: The player's own files and the one-time read

**Files:** create `controls/own.rs`, `controls/v1.rs`; modify `store.rs`
(`pub fn rename(from: &Path, to: &Path) -> Result<(), String>`: `std::fs::rename`
on disk, the entry moved to the new key in local storage), `paths.rs`
(`controls_dir()`, `wheels_dir()` beside `controls_file()`), `controls/library.rs`
(`load` reads both folders through `store::list`, which also lists local-storage keys
on the web).

**Produced:**

```rust
// own.rs
pub fn save(dir: &Path, file_name: &str, f: &DeviceFile, game_revision: Option<u32>) -> Result<(), String>;
pub fn set_aside(dir: &Path, file_name: &str, date: &str) -> Result<PathBuf, String>; // name.json.before-reset-DATE, numbered if taken; store::rename
pub fn differs(own: &DeviceFile, game: &DeviceFile) -> Vec<Function>;
pub fn name_for_device(device_name: &str) -> String;     // "T300RS Racing wheel" → "t300rs-racing-wheel"
// v1.rs
pub struct Report { pub written: Vec<String>, pub equal: Vec<String>, pub left: Vec<String>, pub failed: Vec<String> }
pub fn read_once(config: &Path, lib: &Library, os: Os) -> Report;
```

`read_once` does what the note's "Today's `controls.json`, read once" says, in this
order (the function is written and tested here and first called in Task 8; until
then nothing at start touches `controls.json` differently from today): nothing
unless the file says `"version": 1`; copy to `controls-v1.json` unless
that exists; for the keyboard (through `KeyMap::from_json`, which applies `old_defaults` and
`old_keys`; Task 8 moves that logic here) and for each saved device, compare with the game's file and
write the player's whole only where they differ and no player's file of that name
exists; then write `controls.json` back as version 2 without `keyboard` and `devices`,
every other key as it was. A source the game's file does not list becomes a control
`btn_0x009` named "btn 0x009" (`wheel::Source::label`'s text). If any write fails,
`controls.json` stays version 1 and the next start repeats.

- [ ] **Step 1: the failing tests**, with a scratch folder each:
  - `the_first_change_writes_the_file_whole`: `save` of the keyboard file with
    `camera` moved → the file parses, passes its check, equals the game's except
    `camera`, and carries `made_from: {file: "keyboard", revision: 1}`;
  - `set_aside_never_deletes`: twice on one day gives two files, both readable;
  - `a_broken_own_file_is_left_and_named`: a cut-off `controls/keyboard.json` →
    `Library::load` gives the game's keyboard, one message naming `keyboard.json`,
    and the bytes on disk unchanged;
  - `an_untouched_keyboard_writes_nothing`: v1 with the 24 defaults → `equal ==
    ["keyboard"]`, no file in `controls/`;
  - `the_wheel_of_21_december`: the saved G29 of the note (twelve functions; inline
    JSON, reset on `button:Other(589833)`) on Macos → `wheels/g29-mac.json` written,
    `differs` is `[Reset]`, the file has control `btn_0x009`, `made_from` revision 1,
    and the other eleven equal the game's;
  - `an_unknown_wheel_becomes_its_own_file`: a saved "Some Racing Wheel" with
    `invert` and `auto_rest` → `wheels/some-racing-wheel.json` from `wheel.json`, each
    control under its label, `invert` and `"rest": "auto"` kept;
  - `what_stays_in_controls_json`: after the read, `version` is 2, `settings`, `ffb`
    and `response` are byte-equal in value, `keyboard` and `devices` are gone, and
    `controls-v1.json` equals the old text;
  - `the_read_is_safe_to_repeat`: run twice → the second writes nothing; with
    `controls-v1.json` already there it is not overwritten; with a player's
    `wheels/g29-mac.json` already there it is in `left`; with the folder read-only
    `failed` is non-empty and `controls.json` still says version 1;
  - `old_keyboard_entries_are_carried`: the cases of `keymap.rs`'s
    `carried_over` tests, through `read_once`.
- [ ] **Steps 2 to 5:** run `-- controls::own:: controls::v1::`, implement, pass, commit.

### Task 6: Reading one device

**Files:** create `controls/read.rs`.

**Consumed:** `DeviceFile`, `Control`, `Input`, `Situation`, `Carried`.

**Produced:**

```rust
pub trait Raw {                       // one device, this frame
    fn value(&self, i: &Input) -> Option<f32>;
    fn down(&self, i: &Input) -> bool;
    fn went_down(&self, i: &Input) -> bool;
}
pub struct Reading { pub value: [Option<f32>; NFUNCTION], pub held: FunctionSet,
    pub pressed: FunctionSet, pub choice: Option<(Function, usize)>, pub deliberate: bool }
pub struct Reader { /* per control: armed (press/release), learnt rest, repeat clock; Carried */ }
impl Reader {
    pub fn read(&mut self, file: &DeviceFile, raw: &dyn Raw, steer: Option<f32>,
        sit: &Situation, now: f64) -> Reading;
}
```

`Raw` for a keyboard is `ButtonInput<KeyCode>` with `keymap`'s modifier rule
(`modifier_fits`: a key bound with `Mod` and the same key without are told apart);
for a controller Bevy's `Gamepad` (its filtered axes and `just_pressed`, as
`input.rs` reads it today); for a wheel `wheel::Device` (raw values, as today, with
the device's own record of what was down); for the touch layer `TouchControls`.
A value from an axis is `(raw − rest) / (full − rest)` with the deadzone and `invert`
as `wheel::Binding::value` computes it today; from a button, the file's setting for
the function or 1. A `press`/`release` control arms and re-arms as the right stick
does today; two such controls on one source share their arming (one press until the
source is back inside both releases, as `rstick_held` does). A wheel's button or
axis counts as down past 0.5, as `poll` has it. A repeating function (`replay_back`, `replay_forward`) repeats while held
with today's delays (`telemetry.rs:437-453`). `steer` is the game's steering for that
device, given by the caller for `value:steer` controls.

- [ ] **Step 1: the failing tests**, each with a small fake `Raw`:
  `an_axis_between_its_ends` (rest 1, full −0.9922, raw 0.0039 → 0.5 ± 0.01),
  `a_learnt_rest` (`auto`: first value −1 is rest, later 0 → 0.5),
  `a_button_value_reads_the_setting` (keyboard `brake` → 0.7),
  `mod_r_is_not_r` (Mod+KeyR down → `BackToStart` and not `Reset`),
  `the_right_stick_shifts_once` (0.7, 0.7, 0.2, 0.7 → two presses; 0.7 then −0.7
  in the next frame → one press, not two),
  `a_follow_reads_what_it_follows` (`up: ["=shift_up"]` with the right paddle),
  `the_rim_turned_is_a_press` (steer 0.6 → `Right` once; 0.2 re-arms),
  `replay_back_repeats_while_held`,
  `an_unbound_function_reads_nothing`.
- [ ] **Steps 2 to 5:** run `-- controls::read::`, implement, pass, commit.

### Task 7: The seat, and `gather_input` on it

**Files:** create `controls/seat.rs`; modify `controls/mod.rs`, `input.rs`, `main.rs`.

**Produced:**

```rust
pub struct DeviceReading<'a> { pub kind: DeviceKind, pub steers: bool, pub name: &'a str,
    pub connected_order: usize, pub last_input: f64, pub reading: Reading }
pub struct SeatInput { pub raw: RawInput, pub pressed: FunctionSet, pub held: FunctionSet,
    pub value: [Option<f32>; NFUNCTION], pub choice: Option<(Function, usize)>,
    pub active: String, pub live_pad: [f64; 3],
    pub live_wheel: [Option<(String, f64)>; 3], pub touch_steers: bool,
    pub steer_from: Option<DeviceKind>, pub pedals_from: Option<DeviceKind>,
    pub gear: Option<Function>,                 // a shifter's lever: Gear1..GearReverse, Neutral
    pub edges: Vec<(Function, bool, f64)> }     // a key's function, down or up, seconds before the step's end
pub fn merge(devs: &[DeviceReading], sit: &Situation, capture_waits: bool,
    response: &response::ResponseSet, wheel: &wheel::WheelSettings) -> SeatInput;
#[derive(Resource, Default)] pub struct ControlsFrame(pub SeatInput);
#[derive(Resource)] pub struct Controls { pub library: Library, pub touch: Pick,
    /* a Reader per device */ }
pub fn read_devices(/* keys, gamepads, WheelState, TouchState, Controls, the resources a Situation needs */);
```

`SeatInput` is the first step of the note's control frame: what was read and merged,
with the kind of device that gave the steering and the pedals, the lever a shifter
asks for and the keys' edges with their times, so that stage 2 puts the shared
shaping on it without reshaping it. In stage 1 the shaping stays where it is
(`shaping::InputShaper`, fed the `RawInput` as today); `edges` carry the frame's
time, as no finer one reaches the game yet.

`merge` is the note's "A seat … merges their values by today's rules", one rule per
bullet there, in that order. A wheel's values pass `wheel::wheel_to_steer`, the brake's
`brake_gamma` and the device's response curves on the way in, as `poll` does today
(`wheel.rs:965-985`). What `input.rs:95-262` wrote besides `RawInput` keeps a
writer: `read_devices` writes `wheel.active`, `wheel.live_pad` and
`wheel.live_wheel` from the `SeatInput`, and `gather_input` switches flick steering
off while `touch_steers` (`input.rs:206-208`). `read_devices` runs in `Stage::Input`
(`(wheel::track_raw, controls::read_devices, input::gather_input,
save_on_change).chain()`), after `touch_view::track_touches` and after the
`--touch-menu` hook of `main.rs:756-763` (both get `.before(controls::read_devices)`), builds the `Situation`, reads every device and writes
`ControlsFrame`, also while frozen or with the name card open. `gather_input` keeps
its early returns, autodrive, the paused mask's place and the 20 one-shot effects
(`input.rs:274-351`), each now `if frame.pressed.contains(Function::…)`; its device
reading (`input.rs:95-262`) goes. `gather_input` has 16 parameters, the limit:
`ControlsFrame` takes the place of `ButtonInput<KeyCode>` and the gamepad query.

Systems of the egui pass (`drawer_ui`, `notes_ui`, `name_prompt_ui`, the touch
menu's) read `ControlsFrame` too. First step of this task: read in `bevy_egui` 0.43
where `EguiPrimaryContextPass` runs against `Update` and write the answer in
`controls/mod.rs`'s header. The frame is written once per `Update` and each egui
system runs once per frame, so a press is seen exactly once in either order; the test
below holds that.

In this task all four kinds are still read by their old code: the lines of
`input.rs:95-262` move, kind by kind, into private `legacy_keyboard`, `legacy_pad`,
`legacy_wheel` and `legacy_touch` functions that each give a `Reading` (the keyboard
from `wheel.keys`, so a player's rebinding holds). Tasks 8 to 11 replace one each by
the `Reader` on the device's file and delete it. The 23 `Action::` uses of `input.rs`
become `Function::` here.

- [ ] **Step 1: save the self-test:** `./target/release/7m --selftest > $M7_HOME/selftest-before.txt`.
- [ ] **Step 2: the failing tests**, `controls/seat.rs`, one per rule:
  `keys_steer_before_a_wheel_before_a_finger_before_the_stick`,
  `pedals_come_as_a_pair` (a brake key held with a wheel's throttle down → the
  key's pair), `the_triggers_wake_at_0_02_or_with_the_stick`,
  `the_clutch_is_the_wheels`, `the_latest_controller_drives`,
  `no_controller_while_a_capture_waits`, `on_a_card_every_controller_answers`,
  `the_first_wheel_that_binds_it_gives_it`, `a_press_counts_from_each_kind`,
  `the_active_label` (`"keyboard"`, `"pad"`, `"touch"`, `"wheel (…)"` cut at 28),
  `an_unplugged_device_lets_go` (a wheel giving throttle 1 is removed from the list →
  throttle 0 the same frame, nothing held), and
  `an_egui_system_sees_a_press_once` (an `App` with `read_devices`, `gather_input`
  and a counting system in the egui pass's place; one key press over three frames →
  counted once).
- [ ] **Step 3:** run `-- controls::seat::`; fail. **Step 4:** implement; adapt
  `input.rs`'s `world()` helper (lines 825-853: insert `Controls` built from
  `Library::game_only()` and `ControlsFrame`, run `read_devices` before
  `gather_input`); the 19 tests keep their bodies.
- [ ] **Step 5:** run `-- controls::seat:: input::`; pass. Build, run the self-test,
  `diff` with the saved copy: only wall-clock lines differ. **Step 6:** commit.

### Task 8: The keyboard

**Files:** modify `keymap.rs`, `input.rs`, `telemetry.rs`, `globe.rs`, `drawer.rs`,
`snapshot.rs`, `notes.rs`, `name_prompt.rs`, `help.rs`, `hud.rs`, `course_run.rs`,
`run_hud.rs`, `wheel.rs`, `touch_menu.rs`, `minimap.rs`.

**What changes:**

- `ControlsPlugin::build` calls `v1::read_once` and then `Library::load`, and the
  plugin is added before `WheelPlugin` in `main.rs`, whose `WheelState::load` then
  finds a version 2 file. `WheelState::to_json` writes `"version": 2` and no
  `keyboard` section (`wheel.rs:654-674`; `save` merges into the file, so a version 1
  written back would make the read run again).
- `KeyMap` stays where its 22 readers find it, `WheelState.keys`, and is the
  keyboard's `DeviceFile` in use (its `Pick`), with today's methods on
  `Function`: `bound`, `count`, `pressed`, `just_pressed`, `owner`, `caps`, `label`,
  `first`, `hint`, `assign`, `take_over`, `clear`, `is_default` (equal to the game's
  file), same signatures with `Function` for `Action`. `Action`, `NACT`, `GROUPS`,
  `defaults`, `old_defaults`, `old_keys` and `from_json`'s carrying (moved into `v1.rs`), `is_fixed`, `REPLAY_KEYS`,
  `is_replay_key`, `replay_uses`, `to_json`, `from_json`, `carried_over` go
  (`keymap.rs:175-426, 431-496, 1076-1170`). `Refusal::Fixed` is asked of the file
  (`fixed`, `reserved`); `skip_while_paused` becomes the file's rule "a replay key
  the player gave to Pause pauses", asked of `fixed`.
- A change in the Keyboard tab writes `controls/keyboard.json` whole (`own::save`);
  its reset button sets the player's file aside (`own::set_aside`) and takes the
  game's. A key captured with `Mod` (`KeyEdit`, `drawer.rs:251-290`) and the
  browser's `release_cmd_chords` stay as they are; on the web a rebinding of a
  function the `web` variant holds is written into the variant.
- The remaining 41 `Action::` uses in code become `Function::`; the fixed keys read directly
  become `ControlsFrame` reads: `telemetry.rs:427-471` (`ReplayInput` goes),
  `globe.rs:1010, 1122, 1144-1152, 1189`, `drawer.rs:663, 666`,
  `snapshot.rs:249-254`, `notes.rs:804-813`, `name_prompt.rs:457, 580-581`,
  `input.rs:127, 349`. `drawer.rs:289` (Esc ends a key capture) asks the file for
  `back`.
- `help.rs`'s `Act(..)` and `Pair(..)` rows take `Function`; the card's text is
  unchanged.

- [ ] **Step 1: the tests first.** Change `keymap.rs`'s 12 tests from `Action` to
  `Function` and from `from_json`/`to_json` to the file (`parse`, `own::save`); in
  `library.rs` replace the right-hand sides that used `Action::defaults` by the
  literal list. Add `a_rebound_key_is_saved_whole_and_read_back`,
  `reset_sets_the_file_aside`, `f12_is_fixed_and_i_is_not` (assigning F12 refuses,
  moving `screenshot` off I leaves F12 working), `the_replay_keys_only_in_the_replay`
  (ArrowLeft steers driving, steps back paused), `esc_quits_driving_and_closes_the_globe`.
- [ ] **Step 2:** run `-- keymap:: controls::`; fail. **Step 3:** make the changes
  above. **Step 4:** run `-- keymap:: controls:: input:: help:: drawer:: hud::
  run_hud:: telemetry:: globe:: name_prompt::`; pass. Self-test diff. **Step 5:** commit.

### Task 9: The controller

**Files:** modify `input.rs`, `name_prompt.rs`, `touch_menu.rs`, `controls/mod.rs`.

- [ ] **Step 1: the tests first.** `input.rs`'s controller cases (4 tests with
  `press_pad`/`press_start`), `name_prompt.rs`'s 2 `pad_picks` tests and
  `touch_menu.rs`'s 5 `PadMenu` tests keep their expected values and take their
  input from a `Gamepad` read through `controller.json`. Add
  `start_is_help_and_menu_on_the_touch_layer` and
  `a_bound_wheels_buttons_are_not_a_controllers` (a device whose file binds `steer`
  gives nothing through `controller.json`).
- [ ] **Step 2:** run; fail. **Step 3:** delete the legacy controller reader of Task
  7, `name_prompt::pad_picks` (324-339) and `PadMenu::read` (283-295): the name card
  and the touch menu take `up`, `down`, `left`, `right`, `accept`, `back`, `menu`
  from `ControlsFrame`; `PadMenu` stays as the menu's own record, filled from it.
  `menu` is a shared function, taken from any controller connected, as Start is
  today.
  The stick's deadzone 0.08, the curves and `pedal_wake` are read from
  `wheel.response.gamepad` and `controls.json` as today; the file's `settings` are
  not yet read (stage 2), and a test holds that the file's figures equal the code's.
- [ ] **Step 4:** run `-- input:: name_prompt:: touch_menu:: controls::`; pass.
  **Step 5:** commit.

### Task 10: The wheel

**Files:** modify `wheel.rs`, `input.rs`, `name_prompt.rs`, `drawer.rs`, `ffb/mod.rs`,
`controls/mod.rs`.

**What changes:**

- `wheel::Device` gains `ids: Option<(u16, u16)>` and its `Pick` (the file in use),
  set in `connect`, which `track_raw` now gives `&Controls.library`
  (`connect(e, name, vendor, product, &Library)`). `to_json` and `apply_json` lose
  their `devices` section. `--demo-wheel` connects a device named as
  `demo-wheel.json` matches and builds no profile in code (`wheel.rs:1015-1040`).
  `--ffb-real` (`ffb/mod.rs:393`) loads the library beside `WheelState`, and
  `steer_flip` (482-495) finds the wheel's file by its ids or name. `Func`, `NFUNC`, `Binding`'s saved
  form, `Profile`, `default_profile`, `WheelInput`, `prev_held` and the `devices`
  section of `to_json`/`apply_json` go (`wheel.rs:90-190, 288-367, 616-674` in part).
  `poll()` goes: `read_devices` reads each wheel through `Reader`.
- `bind` and `unbind` change the device's file and write it whole to `wheels/`
  (`own::save`, named as the game's file or `own::name_for_device`). A captured
  source the file does not list becomes a control named by its label.
- The Controller tab's rows (`drawer.rs:1528`, `Func::ALL`) are today's twelve
  functions and, after them, every other function the file in use binds; the words
  shown stay the source's label (the rim's names come with stage 3).
- `ffb/mod.rs:253, 490` read the steering's `invert` from the file's `rim` control.
- `name_prompt::wheel_picks` (353-373) goes: the card takes `up`, `down`, `left`,
  `right`, `accept`, `back` from the frame, which the wheel's file gives
  (`=shift_up`, `value:steer` at 0.5 and 0.25, `cross`, `circle`, or `=start_run` on
  a wheel bound by hand).

- [ ] **Step 1: the tests first.** `wheel.rs`'s 13 tests: the 9 that use `Func` take
  `Function`; the save and load cases (1240-1410) become a file written and read
  back. `input.rs`'s wheel case and `name_prompt.rs`'s keep their values. Add
  `a_g29_with_nothing_saved_works_its_buttons` (the Mac file: `square` → handbrake,
  `l3` → `start_run`, `cross` on the name card → confirm),
  `one_changed_function_leaves_the_rest` (bind `camera` to `minus`; the other
  bindings equal the game's, the file on disk is whole),
  `a_wheel_bound_by_hand_answers_cards` (from `wheel.json`, `start_run` bound →
  `accept` follows it), `an_unbound_wheel_like_device_is_a_controller_last`
  (`pick_pad`'s cases), `the_force_reads_invert_from_the_file`.
- [ ] **Step 2:** run; fail. **Step 3:** make the changes. **Step 4:** run
  `-- wheel:: input:: name_prompt:: drawer:: ffb:: controls::`; pass. **Step 5:** commit.

### Task 11: The touch layer

**Files:** modify `touch.rs`, `touch_view.rs`, `touch_menu.rs`, `name_prompt.rs`,
`input.rs`, `telemetry.rs`, `main.rs`, `controls/mod.rs`.

**What changes:**

- `touch::Control` and `Button` become the file's controls by `place`; `TouchLayout`
  keeps computing a rectangle per place (`steer`, `throttle`, `brake`, `shift_up`,
  `shift_down`, `handbrake`, `corner.0` to `corner.4`, `own`).
  `TouchControls::event` (277-292) gives the control's id; the function comes from
  the file. `TouchFrame`'s nine tap fields go; `steer`, `steer_points`, `throttle`,
  `brake` stay for drawing.
- `touch_view::spawn_overlay`'s literal list (412-428) is the file's controls and
  their names; `@car_control` is the car's own word, as `label_own_control` gives it.
- `touch_menu::MenuItem` and `menu_items` (24-80) are built from the file's `menu`
  rows: a `choice` row is one row per item, `state` adds the state's words, `cars:
  "transfer"` shows the row on a car with a transfer case; `activate` (101-149)
  becomes the function's effect, the same code `gather_input` runs (one place for
  what a function does). `resume` and `replay` are functions the menu takes.
- A tap that egui reports (a menu row, the replay bar, OK and KEEP) happens after
  the frame is built. It goes control → file → function, and the function's effect
  is called there, in the same frame, as today: `input::effect(function, ..)` for
  what `gather_input` also does, `telemetry::apply_function(function, value)` for
  the replay bar's `replay_play`, `replay_seek` (a value), `replay_speed` (a choice
  of `rewind::SPEEDS`) and `pause` (Exit), which the keyboard's replay keys call
  too. Each tap counts once; nothing waits a frame.
- `touch::allowed(Control, Gate)` (paused: the buttons, not RESET) is the
  `Situation`'s rule and goes. The `--touch-menu` hook (`main.rs:756-763`) asks the
  menu to open (`touch_menu::ask_open`) in place of setting `TouchFrame.menu`.
- The name card's OK and KEEP are the file's `card_ok` and `card_keep`; a tap on the
  touch help is `anywhere`, read only while that card is up.

- [ ] **Step 1: the tests first.** `touch.rs` 29, `touch_view.rs` 16 and
  `touch_menu.rs` 39 keep their cases; those that name `Control::`, `Button::` or
  `MenuItem::` (8, 6 and 18) name the file's ids and functions, and those that read a
  tap field of `TouchFrame` (`touch_view.rs:759-770`) read the function. Add
  `the_layer_shows_the_files_names`, `the_menu_is_the_files_rows_in_order`,
  `a_row_for_a_function_the_car_lacks_is_left_out`,
  `the_bar_seeks_and_sets_a_speed`, `a_tap_on_the_name_card_is_not_keep`.
- [ ] **Step 2:** run; fail. **Step 3:** make the changes. **Step 4:** run
  `-- touch:: touch_view:: touch_menu:: name_prompt:: input:: telemetry::
  controls::`; pass. **Step 5:** commit.

### Task 12: Nothing named outside the files; the docs

**Files:** `controls/mod.rs` (a test), `docs/manual.md`, `docs/developing.md`,
`docs/architecture.md`, `CHANGELOG.md`.

- [ ] **Step 1: the failing test**, `no_control_is_named_outside_the_input_layer`: it
  reads every `.rs` of `crates/m7-app/src` up to its test module and fails with the
  file and line of any `KeyCode::`, `GamepadButton::`, `GamepadAxis::`,
  `egui::Key::`, or of an alias of one (`use … KeyCode as K`), outside `keymap.rs`, `ios_pad.rs`, `controls/`, `egui_copy.rs`,
  `wheel.rs` (`Source`'s parsing and labels) and `drawer.rs`'s setup-name field
  (one line, listed by its text). The test module is the first `#[cfg(test)]` directly
  followed by `mod` (`drawer.rs` has an earlier `#[cfg(test)]` item). It also fails
  on a `From<Action>`, a `From<Func>`, a `legacy_` function or the group's
  `allow(dead_code)` left over.
- [ ] **Step 2:** run; it lists what is left. **Step 3:** remove each.
- [ ] **Step 4: docs.** Manual: "Where your files live" (the folders `controls/` and
  `wheels/`, whole files, `controls-v1.json`, what stays in `controls.json`),
  "Keyboard" and "Steering wheel and pedals" (a G29 works its buttons when plugged
  in, with the table; Linux's moved handbrake and camera; cross and circle on the
  name card), "Gamepad" (unchanged behaviour, one sentence on the file). Developing:
  the file form, how a device's file is made and tried, `--pad-debug`. Architecture:
  the Input group's node and the per-frame sequence (devices → `Reading` → seat →
  `ControlsFrame` → effects), the new module group. CHANGELOG "Unreleased". The help
  card and its picture do not change in this stage.
- [ ] **Step 5:** run `cargo test --release -p m7-app -- controls:: keymap:: input::
  wheel:: touch:: touch_menu:: touch_view:: name_prompt:: help:: drawer::`, the
  self-test diff, and `cargo build --release --target wasm32-unknown-unknown -p
  m7-app --bin 7m`. **Step 6:** commit.

## After the tasks

The separate reviewer reads the whole change, with the diff of the adapted tests in
front (cases and expected values unchanged). Its findings are fixed with targeted
runs. Then the branch is reported to the coordinating session as ready for the round.
Not checked by any of this, and to be said in the report: a real G29 on each system
with the files as shipped (share and options on the Mac are to be pressed once before
`g29-mac.json` ships; seven Linux buttons are assumed from the kernel's order), a real
controller, the touch layer on a tablet, and the web build in a browser.
