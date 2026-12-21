# Controls from data: keyboard, controller, wheel and touch

A plan, 21 December 2026. Read from the code at main fec0d50; nothing of it is built.

Everything a player can do is listed once. Each device is described by a file: its
controls with the names printed on them, and what each does by default. A player's
change lies over the file. The help card, the hints and the tabs take their words from
those two places, for the device in that player's hands.

## Why

The same things are written four times today, each with its own defaults and words:

| | List of what it can do | Defaults | Names shown | Saved | Remappable |
|---|---|---|---|---|---|
| Keyboard | `keymap::Action`, 24 | in code (`Action::defaults`) | from the key | `controls.json`, the whole map every time | yes |
| Controller | none: 15 lines name a button in `input.rs`, 6 in `name_prompt.rs`, 5 in `touch_menu.rs` | those lines | written by hand: 13 help rows, written twice (`GAMEPAD`, `IOS_PAD`), and 5 hints | no | no |
| Wheel | `wheel::Func`, 12 | none (nine guessed on Linux) | the input layer's number ("btn 0x006") | `controls.json`, by device name | yes |
| Touch | `touch::Control` 6, `Button` 6, `MenuItem` 12 | in code | in `touch_view.rs` and `touch_menu.rs` | no | no |

What follows from it, each seen in the code:

- A wheel is never named. Stopped in a start box the game says "Y / D-pad down to start"
  whatever is connected (`course_run::ready_hint`); a G29 on the Mac has no D-pad the
  game can read, and a bound wheel is kept off the controller's buttons.
- The help card's controller rows are literal; rebinding is not possible, so they are
  true only because nothing can change.
- All input is read by one function into one record (`input::gather_input`,
  `RawInput`), with "the pad" chosen as the most recently used unbound controller. A
  second player has nowhere to be.
- A wheel's force device is the first supported one on USB; nothing ties it to the
  wheel whose buttons are read.

## The functions

One table in code (`controls/functions.rs`), a row per function, as a car is a row of
the car table. A row holds: the key (saved in files, never renamed; the 24 keyboard keys
and the 12 wheel keys of today, 26 between them, keep theirs), the kind, the scope, when it acts, its
title for the tabs and its words for the help card.

- **Kind.** *axis* −1..1, *value* 0..1, *held*, *press*. A value bound to a button
  reads the device's setting for it while held: full, or what the file gives (the
  keyboard's brake reads 0.7, as today).
- **Scope.** *player*: acts on that player's car and view. *shared*: one for the game,
  taken from any player's device. *card*: answers what is open, from the devices of the
  player it is for.
- **When.** The game is in one mode at a time: *driving*, the *replay* (the game is
  paused) or the *globe*. A function acts in its modes; *always* means in every one.
  A *card* lies over the mode and takes some functions for itself, the rest acting as
  in the mode under it: the name card takes every control; the touch menu, which
  pauses the game, takes `up`, `down`, `accept`, `back` and `menu`; the touch help
  takes `accept`, `back` and `menu`; note mode takes `back` and `screenshot`. All as
  today. A taken function comes before any other on the same control. So one control
  may carry several functions when no two can act together: the controller's A shifts
  down while driving and confirms on a card.

