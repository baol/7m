# Multiplayer: ghosts, then local split screen

A plan, 21 December 2026, brought up to date on 23 December. Built: stage 1 (the ghost),
stage 2 (the simulation's list of cars) and most of stage 4 (camera, HUD, minimap and the
drawn car per view or per car).

Several drivers in one world. First, the driver races the ghost of their own best run.
Then two to four players share one screen, each with their own device, car, view, HUD
and sound, and their cars touch. Online play comes after this plan and is prepared by it
(last section). Each stage merges and can ship alone.

## Decisions

- **Local first.** Split screen on one machine is this plan; online is a later plan.
- **Ghost first.** The first stage is a ghost of the driver's best run: useful alone,
  single player, and it builds the "another car drawn" half of the work.
- **Any number of players, by the machine.** Players are a list, never a pair.
- **Split screen may run at 30 frames a second on older machines, at first.** One player
  keeps the 60 floor everywhere. Two players hold 30 on `low` on the reference low end (a
  two-core office PC with integrated graphics) and 60 where the machine has the room;
  three and four are offered where the machine holds 30. Two players at 60 on the
  reference low end wait for a cheaper physics step, a plan of its own.
- **Cars on one screen touch.** Both cars are simulated by the same machine in the same
  ticks, so their contact is computed exactly, as a car's contact with the world is.
- **One player changes nothing.** Every refactoring stage leaves the game as it is for
  one player: the self-test prints the same lines for every car, the roadster's
  regression trace is untouched (`m7-physics` does not change in this plan).
- **Online, when it comes, is public competition**: a leaderboard that can be trusted.
  Nothing in this plan builds it; the section at the end says what it will need.

## What the plan started from (main 549328b)

Everything followed "the car". By part, with the counts that sized the work; the simulation,
camera, HUD, minimap and car-drawing rows are since done (see "Stages"):

| Part | Where | Today |
|---|---|---|
| Simulation | `sim.rs` `Sim` | one `car` plus 17 fields of that car (shaper, controls, pending shifts, contact state, force-feedback filters, resets, kept parts, fault, log, start) mixed with the world's (layout, terrain, scene, cones, ticks). `.car` is read about 300 times in 31 game files and 340 times in tests and tools. |
| Contact | `contact.rs` `resolve` | a car's five pieces (body, four wheel corners) against static obstacles, with crush per face and guard-rail deflection. No car against car. |
| Input | `input.rs` `gather_input` | keyboard, pad, touch and wheel merged into one `RawInput` for the one car; the pad is "the most recently used one not bound as a wheel"; wheel bindings are keyed by device name and combined over every connected device; the app's toggles live in the same system. |
| Force feedback | `ffb/` `FfbRes` | one writer to the first supported wheel found over HID, not linked to that wheel's controller entry. |
| Camera, view | `camera.rs` `CamState`, `MainCamera`, `SceneView` | one camera state, one 3D camera drawing into one image under one HUD camera; the main camera is looked up in about 25 places in 8 files. |
| Shadows | `world.rs`, `quality.rs` | cascades for the one road-view camera. |
| HUD, minimap | `hud.rs`, `instruments.rs`, `run_hud.rs`, `start_arrow.rs`, `minimap.rs` | one HUD tree, one minimap image and camera. |
| Car drawing, effects, sound | `car_view.rs`, `effects.rs`, `audio.rs` | one car's entities, skids and smoke, three synthesised sound sources. |
| Streaming, origin | `stream.rs` `Streamer`, `origin.rs` | chunks loaded round one point and its lead; the far field built from one centre; the render origin follows the one car. |
| Rewind | `rewind.rs`, `telemetry.rs` `Rewind` | one buffer of one car's poses (about 620 bytes a frame at 60 Hz, five minutes). |
| Timed runs | `course_run.rs` `Runs`, `name_prompt.rs`, `run_hud.rs`, `courses::Bests`, `road_records.rs` | one run, one "Who's driving?", one card queue; best times per place and car, and the coast road's records, with the driver's name. |
| Drawer, notes, control channel | `drawer.rs`, `notes.rs`, `snapshot.rs`, `control.rs`, `m7-mcp` | edit and report "the car" (14 control requests, 12 MCP tools). |

