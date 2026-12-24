# One ground: what the trial found, and what comes to main

24 December 2026.

**The trial.** The game makes the ground more than once: the physics works out a height by formula, the
picture samples and joins its own mesh, and kerbs, railway bed and earth behind walls are a third form. A
research branch, `one-world-trial`, tried one form instead: the scene becomes one set of triangles, built once
for each 256 m square, that the tyres ride, the body hits and the picture draws. It deleted the old forms
first and built the new one in their place. It is research and does not merge.

**In short**

- One set of triangles for wheels, body and picture works, and reading it is fast enough. Drawing it needs
  less detail far away, and building it belongs in the bake.
- What it needs is a rule for who gives way where two surfaces meet. That rule is found and measured, but for
  three cases still to be built. Its place is the bake: the scene stores the finished ground and the game
  reads it.
- How a car is pushed out of a solid is not solved. Guard rails as solids stay research.
- The port makes the ground one. It does not make the game much smaller: the trial's large saving is mostly
  features it does not have (section 5).
- Five steps bring it to main (section 3). The first needs nothing and can start today.

**Words.** *Coast* is the scene Tusa to Cefalù, *Busa* the one at Lake Garda. A *brick* is one square of a
baked scene. A *train* is a branch that collects finished work for main. Commits are named by their first
eight letters; those of section 1 are on `one-world-trial`, at bd2b3787 (37 commits on main 6e4a144e). The
branch is not published, nor are the other branches and trains named here, so their commits open only where
those branches are kept. An earlier, condensed form that was never compiled is on `one-world-draft`
(825ecacf). This note therefore carries every rule and figure worth keeping: section 6 has the rules in full,
section 7 the way each figure was measured.

*Finished ground* is the plan in which the bake stores the shaped ground and the game reads it; its design,
`docs/superpowers/specs/2026-12-23-finished-ground-design.md`, comes with train 9. Its *stage 1a* bakes chosen
bricks and places things last; *1b* stores the finished ground. `low` is the game's lowest picture quality.
The *Scrub Loop* and the *Test Yard* are the timed courses beside the parking lot. *s* is the distance along a
road in metres.

**How sure.** *Proven*: held by a test, or counted over both whole scenes. *Shown once*: one measurement, one
place or one simulation. *Guess*: from reading.

## 1. Findings

### What holds

| | Rule | Evidence | Sure |
|---|---|---|---|
| 1 | **One set of triangles serves wheels, body and picture.** Each triangle carries its surface and whether it is solid | 8cb7b11c, 0e0ede8c. A height reading takes 28 ns on a road and 11 ns on open ground (at befaf2cd; main reads in 20 to 40 ns). The self-test prints main's lines and the roadster's trace is unchanged (at 8a7036d6); both run on ground of their own, so they show that nothing else broke | proven for open ground, roads and junctions in the two road scenes, by wheel and picture; guard rails there too, but their contact is worse than main's. End barriers, bridges, tunnels, far ground, the lot and the world scene kept other forms |
| 2 | **Who gives way is one order of ranks:** open ground, bank, minor road, railway bed, road, junction. The higher cuts the lower | 8cb7b11c, 0a39343d. A road wins over another road's bank, which main has the other way round: at Busa 573 points of one road stand over 30 cm too high by it, on the coast 556 points of two roads lie too low | proven, by counts along every lane |
| 3 | **The surface that is cut takes the height of the one that cuts it,** along the cut | 7b5756b5. Cut edges open by 2 cm or more fell from 226,235 m to 12.7 m at Busa and from 286,573 m to 53.9 m on the coast (at bd2b3787). The open edges were the trial's own, left when main's skirts were deleted; main was not counted. Not in these figures: edges between two surfaces of one rank, about 15,000 m and 18,000 m at befaf2cd. Places with a wall of 10 cm or more in a carriageway rose from 16 to 20 at Busa and from 43 to 45 on the coast | proven; the aim was 0 m |
| 4 | **A border between two squares follows the same rule as the inside,** worked out once from the scene | 2e1b058c, 9b4ac444. Both sides hold the same points to the bit, near beside far too; far ground builds no near square. 11 upright triangles were left on borders with the far ground | proven, by tests |
| 5 | **Where a road runs on into a tunnel or onto a bridge, it has no edge there,** and gives no height | 7b5756b5, 126bd43d. Tunnel and bridge ends with ground inside: 3 left of the 34 found among 100 | proven; 3 left |
| 6 | **Small parts are measured from their own corner,** and a cut part's fan starts at the middle of its outline | 63ae41f4: 610 m of missing ground at Busa and 51 m on the coast, both 0 after it. befaf2cd: a corner no longer moves by 32 mm when the same road is built far from the frame's centre | proven, by tests that fail without it |
| 7 | **What has moved is a list beside the ground, which never changes** | e675b927. A reading beside a guard rail went from 1,816 to 134 ns (the aim was 60), and the physics standing there from 792 to 14,101 steps a second. 800,000 readings equal the build before to the bit | proven |
| 8 | **A bending face is made from its line alone,** so a push builds nothing and a square built later is right | e675b927. A push of up to 1 m renews the list in 0.027 ms on average, 0.079 at longest; a point pushed 3 m is still felt and met | proven, by tests |
| 9 | **Rules and sounds need a material and a point, not the lot's own ground type** | e48382fa: 169 test recordings the same byte for byte. 66896503: the reset key's safe spots and the line a car is on ask any ground | proven for sound; the safe spots on small test grounds only |
| 10 | **Two readings of a crash can differ by micrometres and still give another crash** | e675b927: one rail hit went from 37.8 to 44.1 kN because one face came from the next square, a few micrometres apart; the same hit gives 28 to 44 kN by where the rail stands, before and after | proven. Crash figures are compared as ranges |