| Key | Kind | Scope | When | Keyboard | Controller | G29 | Touch |
|---|---|---|---|---|---|---|---|
| `steer` | axis | player | driving | | left stick | the rim | slide in the left half |
| `steer_left` | held | player | driving | ← A | | | |
| `steer_right` | held | player | driving | → D | | | |
| `throttle` | value | player | driving | ↑ W | RT | throttle pedal | GAS |
| `brake` | value | player | driving | ↓ S | LT | brake pedal | BRAKE |
| `clutch` | value | player | driving | | | clutch pedal | |
| `handbrake` | held | player | driving | Space | X | square | HANDBRAKE |
| `shift_up` | press | player | driving | K E | B, RB, right stick up | right paddle | UP |
| `shift_down` | press | player | driving | M Q | A, LB, right stick down | left paddle | DOWN |
| `neutral` | press | player | driving | N | right stick click | R3 | menu row |
| `gear_1` … `gear_6`, `gear_reverse` | held | player | driving | | | the shifter (wheel plan, stage 2) | |
| `car_control` | press | player | driving; replay: a roof only | X J | d-pad left | R2 | ROOF / 4x4; menu row for the 4x4 lever |
| `engine` | press | player | driving, replay | L | | | menu row |
| `input_aids` | press | player | driving, replay | T | | | menu row |
| `reset` | press | player | driving | R | Back | share | RESET |
| `back_to_start` | press | player | driving | Mod+R | | | menu row |
| `start_run` | press | player | driving | Y | d-pad down | L3 | menu row |
| `restart_run` | press | player | driving | Mod+Y | d-pad up | L2 | |
| `car` | press | player | driving | O | | | menu rows (a choice) |
| `camera` | press | player | always | C | Y | triangle | CAM |
| `minimap` | press | player | always | U | d-pad right | plus | |
| `frame_flex` | press | player | always | F | | | |
| `body` | press | player | always | B | | | |
| `next_scene` | press | shared | driving | G | | | menu rows (a choice) |
| `engine_sound` | press | shared | always | V | | | menu row |
| `pause` | press | shared | always | P | | | PAUSE; Exit on the replay bar |
| `screenshot` | press | shared | always | I, F12 | | | |
| `help` | press | shared | always | H, F1 | Start | options | HELP, menu row |
| `drawer` | press | shared | always, off the touch layer | Tab | | | |
| `controller_tab` | press | shared | always, off the touch layer | F2 | | | |
| `telemetry` | press | shared | always | F3 | | | |
| `quit` | press | shared | always | Esc | | | |
| `menu` | press | shared | always | | Start (touch layer) | | MENU |
| `accept` | press | card | card | Enter | A | cross | a tap |
| `back` | press | card | card, globe | Esc | B | circle | |
| `up` `down` | press | card | card | | d-pad up, down | right, left paddle | |
| `left` `right` | press | card | card | | d-pad left, right | the rim, turned | |
| `replay_play` | press | shared | replay | Space | | | Play / Pause on the replay bar |
| `replay_back` `replay_forward` | press, repeating while held | shared | replay | ← → | | | |
| `replay_prev_slide` `replay_next_slide` | press | shared | replay | [ ] | | | |
| `replay_faster` `replay_slower` | press | shared | replay | ↑ ↓ | | | |
| `replay_first` `replay_last` | press | shared | replay | Home End | | | |
| `globe_pan_west` `_east` `_north` `_south` | held | shared | globe | ← → ↑ ↓ | | | |
| `globe_in` `globe_out` | held | shared | globe | PgUp PgDn | | | |
| `globe_next_area` | press | shared | globe | Home | | | |
| `globe_drive` | press | shared | globe | Enter | | | |

62 functions: 29 for the player while driving or always (seven of them the gears of a
separate shifter, read from the wheel plan's stage 2 on), 10 shared, 6 for cards, 9 for
the replay, 8 for the globe. The columns are today's behaviour, read from the code,
except the G29's, which is the table agreed on 21 December 2026 (the controller's
layout, with the shifts on the paddles). Empty cells are functions a device does not
offer today; a file may bind them.

What keeps code of its own beside its row: `car` and `next_scene` cycle from the
keyboard and are picked by name from the touch menu; the touch replay bar's slider and
its three speeds; the touch menu's Replay and Resume rows, which close the menu.

## A device file

One form for every kind of device, built into the game: wheels in `assets/wheels/`, as
the wheel plan has them, the others in `assets/controls/`. A player's own files sit in
`wheels/` and `controls/` beside `controls.json` and come first.

- `kind`: `keyboard`, `controller`, `wheel` or `touch`. `name`: shown in the tabs.
- `match`: how a connected device is recognised: USB ids where the system gives them,
  the device's name otherwise. A keyboard and the touch layer need none.
- `base` and `on`: a file may stand on another and hold only what differs, for the
  systems or the mode it names (`macos`, `linux`, `windows`, `web`, `ios`, `touch`).
  What a wheel's controls are called is written once; how each arrives on a system is
  that system's file.
- `controls`: each control of the device by an id of the file's own, with the `name`
  printed on it and, in a system's file, its `source` as the input layer reports it. An
  axis has `rest` and `full`; a stick direction used as a button has `press` and
  `release`. A keyboard's controls are the system's keys and are not listed.
- `bindings`: function → controls. A list; empty means unbound.
- `fixed`: bindings of the same form that the tabs do not offer for change (the
  keyboard's panel, replay and globe keys). A function's fixed controls come on top of
  its bound ones: the screenshot is I, which can be changed, and F12, which cannot.
- `settings`: what shapes the device's values (deadzone, response curves, flick
  steering). For a wheel this section is the profile of the wheel plan
  (`2026-12-19-wheel-ffb-design.md`, "Wheel profiles"): rotation, pedals, force.
- `tried`: with what and when, and what in the file is assumed.

