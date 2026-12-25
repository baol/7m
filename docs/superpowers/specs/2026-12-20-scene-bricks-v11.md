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

The brick is the unit. Each brick is a piece of the world of its own, joined to the
bricks beside it: where two bricks meet the car drives from one into the other, whichever
bakes made them. Nothing in the files names a larger whole: no area, no area's list of
parts, no number counted over a whole scene. Sections of any size are baked, merged and
split freely.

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
  brick's edge are drawn as in the whole scene only with the ground beyond it;
- the roads' samples, junctions, structures, kerbed areas, buildings, trees and props
  within `BRICK_MARGIN` (32 m) of the cell, each kept whole when it meets that band; the
  roads' samples and the paved patches within 48 m (`world::PAVING_MARGIN`: the terrain
  looks for paving 40 m round a point) and the railway within 128 m
  (`world::RAIL_MARGIN`: the embankment's cap beside the railway eases out over about
  80 m);
- its own parked vehicles, those centred in its cell, and for the physics those of its
  neighbours within 32 m;
- the look of its pictures: each building's and tree's own number (below, "Every thing
  keeps its own number"), the church porches by their numbers, the village core where it
  reaches the brick, and the names its town signs carry, numbered in the brick;
- no copy of the coarse grids (the 16 m far field and the 60 m panorama).

A brick is about 20 times the area of a 1 km tile: the 32 m band repeats about 3 % of its
area, where 128 m round a 1 km tile repeated 58 %. Inside the brick a felt tile reaches
`MARGIN` (128 m) beyond its cell, as today; at the brick's edge it reaches 32 m. What
reaches further than 32 m is named in "Measured" below.

**Coarse ground.** The grids the middle and far views are drawn from, each cut to its cell
and built in the game as the real-road scenes build their far field today. The far field
stays at level 11, in objects of its own beside the bricks, so the middle view, which
reaches 6 km, reads 16 m ground and never a brick's 2 m ground. The panorama stays at
level 9 with its header (below, "Places and starts"): a level-7 cell (about 80 km) would
hold a whole scene's panorama in one object, rewritten by every bake that touches any of
it.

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

**The globe's pictures from above** (levels 13, 11 and 9, `.top.m7p`, their list
`5/<token>.top.m7l`) lie in the map set: the globe draws them before any brick is read.
`7m --bake-top` draws them from the finished folder's bricks (`docs/world-publishing.md`, 2.7).

Every object keeps the `v10` naming (cell token, checksum, kind), in the folder of its
licence (below), so an unchanged brick is
neither uploaded nor downloaded twice, and is deflated (`miniz_oxide`, already a
dependency: below, "How the ground is coded").

## Sections: baked, merged and split freely

A brick belongs to its cell, and any cell of the grid, at any level, is a section that can
be baked, published, merged or split on its own.

- **One frame per level-5 cell (about 300 km).** Every brick under a level-5 cell is baked
  in that cell's tangent frame, worked out from the cell alone with arithmetic and square
  roots (the same numbers on every machine), its origin at the cell's centre. Every scene
  baked under the cell starts its grids at whole multiples of 256 m of that frame, so the
  2 m ground's nodes and tiles, the cover's and the far field's lie on the same places
  whichever bake made them, and a brick's ground is stored as its own window of that
  lattice. Inside the cell the game works in one frame, as today, so bricks of any bakes
  join node for node; lengths in the plane differ from the ground's by at most about 0.1 %
  near the cell's edge. A bake into a folder whose bricks are in another frame stops and
  says so. Crossing into the next level-5 cell switches frame, as changing scene does
  today. `m7-bake --scene NAME` bakes a scene in its level-5 cell's frame; its file is
  the scene pack's, and the bricks are cut from it.
- **Exact up to 200 km from the frame's centre.** Everything stored is in f64 metres of
  the frame, except three kinds of f32 number: the trees' places (as the scene file has
  them: felt and drawn read the same number, rounded by up to 8 mm 150 km out), the lakes'
  levels in the water cells (the f32 the drawing and the shore band use, under 0.1 mm off)
  and the bases of the hillside olives and scrub stored in a picture's records (from its
  build origin, as every number of a picture: under half a millimetre). The pictures are
  built from their brick's corner on the 250 m squares (`world_bake::build_origin`), the
  parked vehicles, the hillside olives' and scrub's places and the lakes' surfaces with
  them: every f32 number of a picture is measured from within a few km, under half a
  millimetre a step wherever the brick lies, the same steps a road scene has near its
  origin. A distant view's picture, its lakes included, is built from its own cell's
  corner. A jump from the globe opens the bricks that hold the place, anywhere in the
  level-5 cell.