Cost of a car (`design.md`): a physics tick of the hatchback 4x4 costs 91-108 µs on the
development machine (the lot and the loop's stations), about 1.7 ms of every 60 Hz frame. On the owner's
Intel i3-7100 with HD 630 graphics (the reference low end's class) a tick costs about
0.55 ms, five times the development machine's (measured with a discrete card, where the
processor is the limit): about 9 ms of physics per car in every 60 Hz frame. On the coast
road at `low` the main thread took 9.69 ms at 95.7 fps, 5.02 ms of it physics.

## Approaches considered

1. **Refactor first, then split screen.** Seven invisible refactors, then the feature.
   Each merges alone, but nothing new is seen for 5 000-9 000 lines.
2. **Ghost first, then the refactors, then split screen by place** (chosen). Every stage
   can be released, the first one is driven, and nothing it lays is redone: a ghost and
   a second player's car are drawn by the same code, and so will an online player's be.
3. **A thin slice**: two players on the lot behind a flag at once, widened later. Seen
   soonest, but it starts as a side path that is redone.

## The shape

### Players

A `Player` is a seat: a number (1 is today's driver), a name (asked by "Who's
driving?"), the devices it owns, its car (an index into the simulation's list), its view
and its own run in a timed place. Player 1 always exists. With one player everything
belongs to player 1 and the game is today's.

- **Joining**: a device not owned by a player presses its join control (Start on a pad,
  the join key of a free keyboard seat, the Options button on a wheel). A car of the
  player's last choice appears beside player 1's (on the lot: the next free start spot;
  in a scene: the place's own start, offset sideways), the screen splits, and
  "Who's driving?" asks the new player's name.
- **Leaving**: from the touch menu or the drawer, or by holding the join control for two
  seconds. The car is removed and the screen joins up again.
- **Shared things** stay shared and any player's device works them: pause, help, quit,
  scene change, notes, the drawer's opening. Pause stops every car; a scene change takes
  every car with it, each to its place's start.

### Devices

This rests on the controls plan ("controls from data", being written and built in its
own sessions: one list of functions in code, one data file per device, the player's
overrides on top), whose first stage carries the eight points below. Stage 3 here starts
once that stage is merged, and adds the players on top:

1. A device instance has an identity: its model key (for its data file) and an instance
   id for the session, so two identical pads or wheels differ. A wheel's controller entry
   and its HID handle are one device.
2. A device is read alone (`read(device) -> function values`); a merge combines a set of
   devices. One player: the merge over every device, as today.
3. A player owns a set of devices (a wheel and separate pedals are one player's).
   Assigning them is a policy on top of reading; "everything to player 1, the most
   recent pad" is the single-player policy.
4. Every function has a scope: per player (driving, shifts, reset, camera, the car's own
   control, start and restart a run, minimap) or shared (pause, help, quit, scene, notes,
   drawer).
5. A keyboard can carry more than one seat: its file names layouts (the arrows with keys
   round them; W A S D with keys round them). One player: both layouts drive, as today.
6. Settings and overrides belong to a device model (response curves, deadzone, flick
   steering, force-feedback settings), so a player's own layer can sit on top later.
7. Hints and the help card name a function on that player's device; "the device in use"
   is per player; the drawer's capture targets one device instance.
8. Touch is one layer on one screen and belongs to one player.

Force feedback: one writer per wheel, fed from its player's car.

### The simulation

`Sim` holds the world (layout, terrain, scene, cones, hint cones, ticks, the accumulator)
and a list of cars. A car's part holds what is its own: the `Car`, its kind, the shaper,
controls, pending shifts, contact state, force-feedback filters, resets, kept parts,
fault, log, chosen start. The guard rails' deflection (`ContactState::rails`, today
beside the car's crush) moves to the world's part: a rail bent by one car is bent for
every car. A tick steps every car with its own input; cones step against
every car. With one car the tick does the same operations in the same order as today.

**Car-to-car contact.** A new contact kind in `contact.rs`, beside piece-against-obstacle:
each car's five pieces against the other car's, using the same outlines (the cars'
`CarDef` shapes), the same crush per face with its force bound (`face_force_bound`) on
both sides, and equal and opposite forces at the contact point. Two crushing faces in
contact act as two springs in series, each with its own bound; no figure is chosen for
car against car alone. Checked by tests: momentum conserved in a collision of two cars
on flat ground, energy never rising, a car pushed by another at a walking pace moves as
the masses say, the self-test lines of every car unchanged.

**Physics on more than one core.** A car's physics takes about half of one core of the
reference low end (0.55 ms a tick, a thousand ticks a second), whatever the frame rate;
two cars take a whole core, so on one thread they fit no frame rate there. At 30 frames
a second a frame holds 33 ticks: about 18 ms of physics per car, beside two views' drawing
on the main thread. So, natively, every car steps on its own thread:

- cars far apart (bounding spheres more than a few metres apart, the gap that a tick's
  motion cannot close) step their frame's ticks alone, joined before the views read them;
- cars near each other step on their own threads too, meeting at every tick: their
  contact is computed from both cars' state at the tick's start, then each thread steps
  its car. A car's results are the same on one thread or several, so the self-test and
  the regression trace do not see the threads.

What a meeting at every tick costs on a two-core processor is measured in stage 5, on the
reference low end; a miss of 30 there is reported as a miss. The order a view sees stays
the simple one: physics done, then views. The web build has one thread and steps every
car on it; two players there are offered only where the frame holds 30.

**Frame pacing.** With two or more views, a machine that does not hold 60 is paced at an
even 30 rather than an uneven rate between (my call: an even rate drives better). The
simulation's 1 kHz clock does not change; only the views are drawn less often.

### Views

A view is a camera entity with its player: its camera state (today's `CamState` becomes
a component on it), its image and viewport, its shadows, its HUD root, its minimap. The
window is split by the number of views:

```
 one player         two players          three or four
+-------------+    +-------------+      +------+------+
|             |    |      1      |      |  1   |  2   |
|      1      |    +-------------+      +------+------+
|             |    |      2      |      |  3   | (4)  |
+-------------+    +-------------+      +------+------+
```

Two players are split top and bottom, so each keeps a wide view of the road. With three,
the fourth quarter shows the shared map of every car.

- **HUD**: each view draws its player's HUD in its own viewport; text and gauges are
  sized for the view, and every element is checked legible at a half-height view at
  1280x720. The run cards and "Who's driving?" open in the view of the player they
  belong to.
- **Minimap**: per view, with every car's dot (the player's own drawn larger).
- **Shadows**: on `low` there are none. On `medium` and `high` each 3D view has its own
  cascades; with three or four views the quality governor (`quality.rs`) may lower their
  reach or count first, before anything else.
- **Sound**: each car has its three sources (engine, tyres, ground). A player's own car
  is heard at full level in its own half (left and right for the two halves of a
  top-and-bottom split as well as for quarters), the other cars by their distance from
  that player's car.
- **Render origin**: one for every view, kept between the cars. At the scenes' 15 km
  reach f32 still resolves about a millimetre; the stage that streams round several cars
  measures whether that shows as jitter and, if it does, moves the views' cameras into
  their own origin-relative frame.
- **Rewind**: a buffer per car; the replay redraws every car and the panel plots the
  player whose view was clicked.
- **Drawer**: opened by a player's device, it edits that player's car and says whose it
  is in its header. One drawer is open at a time.
- **Notes and screenshots**: record the view clicked in (its player's car, its camera).
- **Control channel and MCP**: requests take an optional player number, player 1 when
  it is left out.

### Streaming

The road scenes and the lot are covered. In the world scene (one area open at a time,
the simulation holding while the ground round the car is read) every player is in the
same area, a hold holds every car (the simulation has one clock), and a jump on the
globe takes every car to the new place, each offset sideways from the first.

The streamer loads chunks round every car (each with its lead); the loaded set is the
union. The far field keeps one centre (the origin) and cuts out the holes of every
loaded chunk. Two cars far apart load twice the chunks: on `low` the load reach per car
shrinks so the triangle budget (`bench::BUDGET_TRIS_TARGET`) holds for the two views
together; the bench gains a split-screen run (`--bench ... --players 2`) to measure it.

### Timed runs together

Each player has their own run in a timed place: their own start box, clock, penalties,
cards and best times under their own name, as today. Two cars in one place each run the
course; their cones are the place's cones (a cone knocked by one is knocked for both).
A **race** is the same run for every player in the place, released together: the cars
line up one behind the other on the way into the start box (the first in it), the start
light releases them all, and each player's clock starts as their own car leaves the box
or crosses the line, as a single run's does, so the course data and the table's rules do
not change. A player's board shows the gap to the others, and the finish card lists the
players by their times. Each player's best time is kept as a
single player's would be.

### Ghosts

A ghost is a car drawn from a recorded run: see-through, no contact, no sound, no
shadow, its body and wheels as the car's own (`car_view`'s driven body), at the time of
the run the clock shows.

- **Whose best.** Best times are kept per place and car today (`courses::Bests`, the
  driver's name stored with the best); the ghost is that best's, whoever drove it. Best
  times per driver come with the local leaderboard of the challenges-as-data plan, and
  ghosts are then kept per entry of it.
- **Recorded** while the clock of a timed run goes (the lot's challenges and the coast
  road's runs), 30 times a second: the body's place and turn in the world, each wheel's
  centre, axle and whole rolled angle in the body's frame (a turn alone would roll a fast
  wheel backwards between two frames), and the steering. About 1 KB a second in the file.
  Kept when it is the first or faster than the one there is for that place and car (on the
  coast road also for the set-up its records go by), in `ghosts/` beside
  `best_times.json`; the browser keeps the last one only, so its storage stays free for
  the best times.
- **Shown** while the clock runs, from each lap's start: by default the car's own best; the
  drawer's Records tab chooses none, own best, or the place's best across the cars. It
  goes by driving time, and fades out where it comes within 6 m of the driver's car.
- **Format**: versioned, with the car's kind, paint and tyre, and kept under the course's
  version (the lot's: a fingerprint of its steps; the coast road's: its challenge
  file's), so a ghost recorded on another machine is drawn the same (poses, not physics)
  and a changed course starts without one. The challenges-as-data plan's local leaderboard
  can point at a run's ghost.
- **Not recorded**: the suspension links, and the city car's roof, which stands as the
  option did when the ghost was drawn.

## Stages

Each stage merges and ships alone. Ranges are lines added or changed, tests and docs
included, estimated from the counts above and the size of what each stage touches; read
the upper ends as likely.

| # | Stage | Delivers | Rests on | Size |
|---|---|---|---|---|
| 1 (built) | Ghost of your best run | the ghost recorded, kept and drawn on the lot's challenges and the coast road; the drawer's choice; the drawn car decoupled from the simulation's car (`car_view` draws any car from poses) | — | 1 000-1 800 |
| 2 (built) | The simulation holds a list of cars | `Sim`'s car part split from the world; every reader takes the car by index; one car behaves as today | — | 1 200-2 200 |
| 3 | Input per player | reading per device, merge per player, the app's toggles in a system of their own, force feedback per wheel | 2; the controls plan's stage 1 with the eight points above | 400-800 |
| 4 (open: sound, skids and rewind per car; the drawer, notes, control channel and MCP taking a player) | Views per player | camera state per view, an image and viewport per view, a HUD root and a minimap per view, sound, skids and rewind per car, the drawer, notes, control channel and MCP taking a player; one view is today's | 2 | 1 800-3 400 |
| 5 | Split screen on the lot | joining and leaving, the screen split for 2-4, car-to-car contact, physics on several cores natively, pacing at 30 where 60 is not held, the bench's split-screen run, the frame rate measured on the reference low end (30 with two players) | 3, 4 | 1 500-2 800 |
| 6 | Split screen in the scenes | streaming round several cars, the shrunk reach on `low`, the origin between the cars (jitter measured) | 5 | 300-700 |
| 7 | Timed runs together | a run per player, their prompts and cards in their own views, the race start and the gap boards | 5 | 900-1 600 |

All seven: 7 100-13 300. Stages 2 to 4 change nothing a player sees; 1, 5, 6 and 7 each
bring something to drive. Every stage ends with its own targeted checks; the full list
runs once per stage, since each stage is its own pull request.

Docs with each stage: `docs/manual.md` (ghosts; joining, leaving, what is shared;
races), the help card for the join control, `docs/developing.md` for `--players` and
the control channel's player number, `docs/architecture.md` for the simulation's car
list, the views and the player seat, README pictures of a ghost and of a split screen.

## Left to the builder

- The bounding-sphere gap and the thread pool used for physics on several cores.
- The HUD's sizes in a half or quarter view, within the legibility check above.
- How a car's sound is panned in a split, within the rule above.

## Online, after this plan

Decided: online is public competition, with a leaderboard that can be trusted. What
this plan prepares for it: players as seats, remote cars drawn as ghosts are, input per
player, views per player.

Still open, for that plan:

- **Same result on every machine.** Today the roadster's trace gives different floats on
  a Mac and on Linux, so a run cannot be re-checked on a server unless the physics gives
  the same result everywhere. The force feedback already does this with pinned maths
  (`libm`); doing it for `m7-physics` would change the roadster's trace once.
- **Where it runs and what it costs**: a relay works from the browser and behind any home
  router; checking runs needs a server that re-runs them (a 3-minute run is about
  18 seconds of one core at today's tick cost).
- **Contact between online cars**, which can only be approximate across the network.