Layers merge by key: an object joins the one below, a list or a value replaces it. A
file is checked when it loads: every binding names a function of the table and a
control of the file (or a raw source), no control carries two functions that act at
the same time (two that share a mode and are not a card's), and a refusal names the file and the
key.

A wheel's file is the wheel plan's "one wheel in one setup" (`g29-mac.json`,
`g29-win-g-hub.json`); `base` only lets the setups of one wheel share its names and
defaults. Which file a device gets is that plan's detection: by system, then ids, then
name; where two fit, the player's Load profile chooses.

### The keyboard, whole: `keyboard.json`

```json
{
  "format": 1,
  "kind": "keyboard",
  "name": "Keyboard",
  "bindings": {
    "steer_left": ["ArrowLeft", "KeyA"],
    "steer_right": ["ArrowRight", "KeyD"],
    "throttle": ["ArrowUp", "KeyW"],
    "brake": ["ArrowDown", "KeyS"],
    "handbrake": ["Space"],
    "shift_up": ["KeyK", "KeyE"],
    "shift_down": ["KeyM", "KeyQ"],
    "neutral": ["KeyN"],
    "car_control": ["KeyX", "KeyJ"],
    "engine": ["KeyL"],
    "input_aids": ["KeyT"],
    "reset": ["KeyR"],
    "back_to_start": ["Mod+KeyR"],
    "start_run": ["KeyY"],
    "restart_run": ["Mod+KeyY"],
    "car": ["KeyO"],
    "camera": ["KeyC"],
    "minimap": ["KeyU"],
    "frame_flex": ["KeyF"],
    "body": ["KeyB"],
    "next_scene": ["KeyG"],
    "engine_sound": ["KeyV"],
    "pause": ["KeyP"],
    "screenshot": ["KeyI"]
  },
  "fixed": {
    "screenshot": ["F12"],
    "help": ["KeyH", "F1"],
    "drawer": ["Tab"],
    "controller_tab": ["F2"],
    "telemetry": ["F3"],
    "quit": ["Escape"],
    "accept": ["Enter", "NumpadEnter"],
    "back": ["Escape"],
    "replay_play": ["Space"],
    "replay_back": ["ArrowLeft"],
    "replay_forward": ["ArrowRight"],
    "replay_prev_slide": ["BracketLeft"],
    "replay_next_slide": ["BracketRight"],
    "replay_faster": ["ArrowUp"],
    "replay_slower": ["ArrowDown"],
    "replay_first": ["Home"],
    "replay_last": ["End"],
    "globe_pan_west": ["ArrowLeft"],
    "globe_pan_east": ["ArrowRight"],
    "globe_pan_north": ["ArrowUp"],
    "globe_pan_south": ["ArrowDown"],
    "globe_in": ["PageUp"],
    "globe_out": ["PageDown"],
    "globe_next_area": ["Home"],
    "globe_drive": ["Enter", "NumpadEnter"]
  },
  "settings": { "brake": 0.7 }
}
```

`Mod` is Cmd on Apple systems and Ctrl elsewhere, as today. The browser's two extra
keys are a file of three lines:

```json
{ "format": 1, "base": "keyboard", "on": ["web"],
  "bindings": { "back_to_start": ["Mod+KeyR", "Backspace"],
                "restart_run": ["Mod+KeyY", "Enter"] } }
```

Basis: `Action::defaults`, `keymap::is_fixed`, `REPLAY_KEYS`, `telemetry.rs:434-471`,
`globe.rs:1010-1189`. The keyboard's own rules stay its code (`keymap.rs`), unchanged:
two keys to a function, one function to a key, a driving function never left without
a key, H, Tab, Esc and the function keys F1 to F35 never on offer (`is_fixed`), `Mod`
with the editing keys, a plain key
held back while its `Mod` twin fires, and a replay key that is bound to Pause pausing.

### A controller, whole: `controller.json`

```json
{
  "format": 1,
  "kind": "controller",
  "name": "Controller",
  "controls": {
    "a": { "source": "button:South", "name": "A" },
    "b": { "source": "button:East", "name": "B" },
    "x": { "source": "button:West", "name": "X" },
    "y": { "source": "button:North", "name": "Y" },
    "lb": { "source": "button:LeftTrigger", "name": "LB" },
    "rb": { "source": "button:RightTrigger", "name": "RB" },
    "lt": { "source": "button:LeftTrigger2", "name": "LT", "rest": 0, "full": 1 },
    "rt": { "source": "button:RightTrigger2", "name": "RT", "rest": 0, "full": 1 },
    "back": { "source": "button:Select", "name": "Back" },
    "start": { "source": "button:Start", "name": "Start" },
    "home": { "source": "button:Mode", "name": "Home" },
    "left_click": { "source": "button:LeftThumb", "name": "left stick click" },
    "right_click": { "source": "button:RightThumb", "name": "right stick click" },
    "dpad_up": { "source": "button:DPadUp", "name": "d-pad up" },
    "dpad_down": { "source": "button:DPadDown", "name": "d-pad down" },
    "dpad_left": { "source": "button:DPadLeft", "name": "d-pad left" },
    "dpad_right": { "source": "button:DPadRight", "name": "d-pad right" },
    "left_x": { "source": "axis:LeftStickX", "name": "left stick", "rest": 0, "full": 1 },
    "right_up": { "source": "axis:RightStickY", "name": "right stick up", "press": 0.6, "release": 0.3 },
    "right_down": { "source": "axis:RightStickY", "name": "right stick down", "press": -0.6, "release": -0.3 }
  },
  "bindings": {
    "steer": ["left_x"],
    "throttle": ["rt"],
    "brake": ["lt"],
    "handbrake": ["x"],
    "shift_up": ["b", "rb", "right_up"],
    "shift_down": ["a", "lb", "right_down"],
    "neutral": ["right_click"],
    "car_control": ["dpad_left"],
    "reset": ["back"],
    "start_run": ["dpad_down"],
    "restart_run": ["dpad_up"],
    "camera": ["y"],
    "minimap": ["dpad_right"],
    "help": ["start"],
    "accept": ["a"],
    "back": ["b"],
    "up": ["dpad_up"],
    "down": ["dpad_down"],
    "left": ["dpad_left"],
    "right": ["dpad_right"]
  },
  "settings": {
    "steer": { "deadzone": 0.08, "curve": 0.5, "max": 1.0, "flick": true },
    "throttle": { "curve": 0.5, "max": 1.0 },
    "brake": { "curve": 0.5, "max": 1.0 },
    "pedal_wake": 0.02
  }
}
```

On the touch layer the controller's Start opens the touch menu, whose Help row is the
help:

```json
{ "format": 1, "base": "controller", "on": ["touch"],
  "controls": { "start": { "name": "Menu" } },
  "bindings": { "help": [], "menu": ["start"] } }
```

Basis: `input.rs:146-191`, `name_prompt.rs:326-331`, `touch_menu.rs:286-290`,
`response.rs` (`Response::PAD`). `pedal_wake`: a controller gives its pedals once a
trigger passes it or its stick steers (`input.rs:163`). The phone's and tablet's controller arrives as these
same buttons (`ios_pad.rs`). A controller with other letters or shapes on it is a file
of its own that stands on this one and gives its controls their names.

### The G29: `g29.json` and `g29-mac.json`

```json
{
  "format": 1,
  "kind": "wheel",
  "name": "G29",
  "match": { "ids": ["046d:c24f"], "names": ["G29 Driving Force Racing Wheel", "Logitech G29"] },
  "controls": {
    "rim": { "name": "the rim" },
    "throttle_pedal": { "name": "throttle pedal" },
    "brake_pedal": { "name": "brake pedal" },
    "clutch_pedal": { "name": "clutch pedal" },
    "cross": { "name": "cross" },
    "square": { "name": "square" },
    "circle": { "name": "circle" },
    "triangle": { "name": "triangle" },
    "right_paddle": { "name": "right paddle" },
    "left_paddle": { "name": "left paddle" },
    "r2": { "name": "R2" },
    "l2": { "name": "L2" },
    "share": { "name": "share" },
    "options": { "name": "options" },
    "r3": { "name": "R3" },
    "l3": { "name": "L3" },
    "plus": { "name": "plus" },
    "minus": { "name": "minus" },
    "dial_right": { "name": "dial right" },
    "dial_left": { "name": "dial left" },
    "enter": { "name": "enter" },
    "centre": { "name": "centre button" },
    "rim_left": { "name": "the rim, turned left" },
    "rim_right": { "name": "the rim, turned right" }
  },
  "bindings": {
    "steer": ["rim"],
    "throttle": ["throttle_pedal"],
    "brake": ["brake_pedal"],
    "clutch": ["clutch_pedal"],
    "shift_up": ["right_paddle"],
    "shift_down": ["left_paddle"],
    "handbrake": ["square"],
    "camera": ["triangle"],
    "reset": ["share"],
    "help": ["options"],
    "neutral": ["r3"],
    "start_run": ["l3"],
    "restart_run": ["l2"],
    "car_control": ["r2"],
    "minimap": ["plus"],
    "accept": ["cross"],
    "back": ["circle"],
    "up": ["right_paddle"],
    "down": ["left_paddle"],
    "left": ["rim_left"],
    "right": ["rim_right"]
  }
}
```

```json
{
  "format": 1,
  "base": "g29",
  "on": ["macos"],
  "controls": {
    "rim": { "source": "axis:LeftStickX", "rest": 0, "full": 1 },
    "throttle_pedal": { "source": "axis:RightStickX", "rest": 1, "full": -0.9922, "deadzone": 0.02 },
    "brake_pedal": { "source": "axis:RightStickY", "rest": -1, "full": 0.9922, "deadzone": 0.02 },
    "clutch_pedal": { "source": "axis:LeftStickY", "rest": -1, "full": 0.9922, "deadzone": 0.02 },
    "cross": { "source": "button:South" },
    "square": { "source": "button:East" },
    "circle": { "source": "button:Other(589827)" },
    "triangle": { "source": "button:West" },
    "right_paddle": { "source": "button:North" },
    "left_paddle": { "source": "button:Other(589830)" },
    "r2": { "source": "button:LeftTrigger" },
    "l2": { "source": "button:RightTrigger" },
    "share": { "source": "button:LeftTrigger2" },
    "options": { "source": "button:RightTrigger2" },
    "r3": { "source": "button:Select" },
    "l3": { "source": "button:Start" },
    "plus": { "source": "button:C" },
    "minus": { "source": "button:Z" },
    "dial_right": { "source": "button:Other(589846)" },
    "dial_left": { "source": "button:Other(589847)" },
    "enter": { "source": "button:Other(589848)" },
    "centre": { "source": "button:Other(589849)" },
    "rim_left": { "source": "axis:LeftStickX", "press": -0.5, "release": -0.2 },
    "rim_right": { "source": "axis:LeftStickX", "press": 0.5, "release": 0.2 }
  },
  "tried": { "game": "0.3.0 and main", "date": "2026-12-21", "with": "macOS, no driving software",
    "seen": "cross, square, circle, triangle, both paddles, R2, L2, R3, L3, plus, minus, dial right, enter; the four axes and their ends",
    "assumed": "share, options, dial left, centre: from the input layer's own numbering, not pressed under these names" }
}
```

Basis: the press log of 21 December 2026 (`--pad-debug` on the Mac, G29 as
`046d:c24f`) for the sources marked seen, the saved bindings of that wheel for the
axes and their ends, the input layer's button table (gilrs-core 0.6.8, macOS) for the
four assumed ones. Two defaults of the agreed table, reset on share and help on
options, rest on assumed sources: each is pressed once with `--pad-debug` before the
file ships. The rim's D-pad and the shifter's gears are left out of the Mac's file:
the D-pad does not reach the game there, and the gears were not pressed. The wheel's
other mode (`046d:c294`, where nothing has switched it) numbers its buttons its own
way and is a file of its own.

A wheel's file is the wheel plan's profile: this note gives it its controls, names and
bindings; that plan's stage 2 gives it its settings (rotation, pedal response, force),
the Windows files, and the tab's Load and Save.

### The touch layer, whole: `touch.json`

```json
{
  "format": 1,
  "kind": "touch",
  "name": "Touch",
  "controls": {
    "steer": { "name": "steer: thumb down, slide sideways", "place": "steer" },
    "gas": { "name": "GAS", "place": "throttle" },
    "brake": { "name": "BRAKE", "place": "brake" },
    "up": { "name": "UP", "place": "shift_up" },
    "down": { "name": "DOWN", "place": "shift_down" },
    "handbrake": { "name": "HANDBRAKE", "place": "handbrake" },
    "menu": { "name": "MENU", "place": "corner.0" },
    "help": { "name": "HELP", "place": "corner.1" },
    "cam": { "name": "CAM", "place": "corner.2" },
    "reset": { "name": "RESET", "place": "corner.3" },
    "pause": { "name": "PAUSE", "place": "corner.4" },
    "own": { "name": "@car_control", "place": "own" },
    "bar_play": { "name": "Play", "place": "replay_bar.play" },
    "bar_exit": { "name": "Exit", "place": "replay_bar.exit" }
  },
  "bindings": {
    "steer": ["steer"],
    "throttle": ["gas"],
    "brake": ["brake"],
    "shift_up": ["up"],
    "shift_down": ["down"],
    "handbrake": ["handbrake"],
    "menu": ["menu"],
    "help": ["help"],
    "camera": ["cam"],
    "reset": ["reset"],
    "pause": ["pause", "bar_exit"],
    "car_control": ["own"],
    "replay_play": ["bar_play"]
  },
  "menu": [
    { "list": "cars", "title": "Car" },
    { "list": "scenes", "title": "Scene" },
    { "title": "Drive" },
    { "function": "start_run", "word": "Start the run" },
    { "own": "replay", "word": "Replay" },
    { "function": "car_control", "word": "4x4 lever (rear drive)", "state": true, "cars": "transfer" },
    { "function": "input_aids", "word": "Traction aid", "state": true },
    { "function": "engine", "word": "Engine", "state": true },
    { "function": "engine_sound", "word": "Sound", "state": true },
    { "function": "neutral", "word": "Neutral" },
    { "function": "back_to_start", "word": "Back to the start" },
    { "function": "help", "word": "Help" },
    { "own": "resume", "word": "Resume" }
  ],
  "settings": { "steer": { "travel_pt": 220, "flick": false } }
}
```

A `place` is a slot of the layout that `touch::TouchLayout` computes from the screen;
where a slot lies stays in code. `@car_control` is the word the car gives its own
control (ROOF, 4x4; none: the control is left out). A row is shown when its function
exists for the car and the place, as today; the 4x4 lever's row only on a car with a
transfer case. An `own` row is the menu's own. Basis: `touch.rs:63-173`,
`touch_view.rs:413-428`, `touch_menu.rs:50-149, 556-577, 626-740`.

## What the player's file keeps

`controls.json` keeps, per device model, the file in use and what differs from it.
Before, the wheel on the Mac as saved on 21 December 2026 (12 functions, each with six
fields; three shown):

```json
"devices": {
  "G29 Driving Force Racing Wheel": {
    "steer": { "auto_rest": false, "deadzone": 0.0, "full": 1.0, "invert": false, "rest": 0.0, "source": "axis:LeftStickX" },
    "start_run": { "auto_rest": false, "deadzone": 0.0, "full": 1.0, "invert": false, "rest": 0.0, "source": "button:Start" },
    "reset": { "auto_rest": false, "deadzone": 0.0, "full": 1.0, "invert": false, "rest": 0.0, "source": "button:Other(589833)" }
  }
},
"keyboard": { "back_to_start": ["Mod+KeyR"], "body": ["KeyB"], "…": "all 24" }
```

After:

```json
"version": 2,
"devices": {
  "046d:c24f": {
    "file": "g29-mac",
    "name": "G29 Driving Force Racing Wheel",
    "changes": { "bindings": { "reset": ["button:Other(589833)"] } }
  },
  "keyboard": { "file": "keyboard", "changes": {} }
}
```

- **Reading a file of today.** Each saved function is compared with the device's file:
  one that says the same is not a change; one that differs is. Of that wheel's twelve,
  eleven say what `g29-mac.json` says. The twelfth, reset, is saved on a source seen
  only in a trial with another button numbering, so it shows as a change, bound to a
  source the file has no name for; pressing share in the tab settles it. The
  keyboard's 24 all equal the defaults: no change.
- A change may bind a raw source (`button:Other(589833)`); it is shown as the input
  layer names it, as every wheel button is today.
- A wheel with no file and saved bindings keeps them all, as changes over nothing; one
  with neither is read as a controller. Both are today's behaviour. On a card a wheel
  that leaves a card function unbound answers as today: `start_run`'s control
  confirms, `shift_up`'s and `shift_down`'s move up and down, the rim turned moves left
  and right.
- Giving a control that another function has writes two changes: the new function's
  list, and the old one's without it.
- A changed default in a built-in file reaches every player who did not change that
  function.
- The key is the device's ids where the system gives them (`046d:c24f`; Bevy reports
  them on connect, the game only logs them today) and its name otherwise. An entry
  keyed by name is found through the file's `match.names`.