**Against main, along the lanes.** The height a wheel meets was compared with the height of the road's centre
line in the scene file, on five lines along every road not marked closed, at every section, about a metre
apart. The road's crossfall is not taken out, so some outer points on banked bends count as off in every
column. There are 215,775 points at Busa and 299,650 on the coast. The trial's figures count end barriers, which
main's do not (135 and 55 points).

| Points more than 30 cm off | Busa: main | main, bank rule | trial | Coast: main | main, bank rule | trial |
|---|---|---|---|---|---|---|
| above the road | 787 | 214 | 361 | 686 | 685 | 511 |
| below the road | 267 | 268 | 269 | 1,360 | 805 | 777 |

At Busa the bank rule (row 2) alone brings main level with the trial. On the coast it does so below the road;
above it the trial has 456 points without its end barriers, against main's 685. Nearly all of that difference
is one stretch of the coast road, s 11,690 to 12,104, on its left side, up to 0.9 m. Its cause is not known.

### Written, not built

| Rule | Basis | Sure |
|---|---|---|
| A junction's height fades over 6 m into the road it lies on, and into nothing else | simulated with the scene files: 74 points put right at Busa, 9 on the coast, none made wrong. Main has no such fault; this repairs the trial's cut only | shown once |
| A bridge deck's underside ranks under the roads | worked out from distances at one place on the coast (0.37 m low). Main has no such fault | guess |
| Two roads of one rank over the same ground: the road's type decides, the same type blends by the distance to each centre line | the trial has no rule. Counted at 2e1b058c: 118 faces on the coast's carriageways moved by over 5 cm, at most 0.86 m | guess |
| A car goes out of a solid the way it came in | five causes shown by switching each off; with all five off, 14 rail and crash tests pass, on flat ground and for rails only | guess: the rule itself has not run |

### What did not hold

| Tried | Why it went |
|---|---|
| Trees and houses in the triangles and also drawn from their records | placed twice, by two readings of the height: trees hung in the air over trunks that could be hit unseen. Deleted in 3a16918a and ef6b82e1. A thing is made once, or not at all |
| A border that takes the uppermost surface's height | pulled a wall across a road where a railway bed lies over its edge. Replaced in 9b4ac444 |
| Faces pulled up to a border that keep their old slope for the physics | drawn in one place and felt in another. Gone in 7b5756b5 |
| A junction that fades into whatever lies under it | bent road edges down: 66 points put right, 30 made wrong, by up to 0.86 m. Not committed |
| Each part of a car takes the nearest way out of a solid, afresh on every step | five rail tests fail with their limits unchanged (579659b4), a sixth at befaf2cd: at 130 and 160 km/h the car rolls over, some cars leave through the far side. Main's rails hold in the four of them that main has |
| Bending every face of a rail for every reading | 1,490 ns a reading in the next cell to the rail, 1,816 in the rail's own; replaced by row 7 |
| A wall of its own at every step between two surfaces | not built: up to 600,000 triangles within 900 m by estimate, against 450,000 for everything in view on `low`. Row 3 adds no faces of its own |
| Full detail at every distance | two to three times main's ground on `low`, 72 to 91 % of it over 150 m away (at 8a7036d6). Detail by distance is needed, and the drawing pipeline in train 9 has it |
| Building a square when the physics first asks | about 22 ms on average and 163 at worst inside a step of 1 ms (at 8a7036d6). Ground must be there before a car is |
| Keeping every square once built | 105 squares hold about 530 MB, worked out. Squares must be let go of |
| Roads on bridges and in tunnels as things that stand | felt and not drawn: the ground's picture left them to the structures', and that one to the ground's. One of the two must own them |
| Making a junction one surface for each cell of its raster | likely cause, by reading, of saw-tooth gaps along Cefalù's streets; stone in junctions became asphalt and 93 of 1,522 kerbs came out too low |

