# Controls from data: keyboard, controller, wheel and touch

A plan, 21 December 2026. Read from the code at main fec0d50. Built so far: the `settings`
that shape each device (`keyboard.json`, `controller.json`, `wheel.json`) and the driving
aids (`aids.json`), in the game's files and in a player's own (stage 2).

Everything a player can do is listed once. Each device is described by a file: its
controls with the names printed on them, and what each does. Every binding of every
device is in such a file, the game's or the player's own, and a player's file is whole:
the same form, complete without the game's beside it. The help card, the hints and the
tabs take their words from the list and the file, for the device in that player's
hands.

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

- **Kind.** *axis* −1..1, *value* 0..1, *held*, *press*, *choice* (one of a list:
  a car, a scene, a replay speed). A value bound to a button
  reads the device's setting for it while held: full, or what the file gives (the
  keyboard's `brake.full_press`, 0.7 as today).
- **Scope.** *player*: acts on that player's car and view. *shared*: one for the game,
  taken from any player's device. *card*: answers what is open, from the devices of the
  player it is for.
- **When.** The game is in one mode at a time: *driving*, the *replay* (the game is
  paused) or the *globe*. A function acts in its modes; *always* means driving and the
  replay. A *card* lies over the mode and takes functions for itself: the name card and
  note mode take every control; a key being captured in a tab takes the keyboard (Esc
  there is `back`), a wheel's capture the controllers and wheels; the touch menu, which pauses
  the game, takes `up`, `down`, `accept`, `back`, `menu` and `pause`, and the touch
  help `accept`, `back` and `menu`, the rest acting as in the mode under them. In the
  globe only its own functions, `back`, `telemetry` and `screenshot` act. All as today. A taken function comes
  before any other on the same control. So one control may carry several functions
  when no two can act together: the controller's A shifts down while driving and
  confirms on a card.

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
| `car` | press | player | driving | O | | | |
| `choose_car` | choice | player | card | | | | menu rows, one per car |
| `camera` | press | player | always | C | Y | triangle | CAM |
| `minimap` | press | player | always | U | d-pad right | plus | |
| `frame_flex` | press | player | always | F | | | |
| `body` | press | player | always | B | | | |
| `next_scene` | press | shared | driving | G | | | |
| `choose_scene` | choice | shared | card | | | | menu rows, one per scene |
| `engine_sound` | press | shared | always | V | | | menu row |
| `pause` | press | shared | always | P | | | PAUSE; Exit on the replay bar |
| `screenshot` | press | shared | always | I, F12 | | | |
| `help` | press | shared | always | H, F1 | Start | options | HELP, menu row |
| `drawer` | press | shared | always, off the touch layer | Tab | | | |
| `controller_tab` | press | shared | always, off the touch layer | F2 | | | |
| `telemetry` | press | shared | always | F3 | | | |
| `quit` | press | shared | always | Esc | | | |
| `menu` | press | shared | always | | Start (touch layer) | | MENU |
| `accept` | press | card | card | Enter | A | cross | OK on the name card |
| `back` | press | card | card, globe | Esc | B | circle | KEEP on the name card; a tap anywhere on the help |
| `resume` | press | card | card | | | | menu row Resume |
| `replay` | press | card | card | | | | menu row Replay |
| `up` `down` | press | card | card | ↑ ↓ | d-pad up, down | as `shift_up`, `shift_down` | |
| `left` `right` | press | card | card | ← → | d-pad left, right | the rim, turned | |
| `switch_table` | press | card | card (the records pane) | Space | Y | | |
| `replay_play` | press | shared | replay | Space | | | Play / Pause on the replay bar |
| `replay_back` `replay_forward` | press, repeating while held | shared | replay | ← → | | | |
| `replay_prev_slide` `replay_next_slide` | press | shared | replay | [ ] | | | |
| `replay_faster` `replay_slower` | press | shared | replay | ↑ ↓ | | | |
| `replay_first` `replay_last` | press | shared | replay | Home End | | | |
| `replay_seek` | value | shared | replay | | | | the replay bar's slider |
| `replay_speed` | choice | shared | replay | | | | the replay bar's three speeds |
| `globe_pan_west` `_east` `_north` `_south` | held | shared | globe | ← → ↑ ↓ | | | |
| `globe_in` `globe_out` | held | shared | globe | PgUp PgDn | | | |
| `globe_next_area` | press | shared | globe | Home | | | |
| `globe_drive` | press | shared | globe | Enter | | | |