- A file of today loads to the bindings it holds, the keyboard's older defaults and
  entries included (`keymap::old_defaults`, `old_keys`). It is copied once to
  `controls-v1.json` beside it and from then on written in the new form. Response curves and wheel settings stay where they are in the file
  until their device's stage moves them.

## Where the words come from

One function, `controls::name(function, seat)`:

1. the seat's device in use: the one of its devices with the latest deliberate input
   (a press, or an axis moved clearly: `wheel::Device::last_input` holds this for
   controllers and wheels today);
2. that device's file with the player's changes: the function's controls, each by its
   `name`; a keyboard key by its cap, as `keymap::bind_text` does;
3. the answer is a control ("L3", "K or E"), a menu row ("Start the run") or nothing.

**"Start a timed run", stopped in the start box** (`course_run::ready_hint`). The
sentence is written once: a control gives "*name* to start", a menu row "*row* in the
menu", nothing "press start".

| In the player's hands | `start_run` is bound to | Shown |
|---|---|---|
| keyboard | `KeyY` | Y to start |
| controller | `dpad_down`, named "d-pad down" | d-pad down to start |
| G29 | `l3`, named "L3" | L3 to start |
| touch | no control; a menu row with the word "Start the run" | Start the run in the menu |

**The car has stopped on a fault** (`hud.rs:1305`): "*fault* - press *name* to reset"
gives "press R", "press Back", "press share", "press RESET".