**What the trial's green tests cover:** less than main's. 16 of main's tests were switched off there and 189
were gone with the features they test.

## 2. What is in main, or on its way

Main (5796db48) has none of the trial's code. On the trains:

| Work | Commit | Lines of code | Tests | From the trial |
|---|---|---|---|---|
| Guard rails drawn as cars have bent them | 6716a400, train 10 | +718 −130 | +795 −15 | the way of drawing: a mesh of its own for the rails near a hit. How a rail gives is main's and unchanged |
| One shared list of what cars change: bends, tyre marks, cones at rest | d44e0c89, `train-12-shared-state` | +575 −306 | +742 −110 | the design: what never changes apart from what does (row 7) |

Beside them, and needed by the steps below:

- **Stage 1a of the finished ground** (bd34daf4, in train 9): the bake works brick by brick and places things
  last, on the ground as stored. It is independent work, in the order the trial's rules ask for.
- **The drawing pipeline** (d0bf9e9c, in train 9): near, middle and far detail chosen for each view.
- **The bank rule for today's scenes** (1fb58d82 and f901ff01, branch `link-banks`): row 2 for roads that are
  not streets, +34 −14 lines, on no train. The finished ground contains the same rule, so it lands there;
  alone it is useful only if the finished ground waits.

## 3. What to port, in order

Each step merges alone. Lines are game and baker code, then tests. Trace: the roadster's regression trace.
Self-test: the lines `7m --selftest` prints.

### Step 1. Rules and sounds ask the ground by point and material

- **A player gets:** nothing new to see. The demo is the reset key on the Scrub Loop and in the Test Yard, and
  the sound of every surface, as today but for a car on the face of a berm (below). It opens the reset key's
  safe spots to a challenge on any ground.
- **Deletes:** the lot's ground type as an argument of the reset rules; the test strips in the sound, marks
  and feel tests.
- **Files:** `courses.rs`, `course_run.rs`, `circuit.rs`, `sound_lab.rs`, and tests in `audio.rs`,
  `effects.rs`, `feel.rs`, `course_tests.rs` (only its calls of the changed functions); `main.rs` for the new
  module's line; `terrain.rs` in `m7-scene`; new `test_ground.rs`.
- **Size:** +310 −153, tests +260 −90: the size of the two trial commits (e48382fa, 66896503). They are
  written again on today's main, where neither applies: main still has the loop's and yard's own ground. 193
  of the 310 are the test grounds, built for tests only.
- **Needs first:** nothing.
- **Risk:** none to the trace. The self-test did not change by a line on the trial.
- **Why first:** small, proven for sound and on made ground for the reset rules, and the lot cannot become
  bricks while rules and tests ask its own type.
- **How to start:**
  1. `Surface::ground(self, Moisture) -> Ground` in `terrain.rs`, taken out of `SceneTerrain::ground_near`:
     loose ground of the surface's soil where it has one, else rigid ground of its friction.
  2. `test_ground.rs`: `material(name)` gives ground and sound from that table; `Split` is two materials that
     meet at a line, level or on a grade; `stand` puts a car on it facing west; `SoftDriver` drives it (up to
     8 m/s for 5 s, 4 s weaving 3 m either side, then the
     brakes); it is main's `input::autodrive_area`, whose own caller in the game must keep working. Names: asphalt, gravel, loam, wet and dry
     sand, clay, mud, deep mud. Clay is the dry marsh soil, deep mud the wet one. Two are put together in the
     test: loam is the table's grass on sandy loam, mud is the wet marsh soil 15 cm deep.
  3. `safe_spot`, `firm_and_level` and `hollows` take `&dyn Terrain`, and the game gives them the simulation's
     own terrain. `Spot::hollow` goes: a hollow is worked out when the key is pressed.
  4. `Way::past_edge(point)` says how far a point is past the way's nearer edge; `Course::line_at` picks the
     way the point is furthest inside; outside every way it answers none. For this `Course::ways` holds each
     way itself; on main it holds a name, a length and whether it is closed. The Test Yard has no way on main,
     where its whole ground answers "A": keep that answer. `Course::area` goes.
  5. The sound of a surface is `feel::of_surface(surface, wet)`, already on main.
