# Steering wheels and force feedback on Windows, Linux and macOS

A plan, 19 December 2026. Stage 1 is built (branch wheel-ffb-stage1); the later stages are not.

## Decisions

- The wheel behaves the same on all three systems: the force is computed once, in
  shared code, and each system's device layer only carries it.
- Any wheel is supported generically, through the system's force-feedback interface
  where one exists. What is particular to a wheel is data: a JSON profile, added as
  wheels are discovered and tried, shareable between players.
- A wheel read without force feedback (steering, pedals, gears from its profile) is a
  stage of its own, released before the force for that wheel.
- The browser build keeps what it has; wheels and force feedback are for the three
  desktop systems.

## What exists (read from the code, main 9f8602c)

- **Reading the wheel** (`wheel.rs`): every axis and button arrives as a raw controller
  event (bevy's gamepad layer, gilrs underneath). Each function (steering, throttle,
  brake, clutch, shift up and down, handbrake and six more) is bound by hand in the
  drawer's Controller tab, with rest and full positions, invert and deadzone, saved per
  device name in `controls.json`. On Linux a G29 starts with a built-in guess. Steering
  is 1:1, scaled by two settings (wheel range 900 deg, rotation for full lock 612 deg);
  the lock is a setting, the same for every car. Gears are sequential (two buttons);
  an H-pattern shifter and a combined pedal axis have no handling of their own.
