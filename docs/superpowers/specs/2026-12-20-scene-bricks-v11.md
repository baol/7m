# Scene bricks (v11): the scene's own data, downloaded brick by brick

## What it is

The world scene's online bricks carry the same information as a scene file of format 9:
the ground lattice, the roads and their samples, junctions, structures, buildings, trees,
props, land cover, water and places, each cut to the brick it lies in. The game builds the
pictures from them while driving, with the chunk builder the real-road scenes use today
(`road_view::chunk_tiles`, streamed by `stream.rs`), so a brick costs about what the same
ground costs in a scene file, and a player downloads only the bricks round the car.

Bricks are the cells of the S2 grid the world already uses (`v10`), and the publishing
order stays as it is (children first, directories, the index last); the folder is
`v11/`. Each area has directories of its own, so areas never share a file but the index.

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

**Level 5: one directory per area.** `v10` names a directory by its cell alone
(`5/1314.m7t`), so two areas in one cell share the file and publishing the second one has
to read, merge and rewrite it (the coast road and Etna share `1314`). In `v11` each area
has its own: `osm/5/<token>.<area>.m7t`, listing that area's level-9 cells, its places, its
frame and the checksums of the objects below. Publishing an area writes only its own
files; nothing another area published is read or rewritten. Rebaking an area replaces its
own directories and nothing else.

**`index.m7i`: the one shared file.** It names every area's directories, so the globe finds
an area without a new build. Publishing an area reads it, replaces that area's line and
writes it last; it is a few bytes per area. A publish that finds the index changed since
it read it (its checksum) reads it again and retries, so two areas published at once both
stay listed.

**The globe's pictures from above** stay as they are (level 13, `.top.m7p`): the globe
draws them before any brick is read.

Every object keeps the `v10` naming (cell token, checksum, kind), in the folder of its
licence (below), so an unchanged brick is
neither uploaded nor downloaded twice, and is compressed with zstd (the decoder,
`ruzstd`, is already a dependency).

## Baking regions on their own, and again in part

Areas are baked, published and rebaked independently, and a rebake after an edit changes
only the bricks the edit reaches:

- **Each area's files are its own** (its directories above); the index is the only shared
  file.
- **The same inputs give the same bytes on every machine.** An area's frame is kept as
  fixed numbers in a tracked file beside its window (`data/<area>/frame.json`), written at
  its first bake and read by every later one, instead of being worked out again with the
  platform's `sin` and `cos` (which differ in the last bit between systems and would
  rename every object).
- **A brick depends only on the inputs within its margin.** An edit to the map or the
  ground changes the bricks whose margin it lies in and the coarse cells above them;
  every other brick keeps its bytes and its name, so it is neither uploaded nor
  downloaded again. Publishing an area uploads what is new and rewrites its directories.

## Two sets of files, one per licence

What comes from OpenStreetMap and what comes from open elevation data are kept in separate
files, each set with its own licence file beside it:

| Set | Folder | Licence | Holds |
|---|---|---|---|
| Map | `v11/osm/` | ODbL 1.0, OpenStreetMap contributors | roads and their samples, junctions, structures, kerbed areas, buildings, trees, props, parked vehicles, land cover, water, places; the carving of the ground (below); the directories and the index; the globe's pictures from above |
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
  folder; a brick is one object in each set, read together. The directories list both.
- Each folder's `LICENCE.txt` credits that set's sources and nothing else.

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
| Scene bricks without the coarse grids, zstd | about 45 to 55 MB (the scene file's 41 MB compressed, plus the margins) |
| Coarse ground, levels 11 and 9 | a few MB |
| Pictures from above | 34 MB, unchanged (fetched only by the globe) |
| What a `low` player downloads for the whole road | about 55 MB, against 195 MB today and 98 MB for the scene file |

These are estimates from the measurements above; the first stage measures them.

## Stages

Each stage merges and can ship alone.

1. **Scene bricks for one area, beside `v10`.** The cut without the coarse grids, zstd,
   the coarse levels, the two sets (the heights apart from the carving), a directory per
   area, the area's frame from its tracked file, a `v11/` folder written by
   `--bake-world`, and the game reading it with the chunk builder; `v10` stays the
   default. Checks: the parity check on the coast road; the same bake twice, and on macOS
   and Linux, gives the same bytes; a small edit changes only the bricks within its
   margin; sizes measured; the frame rate and the chunk build times measured on the
   development machine and on the low-end reference machine (an older office PC with
   integrated graphics and 2 cores).
2. **Every area in `v11/` and published.** The coast road, the Busa and Etna baked,
   uploaded, each with its own directories; the game reads `v11/` by default.
3. **`v10` retired.** The picture-piece code paths and their writer removed; the `v10/`
   folder stays in the bucket for the builds that read it.

## Non-goals

The baked scene files of the scene packs stay as they are; how the world is baked from the
source data does not change; the look does not change.