- **One known difference:** a car on the face of a berm counts as off the track, on the line it was last on.
- **Done when:** the recordings of the sound tests are the same byte for byte as before (120 of the sound lab,
  49 others; those tests are ignored by default, and the "before" set is made on main first), the self-test's
  lines are unchanged, and `firm_and_level`, `hollows`, `line_at` and `safe_spot` each have a test on level,
  soft, dipped, stepped and sloping ground.

### Step 2. The bake makes the finished ground (stage 1b of the finished ground)

- **A player gets:** no road leaning or sagging under another road's bank. Demo: Via Giacomo Matteotti at Busa
  before and after, then the coast road.
- **Deletes:** nothing yet; older bricks still need the game's rules until step 3.
- **Files:** the baker in `m7-scene/src/bake/`, `format.rs`, `terrain.rs`; reading and near drawing in
  `road_view.rs` and the brick files. From the trial: `one_world.rs` and `one_world/close.rs`.
- **Size:** +1,100 to 1,400, the estimate of the finished-ground design. The trial gives about 390 lines of
  making, 600 of cutting and 300 of reading. Tests: about +1,000, from the 1,098 lines of the trial's cut
  tests.
- **New here, not in the trial:** earth behind walls, pavement slabs and platforms, which move over from
  main's `backfill.rs` and `ground.rs`; the three rules under "Written, not built" that concern the ground,
  the same bytes from any window, and the 12.7 m and 53.9 m still open.
- **Needs first:** 1a and the pipeline (train 9).
- **Risk:** none to the trace, which runs on ground of its own; none to the self-test, which runs in the lot.
  Driving on the scenes changes on purpose and is compared lane by lane, as above.
- **How to start:** the baker's order, the cut, its closing and what each needs are in section 6, parts A to
  D. The design with the brick's format is `2026-12-23-finished-ground-design.md`; it comes with train 9. Work
  has begun on branch `finished-ground-1b`: three rules beside the roads as tests that fail on today's bakes.
- **Order inside the step:** the makers and the order of ranks; the cut and its closing; the three changes
  that give the same bytes from any window; the three rules not yet built; storing; reading; drawing.
- **Tests to write again in the baker** (made scenes, no scene file needed): every side of every ground face
  is another face's too, to the bit; no ground in a bore or on a deck; a track comes up to a road, and passes
  over it on a bridge; a road runs on into a bore and onto a deck; two surfaces of one rank; what is felt is
  what is drawn; a scene moved 100 km from the frame's centre gives the same ground.
- **Done when:** no edge is open by 2 cm or more on either scene, those between two surfaces of one rank
  included; no ground stands in a lane at a tunnel or bridge end; the lanes are at least as good as the
  trial's without its end barriers (226 and 456 points over 30 cm above the road, 269 and 777 below), and the
  coast road at s 11,690 to 12,104 is looked at; one brick baked alone has the bytes of the whole bake; `low`
  stays at 400,000 triangles, 450,000 at most.

### Step 3. The game's own ground rules leave

- **A player gets:** the same ground, with one thing less that can differ between what is seen and felt. Demo:
  one route driven on the build before and after.
- **Deletes:** the bank, shared-surface and junction rules the game applies to a scene, then the picture's own
  sampling, edge pulls, skirts and wall cuts.
- **Files:** `terrain.rs`, `ground.rs`, `backfill.rs`, `road_view.rs`, `junction_view.rs`.
- **Size:** −600 to −3,300. The first figure is the finished-ground design's for its last stage, the scene
  file's reader included; the ground rules alone are about 290 of it. The second is a ceiling from the trial:
  87 functions of `road_view.rs` and 18 of `junction_view.rs` that shape ground, 3,447 lines on main, had no
  use once the triangles were drawn (picked by reading; trees, masts and water left out); about 150 stay,
  since a road is stored as sections.
- **Needs first:** step 2, every brick baked again, and scene packs as bricks (stages 4 to 7 of the finished
  ground).
- **Risk:** none to the trace or the self-test. The baker calls some of these rules: what it still uses moves
  to it and is no saving.
