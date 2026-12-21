# Scene bricks (v11): the scene's own data, downloaded brick by brick

## What it is

The world scene's online bricks carry the same information as a scene file of format 9:
the ground lattice, the roads and their samples, junctions, structures, buildings, trees,
props, land cover, water and places, each cut to the brick it lies in. The game builds the
pictures from them while driving, with the chunk builder the real-road scenes use today
(`road_view::chunk_tiles`, streamed by `stream.rs`), so a brick costs about what the same
ground costs in a scene file, and a player downloads only the bricks round the car.

Bricks are the cells of the S2 grid the world already uses (`v10`), and the publishing
order stays as it is (children first, the lists, the index last); the folder is `v11/`.
The files know no areas: sections of any size are baked, merged and split freely.

## Where it starts from (coast road, measured 20 December 2026)

| | Size |
|---|---|
| Scene file, format 9 (`tusa-cefalu.m7scene`) | 98.2 MB; 48.2 MB deflated, 40.8 MB with zstd 19 |
| `v10` in all | 546 MB |
| `v10` physics bricks (format-10 scene cuts, deflated) | 65.1 MB in 158 bricks |
| `v10` picture pieces (finished triangles, level 15, low and full) | 447 MB |
| `v10` middle and far views | 13.5 MB |
| `v10` pictures from above (the globe's map) | 34.3 MB |
| What a `low` player downloads today | about 195 MB |

The physics bricks are already the scene's data cut to cells. They are 1.35 times the
deflated scene file because each one also carries the area's whole coarse grids (the
grid of heights every 16 m and its land cover, zeroed outside the brick: 519 MB before
deflating)
and a 128 m margin of roads, trees and buildings repeated from its neighbours.

## The bricks

**Level 11 (about 4.5 km): the scene brick.** One per cell, the only object a car needs
round it; the game cuts its 1 km felt tiles (level 13) and their pictures out of it. It
holds:

- the 2 m ground lattice and the 4 m land cover of its cell plus `BRICK_GROUND_MARGIN`
  (128 m): the chunk builder draws a 250 m square's ground whole, so the cells on a
  brick's edge are drawn as in the area only with the ground beyond it;
- the roads' samples, junctions, structures, kerbed areas, buildings, trees and props
  within `BRICK_MARGIN` (32 m) of the cell, each kept whole when it meets that band; the
  roads' samples and the paved patches within 48 m (`world::PAVING_MARGIN`: the terrain
  looks for paving 40 m round a point) and the railway within 128 m
  (`world::RAIL_MARGIN`: the embankment's cap beside the railway eases out over about
  80 m);
- its own parked vehicles, those centred in its cell, and for the physics those of its
  neighbours within 32 m;
- the look of its pictures: the number each building and tree has in the area (their
  look is seeded by it), the church porches and the village core found over the area, the
  names its town signs carry;
- no copy of the area's coarse grids (the 16 m far field and the 60 m panorama).

A brick is about 20 times the area of a 1 km tile: the 32 m band repeats about 3 % of its
area, where 128 m round a 1 km tile repeated 58 %. Inside the brick a felt tile reaches
`MARGIN` (128 m) beyond its cell, as today; at the brick's edge it reaches 32 m. What
reaches further than 32 m is named in "Measured" below.

**Coarse ground.** The grids the middle and far views are drawn from, each cut to its cell
and built in the game as the real-road scenes build their far field today. The far field
stays at level 11, in objects of its own beside the bricks, so the middle view, which
reaches 6 km, reads 16 m ground and never a brick's 2 m ground. The panorama stays at
level 9 with the scene's header: a level-7 cell (about 80 km) would hold a whole area's
panorama in one object, rewritten by every bake that touches any of it.

| Grid | Spacing of its heights | Cell | Heights in a cell |
|---|---|---|---|
| Ground near the car (in the scene brick) | 2 m | level 11, about 4.5 km | about 2300 x 2300 |
| Far field and its land cover | 16 m | level 11, about 4.5 km | about 300 x 300 |
| Panorama | 60 m | level 9, about 20 km | about 330 x 330 |

**Level 5 (about 300 km): the brick lists.** The game reads these first, because a bucket
cannot be listed. Each is a table of rows sorted by cell number, one row per object in its
square: the cell, the kind, the licence set, the object's name (its checksum). There are
no areas in it.

**`index.m7i`**: the level-5 squares that have a list, so the globe finds new ground
without a new build.