- **The force** (`ffb.rs`, `sim.rs`): the physics sums the tie-rod forces along the rack
  at each of its 1,000 steps a second and multiplies by the rack travel per radian of
  steering wheel: a **steering-column torque** in Nm (`Telemetry::rack_torque`; rigid
  column, no assistance, no column friction). `sim.rs` low-passes it at 35 Hz (one
  pole). Once per drawn frame `ffb.rs` turns it into a motor fraction: torque x gain /
  2.1 Nm (the G29's peak torque, basis not stated in the code), a soft limit above 0.6,
  a damping term, strength, a hard cap at 0.85. A writer thread sends it at 500 Hz with
  a slew limit of 12 full scales a second and a watchdog. Three parts are aids, not
  physics: a centring spring with friction below 3 m/s (the tyre gives no usable torque
  at standstill), the minimum-force setting, and the slide rumble.
- **The device**: raw HID output reports in the classic protocol of the G29 family
  (G29, G27, G25 and two relatives), through `hidapi` (already a dependency). It sets
  constant force, autocentre and rotation range. `--ffb-test` plays a left and right
  pulse from the command line.

| Platform | Today | Target | How checked |
|---|---|---|---|
| macOS | Axes and force work with the G29 (the owner's wheel; the only wheel and system tried). | G29 family by raw HID; other wheels by profile, force for USB force-feedback-class wheels (stage 5). | Owner, G29. The notarised app opening the wheel is confirmed by the owner once. |
| Linux | Compiles; raw HID beside the kernel's own wheel driver, after installing a udev rule. The owner has driven it with the G29 and recalls it working; to be confirmed again in stage 1. | The kernel's force-feedback event interface for every wheel it drives; no udev rule where the system already grants controllers to the seat's user. | Fake device in tests; owner with the G29 on the Linux PC. |
| Windows | The game runs: players have tried releases on Windows, and the Windows build runs on Linux under Proton. A steering wheel has been driven there: steering and pedals worked, the force possibly not (the owner's recollection). | The system's force-feedback interface (DirectInput) for every wheel with a driver. | Fake device in tests; a person with Windows and a wheel. |
| Browser | Wheel axes if the browser lists the wheel as a gamepad; no force (the gamepad interface offers rumble effects only). | Unchanged. | - |
| iPad | Touch and controllers; no wheel. | Unchanged. | - |

## Approaches considered

1. **Raw HID, one protocol per maker, on all three systems.** Already there for one
   family; identical bytes everywhere. Each further maker is new protocol code.
2. **Each system's own interface behind one trait in the game** (chosen). Linux: the
   event interface (constant force, autocentre, gain; rotation range through the
   driver's attribute). Windows: DirectInput constant force. macOS: the system's
   force-feedback framework needs a maker's driver plug-in, and none is assumed, so
   the Mac keeps raw HID. No new dependency: `libc` and `windows` are in the lock file
   (to confirm at the stage which features must be enabled).
3. **A library that covers all three** (SDL's haptic part: zlib licence, actively
   kept). It would bring a second input system beside bevy's and a C build into every
   package for one small interface. gilrs's own force feedback is rumble only.

Chosen: 2, with the existing raw HID code kept as one backend of the trait. It is the
only route on the Mac, and it is the same code on all three systems for the G29, which
gives the owner one wheel to compare the three with.

## The force, from the physics

- Motor fraction = column torque x strength / the wheel's peak torque (from its
  profile, with its basis). Strength 1.0 is the car's true torque up to the wheel's
  capacity; the drawer shows the scale in plain words ("1 Nm at the car = 3.6 % of the motor; soft limit from 8 Nm, limit 50 %").
- Clipping is shown: a meter in the Controller tab and a mark in the telemetry panel
  with the share of the last seconds spent at the limit.
- A force limit per wheel is the soft limit's ceiling (the old strength's second role),
  so old settings give the same force at every torque (old strengths of 0.05 and above).
- The soft limit, damping, minimum force, slew limit and the 35 Hz filter stay, each
  named in the drawer and the manual as what it is. Slide rumble and the standstill
  centring are listed as aids with their own switches.
- Standstill: a parking torque from the contact patch turning on the ground is to be
  derived in `m7-physics` as a telemetry output (steering is position-driven, so the
  cars' traces stay as they are). Until then the centring aid stands in, labelled.
- Rate and latency: physics 1 kHz, filter 4.5 ms, one drawn frame (up to 17 ms at 60
  frames a second), writer 2 ms, USB about 1-2 ms (assumed). Budget: 25 ms worst case,
  measured from the recorded trace. Feeding the writer every physics step needs the
  physics on its own clock; left open until a direct-drive wheel is at hand.

## Architecture changes

- `m7-app/src/ffb.rs` becomes a module group: `ffb/feel.rs` (torque to fraction,
  settings, clip meter; pure, shared by all systems), `ffb/device.rs` (trait
  `FfbDevice`: capabilities, `set_force`, `set_range`, `set_autocentre`, `stop`),
  `ffb/writer.rs` (the thread, watchdog, slew), and backends `classic_hid.rs` (today's
  code), `evdev.rs` (Linux), `dinput.rs` (Windows), `fake.rs` (records what it is sent).
- `m7-app/src/wheel_profiles.rs` and `assets/wheels/*.json`: per device id, its name,
  rotation, peak torque with basis, force backend, and per system the axes and buttons
  for steering, pedals (split or combined, with or without clutch), paddles, H-pattern
  gears and handbrake. A player's own profiles live in their folder beside
  `controls.json` and win; the Controller tab gets **Save as profile**, which writes
  the file to share. A profile only pre-fills the bindings; hand-binding stays.
- `wheel.rs`: bindings start from the profile (replacing the Linux built-in guess); new
  functions for H-pattern gears and neutral; rotation for full lock taken from the
  driven car's steering-wheel turns (each car's descriptor has them), with the setting
  kept as an override.
- `cli.rs`: `--ffb-trace FILE` replays a recorded torque trace through the feel stage
  into the fake or the real device and prints what was commanded.
- `m7-physics`: the parking torque output, in its own stage with its own reviewer.
- Docs with each stage: manual (wheel chapter, known limits), help card when a key
  moves, `developing.md` (options), `architecture.md` (the module group, the profile
  path), README (Linux rule), CHANGELOG.

## Stages (each merges and can be released alone)

1. **One feel, three systems, G29.** The trait, the feel stage with the derived scale
   and the clip meter, the fake device, the trace replay; today's raw HID as the first
   backend. Checked: tests against a recorded trace; the owner drives the same lap on
   Mac, Linux and Windows and compares.
2. **Profiles, axes only.** The JSON profiles, Save as profile, H-pattern gears,
   combined pedals, lock from the car. Any wheel the system lists is driven without
   force.
3. **Linux event interface.** Every wheel the kernel drives; the udev rule shrinks or
   goes. Checked by the owner with the G29; other wheels by testers.
4. **Windows DirectInput.** Every wheel with a driver. Checked by a player with Windows and a wheel, and under Proton on
   Linux, where the same interface is provided by the compatibility layer.
5. **USB force-feedback-class wheels on the Mac**, when someone has one to try.
6. **Parking torque** from the physics; the centring aid retires.

## Checked without hardware, and what needs a person

Without a wheel: the feel stage against a recorded torque trace (same trace, same
command sequence on every system, bit for bit), the fake device in the writer's tests
(watchdog, slew, stop on exit), profiles parsed and applied, each backend's encoding
against its interface's documented layout. With a wheel only: direction, strength,
centre feel, range, latency by hand, and that the system lets the game open the
device. The owner covers the G29 on all three systems; every other wheel, and Windows
on other machines, needs testers, and the manual says which wheels have been tried.

## Open

- Measured on 20 December 2026 with the released 0.3.0 and a G29 on Linux (kernel 7.0,
  the kernel's own driver attached), the rim's angle read back from the event device:
  - Linux, AppImage: every report is written and the free rim turns both ways. It first
    moves 8 to 33 ms after the report; 20 % for 0.3 s turns it 6 degrees, 20 % for 1 s
    32 to 44 degrees, 40 % reaches 60 degrees in 0.23 s. The test's pulse (20 %, 0.3 s)
    is too short to feel with hands on the rim: the test now pulls for 1 s each way.
  - Windows build under Proton (GE-Proton 10-34, started without Steam): with Proton's
    defaults the wheel is a device Proton makes up, every write is refused ("Invalid
    parameter") and the rim stays still. With `PROTON_ENABLE_HIDRAW=1` the writes go
    through and the rim turns. The DirectInput backend (stage 4) is the one that needs
    no switch under Proton, so it serves Proton as well as Windows.
  - Started from Steam, whose controller layer comes first, with
    `PROTON_ENABLE_HIDRAW=1 %command%` as the launch options: the force was felt at
    the rim (by hand, not measured).
- On Windows 10 itself (20 December 2026, released 0.3.0, the maker's software installed
  but not running): the G29, its switch on PS3, shows as `046d:c294`, the compatibility
  mode in which it stands for an older wheel, and the game stops at "no supported
  Logitech wheel" without a write. With the maker's software installed and running the
  wheel changes to its own mode (`c24f`) without a replug, the game opens its joystick
  collection and every report is written (17 bytes each) and the rim pulls left, then
  right (seen at the wheel, not measured). In the game the wheel is recognised, and the brake pedal reads
  inverted: a case for the profiles' axis directions (stage 2). For the Windows stage: either the game asks the wheel to
  change mode itself, as the Linux kernel's driver does, or it takes the wheel through
  DirectInput in whatever mode it is in; until then the manual says the maker's software
  must be running. A wheel seen but not supported is worth a line on the Controller tab.
- The G29's 2.1 Nm: no basis found; replaced by the maker's stated 2.3 Nm (stage 1).
- Which features of the `windows` crate DirectInput needs, and the MinGW cross-build.
- The Mac's own force-feedback framework for class-compliant wheels (stage 5).
- How shared profiles reach the project (a pull request or an attached file).
- Where the Linux and Windows backends live in the end. `evdev.rs` and `dinput.rs`
  (stages 3 and 4) take only the trait's types and name nothing of the game, so that
  once each has driven a real wheel they can become a crate of their own or a proposal
  to the input library the game's engine uses, which today offers rumble only.