- **How to start:** take the callers away first, then let the compiler name what nothing uses. Start in
  `terrain.rs` with the bank over other roads, the surface shared by two roads and the junction's fade; then
  in `road_view.rs` the grid's sampling, the pulls at road edges, the skirts and the cuts at walls.
- **Done when:** the lanes and the pictures from the same places equal step 2's, and no function in the game
  makes a height that a finished brick stores.

### Step 4. The lot on bricks

- **A player gets:** the lot, the loop, the yard and the training area as a place like any other, on a
  platform at sea. Demo: every car's scripted drives on both versions.
- **Deletes:** the second way of drawing ground. The shapes move to the baker's input.
- **Files:** `world.rs`, `layout.rs`, `ground_look.rs`, `training*.rs`, `field.rs`, `circuit*.rs`,
  `test_yard*.rs`.
- **Size:** 0 to −1,900. The finished-ground design counts about 5,600 lines that leave the game or move, and
  leaves new code unsized. The 1,960 lines of drawing the trial deleted there (`circuit_view.rs`,
  `test_yard_view.rs`, `training_view.rs`, and parts of `ground_look.rs` and `world.rs`) are the most that can
  be saved.
- **Needs first:** steps 1 to 3.
- **Risk:** the highest to the self-test, which drives here: its lines and the lot's shapes are held by the
  guards of 458b9e78 (branch `lot-guards`). None to the trace.
- **How to start:** save the self-test's lines and the lot's shapes. Then one place at a time: the lot, the
  training area, the loop, the yard. Its kerbs have faces 12 mm wide, finer than any grid, so they are stored
  as exact shapes; obstacles and cones keep their written order, which the self-test depends on.
- **Done when:** the self-test prints the same lines for every car, and the four places look as before.

### Step 5. What is drawn is what is hit: walls, houses, barriers, piers

- **A player gets:** a car stops at the wall it sees, at its real corner and height, and can stand on what is
  low enough. Demo: ten chosen walls, corners and bridge piers, before and after.
- **Deletes:** the walls, buildings and end barriers in `Layout::road`,
  about 60 lines. Guard rails, parked cars and the
  grid that finds them stay.
- **Files:** `contact.rs`, `layout.rs`, `scenery_view.rs`, `structures_view.rs`, the baker.
- **Size:** +460 to +610: solids 247 lines and contact 272 on the trial, less the 60; the contact rule adds
  about 150 by its own estimate.
- **Needs first:** steps 2 and 3, and the first four cases of the contact rule: a cross wall met while sliding
  along another, the edge of a terrace, a rail's end, front wheels up on a step. With several players, ground
  loaded round every car (stage 6a of the multiplayer plan).
- **Risk:** contact figures in the scenes change. In the lot the self-test's lines must stay; the trace is
  unaffected.
- **How sure:** 40 house walls were pushed against once and all 40 held (0e0ede8c); no other wall was tried.
  The houses' faces were then deleted.
- **How to start:** the four small cases as tests on made ground, before any scene. Then the contact rule and
  the question the car asks (section 6, parts E and F), then one kind of thing at a time: walls, houses, end
  barriers, piers. Each kind is made once, by the baker, and drawn from the same faces.
- **Done when:** a car is stopped by what is drawn and by nothing else, checked both ways over whole squares;
  today's crash tests keep their limits; a physics step stays under 1 ms.

**Why this order.** Step 2 puts the rules where they stay, so nothing written for the game is moved again.
Step 3 removes the old forms before the lot arrives, so the lot is fitted to one form only. Step 5 comes last
because a wall can only stand on the drawn ground once there is one.

## 4. What stays research

| | What must be shown first |
|---|---|
| **Guard rails as solids that move** (rows 7 and 8, about 700 lines beside the contact) | the failing rail tests (section 6, part F) pass with speeds, angles and limits unchanged; every car that holds today still holds; the difference at 58 km/h is explained (20 to 23 km/h left in the repeated hit, where main keeps 27 to 33) |
| **The way out of a solid is the way in** | its four small cases, then the rail and crash tests, on ground that is not flat |
| **The cut as the maker of kerbs, platforms and the earth behind walls** | the trial has none of them. Shown when one of the three comes out of the cut as today's does, in fewer lines than its part of `ground.rs` and `backfill.rs` (3,748 lines together) |
| **Trees, signs, posts and parked cars as solids of the same set** | one kind made once, drawn and hit from the same triangles, within `low`'s triangle limit and today's time for a step |
| **Setts, paint and loose layers as materials of a triangle** | a stone street feels, sounds and looks as today with the height read from the material |

