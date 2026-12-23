# Stone setts in fans: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A stone street shows granite setts laid in fans and the tyres, the sound and the
steering wheel meet the same stones.

**Architecture:** One description of the paving, `m7_scene::setts`, says for a place
(across, along) which stone lies there and how high its top is. The terrain asks it for
the height under a tyre; the view generates one small pattern from it and draws it on the
stone triangles that are there, as a draw group of their own; the sound has a ground of
its own for it. A point's place on the paving comes from one function of the terrain,
used by both.

**Tech stack:** Rust, Bevy 0.20.1 `StandardMaterial` with a generated `Image`; no new
dependency, no asset file, no shader.

**Spec:** `docs/superpowers/specs/2026-12-22-stone-setts-design.md` (the approved note
`setts-design-2026-12-22.md`, committed with Task 1). The trial is the reference for the
view: `setts-2026-12-22/round2/trial.diff.txt` and `setts_spike.rs.txt` (throwaway, read
for the method, not copied in).

## Global constraints

- Starts from main once scene pack 6 is on it; one pull request; no rebake, no change to
  the scene format.
- Each task ends with targeted checks; the full list of `AGENTS.md` runs once, on the
  final code with the latest main merged, after the reviewer has nothing left.
- One build or test run at a time, `-j 4`, announced in `~/Developer/agent-chat-rooms/`;
  `M7_HOME` a scratch folder; pictures offscreen with `M7_SNAPSHOT_AT_FRAME=999999`;
  build targets in the scratchpad. `--bench` only on request.
- The roadster's regression trace is never re-recorded; `7m --selftest` prints the same
  lines for every car (saved before Task 2, diffed after Tasks 2 and 4).
- Every figure carries its basis by kind in the code; estimates are flagged. Sources are
  named to the owner in chat. Our own words and shapes; the look photo stays outside the
  repository.
- `low` at Cefalù's station stays within `bench::BUDGET_TRIS_LIMIT` (450,000): the setts
  add no triangle.
- A stone's place is the same in a scene pack, in scene bricks and about any build origin.
- Commit locally after each task; push, pull request and merge on the owner's word.

## Figures (from the spec)

| Name | Value | Basis |
|---|---|---|
| `PITCH` | 0.10 m | published size class of small setts |
| `JOINT` | 0.010 m | published 6-10 mm |
| `FAN_CHORD`, `FAN_RISE` | 1.2 m, 0.25 m | published laying dimensions |
| `JOINT_DEPTH` | 0.006 m | estimate from the look photo |
| `CROWN` | 0.003 m | estimate |
| `LIPPING` | 0.002 m | estimate until a laying tolerance is read |
| `TILE` | 4.8 m by 4.8 m (4 fans, 48 rows) | the pattern's period |
| `FELT_OVER` | 0.033 m | the contact rays' spacing (`m7-physics` `car.rs`) |
| stone streets' `Gd(n0)` | 256e-6 m³ | ISO 8608 class C; measured stone pavements lie in C to E |

## Review focus

1. A street that ends inside a junction: its fans go straight on from its last sample,
   with stones of the stated size (no stretching). Test in Task 2.
2. A street that passes the same junction twice or comes within 8 m of itself: a piece
   takes the pass its middle lies on. Test in Task 2.
3. A place 200 km from the build origin (a scene brick): the pattern's coordinates keep
   millimetres (whole tiles are taken off per triangle before the cast to `f32`). Test in
   Task 3.
4. A road whose surface turns from stone to asphalt between two samples, and `low`'s
   two-sample quads: the picture and the tyres change at the same place. Test in Task 3.
5. A quality change while driving (`low` to `high`): the setts' material follows it, with
   no stale pattern. Test in Task 3.

---

### Task 1: The paving's description

**Files:**
- Create: `crates/m7-scene/src/setts.rs`; modify `crates/m7-scene/src/lib.rs` (`pub mod setts;`)
- Create: `docs/superpowers/specs/2026-12-22-stone-setts-design.md`, this plan as
  `docs/superpowers/plans/2026-12-22-stone-setts.md`