69 functions: 30 for the player (seven of them the gears of a separate shifter, read
from the wheel plan's stage 2 on), 11 shared, 9 for cards, 11 for the replay, 8 for the
globe. The columns are today's behaviour, read from the code, except the G29's, which
is the table agreed on 21 December 2026 (the controller's layout, with the shifts on
the paddles). Empty cells are functions a device does not offer today; a file may bind
them.

### What is a binding, and what is a rule

A binding says which control of a device gives which function. Every one is in a
device file; the code names no key, button, axis or on-screen control. What stays in
code is rules about bindings, the same for every file:

- what a function does once it is given (shift, reset, the next car);
- the modes, and which functions a card takes;
- how a seat merges its devices ("Players and devices");
- how the keyboard tells a key with `Mod` from the same key without, and that a
  replay key the player gave to Pause pauses;
- which lists a *choice* offers: the car table, the scenes on offer, the replay's
  three speeds;
- where a touch control lies on a screen of a given size (`touch::TouchLayout`), and
  how a system's controller reaches the input layer (`ios_pad.rs`).

The pointer (dragging the view or the globe, a click on a place, a note's pin, a row
or a letter tapped on a card) and editing text (typing, `Mod` with A, C, X, V) are the
interface, not bindings.

## A device file

One form for every kind of device, and every file whole: it needs no other file to be
read. The game's own are built in, wheels in `assets/wheels/` as the wheel plan has
them, the others in `assets/controls/`. A player's own sit in `wheels/` and
`controls/` beside `controls.json` and come first. Every file is read through
`data_file.rs`, the game's one reader of data files: a mistake is named with the file,
the line and the field.

- `kind`: `keyboard`, `controller`, `wheel` or `touch`. `name`: shown in the tabs.
- `revision`: counted up whenever the game's file changes. A player's file carries
  `made_from`, the name and revision of the file it was made from.
- `match`: how a connected device is recognised: USB ids where the system gives them,
  the device's name or a part of it otherwise. A keyboard and the touch layer need none. A wheel's
  file is for one setup, as the wheel plan has it, and says so with `on` (`macos`,
  `linux`, `windows`).
- `controls`: each control of the device by an id of the file's own, with its
  `source` as the input layer reports it and the `name` printed on it. An axis has
  `rest` and `full`, and may have `deadzone`, `invert`, and `"rest": "auto"` (learnt
  from its first value); a direction used as a button has `press` and `release`, on
  an axis or on the steering the game reads from that device, after its rotation and
  response (`value:steer`). A keyboard's
  controls are the system's keys and are not listed.
- `layouts`: named sets of bindings, function → controls, each enough for one player or
  several one player's. A list; empty means unbound. A keyboard has two, `arrows` and
  `letters`, with one key to a function in each. An entry `=function` follows whatever that
  function is bound to.
- `fixed`: bindings of the same form that the tabs do not offer for change (the
  keyboard's panel, replay and globe keys). A function's fixed controls come on top of
  its bound ones: the screenshot is I, which can be changed, and F12, which cannot. A
  control fixed for a function that acts *always* is offered to no other function;
  `reserved` lists controls kept free besides (`F4-F11`: a run of function keys). A
  binding on a reserved control is refused when the file loads.
- `variants`: what differs in one file for a system or a mode (`web`, `ios`, `touch`):
  the browser's two extra keys, the controller's Start on the touch layer. While that
  system or mode holds, a variant's entry stands in place of the file's entry of the
  same key, and a rebinding made there is written there.
- `settings`: what shapes the device's values (thresholds, deadzone, response curves,
  flick steering). For a wheel this section is the profile of the wheel plan
  (`2026-12-19-wheel-ffb-design.md`, "Wheel profiles"): rotation, pedals, force.
- `tried`: with what and when, and what in the file is assumed.

A file is checked when it loads: every binding names a function of the table and a
control of the file or a function it follows, no control carries two functions that act at the same time (two
that share a mode and are not a card's; a replay key may also carry a function that
acts always, and in the replay its replay function comes first), and a refusal names the file and the key.

Which file a device gets is the wheel plan's detection: the player's before the
game's, then by system, then the closest match: ids, the whole name, a part of the
name, `wheel.json` last. Where two still fit, the player's Load profile chooses.

### The keyboard, whole: `keyboard.json`

```json
{
  "format": 2,
  "revision": 1,
  "kind": "keyboard",
  "name": "Keyboard",
  "layouts": {
    "arrows": {
      "throttle": ["ArrowUp"],
      "brake": ["ArrowDown"],
      "steer_left": ["ArrowLeft"],
      "steer_right": ["ArrowRight"],
      "handbrake": ["Space"],
      "shift_up": ["KeyK"],
      "shift_down": ["KeyM"],
      "neutral": ["KeyN"],
      "engine": ["KeyL"],
      "car_control": ["KeyX"],
      "input_aids": ["KeyT"],
      "car": ["KeyO"],
      "start_run": ["KeyY"],
      "reset": ["KeyR"],
      "back_to_start": ["Mod+KeyR"],
      "restart_run": ["Mod+KeyY"],
      "next_scene": ["KeyG"],
      "camera": ["KeyC"],
      "frame_flex": ["KeyF"],
      "body": ["KeyB"],
      "engine_sound": ["KeyV"],
      "minimap": ["KeyU"],
      "pause": ["KeyP"],
      "screenshot": ["KeyI"]
    },
    "letters": {
      "throttle": ["KeyW"],
      "brake": ["KeyS"],
      "steer_left": ["KeyA"],
      "steer_right": ["KeyD"],
      "shift_up": ["KeyE"],
      "shift_down": ["KeyQ"],
      "car_control": ["KeyJ"]
    }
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
    "up": ["ArrowUp"],
    "down": ["ArrowDown"],
    "left": ["ArrowLeft"],
    "right": ["ArrowRight"],
    "switch_table": ["Space"],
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
  "reserved": ["F4-F11", "F13-F35"],
  "settings": {
    "steer": {
      "turn_in_speed": 2.2,
      "turn_in_halves_at": 36,
      "return_speed": 3.5,
      "return_halves_at": 90,
      "reach_halves_at": 50.4,
      "least_reach": 0.18,
      "reach_sharpness": 2,
      "parking_lock_halves_at": 14.4,
      "parking_lock_sharpness": 4
    },
    "throttle": {
      "press_speed": 5,
      "release_speed": 8,
      "full_press": 1
    },
    "brake": {
      "full_press": 0.7,
      "press_speed": 5,
      "release_speed": 10
    },
    "handbrake": {
      "pull_speed": 10,
      "release_speed": 10
    }
  },
  "variants": {
    "web": {
      "layouts": {
        "letters": {
          "back_to_start": ["Backspace"],
          "restart_run": ["Enter"]
        }
      }
    }
  }
}
```

The `settings` are in the game's file and read already (`KeySettings`,
`controls/shaping/keyboard.rs`): rates at a standstill in lock fractions or pedal travels
per second, speeds in km/h at which a figure has halved, and how far a key presses its pedal;
their table is `controls/figures.rs`. The handbrake is one rule for all kinds: each file has its
own `handbrake`, and the lever moves by the file of the device that gives the pedals. A
player's own `controls/keyboard.json` is read for them at the start of a normal run, and
written when they are tuned in the drawer. The
bindings are in the same file, read by `controls/bindings.rs`.