**The help card.** Its sections are groups of the function table; a row is a function
with its words, and its caps are the names of the controls bound to it. The keyboard's
sections are laid out as today. Below them, one section for the other device in use,
made from its bindings in the table's order. For the controller, from the file above:

```
CONTROLLER
left stick                 steer; flick it for small steps
RT                         throttle
LT                         brake
X                          handbrake
B  RB  right stick up      shift up
A  LB  right stick down    shift down
right stick click          neutral
d-pad left                 car's own control (roof, 4x4 lever)
Back                       reset the car
d-pad down                 start a timed run
d-pad up                   restart the timed run
Y                          camera
d-pad right                minimap  near / wide / off
Start                      this help
```

and for the G29 "WHEEL: G29" with the rim, the pedals, "right paddle  shift up",
"L3  start a timed run" and so on. Rows that name the mouse ("drag", "click") stay
written in the card's layout. The card's closing line and the name card's line
("Enter or A: OK") are sentences over `name(accept)` and `name(back)`.

**The tabs.** The Keyboard tab's groups and row titles are the table's. The Controller
tab lists each connected device by its file's name; a function's row shows its title,
the control's name ("L3"), a mark where the player changed it, and **Reset to
profile**. Its list of live inputs shows each control's name beside its source. A
capture binds on the device that answered it, as today.