**The globe's pictures from above** stay as they are (level 13, `.top.m7p`): the globe
draws them before any brick is read.

Every object keeps the `v10` naming (cell token, checksum, kind), in the folder of its
licence (below), so an unchanged brick is
neither uploaded nor downloaded twice, and is deflated (`miniz_oxide`, already a
dependency: below, "How the ground is coded").

## Sections: baked, merged and split freely

The world has no areas in its files: a brick belongs to its cell, and any cell of the
grid, at any level, is a section that can be baked, published, merged or split on its own.

- **One frame per level-5 cell (about 300 km).** Every brick under a level-5 cell is baked
  in that cell's tangent frame, worked out from the cell alone with arithmetic and square
  roots (the same numbers on every machine), its origin at the cell's centre. Every area
  baked under the cell starts its grids at whole multiples of 256 m of that frame, so the
  2 m ground's nodes and tiles, the cover's and the far field's lie on the same places
  whichever area holds them, and a brick names where its area's grid starts. Inside the
  cell the game works in one frame, as today, so bricks of any regions join node for
  node; lengths in the plane differ from the ground's by at most about 0.1 % near the
  cell's edge. A bake into a folder whose bricks are in another frame stops and says so.
  Crossing into the next level-5 cell switches frame, as changing scene does today.
  `m7-bake --world AREA --world-format v11` bakes an area in its level-5 cell's frame;
  the bricks are cut from such an area only.
- **Exact up to 200 km from the frame's centre.** Everything stored is in f64 metres of
  the frame, except three kinds of f32 number: the trees' places (as the scene file has
  them: felt and drawn read the same number, rounded by up to 8 mm 150 km out), the lakes'
  levels in the water cells (the f32 the drawing and the shore band use, under 0.1 mm off)
  and the bases of the hillside olives and scrub stored in a picture's records (from its
  build origin, as every number of a picture: under half a millimetre). The pictures are built from
  their brick's corner on the 250 m squares (`world_bake::build_origin`), the parked
  vehicles, the hillside olives' and scrub's places and the lakes' surfaces with them:
  every f32 number of a picture is measured from within a few km, under half a millimetre
  a step wherever the brick lies, the same steps a road scene has near its origin. A
  distant view's picture, its lakes included, is built from its own cell's corner. A jump
  from the globe opens the area whose bricks hold the place, anywhere in the level-5 cell.
- **A brick is self-contained:** its own data with its margin. It does not record which bake or region made it, so
  merging or splitting sections never changes a brick's bytes or its name.
- **A brick depends on the source data within its margin.** Its ground is stored as its
  own window of the frame's shared lattice, from the first 256 m block it holds, so the
  same ground gives the same bytes whichever area holds it; an edit changes only the
  bricks whose margin it lies in (and the coarse cells above them), and every other brick
  keeps its bytes and its name, so it is neither uploaded nor downloaded again. Three
  things in a brick come from the area that baked it: the numbers its buildings and trees
  have in the area (their look is seeded by them) and the area's village core; at the
  area's own edge, where its ground and its 60 m panorama stop; and, for a brick across
  the frame's centre lines, the last bit of a height sampled there. Where two regions
  meet, the bricks along the seam therefore come out the same when one bake makes both
  regions; baked apart, the newer bake's brick is kept and the seam check below compares
  the two.