`Mod` is Cmd on Apple systems and Ctrl elsewhere, as today. Basis:
the keys the game had in code (`keymap.rs`, `telemetry.rs`, `globe.rs`). The keyboard's rules
stay in `keymap.rs`, unchanged: two keys to
a function, one function to a key, a driving function never left without a key.

### A controller, whole: `controller.json`

```json
{
  "format": 1,
  "revision": 1,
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
    "pedal_wake": 0.02,
    "stick": {
      "grip": 1.2,
      "margin": 6,
      "margin_speed": 28,
      "margin_fast": 2.5,
      "margin_fast_speed": 47,
      "margin_top": 2,
      "margin_top_speed": 55.5,
      "slip": 9,
      "follow": 12,
      "follow_speed": 16.5,
      "follow_fade": 2.5,
      "follow_limit": 10,
      "aid_from": 2,
      "aid_over": 3,
      "slide_speed": 2,
      "hand_speed": 800
    },
    "slide": { "from": 4, "full": 8, "catch": 4, "catch_from": 25, "catch_full": 50 },
    "flick": {
      "edge": 0.85,
      "speed": 10,
      "settle": 0.03,
      "filter": 0.02,
      "converged": 0.002,
      "turn": 2.2,
      "turn_half_speed": 10,
      "centre": 3.5,
      "centre_half_speed": 25,
      "reach_half_speed": 14,
      "reach_floor": 0.18,
      "extra_lock_speed": 4
    },
    "triggers": {
      "throttle": { "rise": 30, "fall": 40 },
      "brake": { "rise": 20, "fall": 20 }
    },
    "handbrake": { "rise": 10, "fall": 10 }
  },
  "variants": {
    "touch": { "controls": { "start": { "name": "Menu" } },
               "bindings": { "help": [], "menu": ["start"] } }
  }
}
```

Basis: `input.rs:146-191`, `name_prompt.rs:326-331`, `touch_menu.rs:286-290`,
`response.rs` (`Response::PAD`). `pedal_wake`: a controller gives its pedals once a
trigger passes it or its stick steers (`input.rs:163`). `stick`, `slide`, `flick`,
`triggers` and `handbrake` are in the game's file and read already (`ControllerSettings`,
`controls/shaping/stick.rs`, which says each one's unit), and in a player's own
`controls/controller.json`; the bindings, the deadzone, the curves and the wake join them
with stage 1. The phone's and tablet's
controller arrives as these same buttons. A controller with other letters or shapes on
it is a file of its own, whole, with its names.