**Interfaces (produces):**
```rust
pub const PITCH: f64; pub const JOINT: f64; pub const FAN_CHORD: f64; pub const FAN_RISE: f64;
pub const JOINT_DEPTH: f64; pub const CROWN: f64; pub const LIPPING: f64;
pub const TILE: [f64; 2]; pub const FELT_OVER: f64;
/// The stone at (d across, s along) [m]: its cell, two seeds in 0..1 for its tone, and
/// how far the surface lies below the level of the stones' tops there [m].
pub struct Stone { pub cell: [i64; 3], pub tone: [f64; 2], pub below: f64 }
pub fn stone(d: f64, s: f64) -> Stone;
/// Height against the tops' level [m], with each stone's own lipping.
pub fn height(d: f64, s: f64) -> f64;
/// `height` averaged over `FELT_OVER`, what a tyre's contact rays resolve; from a tile
/// computed once (0.0125 m grid).
pub fn felt(d: f64, s: f64) -> f64;
```

- [ ] **Step 1: failing tests** in `setts.rs`:
  - `every_point_has_one_stone`: on a 5 mm grid over two tiles, `stone` returns a cell,
    and points with `below < 1e-9` on both sides of a joint have different cells.
  - `joints_as_stated`: across 2,000 rows' middles the joint is 10 mm wide within 3 mm
    (stones vary) and `below` reaches `JOINT_DEPTH` in it, never more.
  - `tile_repeats`: `stone(d + TILE[0], s)` and `stone(d, s + TILE[1])` equal `stone(d, s)`
    in cell (mod the period), tone and `below`, at 10,000 points.
  - `lipping_within_bound`: neighbouring stones' tops differ by at most `LIPPING`.
  - `felt_is_smooth_and_small`: `felt` has peak-to-peak between 0.5 mm and 3 mm over a
    tile and no step above 0.3 mm per 5 mm; the figures are printed.
- [ ] **Step 2:** run `cargo test --release -p m7-scene setts::`, expect failures to compile.
- [ ] **Step 3: implement.** The fan: bay `floor(d / FAN_CHORD)`, the arc's radius from
  chord and rise, row `floor((s - arc) / PITCH)`, stones along the arc with the row's own
  stagger and length (0.9 to 1.15 of `PITCH`), a rounded arris 12 mm wide, the crown a
  paraboloid. Module header: every figure with its basis, estimates flagged.
- [ ] **Step 4:** tests pass.
- [ ] **Step 5:** commit ("Setts: the fans' description, and the design").

### Task 2: The tyres meet the stones

**Files:** modify `crates/m7-scene/src/terrain.rs`, `crates/m7-scene/src/rough.rs` (only
if the per-road scale lives there); tests in `terrain.rs`'s test module.

**Interfaces:**
- Consumes: `setts::felt`, `setts::TILE`.
- Produces:
```rust
impl SceneTerrain {
    /// A point's place on the setts laid there, (across, along) [m]: on a stone street
    /// (and a junction piece that is its) the offset from its centre line and the metres
    /// along the whole road (`sample_no`); past its end straight on from its last sample;
    /// on a square paved in setts east and north from its latitude and longitude. None
    /// where no setts are laid.
    pub fn sett_place(&self, x: f64, z: f64, y: f64) -> Option<[f64; 2]>;
    /// The same for a point known to belong to street `road` (a junction piece).
    pub fn sett_place_on(&self, road: usize, x: f64, z: f64, near: f64) -> [f64; 2];
}
pub const STONE_GD0: f64 = 256e-6;
```
- Removes `SETT_JOINT`, `SETT_PITCH` and `joint`.

- [ ] **Step 1:** save the outputs: `7m --selftest` to the scratchpad; note that
  `cargo test --release -p m7-physics --test regression` passes.