- **A region bake makes the bricks it covers whole.** A brick is written by a region
  bake only when its cell and the margins it stores lie inside the region's data, in both
  sets; a brick it reaches in part is left as published (one not yet published is left to
  the area's whole bake), and the bake says how many it left. The seam check below then
  compares the bricks written with those left.
- **Borders always match.** A rebake covers every brick whose margin the changed source
  data reaches, including the neighbours just outside the section, so a seam is always
  made from the same data on both sides. Each bake then checks every seam it touches
  against the brick already published on the other side (the ground's shared nodes, the
  roads crossing it) and stops if they differ, naming the neighbours to rebake.
- **Splitting** a section off is taking its rows: the cell numbers of everything inside a
  cell form one unbroken range, so a section is one contiguous run of each list's rows.
- **Merging** two sections or regions is merging sorted tables; where both have a row for
  the same cell, the newer bake's row is kept, and every row the newer bake does not make
  stays as it was (a cell no bake makes any more keeps its row until it is taken out of
  the list). Publishing a section writes its objects, then the rows of the lists it
  touches, then the index.
- **Coarse cells are joined.** A coarse cell (the far field, its cover and the water cells
  at level 11, the panorama and the header at level 9) is shared by every area under it.
  It keeps each area's part as that area's bake made it, with the area's name (the name its
  scene is baked under, `world-<area>`, which a region bake of it carries too) and the box
  of its 2 m ground, and publishes them joined: a node takes the value of the area whose
  ground holds it, else of the area whose ground is nearest that has a value there (the
  first by name on a tie). A bake replaces its own area's part alone, so the areas may be
  baked in any order with the same bytes, and an area baked again leaves nothing of its
  older bake: a coarse cell it no longer reaches loses its part, the other areas' parts
  joined again, and a cell of its part alone goes from the list. A region bake replaces
  its area's part inside the region's box and keeps the rest, and the area's header. An area whose ground overlaps another's is refused: a place's
  ground is one area's. A cell with one area keeps its grids once; a cell of two keeps both
  parts beside the joined grids. The header lists every area's start, credits and places,
  spans the areas' 2 m ground (a brick's ground, stored on its own blocks, is laid back in
  that span when it is read, which is where the near ground is drawn) and has the sea of
  any coastal area among them. A water cell holds its lake's level, not a number in an
  area's list of waters, so the cells of several areas join as they are; the list a scene
  needs is made where they are read. Between two areas' grids, where neither has a far
  field, the panorama is drawn.

## Two sets of files, one per licence

What comes from OpenStreetMap and what comes from open elevation data are kept in separate
files, each set with its own licence file beside it:

| Set | Folder | Licence | Holds |
|---|---|---|---|
| Map | `v11/osm/` | ODbL 1.0, OpenStreetMap contributors | roads and their samples, junctions, structures, kerbed areas, buildings, trees, props, parked vehicles, land cover, water, places; the carving of the ground (below); the brick lists and the index; the globe's pictures from above |
| Heights | `v11/open/` | each source's own: CC BY 4.0 (the national lidar, the Trento lidar, TINITALY), the Copernicus DEM licence | the ground as measured, resampled to the brick's grid: the 2 m lattice, the 16 m far field, the 60 m panorama |

- **The ground is stored as heights plus carving.** The heights set holds the elevation
  data as measured, only resampled to the 2 m, 16 m and 60 m grids. The map set holds the
  carving the baker adds from the roads (road beds, embankments, cuttings, junctions, lake
  beds): the change in height at each node, zero where nothing is carved. The game adds the
  two when it reads a brick; the result is the ground the baker makes today, node for node.
- **The globe's pictures from above** are a rendering of the map's features shaded by the
  heights: they belong to the map set, whose licence also credits the heights they are
  shaded with.
- **Each set's objects are named as today** (cell token, checksum, kind), under their own
  folder; a brick is one object in each set, read together. The lists hold both.
- Each folder's `LICENCE.txt` credits that set's sources and nothing else.

## How the ground is coded (coast road, measured 20 December 2026)

The heights are kept in whole centimetres, the scene file's own unit, so the heights plus
the carving give the baker's ground node for node. Each brick's 2 m ground is coded in its
16 x 16-node blocks, each height as the difference from the one before it along the row
(integer adds only to read back), the differences zigzagged into four byte planes and
compressed. The far field (16 m) and the panorama (60 m, in
decimetres) are coded the same way. Measured with `crates/m7-scene/examples/heights_size.rs`
on the coast road's 105 bricks (22.4 million nodes with their margins), reading back on
the development server (4 cores, release build):

| Coding of the 2 m heights (1 cm) | Whole road | A brick: mean, largest | Reading a brick: mean, longest | One stream, zstd 19 |
|---|---|---|---|---|
| Difference from the one before, row order | 19.3 MB | 184 kB, 443 kB | 1.6 ms, 3.6 ms | 12.6 MB |
| Difference from the one before, z-order | 23.9 MB | 228 kB, 503 kB | 3.2 ms, 5.9 ms | 15.4 MB |
| Mean of left and upper | 18.6 MB | 177 kB, 408 kB | 1.7 ms, 3.9 ms | 11.8 MB |
| Median of left, upper, upper-left | 17.7 MB | 169 kB, 397 kB | 2.1 ms, 4.6 ms | 10.8 MB |
| Plane of left, upper, upper-left | 16.9 MB | 161 kB, 411 kB | 1.8 ms, 4.0 ms | 10.1 MB |