### The G29 on the Mac, whole: `g29-mac.json`

```json
{
  "format": 1,
  "revision": 1,
  "kind": "wheel",
  "name": "G29",
  "on": "macos",
  "match": { "ids": ["046d:c24f"], "names": ["G29 Driving Force Racing Wheel"] },
  "controls": {
    "rim": { "source": "axis:LeftStickX", "name": "the rim", "rest": 0, "full": 1 },
    "throttle_pedal": { "source": "axis:RightStickX", "name": "throttle pedal", "rest": 1, "full": -0.9922, "deadzone": 0.02 },
    "brake_pedal": { "source": "axis:RightStickY", "name": "brake pedal", "rest": -1, "full": 0.9922, "deadzone": 0.02 },
    "clutch_pedal": { "source": "axis:LeftStickY", "name": "clutch pedal", "rest": -1, "full": 0.9922, "deadzone": 0.02 },
    "cross": { "source": "button:South", "name": "cross" },
    "square": { "source": "button:East", "name": "square" },
    "circle": { "source": "button:Other(589827)", "name": "circle" },
    "triangle": { "source": "button:West", "name": "triangle" },
    "right_paddle": { "source": "button:North", "name": "right paddle" },
    "left_paddle": { "source": "button:Other(589830)", "name": "left paddle" },
    "r2": { "source": "button:LeftTrigger", "name": "R2" },
    "l2": { "source": "button:RightTrigger", "name": "L2" },
    "share": { "source": "button:LeftTrigger2", "name": "share" },
    "options": { "source": "button:RightTrigger2", "name": "options" },
    "r3": { "source": "button:Select", "name": "R3" },
    "l3": { "source": "button:Start", "name": "L3" },
    "plus": { "source": "button:C", "name": "plus" },
    "minus": { "source": "button:Z", "name": "minus" },
    "dial_right": { "source": "button:Other(589846)", "name": "dial right" },
    "dial_left": { "source": "button:Other(589847)", "name": "dial left" },
    "enter": { "source": "button:Other(589848)", "name": "enter" },
    "centre": { "source": "button:Other(589849)", "name": "centre button" },
    "rim_left": { "source": "value:steer", "name": "the rim, turned left", "press": -0.5, "release": -0.25 },
    "rim_right": { "source": "value:steer", "name": "the rim, turned right", "press": 0.5, "release": 0.25 }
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
    "up": ["=shift_up"],
    "down": ["=shift_down"],
    "left": ["rim_left"],
    "right": ["rim_right"]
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
file ships. The rim's D-pad and the shifter's gears are left out: the D-pad does not
reach the game on the Mac, and the gears were not pressed.

The same wheel on Linux is `g29-linux.json`, whole, with the same names and table
and the Linux sources; it matches by a part of the name ("g29", "driving force") and
its pedals learn their rest, as the code's guess does today (`wheel.rs:337-367`),
which it replaces. The wheel's other mode (`046d:c294`) numbers its buttons its own way and is a
file of its own. A file with the same names and table for another setup is kept in
step by a test: the files of one wheel agree on names and bindings, or say where not.

A wheel the game has no file for starts from `wheel.json`, which also says what a
wheel is called:

```json
{
  "format": 1,
  "revision": 1,
  "kind": "wheel",
  "name": "Wheel",
  "match": { "names_contain": ["wheel", "racing", "driving force", "g29", "g92", "t300", "t150", "fanatec"] },
  "controls": {
    "rim_left": { "source": "value:steer", "name": "the rim, turned left", "press": -0.5, "release": -0.25 },
    "rim_right": { "source": "value:steer", "name": "the rim, turned right", "press": 0.5, "release": 0.25 }
  },
  "bindings": {
    "accept": ["=start_run"],
    "up": ["=shift_up"],
    "down": ["=shift_down"],
    "left": ["rim_left"],
    "right": ["rim_right"]
  },
  "settings": { "handbrake": { "rise": 10, "fall": 10 } }
}
```

Its `settings` are in the game's file and read already (`WheelFeel`,
`controls/shaping/wheel.rs`), and in a player's own `wheels/wheel.json`: the hands and feet
are a wheel's shaping, so the handbrake's rates are all it has until the wheel plan's
settings join. Nothing of the bindings drives until the player binds it in the tab; until
then the device is read as a controller, behind any other controller, as today. Basis:
`wheel::pick_pad`, `name_prompt.rs:343-369`.

A wheel's file is the wheel plan's profile: this note gives it its controls, names and
bindings; that plan's stage 2 gives it its settings (rotation, pedal response, force),
the Windows files, and the tab's Load and Save.

### The touch layer, whole: `touch.json`

```json
{
  "format": 1,
  "revision": 1,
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
    "bar_seek": { "name": "the slider", "place": "replay_bar.slider" },
    "bar_speeds": { "name": "the speeds", "place": "replay_bar.speeds" },
    "bar_exit": { "name": "Exit", "place": "replay_bar.exit" },
    "card_ok": { "name": "OK", "place": "name_card.ok" },
    "card_keep": { "name": "KEEP", "place": "name_card.keep" },
    "anywhere": { "name": "tap anywhere", "place": "touch_help" }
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
    "replay_play": ["bar_play"],
    "replay_seek": ["bar_seek"],
    "replay_speed": ["bar_speeds"],
    "accept": ["card_ok"],
    "back": ["card_keep", "anywhere"]
  },
  "menu": [
    { "function": "choose_car", "title": "Car" },
    { "function": "choose_scene", "title": "Scene" },
    { "title": "Drive" },
    { "function": "start_run", "word": "Start the run" },
    { "function": "replay", "word": "Replay" },
    { "function": "car_control", "word": "4x4 lever (rear drive)", "state": true, "cars": "transfer" },
    { "function": "input_aids", "word": "Traction aid", "state": true },
    { "function": "engine", "word": "Engine", "state": true },
    { "function": "engine_sound", "word": "Sound", "state": true },
    { "function": "neutral", "word": "Neutral" },
    { "function": "back_to_start", "word": "Back to the start" },
    { "function": "help", "word": "Help" },
    { "function": "resume", "word": "Resume" }
  ],
  "settings": { "steer": { "travel_pt": 220, "flick": false } }
}
```

A `place` is a slot of the layout that `touch::TouchLayout` computes from the screen.
`@car_control` is the word the car gives its own control (ROOF, 4x4; none: the control
is left out). A row is shown when its function exists for the car and the place, as
today; the 4x4 lever's row only on a car with a transfer case. A row of a *choice*
function is one row per item of its list; `state` adds the function's present state
in its own words (ON, OFF, the engine's name). Basis: `touch.rs:63-173`,
`touch_view.rs:413-428`, `touch_menu.rs:50-149, 556-577, 626-740`.

### The driving aids, whole: `aids.json`

```json
{
  "format": 1,
  "revision": 1,
  "kind": "aids",
  "name": "Driving aids",
  "settings": {
    "traction": {
      "slip": 0.12,
      "ease": 2,
      "ease_per_slip": 20,
      "ease_limit": 8,
      "give_back": 1.2,
      "floor": 0.1
    }
  }
}
```

The traction aid is the player's, whatever device is in their hands, so its figures are in a
file of their own, of the same form (`AidSettings`, `controls/shaping/traction.rs`): the slip
of the driven wheels above which the throttle's ceiling comes down, how fast it does (a base,
more per slip, a most), how fast it is given back, and the least it leaves. A player's own is
`controls/aids.json`.

## The player's own files

A player who changes nothing has no file and plays the game's. The first change to a
device (a rebound control, a calibration) writes that device's file whole into the
player's folder, with `made_from`; later changes rewrite it. The player's file is then
the one in use, and can be copied to another machine or handed to another player as it
is.

- A player's file is named as the game's it was made from; one made for a wheel the
  game has no file for is named after the device, from `wheel.json`.
- **Reset to profile** in the tab puts the game's file back in use. The player's file
  is moved aside (`g29-mac.json.before-reset-DATE`), never deleted.
- **A row's mark.** The tab compares the player's file with the game's of the same
  name and marks each function that differs.
- **When the game's file changes.** A player's file stays as it is: a new default does
  not reach it by itself. When the game's file has a higher revision than
  `made_from`, the tab says so on that device, lists the functions that differ, and
  offers **Take the game's file** (as Reset to profile) and **Keep mine** (which
  notes the revision as seen, in `made_from`). A player with no file has the new default at once.
- **Giving a control another function has** takes it from the first, in the same file.
- **An unnamed source** (a wheel with no file of the game's, a button the file does
  not list) becomes a control of the player's file, under the input layer's name for
  it ("btn 0x009", its id `btn_0x009`), until the player or a later file names it.

### Today's `controls.json`, read once

Before, the wheel on the Mac as saved on 21 December 2026 (12 functions, each with six
fields; three shown), and the keyboard:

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

The first start with this plan reads it once, device by device:

- **Keyboard.** The saved keys, with the older defaults and entries carried as today
  (`keymap::old_defaults`, `old_keys`), are compared with `keyboard.json`. Equal: no
  file is written. That is this file's case, all 24. Different: `controls/keyboard.json`
  is written whole, the game's file with the saved keys in it.
- **A wheel the game has a file for.** The same comparison, function by function, on
  source and ends. Of this wheel's twelve, eleven equal `g29-mac.json`; reset is saved
  on a source seen only in a trial with another button numbering. So
  `wheels/g29-mac.json` is written whole: the game's file, with one more control

  ```json
  "btn_0x009": { "source": "button:Other(589833)", "name": "btn 0x009" }
  ```

  and `"reset": ["btn_0x009"]`, and `"made_from": { "file": "g29-mac", "revision": 1 }`.
  The tab marks reset as differing; Reset to profile puts it on share.
- **A wheel the game has no file for.** Its file is written whole: `wheel.json` with
  the saved bindings in it, every control under the input layer's name, `invert` and
  the learnt rest kept.
- The read happens when `controls.json` says `"version": 1`. It is first copied to
  `controls-v1.json`, then written back as version 2 without its `keyboard` and
  `devices` sections. Its response curves, wheel settings and force settings stay in
  it and are read as today, before a file's own, until stage 2 moves each into
  its device's `settings`. A player's file that is already there is left as it is.

## Where the words come from

One function, `controls::name(function, seat)`:

1. the seat's device in use: the one of its devices with the latest deliberate input
   (a press, or an axis moved clearly: `wheel::Device::last_input` holds this for
   controllers and wheels today);
2. the file in use for that device, the player's own or the game's: the function's
   controls, each by its `name`; a keyboard key by its cap, as `keymap::bind_text`
   does;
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
tab lists each connected device by its file's name, and says whether the file is the
game's or the player's; a function's row shows its title, the control's name ("L3")
and a mark where the player's file differs from the game's; **Reset to profile** and
the note on a newer file are there. Its list of live inputs shows each control's name
beside its source. A capture binds on the device that answered it, as today. When the
control for `start_run` is set on a wheel whose `accept` is empty, the tab sets
`accept` to it as well and shows it, so a wheel bound by hand answers cards as today.

## Players and devices

What several players with mixed devices need of this shape, agreed with the split
screen survey of 21 December 2026:

- **A device** is a kind, a model (its file, found by ids or name) and an instance:
  the connected device as the input layer hands it over for the session. Two
  controllers of one model share a file and are two instances. The ids are stored at connect.
- **Wheel or controller.** A device is a wheel when its file binds `steer`: the
  game's file for it, or the player's. Otherwise it is a controller. A device that
  fits only `wheel.json`, which binds nothing that drives, is read as a controller,
  and stands back while another controller is there (`wheel::pick_pad`, as today).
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
- **Assignment is a policy over seats**, by layout. The one policy of this plan gives
  every layout of every device to seat one, which is today's game. Split screen adds
  policies, not readers.
- **Scope** decides whose device counts: a player's functions from that seat, shared
  ones from any seat, a card's from the seat it is for.
- **Names take the seat**, so each player reads the control in their own hands.
- **A keyboard** is one device with one file and two layouts in it, each a player's or
  both one player's (the interface note, "Concepts and flow").
- **The touch layer** is one device, owned by one seat.
- **Settings are the device's**, in its file, by model. Today
  the stick's curves and flick steering are one setting for every controller, and the
  wheel's rotation one for every wheel; each moves with its device's stage.

Left to the plans that need them: a wheel's force device found for the seat's wheel by
its ids (wheel plan, stage 2); how players join and leave (split screen plan).

Not known: whether the input layer hands a reconnecting device over as the same
instance; how two wheels of one model are told apart for force feedback, where the
buttons come from one library and the force goes to another.

## The control frame, shaping, and the car's side

Added 22 December 2026. The devices fill one frame of control positions; what turns a
device's raw values into those positions is a small set of shared pieces; and the game
hands the control module what the driven car offers.

**The frame** (one per seat, per step): the positions of the car's own controls and
what was pressed.

| Field | Is | Filled by |
|---|---|---|
| `steer` | the car's steering wheel, −1..1 lock to lock | keys, a stick, a finger, a rim |
| `throttle` `brake` `clutch` `handbrake` | each 0..1 | keys, triggers, touch pedals, pedals |
| `gear` | the lever asked for: none, neutral, 1 to 6, reverse | a separate shifter |
| `steer_from` `pedals_from` | the kind of device that gave them | the seat's merge |
| `pressed` `held` | sets of functions | every device |
| `value` `choice` | a slider's value, an item of a list | touch |
| `device` | the device in use, for the names | the seat's merge |

It is filled in two steps. Reading, once a drawn frame, gives each device's raw
values per function and merges them by the seat's rules; this is what a replay
records, as today (`RawInput`). Shaping, once a physics step, turns the merged values
into the positions, with the car's side in hand.

**Shaping** is the device's, chosen and set in its file's `settings`, and made of
pieces written once (`controls/shaping/`):

| Piece | Does | Today in |
|---|---|---|
| a curve through points, read forwards and backwards | press, release and level curves | the key-feel model |
| a power curve with a maximum | a stick's, a trigger's, a pedal's response | `response.rs` |
| a deadzone and a rest-to-full scale | axes | `wheel.rs`, `input.rs` |
| moving towards a target by a rate or a time constant, capped | key rates, the follow of a tap train, damping | `shaping.rs`, the key-feel model |
| a limit that depends on road speed and slip | the lock a stick or the keys may ask for | `shaping.rs` |

Each device's shaping is a combination of them:

- **Keyboard.** Two kinds, chosen by the file. *Rates*: today's speed-scaled rates
  with the free-wheel return (`InputShaper`'s keyboard path, moved, its figures
  unchanged). *Taps*: the key-feel model (`tools/keyfeel/`, fitted to measured
  tapping), one channel per key: a press and a release curve, a tap train's steady
  level, flick to hold. Its parameters are the object the key-feel page saves, as it
  is, under `"settings": { "feel": { … } }`. The frame gives the model the time of
  each key edge inside a step.
- **Controller.** Deadzone, the power curves, flick steering, the speed and slip
  limit: today's stick path, moved.
- **Wheel.** Rest-to-full, the rotation for full lock, the pedals' curves; the hands
  are the rest.
- **Touch.** The slide's travel and the pedals' curves.

**The car's side.** Each step the game gives the control module what the driven car
offers, and each device takes what it can use:

| Offered | From | Used by |
|---|---|---|
| steering wheel turns lock to lock | the car's descriptor (`wheel_turn`) | keys and stick (the hands' speed), a rim (rotation for full lock) |
| steering wheel diameter | the car's descriptor, a new figure taken from the cabin's drawn wheel | keys and stick: the hands move the rim at a speed, so a large wheel turns slower than a small one |
| road-wheel full lock, wheelbase | the car's parameters | the speed and slip limit |
| speed, front and rear slip, slip rate | the sim, each step | limits, the traction aid, the free-wheel return |
| the steering's force | the sim (`ffb::FfbInput`) | a wheel's force feedback |
| rumble sources: slide, wheelspin, a hit | the sim (`ffb::slide_rumble` and the like) | a wheel's rumble, a controller's motors |
| gears and their pattern, a clutch or none | the car's parameters | a shifter, the clutch pedal |
| the word for its own control | the car's descriptor | touch, the names |

A wheel's force device is found for the seat's wheel and driven through this side,
so the force and the buttons belong to one device.

## Approaches considered

- **A table of functions in code, devices as whole files** (taken). The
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

From the first stage on the code reads bindings from files only, for all four kinds of
device. That makes the first stage the large one; inside it the work goes device by
device, and it merges as one.

1. **Every binding in a file, one reading path.** The function table; the file form
   and its check; `keyboard.json`, `controller.json`, `touch.json`, `wheel.json`,
   `g29-mac.json`, `g29-linux.json`; the player's own files, whole, with today's
   `controls.json` read once; devices read one by one and merged by one seat under the
   rules above; the panel, replay and globe keys, the touch controls and the touch
   menu's rows all through the table. *The player sees:* at the keyboard, a controller
   and the touch layer, the game as it is. A G29 with nothing saved works its buttons
   when plugged in, by the agreed table; on Linux that moves its handbrake from cross
   to square and its camera from options to triangle (by the kernel's button order,
   not pressed). On the name card a G29's cross confirms and circle keeps the name.
   Saved bindings are now files in `controls/` and `wheels/`, and `controls-v1.json`
   is the old file. The sentences of the hints and the help card still carry their
   control names in their own text until stage 3. *Tests:* the table's own (keys
   unique, the 26 keys of today unchanged, words present); each of the game's files
   does, control by control and mode by mode, what the code did; `input.rs`'s,
   `keymap.rs`'s and the touch layer's tests keep every case and every expected value,
   with only the way a case sets up its devices adapted, and that diff is reviewed for
   it; a saved file of today gives the same bindings, the saved wheel of 21 December
   as shown above; no key, button or axis is read by name outside the input layer
   (`keymap.rs`'s modifiers, `ios_pad.rs`, text editing), a search kept as a test.
2. **Shaping in the control module, and the car's side.** The frame's second step:
   the shared pieces in `controls/shaping/`, the keyboard's two kinds with the key-feel
   model as *taps*, the controller's and the wheel's shaping moved there, each
   device's `settings` read from its file (today's saved curves, flick and wheel
   settings arrive there), the car's side handed over each step, the steering wheel's
   diameter in each car's descriptor. *The player sees:* the keyboard's feel chosen
   and tuned in its file, and the page's saved file driving the game; everything else
   as before. *Tests:* the *rates* kind gives today's positions step for step; the
   *taps* kind gives the page's model's positions on its recorded key patterns; the
   self-test's lines unchanged; each car's side equals its descriptor.
   *In already:* the shaping settings of the keyboard, the controller and the wheel's
   handbrake, and the traction aid's, each read from the game's file or the player's own.
3. **Names in the player's hands.** `name(function, seat)`, and through it the hints,
   the whole help card and the tabs; Reset to profile and the note on a newer file.
   *The player sees:* "L3 to start" with the wheel, "d-pad down to start" with a
   controller; rim names in the tab; the status line names the device in use (today a
   connected controller counts as in use); a new help card picture. *Tests:* each
   hint for each device; the help card's sections from each file; one changed
   function leaves the others; a file older than the game's is noticed, taken or
   kept; no control is named in a sentence's own text (the search of stage 1,
   widened).
4. **The controller, rebindable.** Controllers in the Controller tab, with capture
   and their own file when changed. *The player sees:* a controller can be rebound, and its hints and
   help section follow. *Tests:* a rebound button moves its hint and its help row;
   its rumble from the car's side.

### Sizes

Counted on main: what each stage takes over.

| Stage | Takes over | Lines counted |
|---|---|---|
| 1 | `gather_input`'s device reading, `input.rs:95-262` | 168 |
| 1 | the controller's and the wheel's part of the name card, `name_prompt.rs:324-373` | 50 |
| 1 | `PadMenu::read`, `touch_menu.rs:273-293` | 21 |
| 1 | `Action`, its keys, titles, defaults, groups, `keymap.rs:175-426` | 252 |
| 1 | the keyboard's saved form, `keymap.rs:1076-1170` | 95 |
| 1 | `wheel::Func` and the saved wheel form, `wheel.rs:90-190, 288-367, 654-674` | 202 |
| 1 | fixed keys read directly: telemetry 11, globe 6, drawer 3, input 2, snapshot 1 | 23 |
| 1 | `touch::Control`, `Button`, `touch_menu::MenuItem`, their words and rows | 12 + 12 kinds |
| 1 | the setup of the cases in the tests of `input.rs` (756 lines), `keymap.rs` (470), `touch.rs` (872), `touch_menu.rs` (721) | not counted |
| 2 | `shaping.rs` 1,062 lines and `response.rs` 406 with their tests, the key-feel port 432 | 1,900, mostly moved |
| 3 | places that put a control's name into a sentence | 20 places |
| 3 | `help.rs`: 70 rows in 9 sections, 45 of them literal | 70 rows |
| 4 | the Controller tab's rows for a wheel, opened to controllers, `drawer.rs:1408-1685` | 278 |

The files written out above are the data: 80, 98, 60, 19, 62 and 16 lines between their fences.

New code is not counted, because it is not written. Two existing modules do a
comparable job for one device each and give its order: `keymap.rs` 1162 lines of code
and 470 of tests (a list, defaults, saved form, names, conflicts), `wheel.rs` 1072 and
483 (devices, bindings, capture, saved form). Stage 1 carries nearly all the new code
(the table's 68 rows, the file form, reading, merging, the one-time read) and touches
the tests of four modules; the later stages build on it. Each stage's plan counts its
own tasks before it starts, and that count is reported with it.

## Open

- **Which kind the game's keyboard file ships:** today's *rates*, or *taps* with the
  parameters fitted on 22 December 2026. Recommended: *taps* once it has been driven
  in the game; until then *rates*.
- **The hands' speed from the wheel's diameter** changes how fast the keys and the
  stick turn the wheel on every car but the one it is fixed on, so those cars' lines
  of the self-test change. Recommended: fix the rim speed on the roadster (800
  degrees a second on its wheel, today's figure), let the others follow from their
  diameters, and accept their new lines once, with the figures shown.
- Where the key-feel code is first committed, `controls/shaping/` or its trial
  place, is being agreed with the session that wrote it.
- A controller's rumble: which sources, and how strong, is a feel to be tried.
- **What differs per system or mode: inside the file, or a file each.** Drawn here:
  `variants` inside the one file (the browser's two keys, Start on the touch layer),
  so each device has one whole file. The other way is a whole file per case
  (`keyboard-web.json`, 60 lines for two keys' difference), kept in step by a test.
  Recommended: `variants`.
- **A newer game's file against a player's own.** Drawn here: the tab says so, lists
  what differs and offers to take it or keep one's own. The other way is to say
  nothing and leave Reset to profile. Recommended: say so.
- Share and options on the Mac: pressed once with `--pad-debug` before stage 1 ships
  `g29-mac.json` (two of thirteen button defaults rest on them). The same for every
  source of `g29-linux.json` beyond those the code has today.
- Whether the hint at the keyboard keeps naming a connected controller too ("Y /
  d-pad down to start", as today) or only the device in use ("Y to start").
  Recommended: the device in use.

## The branch `wheel-rim-names`

Commit 2c0d5d3 stays as the build to try the wheel's buttons with. Stage 1 takes from
it the rim's names and the agreed table, as the file above, and its words for the
manual; its code is not merged.