- **A brick is self-contained:** its own data with its margin, and nothing else. It does
  not record which bake made it, so merging or splitting sections never changes a brick's
  bytes or its name.
- **A brick depends on the source data within its margin alone.** The same data gives the
  same bytes whichever bake makes the brick; an edit changes only the bricks whose margin
  it lies in (and the coarse cells above them), and every other brick keeps its bytes and
  its name, so it is neither uploaded nor downloaded again. Two things reach a little
  further: the village core a brick stores (found over the scene it was baked from, kept
  where the core reaches the brick), and, for a brick across the frame's centre lines,
  the last bit of a height sampled there.
- **Each brick is baked on its own, and its borders are measured.** Within one bake a
  border is made from the same data on both sides. Where a bake's bricks meet bricks
  already published in the folder, every such border is measured and reported with the
  bake, in words and as one line of JSON per border (`world_bricks_border.rs`). Each kind
  is compared where both bricks hold it, over the margin a brick takes from round its
  cell: the ground and the land cover over 128 m, the road samples and the paved patches
  over 48 m, the railway over 128 m, everything else over 32 m.

  | Measured | How |
  |---|---|
  | Ground as built and as measured (the carving is their difference) | node for node: the largest (and where), the typical (the median); the nodes held on one side only |
  | Land cover | the nodes of another class; the nodes held on one side only |
  | Roads | each side's samples against the other side's road of the same own number, both ways: height and line (largest, where, typical), widths (largest); the roads on one side only; samples moved; samples in place with another number or stations |
  | Parked vehicles, trees, buildings, walls, props (town and name signs by the place they name, no-exit signs by their place and heading), rails, barriers, minor ways, railway, structures (by their road's own number), paved patches, islands, paint, viaducts and portals | compared whole: how many stand on one side only, each as often as it is held |
  | Parked vehicles against their own brick | each brick's own vehicles as it places them, against the other side's record of them |
  | Church porches, village core | the buildings in the overlap a porch on one side only; the core, if not the same, or kept by one side only where the other holds a building within its reach |

  Ground or land cover whose nodes do not meet the neighbour's is said so. A neighbour that cannot be read is named in the report. The report never stops the
  bake, and the bricks keep their bytes; it is what the owner reads to decide what to
  bake next. Not measured: the coarse grids (far field, panorama, water cells), which
  each bake writes over the published ones as described below, the parked vehicles'
  colours and heights (only the brick holding a vehicle stores them), and the bridge
  groups (their structures are compared).
- **Trees** are scattered on cells fixed to the frame, so their jitter is the frame's; whether
  a tree stands follows the data at its point. Trees within a few nodes of a window's edge
  can differ between two bakes; borders lie well inside.
- **Splitting** a section off is taking its rows: the cell numbers of everything inside a
  cell form one unbroken range, so a section is one contiguous run of each list's rows.
- **Merging** two sections is merging sorted tables; where both have a row for the same
  cell, the newer bake's row is kept, and every row the newer bake does not make stays as
  it was. Publishing a section writes its objects, then the rows of the lists it touches,
  then the index.
- **Coarse cells are baked over.** A coarse cell (the far field, its cover and the water
  cells at level 11, the panorama and the header at level 9) holds one set of grids. A
  bake writes its values over the published ones: within the water's margin (480 m) of
  its own 2 m ground it answers for every node its data holds; beyond, a node keeps the
  published value where there is one and takes the bake's where there is none, and a lake
  the bake finds there takes a dry node. Each bake so answers for the ground it brings and
  keeps what others found beyond it; where two bakes' data disagree beyond both their own
  ground, the first one published stands. A water cell holds its lake's level, not a number
  in a scene's list of waters, so the cells of several bakes go together as they are; the
  list a scene needs is made where they are read. Where no bake has a far field, the
  panorama is drawn.

### Every thing keeps its own number

A building's, a wall's and a tree's look (its colours, its style, its height steps) is
seeded by its place on the earth, found from the brick's metres through its frame
(`scenery_view::look_key`, `wall_key`, `road_view::tree_calls`), as in a scene file. Each
building and tree keeps its own number, stored in the brick with it: the
FNV-1a hash of its footprint's corners (a tree: of its place) in whole centimetres of the
frame (`world::building_key`, `world::tree_key`). It is made from the thing alone, so it
is the same in every bake and in every brick that holds the thing: the church porches are
named by it, and the border report matches the two sides' things. A road's own number, which
seeds its rough surface and the looks along it, is made from the map's ways it was built
from, its kind and name (`world::road_keys`). Its stations, its first sample's number and
its widest formation (`format::RoadPiece`) come from the road as the bake holds it: the
same in every brick of one bake; across bakes, the border report counts the road samples
whose numbers or stations differ.

What a whole scene counted along a road is counted by the road itself:

- the one-way arrows stand every 35 m of the street's own stations from 8 m past its
  first, each at the nearest clear station within 10 m (open, off the junction patches;
  the first one on a patch where there is no other), none within 8 m of an end, one in the
  middle of a street under 18 m (`road_view::arrow_stations`);
- at `low` geometry, sections are paired from the samples at even stations
  (`road_view::road_mesh`);
- the parked vehicles are placed by each brick from its own cut (below).

The church porches are found where the brick is baked and stored by their numbers; the
town signs name their places from the brick's own short list of names.

The look of the online world therefore differs from `v10`'s: almost every building and
tree takes another colour or style, the one-way arrows and the `low` sections stand a few
metres from where `v10` has them, and the parked vehicles are others. The felt rough
patches and the kerbs' jitter are seeded by the road's own number, so they too differ
from `v10`'s and from the scene files of the scene packs; those files keep their look and
their feel.

### Places and starts

Each level-9 cell's header holds the frame, the credits, the sea's level, the box of the
bakes' 2 m ground (the near ground is drawn on it; a bake widens it to hold its own) and
the places of the map in the cell. A place within 300 m of an open road (`START_REACH`, a choice: a
village's middle to its streets) is a start: the globe lists it as a jump point and lands
the car on the road nearest it. A bake writes its places over the header's: those of the
published header inside its 2 m ground are replaced, the others kept. The folder's own
start is the first start by name. Starting from the map's places is a choice open to
revision (a start pose stored per brick is the alternative).

### Parked vehicles by brick

Each brick places its parked vehicles from its own cut and keeps those whose centre lies
in its cell: at the kerbs of its streets, on spots every 7 m of the street's own stations;
at the kerbs of the other roads where they run through built-up ground (2 buildings within
28 m), every 9 m; and in the marked parking rows of the file beside the scene. Every
choice is seeded by the spot's place, so the same data places the same vehicles, and an
edit moves only the vehicles round it. For the physics a brick also carries its
neighbours' vehicles within 32 m. The figures are estimates, `parking::place`.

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
- Each folder's `LICENCE.txt` credits every source whose content is in that set: in `open/`
  the elevation data, in `osm/` the map and the same elevation data, from which the heights
  of roads and buildings, the houses the map lacks, the trees and the carving are made.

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
cells. The look of what is drawn does not depend on where the brick is cut: buildings,
walls and trees are seeded by their places on the earth, roads by their own numbers, roads and their samples drawn from the
whole road's stations, and the church porches, the village core and the town signs'
names come with the brick (`scenery_view::Look`).

## Measured (coast road, 21 December 2026)

18 bricks, 155 felt tiles, 2016 pictures at each geometry; the development server (4-core
Intel i5-6600K), bricks read from a local folder.

| | Size, deflated |
|---|---|
| Map set: 18 bricks (`osm/11`) | 22.7 MB |
| of which repeated by the 32 m margin | 0.9 % (21.42 MB for the cells alone, 21.61 MB with the margin) |
| Heights set: the bricks' 2 m ground (`open/11`), 128 m beyond the cell | 17.2 MB |
| Far field (level 11) and panorama (level 9), both sets | 2.2 MB |
| **The whole road** | **42.1 MB**, against 48.2 MB for the deflated scene file |
| What a `low` player downloads for the whole road | the same 42.1 MB, against 195 MB today |

| Building the pictures | Time |
|---|---|
| A brick made ready to draw (read, physics surface, shared part) | 0.35 s mean |
| A level-15 picture at full geometry, one thread | 113 ms mean (today's bake: 253 ms per 250 m square on one thread) |
| A felt tile's 16 pictures, full geometry, one thread | 1.4 s mean, 32 s at most (the town squares) |
| Where the time goes | 97 % the chunk builder itself; 3 % the physics surface |

The parity check compares the bricks with the reference bake of the same scene in `v10`,
both numbered and placed by the same rules.

| Parity with the reference bake | Low | Full |
|---|---|---|
| Pictures 128 m or more inside a brick | 1532 / 1533 | 1532 / 1533 |
| Pictures within 128 m of a brick's edge (its ground 128 m beyond it) | 430 / 483 | 431 / 483 |
| Felt tiles equal to the reference's | 105 / 155 | |

On an earlier bake, the pictures at a brick's edge came out equal for 287 of 472 at `low`
with the ground 8 m beyond the brick, 381 with 32 m and 440 with 128 m, as made.

The felt tiles the game cuts at a brick's edge hold what the brick holds: 32 m of the map
beyond it, where a `v10` tile held 128 m; the 50 felt tiles that differ from the
reference's are those, and differ in buildings, trees and road samples beyond 32 m. Keeping the road
samples and paved patches to 48 m and the railway to 128 m (above) changed 4 pictures;
the ground beyond the edge made the difference.

A brick's road is drawn as the whole road is: the look carries, for each road of the
brick, its own number, its first sample's number along the whole road and the whole
road's first and last stations. With them a bridge, a tunnel and its lights, a tunnel's
closing wall, a culvert, the median's hatching, the repaired patches, the one-way arrows
and the `low` sections (by the rules above) stand where the whole road puts them; a
scene file drawn whole has no look and draws as before.

`cargo test -p m7-app -- --ignored why_pictures_differ` names, for each picture built
from a brick that differs, the narrowest margin of the brick's cut that gives the
reference's picture. On the coast road at `low`, 53 of the 54 that differ are on a
brick's edge; 17 come out as the reference's with a 128 m margin and 36 with 512 m. They
differ in the terrain's pieces, a wall's layer and a minor road: the 250 m squares of the
chunk builder straddle the brick's edge, and a square's pieces see what lies in the whole
square, more than 32 m beyond the brick. The walls themselves (their backfill, foot and
the ground under them) and the ground set the wheels feel are the reference's there. The
one other, 854 m inside its brick, differs in its ground pieces and comes out as the
reference's only from the whole scene.

The single-file scenes and their parking are unchanged: `7m --selftest` prints the same
lines as on `main`, apart from wall-clock times.

The same bake twice gives the same bytes (Linux, two runs). A tree moved by a metre and
rebaked over the bake before changes only the bricks within 32 m of it, and their
neighbours through a vehicle placed otherwise round it.

## Stages

Each stage merges and can ship alone.

1. **Scene bricks beside `v10`.** The cut without the coarse grids, deflated, the coarse
   levels, the two sets (the heights apart from the carving), each brick's frame from its
   cell, the sorted brick lists, a `v11/` folder written by `--bake-world`, and the game
   reading it with the chunk builder; `v10` stays the default. Nothing in the files names
   a larger whole than a brick: each building, tree and road keeps its own number, the
   roads' arrows and `low` sections follow rules of their own stations, each brick places
   its own parked vehicles, a bake writes the coarse cells over the published ones, and
   the level-9 headers list the places and the starts among them; every border with a
   published brick is measured and reported. Checks: the parity
   check against the reference bake of the same scene; the same bake twice, and on macOS and Linux, gives the same
   bytes; a small edit changes only the bricks within its margin; a section baked alone
   gives the same bricks as the whole road; splitting and merging lists; sizes measured;
   the frame rate and the chunk build times measured on the development machine and on
   the low-end reference machine (an older office PC with integrated graphics and 2
   cores).
2. **Bricks from any sources.** Any set of bricks baked from several source folders at
   once, a region bake as the set of bricks it covers, and `--remove` taking bricks and
   their rows out of a folder.
3. **Every scene in `v11/` and published.** The coast road, the Busa and Etna baked,
   uploaded; the game reads `v11/` by default.
4. **`v10` retired.** The picture-piece code paths and their writer removed; the `v10/`
   folder stays in the bucket for the builds that read it.
5. **Joined borders.** A border whose two sides differ by little is joined at bake time
   in the new bricks: heights and road lines blended across the overlap, each thing kept
   by the brick holding it.
6. **Growing bakes.** A bake that adds the neighbours whose borders it cannot join,
   baked from the same data, until every border fits.

## Non-goals

The baked scene files of the scene packs stay as they are, their look too; how the world
is baked from the source data does not change.