The row-order difference is the simplest and the fastest to read; the plane predictor
saves 13 % at `ruzstd`'s level. With coarser steps the row-order difference gives 17.2 MB
(2 cm) and 14.1 MB (5 cm), and the ground the car feels is off by at most 1 cm (RMS
0.6 cm) and 2 cm (RMS 1.3 cm), well inside the lidar's vertical accuracy (of the order of
15 cm, the national survey's stated figure, assumed); at 1 cm it is exact.

| The rest of the ground | Size |
|---|---|
| Far field as measured (16 m, 1 cm) | 0.49 MB (0.38 MB with zstd 19) |
| Panorama as measured (60 m, 1 dm) | 1.33 MB (0.99 MB with zstd 19) |
| Carving of the 2 m ground: 0.5 % of the nodes, up to 11.9 m, as zero runs | 0.24 MB (0.16 MB with zstd 19) |
| Carving of the far field and the panorama | under 0.01 MB |

All the coast road's heights come to 21.1 MB at `ruzstd`'s level, against 23.5 MB for its
measured-ground file with zstd 19; the carving adds 0.25 MB.

The compressor behind the row-order difference is chosen by how fast a brick reads back,
then by size. Each brick of the coast road (103 with ground), read back whole (inflated,
the difference undone) on one thread, the best of three passes:

| Compressor | Whole road | A brick: mean, largest | Reading a brick, development server: median, longest | The same on one core | Development Mac: median, longest |
|---|---|---|---|---|---|
| deflate, level 6 (`miniz_oxide`) | 14.6 MB | 141 kB, 333 kB | 1.4 ms, 3.0 ms | 1.4 ms, 3.0 ms | 0.9 ms, 1.8 ms |
| deflate, level 1 | 15.8 MB | 153 kB, 347 kB | 1.6 ms, 3.3 ms | 1.6 ms, 3.3 ms | 1.0 ms, 2.1 ms |
| zstd at `ruzstd`'s level (about zstd 1) | 18.5 MB | 180 kB, 429 kB | 1.4 ms, 3.6 ms | 1.4 ms, 3.5 ms | 0.8 ms, 1.9 ms |
| none | 85.9 MB | 834 kB, 1327 kB | 0.7 ms, 1.1 ms | 0.7 ms, 1.1 ms | 0.5 ms, 0.8 ms |

The development server is a 4-core Intel i5-6600K; "one core" is the same pinned to one
core (`taskset -c 0`), a stand-in for the low-end reference machine's 2 cores, which was
not measured. Deflate at level 6 reads back as fast as zstd and is a fifth smaller: the
bricks are deflated at level 6.

The time a brick has: the store asks for every brick within 2 km of the car
(`world_store::TILE_WANT`) and holds the car 60 m before one that is missing
(`HOLD_REACH`), so at 200 km/h (55.6 m/s) a brick has 35 s from being asked for until the
car needs it. Driving straight, about five new bricks (estimate: the circle is 4 km across, in bricks of about 1 km) come into the 2 km circle per
kilometre, one every 3.6 s at that speed; reading one back takes at most 3 ms of that on
one loader thread (0.1 %).

## Building the pictures in the game