## Players and devices

What several players with mixed devices need of this shape, agreed with the split
screen survey of 21 December 2026:

- **A device** is a kind, a model (its file, found by ids or name) and an instance:
  the connected device as the input layer hands it over for the session. Two
  controllers of one model share a file and a player's changes, and are two
  instances. The ids are stored at connect.
- **Wheel or controller.** A device is a wheel when a wheel file fits it or it has
  saved wheel bindings; otherwise it is a controller. A device named like a wheel,
  with neither, stands back as a controller while a real one is there
  (`wheel::pick_pad`, as today).
- **Reading is per device.** `read(device) -> values` gives each function's value from
  that device's bindings. Nothing in the reading knows of another device.
- **A seat** owns a set of instances (a wheel and separate pedals are one seat's) and
  merges their values by today's rules, written once:
  - of the seat's controllers one drives, the most recently used, and none while the
    tab waits for a wheel's control; on a card every controller and wheel answers;
  - of several wheels, the first connected that binds a function gives it;
  - a press or a hold counts from the keyboard, the touch layer, the controller that
    drives and the wheel that gives the function;
  - steering comes from the first of: keys held, a wheel that steers, a finger on the
    touch layer, the controller's stick;
  - the pedals come as a pair from the first of: a pedal key held, a wheel's pedals, a
    touched pedal, the controller's triggers once awake;
  - the clutch comes from a wheel.
- **Assignment is a policy over seats.** The one policy of this plan gives every
  device to seat one, which is today's game. Split screen adds policies, not readers.
- **Scope** decides whose device counts: a player's functions from that seat, shared
  ones from any seat, a card's from the seat it is for.
- **Names take the seat**, so each player reads the control in their own hands.
- **A keyboard** is one device with one file; a second layout for a second player is a
  second keyboard file.
- **The touch layer** is one device, owned by one seat.
- **Settings are the device's**, in its file and the player's changes, by model. Today
  the stick's curves and flick steering are one setting for every controller, and the
  wheel's rotation one for every wheel; each moves with its device's stage.

Left to the plans that need them: a wheel's force device found for the seat's wheel by
its ids (wheel plan, stage 2); how players join and leave (split screen plan).

Not known: whether the input layer hands a reconnecting device over as the same
instance; how two wheels of one model are told apart for force feedback, where the
buttons come from one library and the force goes to another.

## Approaches considered

- **A table of functions in code, devices as files with layers** (taken). The
  functions are the game's and change with its code, as cars and challenges do;
  devices are found in the world, tried, corrected and shared, which is what files are
  for and what the wheel plan decided.
- **Devices as tables in code too.** Smaller, and no file form to check. A wheel
  someone else owns would need a build to try, and a player could not share theirs.
- **An input-mapping library for the engine** (the widely used one maps actions to
  keys, buttons and axes per player). It would give the reading and merging per seat.
  It has no place for the name printed on a control, for a wheel's buttons that arrive
  unnamed, for an axis with its rest and full ends, or for touch, so the files and the
  naming would be built beside it; and a release for Bevy 0.20 was not confirmed. A
  new dependency for a third of the work.

## Non-goals

An editor for the touch layout; rebinding the replay's and the globe's keys;
gestures and chords beyond `Mod`; split screen itself.

## Stages (each merges and can be released alone)

Each stage ends with its own targeted checks; the full list runs once before review.
The self-test prints the same lines throughout: it drives without input devices.

Until its own stage a device answers through the same interface from the code it has:
the keyboard from `keymap` and its fixed keys (Enter and Esc on a card among them),
the touch layer from `touch` and `touch_menu`, a wheel from its saved bindings.

1. **One reading path.** The function table; the file form with its layers and its
   check; `controller.json` and its touch-layer file, read in place of the 26 lines
   that name a button; devices read one by one and merged by one seat under the rules
   above. *The player sees:* nothing: same behaviour, words, pictures and saved file.
   *Tests:* the table's own (keys unique, the 26 keys of today unchanged, words
   present); the controller's file does, button by button and mode by mode, what the
   code did; `input.rs`'s tests keep every case and every expected value, with only the
   way a case sets up its devices adapted, and that diff is reviewed for it.