## 5. Line count

Rust lines, comments and blank lines included; tests apart.

| | Code | Tests |
|---|---|---|
| Main when the trial began its last stretch, 6e4a144e | 164,273 | 68,610 |
| The trial, bd2b3787 | 145,407 | 55,389 |
| Main now, 5796db48 | 181,017 | 81,056 |

The trial stands 35,610 lines of code under main. Main's own growth since is 16,744 of them; the trial's own
balance is −18,866. Where that comes from, by file (code, new lines against old in the same file):

| Left out of the trial, or replaced | Lines |
|---|---|
| Houses, walls, trees and props (`scenery_view.rs`) | −3,475 |
| Parked cars | −1,328 |
| The lot's places and their drawing | −5,535 |
| Road roughness | −475 |
| Trees, masts, crossings and water edges in `road_view.rs` | about −1,400 |
| **Features that must come back** | **about −12,200** |
| The old forms of the ground (`ground.rs`, `backfill.rs`, and parts of `terrain.rs`, `road_view.rs`, `junction_view.rs`) | about −9,500 |
| New files of the trial | +3,878 |
| Everything else | about −1,000 |

Like for like the trial replaced about 9,500 lines by about 3,700 (its new files without its example and test
grounds, and 272 more in the contact), without platforms, earth behind walls, stone in junctions or paint as a
surface.

**What the port leaves main at,** by adding the steps up:

| | Code |
|---|---|
| Main now | 181,017 |
| with trains 9, 10 and 12 | 184,540 |
| Step 1 | +157 |
| Step 2 | +1,100 to +1,400 |
| Step 3 | −600 to −3,300 |
| Step 4 | 0 to −1,900 |
| Step 5 | +460 to +610 |
| **After the port** | **about 181,100 to 186,100** |

All but step 1 are estimates, on the bases given in section 3. The port is worth doing for one ground, drawn
and felt alike, and for places put right by rebaking a few bricks. The line count stays about level.

## 6. The rules in full

### A. The order of ranks

Every part of the ground is made as triangles with a rank, then cut. From the lowest:

| Rank | Made from | Shape |
|---|---|---|
| Open ground | the 2 m heights | two triangles a cell, always split along the same diagonal |
| Bank | each road's two edges | from the edge to where it meets the 2 m ground: 0.65 up per metre along, 40 at a retaining wall; looked for every 0.5 m, at most 24 m out or as far as the road has room. If it never meets the ground it ends on it there, steeper |
| Minor road | its line | flat, 2 m each side: the trial's simplification, the true width is wanted |
| Railway bed | its line | ballast 0.45 m high and 3 m wide, its shoulders straight down to 0.30 m under the line's height at 2.6 m from the middle |
| Road | its cross-sections | carriageway, kerb and verge or pavement as flat strips between two sections |
| Junction | its 0.5 m heights | cells where a corner is paved or within 1 m of the paving |

- The slope, the wall's slope, the 24 m and the bed's figures are main's; the bed's have no published basis.
- A bank never cuts another road: that alone cures the leaning roads (section 1, row 2).
- **Under a deck and over a bore** the ground gives way: it lies on the tunnel's roof, 0.5 m over the bore's
  clear height, or under the deck, 1.0 m below the road. Both are choices; main's deck is 1.2 m deep
  (`terrain::DECK`), and the baker keeps main's. In the baker the deck's underside ranks over the ground and
  the bed, and under the roads; the tunnel's roof over everything.
- **A bridge's road and a tunnel's floor** cut nothing. They are a second layer over or under the ground, and
  reach 1 cm over the open road at each end, so that a wheel cannot fall between the two.
- **A point's height:** if the first face above it looks up, the point is inside a solid and reads that face.
  Otherwise it reads the highest face under it that looks up. Any number of layers works.

### B. The cut

1. Work cell by cell on the 2 m grid. In a cell take the triangles from the highest rank down.
2. Clip each to the cell. Take away the outline of every higher rank already there. A triangle and a convex
   outline give convex parts, so clipping by one line at a time is enough.