- [ ] **Step 2: failing tests:**
  - `sett_place_same_in_pack_and_about_another_origin`: 200 points on stone streets and a
    square of `tusa-cefalu`; the place is the same with the scene moved by a whole number
    of metres, and the same on the piece and on the whole road (`piece`, `sample_no`).
  - `past_a_streets_end_goes_straight_on` (review focus 1): 5 m past an end the place
    moves 1 m per metre, both ways.
  - `a_street_near_itself` (review focus 2): `sett_place_on` with `near` returns the pass
    within 8 m of it.
  - `stone_height_is_the_fans`: on a stone street, in a stone junction piece and on a
    square, `height_at` less the long waves equals `setts::felt` at `sett_place`, at 1,000
    points, within 0.1 mm.
  - `stone_spectrum_class_c`: a 200 m profile along a stone street: `Gd(n0)` within the
    class C band (128e-6 to 512e-6 m³), and a line at 10 cycles/m above the neighbours.
- [ ] **Step 3: implement.** `rough_on` and the junction and square paths take
  `setts::felt` at `sett_place`; the long waves on a `surf::STONE` road and on setts are
  scaled by `(STONE_GD0 / gd0).sqrt()`. `STONE_MU` keeps 0.85 with its comment saying a
  published figure for dry setts has not been found.
- [ ] **Step 4:** the tests pass; `cargo test --release -p m7-scene`; self-test diff
  empty; `m7-physics --test regression` passes.
- [ ] **Step 5:** commit ("Terrain: stone streets are setts in fans under the tyres").

### Task 3: The picture