2. **The wheel's file; names in the player's hands.** `g29.json`, `g29-mac.json`,
   `g29-linux.json`; the player's file in its new form for wheels; `name(function,
   seat)`, and through it the hints, the help card's device section and the Controller
   tab. *The player sees:* a G29 works its buttons when plugged in; "L3 to start" with
   the wheel, "d-pad down to start" with a controller; rim names in the tab; Reset to
   profile; the status line names the device in use (today a connected controller
   counts as in use); on the name card cross confirms and circle keeps the name (L3
   confirmed); on Linux a G29 that was never bound gets the agreed table, which moves
   its handbrake from cross to square and its camera from options to triangle (by the
   kernel's button order, not pressed); a new
   help card picture. *Tests:* every built-in file loads and is consistent; the saved
   wheel of 21 December reads as shown above; one changed function leaves the others;
   each hint for each device.
3. **The controller, rebindable.** Controllers in the Controller tab; the player's
   changes saved by model; the stick's deadzone, curves and flick as the controller's
   settings. *The player sees:* a controller can be rebound, and its hints and help
   section follow. *Tests:* a rebound button moves its hint and its help row; today's
   saved curves and flick read as the controller's changes.
4. **The keyboard's file.** `keyboard.json` and the browser's; the panel, replay and
   globe keys through the table; the saved keyboard reduced to changes; the whole help
   card from the table. *The player sees:* the keys as they are; a saved file that
   holds only their changes; with the touch layer on a computer, Enter and Esc work
   its menu (today Esc quits there). *Tests:* `keymap.rs`'s tests keep every case and expected
   value on the file's defaults; a saved file of today gives the same keys.
5. **The touch layer's file.** `touch.json`: words, bindings, menu rows, the replay
   bar's two buttons. *The player sees:* nothing new. *Tests:* the layout's and the
   menu's tests keep their cases; the overlay and the menu rendered offscreen match
   today's pictures.

### Sizes

Counted on main: what each stage takes over.

| Stage | Takes over | Lines counted |
|---|---|---|
| 1 | `gather_input`'s device reading, `input.rs:95-262` | 168 |
| 1 | the controller's and the wheel's part of the name card, `name_prompt.rs:324-373` | 50 |
| 1 | `PadMenu::read`, `touch_menu.rs:273-293` | 21 |
| 1 | the setup of the cases in `input.rs`'s tests (756 lines of tests) | not counted |
| 2 | `wheel::Func` and the saved wheel form, `wheel.rs:90-190, 288-367, 654-674` | 202 |
| 2 | places that put a control's name into a sentence | 20 places |
| 2 | `help.rs` `GAMEPAD`, `IOS_PAD`, `WHEEL` | 49 |
| 3 | the Controller tab's rows for a wheel, opened to controllers, `drawer.rs:1408-1685` | 278 |
| 4 | `Action`, its keys, titles, defaults, groups, `keymap.rs:175-426` | 252 |
| 4 | fixed keys read directly: telemetry 11, globe 6, drawer 3, input 2, snapshot 1 | 23 |
| 5 | `Control`, `Button`, `MenuItem`, their words and rows | 12 + 12 kinds |

The files written out above are the data: 59, 3, 55, 3, 55, 34 and 52 lines between their fences.

New code is not counted, because it is not written. Two existing modules do a
comparable job for one device each and give its order: `keymap.rs` 1162 lines of code
and 470 of tests (a list, defaults, saved form, names, conflicts), `wheel.rs` 1072 and
483 (devices, bindings, capture, saved form). Stage 1 carries the most new code: the
function table (62 rows), the file form, reading and merging; each later stage mostly
moves what exists onto it. Each stage's plan counts its own tasks before it starts,
and that count is reported with it.

## Open

- Share and options on the Mac: pressed once with `--pad-debug` before `g29-mac.json`
  ships (two of thirteen button defaults rest on them). The same for every source of
  `g29-linux.json` beyond the five the code has today.
- Whether the hint at the keyboard keeps naming a connected controller too ("Y /
  d-pad down to start", as today) or only the device in use ("Y to start").
- The order of stages 3 to 5.

## The branch `wheel-rim-names`

Commit 2c0d5d3 stays as the build to try the wheel's buttons with. Stage 2 takes from
it the rim's names and the agreed table, as the files above, and its words for the
manual; its code is not merged.