3. Ground on the wrong side of a deck or a tunnel's roof takes that face's place there.
4. Things that stand (rails, barriers, a bridge's road) and upright faces stay whole and cut nothing.
5. Drop parts under 1e-9 m². Skip a side shorter than 1e-6 m: it has no direction.
6. Measure areas from the part's own corner. Measured from the frame's centre, 100 km away, the rounding (1e-7
   m²) is larger than the parts, and whole parts go missing.
7. Turn a part into triangles by the best-shaped ear first. A part whose border has extra points is a fan from
   the middle of its area.

### C. Closing the cut

1. Corners within 1 mm of each other become one point, that of the first part that has it.
2. A side takes every point that lies on it, all at once. Taking the first one found bends the side, and it
   can miss a second point 1 to 2 mm away.
3. At each point the highest rank gives the height; between two parts of one rank, the higher.
4. A part of a lower rank takes that height. A part of the same rank keeps its own.
5. Where a road's end is to the bit the end of a bridge's or tunnel's road, the surface runs on: it gives no
   height there, and the ground keeps its own. At the two ends of that line this wins over the other edges
   that meet it.
6. A face moved off its plane gets the plane of its new corners, so it is felt as it is drawn. If it is then
   under 1 cm² it is drawn and not solid, because a car would catch on it.

High steps become steep faces, since the ground has one cell, 2 m at most, to reach the road's height. Of the
cut edges before the rule, 9,800 m at Busa and 28,600 m on the coast had a step of 1 m or more. Roads have
banks for this; the railway bed and minor roads may need them.

### D. What the baker needs that the trial did not have

- **The same bytes from any window.** Triangles of one rank are cut in the order they were made, so that order
  must follow the map's own numbers. Joining corners within 1 mm depends on where the count starts, so it
  starts at a fixed place. Every corner is rounded to 1/8192 m, not only those on borders.
- **How far to look:** a brick keeps ground 128 m past its edge and a bank reaches 24 m, so roads to about 150
  m.
- **The order:** measured ground; wall lines and tops; roads; surfaces of one rank; banks; minor roads and
  bed; junctions; decks and bores; earth behind walls, 2.4 m wide; the cut; pavements and platforms; then
  things, whose heights are read last from the ground as stored.
- **What to store:** 2 m heights on open land, and the exact cut faces in the cells a made edge crosses. With
  heights alone 37 % of the points in such cells on the coast road would be over 5 cm off.
- **Roads stay cross-sections.** Over all 103,500 stretches of both scenes the road's curve and a flat face
  differ by 8 mm at most.
- **Three rules to build:** the junction's fade, the deck's rank, two roads of one rank ("Written, not
  built"). Places to test: Busa road 246 at 34 to 39 m along it (0.60 m high in the trial) and road 119 at 15
  to 28 m (0.41 m low); coast road 26 at 74.6 m (0.37 m low).
- **Still open in the trial:** 12.7 m and 53.9 m of cut edge, and the edges between surfaces of one rank;
  ground in the lane at three tunnel or bridge ends (Busa road 204, 1.13 m; coast roads 23 and 26, 7 cm);
  walls of 10 cm or more in a carriageway at 20 and 45 places (16 and 43 before the closing).

### E. What moves, and what the car's body asks

- **Fixed ground never changes.** Each cell lists the faces that meet it, and apart from them those a wheel
  can stand on.
- **Moved faces are a second list,** in blocks of 8 by 8 cells. A push makes new blocks where faces leave or
  arrive and keeps the others. The list is handed over whole, with a number: a reader compares the number and
  takes the lock only when it changed. A face found in the fixed ground is asked whether it has moved, and
  passed over if so.
- **A guard rail as solids:** a node every 0.5 m, a beam from 0.45 to 0.80 m high and 0.24 m deep, a post 0.1
  m thick every 2 m, reaching 0.5 m into the ground. It gives at 20 kN, 60 kN at 0.45 m and 90 kN at 0.9 m,
  then stiffly up to 250 kN: main's figures, estimates from published crash-test descriptions. An end barrier
  is a block 0.7 m wide and 1.3 m high.
- **The body** gathers the faces within 3 m of the car, again each time it has moved 0.5 m or something has
  bent. A face steeper than 60 degrees is met from the side; a flatter one is left to the tyres and the
  underbody. Only the part of a face above the ground in front of it counts. Two triangles over one line are
  one face, and keep one name from step to step.

### F. The way out of a solid (designed, not built)

**A car goes out of a solid the way it came in.** The body and the four wheel corners each remember what holds
them. In each place a part is in, the first of these that exists holds it:

1. The face it has just come through: outside one step ago, inside now.
2. The face that held it before, or the next one along as it slides.
3. A face looking the same way as one that already holds the car on this solid. If this place has none, it
   adds nothing.
4. The shortest way out, if nothing on this solid holds the car yet.

- Rules 3 and 4 never choose a face at the back of one that already holds the car. The hold ends when the part
  is clear of the face and of those joined to it.
- A point that went in through a side reads the ground in front of that side. Today it reads the beam's top,
  0.80 m up, and the car is lifted.
- A wheel that stands and can roll climbs whatever is lower than its hub; the tyre does that, not the body.
- Whether a wheel climbs is decided when it meets the face, and then kept. Ahead of the wheels the car's
  underside decides.
- A part is measured along its whole edge, and the load is shared over the length in contact.
- "Inside" is measured on the part's undamaged shape; the push starts beyond what is already crushed.
- A rail and its posts are one solid. A bend goes the way the push goes; a push along the rail bends nothing.
- The ground is open and has no inside: its steep faces hold the parts, its tops are carried by the tyres and
  the underbody. Such a top still counts as holding the car.

**The five causes it answers,** each shown by switching it off, for rails only: a point inside the beam reads
the beam's top; each part takes its own nearest face; a face counts only for a part whose centre is outside
it; only corners are tested; one push direction holds for a whole rail.

**The rail tests that fail without it,** limits unchanged (run at 579659b4 and befaf2cd). The last is the
trial's own and is not on main: a rail is bent by one hit, then hit from behind, and must go back:

| Test in the rail and crash tests | Result | Limit |
|---|---|---|
| `impact_rail_20_to_30deg_100_to_160kmh`, at 130 and 160 km/h | tilt 140 to 172 degrees | 40 |
| `rail_side_hits_every_car_and_a_lower_rail`, 9 of 36 hits, all at 130 km/h | 38 to 51 kN the wrong way | 2 |
| the test in `rail_tests.rs` of the coast road's own rails, s 21,300 to 21,960, at 100 km/h (befaf2cd); it stops at its first miss | 29.5 kN the wrong way | 2 |
| `crash_sweep_angles`, head-on at 87 km/h | the rail bends 1.68 m | 1.1 |
| `cars_dropped_across_a_rail_a_barrier_and_a_low_wall_rest_on_them`, 4x4 and saloon | the rail ends up inside the car | rests on it |
| `a_bent_rail_hit_from_behind_goes_back` | the rail moves 0.77 m towards the car | 0 |

One more test failed and is not about rails: `reset_beside_a_bridge_deck_stays_on_the_ground` sets the car
down 0.75 m too high, limit 0.5.

**Done when,** beside those tests: the same hits on a barrier, a retaining wall and a post leave no car behind
the thing, tilted over 40 degrees or with more energy; a 12 cm kerb does what it does on main, and a block
higher than the hub stops the car; a lane between two walls holds it on both sides; pushed in, pulled clear
and pushed in from the other side, it is held from there.

**Four small cases come first:** a cross wall met while sliding along another; the edge of a terrace; a rail's
end past the first half metre; front wheels up on a step whose side touches the sill. If one fails, the design
is looked at again. **Not explained:** with the five causes switched off, the first hit from behind bent the
rail 0.85 m where it bends 0.32.

## 7. How it was measured

Scene pack 6, both scenes, December 2026. The physics runs 1,000 steps a second.

| Figure | Way | Commit |
|---|---|---|
| Lanes | at every section of every road not marked closed, bridges and tunnels included, five points: the middle, and half and nine tenths of the half width to each side. The ground is asked for a point 0.3 m over the stored height of the section's middle | main 6e4a144e; the bank rule on main, 60206fc7; trial bd2b3787 |
| Open edges | every side of a ground face that no other face shares, sampled every 25 cm; open where the ground beside it is 2 cm or more lower. 2 cm along the squares' borders are left out | before befaf2cd, after bd2b3787 |
| Tunnel and bridge ends | the ground's faces 5 cm to 1.5 m over the lane, within 3 m of the end | b15cbcf7, bd2b3787 |
| Walls in a carriageway | faces too steep to stand on, 10 cm to 1.5 m over the road and its verges, every 0.5 m | 469163ce, bd2b3787 |
| Time of a reading | the same points read again and again on a quiet machine | befaf2cd, e675b927; before it 8a7036d6 |
| Triangles on `low` | eight views in streets and on main roads, counted by kind and distance | 8a7036d6 |
| Time to build a square | one hidden drive in each scene, timed by square: 21.6 and 23.8 ms on average, 163 and 158 at longest | 8a7036d6 |
| Lines | Rust lines of the whole tree by commit; tests are test files and test modules | as named |

## Non-goals

- Merging the trial, or keeping it up to date with main.
- Changing how a guard rail gives, or any figure of a car.