**Files:**
- Create: `crates/m7-app/src/setts_view.rs` (the pattern and its material)
- Modify: `meshes.rs` (`MeshBuilder::uv`, `tri_uv`), `road_view.rs` (`LAYER_SETTS`, the
  street's stone quads, `build_chunk_here`, `layer_range`), `junction_view.rs` (`Laid`
  for stone, the squares' cells), `stream.rs` (material, `layer_group`, `chunk_casts`),
  `quality.rs` (the pattern's size and filter per preset), `main.rs`
- Tests: `stream_tests.rs`, `setts_view.rs`

**Interfaces:**
- Consumes: `SceneTerrain::sett_place`, `sett_place_on`, `setts::stone`, `setts::TILE`.
- Produces: `road_view::LAYER_SETTS: u8 = 20`;
  `MeshBuilder::tri_uv(a, b, c, outside, place: [[f64; 2]; 3])` (whole tiles taken off per
  triangle, then `f32`); `setts_view::pattern(size: usize) -> Image` (colour, with its
  mip chain, repeating); `setts_view::material(preset, &mut Assets<Image>) -> StandardMaterial`;
  `quality::Preset::setts() -> (usize, u16)`: `(256, 1)` on `low`, `(1024, a)` on `medium`
  and `high`, `a` chosen in Step 5.

- [ ] **Step 1: failing tests:**
  - `setts_view::pattern_is_the_fans`: at 1,000 texels the colour is the stone's tone or
    the joint's earth as `setts::stone` has it at the texel's place.
  - `stream_tests::setts_draw_group`: `layer_group(LAYER_SETTS) == LAYER_SETTS` on every
    preset; it casts no shadow; its range is the road's.
  - `stream_tests::setts_triangles_carry_their_place`: for the chunks at Castel di Tusa's
    three-way and Cefalù's Via Vittorio Emanuele, every `LAYER_SETTS` triangle's centre
    has `sett_place` equal to its coordinates times `TILE` (mod a tile) within 5 mm, and
    no stone-coloured triangle is left in layers 1 and 7.
  - `stream_tests::setts_far_from_the_origin` (review focus 3): the same chunk built about
    an origin 200 km away gives the same coordinates within 1 mm.
  - `stream_tests::stone_to_asphalt_at_the_same_place` (review focus 4): along a road
    whose `surf` changes, on `high` and on `low`, the last sett triangle ends where
    `surface` stops being `Stone`, within one sample.
  - `low_quality_budget` (existing) stays green, and the count at Cefalù's station is
    printed before and after.
- [ ] **Step 2:** run them (`cargo test --release -p m7-app -- setts`), expect failures.
- [ ] **Step 3: implement.** Stone triangles of streets, of junction pieces (`Laid`, with
  the street it belongs to) and of squares go to the chunk's `LAYER_SETTS` builder with
  `tri_uv`, white vertex colour; the pale bands and their cuts go. The material is made
  with the stream's others and made again when the preset changes (review focus 5: a test
  `setts_material_follows_quality`).
- [ ] **Step 4:** tests pass.
- [ ] **Step 5: frame rate.** Offscreen, once, at a quiet moment, at the trial's views
  (Via Castello `--at -68730.2,-36474.4`, Via Vittorio Emanuele `--at -88863.7,-39873.3`,
  `--time 11:00`, `--frames 600`): today's main, and the pattern at anisotropy 16, 4 and
  1 on `high`; `low` with its own. Choose the lowest setting whose picture at the three
  junction views is not visibly worse, write the figures into `docs/design.md`, and say in
  the report that an offscreen figure is not a bench.
- [ ] **Step 6: pictures.** The ten views of `round2/` again from the build, looked at,
  into the notes folder; holes, plain patches and seams are listed with their place.
- [ ] **Step 7:** commit ("Stone streets: setts in fans, drawn on the stones that are there").

### Task 4: Sound and marks

**Files:** modify `crates/m7-app/src/feel.rs`, `audio.rs`, `effects.rs`, `sound_lab.rs`;
their test modules.

**Interfaces:** `Feel::Setts` (the eleventh; `FEELS = 11`), `of_surface(Surface::Stone) ==
Feel::Setts`, `rubber()` true for it; its `RECIPE` row is the rubber's with a band-limited
rumble at `speed / setts::PITCH`; its `mark_style` is the rubber's.

- [ ] **Step 1: failing tests:** `feel`: stone is `Setts`, every table has eleven rows;
  `audio`: at 30 km/h the setts' voice has a peak within 5 Hz of 83 Hz and at 50 km/h of
  139 Hz, and none on asphalt; the voice is silent at rest.
- [ ] **Step 2:** run (`cargo test --release -p m7-app -- feel:: audio::`), expect failures.
- [ ] **Step 3: implement.** The rumble's level is set by ear and flagged as an estimate
  in the code, with the note that its pitch is derived.
- [ ] **Step 4:** tests pass; self-test diff empty.
- [ ] **Step 5:** commit ("Sound: setts have a voice of their own").

### Task 5: The cars on the stones

**Files:** tests in `crates/m7-app/src/village.rs` and a new
`crates/m7-app/src/setts_drive_tests.rs`.

- [ ] **Step 1:** run first the checks with little margin:
  `cargo test --release -p m7-app -- --ignored village` (speed floors, no underbody
  contact) and `station_yard_setts_are_stone`. A failure is reported with its figures and
  fixed in the model, not in a band.
- [ ] **Step 2: new test** `setts_load_and_rack_variation`: the roadster and the city car
  at 30 km/h for 100 m on Via Castello and on the main road's asphalt beside it; the
  standard deviation of wheel load and of rack torque on setts is above asphalt's; both
  pairs of figures are printed and written into `docs/design.md`. A regression band
  around the measured values, with the figures beside it.
- [ ] **Step 3:** commit ("Tests: the cars on the setts").

### Task 6: Docs and pictures

- [ ] `docs/manual.md` (what a stone street is to drive), `docs/design.md` (the model,
  every figure with its basis, the estimates, the measured figures of Tasks 1, 3 and 5,
  what is not modelled: rain, other pavings), `docs/real-roads.md` (stone streets and
  squares: what the baker's `surf::STONE` and `paint::SETTS` become),
  `docs/architecture.md` (`m7_scene::setts` read by terrain, view and sound; the new draw
  group; the first generated texture), `CHANGELOG.md` "Unreleased".
- [ ] A README picture of a stone street, 1600x900, rendered from the build and looked at.
- [ ] Before the docs are final: one more search for published dry and wet friction of
  granite setts and for a laying tolerance; what is found replaces the estimate with its
  basis, what is not stays flagged. Sources go to the owner in chat.
- [ ] Commit ("Docs: stone streets").

### After the tasks

- [ ] A separate reviewer reads the whole change, the figures against their sources
  included; findings fixed with targeted runs until none must or should be fixed.
- [ ] Latest main merged; the full list of `AGENTS.md` once; `--selftest` diffed.
- [ ] The pictures and a build to try go to the coordinating session for the owner.