A brick read in is made ready to draw once (its scene with the coarse grids round it, its
physics surface, the drawing's shared part) and handed to the chunk builder on its worker
threads, as a scene file's chunks are today. Each 250 m square of the builder is built
once, from the whole brick, and gives its pieces to the felt tiles it meets as they are
asked for; a square across the brick's edge is built from each brick for that brick's own
cells. The look of what is drawn does not depend on where the brick is cut: buildings and
trees are seeded by their numbers in the area, roads and their samples by the whole
road's, and the church porches, the village core and the town signs' names come with the
brick (`scenery_view::Look`).

## Measured (coast road, 20 December 2026)

17 bricks, 152 felt tiles, 1961 pictures at each geometry; the development server (4-core
Intel i5-6600K), bricks read from a local folder.

| | Size, deflated |
|---|---|
| Map set: 17 bricks (`osm/11`) | 23.1 MB |
| of which repeated by the 32 m margin | 1.0 % (22.24 MB for the cells alone, 22.46 MB with the margin) |
| Heights set: the bricks' 2 m ground (`open/11`), 128 m beyond the cell | 17.1 MB (15.4 MB with 8 m, 15.7 MB with 32 m) |
| Far field (level 11) and panorama (level 9), both sets | 2.2 MB |
| **The whole road** | **42.4 MB**, against 48.2 MB for the deflated scene file |
| What a `low` player downloads for the whole road | the same 42.4 MB, against 195 MB today |

| Building the pictures | Time |
|---|---|
| A brick made ready to draw (read, physics surface, shared part) | 0.35 s mean |
| A level-15 picture at full geometry, one thread | 113 ms mean (today's bake: 253 ms per 250 m square on one thread) |
| A felt tile's 16 pictures, full geometry, one thread | 1.5 s mean, 33 s at most (the town squares) |
| Where the time goes | 97 % the chunk builder itself; 3 % the physics surface |

| Parity with the `v10` pieces of the same bake | Low | Full |
|---|---|---|
| Pictures inside a brick, not touching its edge | 1485 / 1489 | 1487 / 1489 |
| Pictures on a brick's edge, ground 8 m beyond the brick | 287 / 472 | 360 / 472 |
| the same, ground 32 m beyond | 381 / 472 | 427 / 472 |
| the same, ground 128 m beyond (as made) | 440 / 472 | 442 / 472 |
| Felt tiles equal to `v10`'s | 104 / 152 | |

The felt tiles the game cuts at a brick's edge hold what the brick holds: 32 m of the map
beyond it, where a `v10` tile held 128 m; the 48 felt tiles that differ from `v10`'s are
those, and differ in buildings, trees and road samples beyond 32 m. Keeping the road
samples and paved patches to 48 m and the railway to 128 m (above) changed 4 pictures;
the ground beyond the edge made the difference.

A part's road is drawn as the whole road is: the look carries, for each road of the
brick, the whole road's number, its first sample and its first and last stations, the
state of the `low` pairing of its sections at the brick's first sample, and the stations
of the arrows on a one-way street (placed from the whole street's ends). With them a
bridge, a tunnel and its lights, a tunnel's closing wall, a culvert, the median's hatching,
the one-way arrows, the repaired patches and the `low` sections stand where the whole
scene puts them; a scene drawn whole has no look and draws as before.

`cargo test -p m7-app -- --ignored why_pictures_differ` names, for each picture built
from a brick that differs, the narrowest margin of the brick's cut that gives the area's
picture. On the coast road at `low`, all 36 that differ are on a brick's edge or within
255 m of it; 23 come out as the area's with a 128 m margin and 13 with 512 m. They differ
in the terrain's pieces, a wall's layer and a minor road: the 250 m squares of the chunk
builder straddle the brick's edge, and a square's pieces see what lies in the whole
square, more than 32 m beyond the brick. The walls themselves (their backfill, foot and
the ground under them) and the ground set the wheels feel are the area's there.

**Parked vehicles by brick.** The first bake of a brick keeps the vehicles of the whole
area's parking pass centred in it: the positions of the single-file scene. A rebake over
published bricks keeps each brick's published vehicles, except within `PARK_REACH`
(50 m, an estimate: a vehicle's length and the gaps kept round it, with room) of what
changed in the brick (a road sample, tree, building, wall, prop, line, island, kerbed
area, patch or scenery piece in one and not the other, or a node of ground), where the
pass's vehicles stand instead; one of those overlapping a kept vehicle is left out. An
edit so moves only the vehicles round it. The single-file scenes and their parking are
unchanged: `7m --selftest` prints the same lines as on `main`, apart from wall-clock
times.

The same bake twice gives the same bytes (Linux, two runs). A tree moved by a metre and
rebaked over the bake before changes only the bricks within 32 m of it, and their
neighbours within 82 m through a vehicle placed again round it.

## Stages

Each stage merges and can ship alone.

1. **Scene bricks for one area, beside `v10`.** The cut without the coarse grids, deflated,
   the coarse levels, the two sets (the heights apart from the carving), each brick's
   frame from its cell, the sorted brick lists, a `v11/` folder written by
   `--bake-world`, and the game reading it with the chunk builder; `v10` stays the
   default. Checks: the parity check on the coast road; the same bake twice, and on macOS
   and Linux, gives the same bytes; a small edit changes only the bricks within its
   margin; a section baked alone gives the same bricks as the whole road; splitting and
   merging lists; sizes measured; the frame rate and the chunk build times measured on the
   development machine and on the low-end reference machine (an older office PC with
   integrated graphics and 2 cores).
2. **Every area in `v11/` and published.** The coast road, the Busa and Etna baked,
   uploaded; the game reads `v11/` by default.
3. **`v10` retired.** The picture-piece code paths and their writer removed; the `v10/`
   folder stays in the bucket for the builds that read it.

## Non-goals

The baked scene files of the scene packs stay as they are; how the world is baked from the
source data does not change; the look does not change.
