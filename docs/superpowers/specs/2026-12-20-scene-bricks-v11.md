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

**Level 13 (about 1 km): the scene brick.** One per cell, as the physics brick today, and
the only object a car needs round it. It holds:

- the 2 m ground lattice and the 4 m land cover of its cell plus `GROUND_MARGIN` (8 m), as
  today;
- the roads' samples, junctions, structures, kerbed areas, buildings, trees, props and
  parked vehicles within `MARGIN` (128 m) of the cell, as today: what the chunk builder and
  the physics need to finish the cell's edge;
- the water within `WATER_MARGIN`, as today;
- no copy of the area's coarse grids (the 16 m far field and the 60 m panorama: they
  move to the levels below).

**Level 11 (about 5 km) and level 9 (about 20 km): coarse ground.** The grids the middle
and far views are drawn from, each cut to its cell and built in the game as the real-road
scenes build their far field today:

| Grid | Spacing of its heights | Cell | Heights in a cell |
|---|---|---|---|
| Ground near the car (in the scene brick) | 2 m | level 13, about 1 km | about 500 x 500 |
| Far field and its land cover | 16 m | level 11, about 5 km | about 300 x 300 |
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
  roots (the same numbers on every machine), and stores its coordinates relative to its own
  corner, a whole-metre shift of that frame. Inside the cell the game works in one frame,
  as today, so bricks of any regions join exactly; lengths in the plane differ from the
  ground's by at most about 0.1 % near the cell's edge. Crossing into the next level-5
  cell switches frame, as changing scene does today.
- **A brick is self-contained:** its own data with its margin. It does not record which bake or region made it, so
  merging or splitting sections never changes a brick's bytes or its name.
- **A brick depends only on the source data within its margin.** A section is baked from
  the source data of its cells plus the margin round them; where two regions meet, the
  bricks along the seam come out the same whichever bake makes them, and an edit changes
  only the bricks whose margin it lies in (and the coarse cells above them). Every other
  brick keeps its bytes and its name, so it is neither uploaded nor downloaded again.
- **Borders always match.** A rebake covers every brick whose margin the changed source
  data reaches, including the neighbours just outside the section, so a seam is always
  made from the same data on both sides. Each bake then checks every seam it touches
  against the brick already published on the other side (the ground's shared nodes, the
  roads crossing it) and stops if they differ, naming the neighbours to rebake.
- **Splitting** a section off is taking its rows: the cell numbers of everything inside a
  cell form one unbroken range, so a section is one contiguous run of each list's rows.
- **Merging** two sections or regions is merging sorted tables; where both have a row for
  the same cell, the newer bake's row is kept. Publishing a section writes its objects,
  then the rows of the lists it touches, then the index, re-reading a list and retrying if
  it changed since it was read.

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

A brick read in is handed to the chunk builder on its worker threads, as a scene file's
chunks are today: the picture of a 250 m chunk comes from the scene brick holding it (its
margin covers the chunk's edge work: kerbs, walls, minor roads, trees across the line).
Today's builder takes 86 ms per chunk on average and 350 ms at most on the development
machine, off the frame; the stream keeps a ring of chunks built ahead of the car. The
middle and far views are built from the coarse levels the same way.

The pictures are the same triangles `v10` stores, because `v10`'s picture pieces were made
by the same builder from the same data: a parity check compares, chunk by chunk, the
triangles built from the scene bricks with the `v10` pieces of the same bake.

## Expected sizes (coast road)

| | Size |
|---|---|
| Scene bricks without the coarse grids, deflated | about 45 to 55 MB (the scene file's 41 MB compressed, plus the margins) |
| Coarse ground, levels 11 and 9 | a few MB |
| Pictures from above | 34 MB, unchanged (fetched only by the globe) |
| What a `low` player downloads for the whole road | about 55 MB, against 195 MB today and 98 MB for the scene file |

These are estimates from the measurements above; the first stage measures them.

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
