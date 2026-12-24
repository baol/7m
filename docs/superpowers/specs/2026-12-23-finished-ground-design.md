# Finished ground in the bricks

## What it is

The bake shapes the ground once, stores it finished in the bricks, and the game reads it. The
wheels, the picture and everything placed on the ground use the same stored surface. A place is
put right by a rule in the baker and a new bake of the few bricks it touches.

Bricks (format v11) become the one format of every scene: a pack is the bricks it needs, zipped,
and the same bricks are used in packs, in local runs and online.

The first place it puts right: Via Giacomo Matteotti at the Busa, where the bank of the road above
lies over the road's own surface.

## What a brick stores

| Ground | Stored as |
|---|---|
| Open land and banks | heights every 2 m, in whole centimetres, as today |
| Roads | their cross-sections, as today |
| Junctions, squares and other paving | their 0.5 m height pieces, as today |
| Squares of the 2 m grid that a made edge crosses | **the exact cut**: its faces, each with its surface kind |
| Bridge decks and tunnel floors | a second layer, with the ground or the road below or above them kept |

- **Why the cut is stored:** where a bank meets a road, a height read from the 2 m grid alone is more
  than 5 cm off at 37 % of the points (coast road, pack 6; at 0.5 m still 10 %). The cut gives the edge
  to 1 cm.
- **Roads need no faces of their own:** a road is a gentle curve in height between two sections, 1 m
  apart, and a cut face is straight. Over all 103,500 stretches of both scenes the two differ by at most
  8 mm, and by at most 1.6 mm in 99 of 100 (measured, pack 6).
- **Tiny faces:** one under 1 cm² that lies off its plane is joined to a neighbour, or carries a mark
  that it is drawn and not solid, so that it catches no car.
- **Licences stay apart:** the heights as measured stay in `open/`. The banks (finished minus measured)
  and the cut faces come from the map and go in `osm/`.
- **A version number on the brick:** a finished brick is object version 2. The game reads 1 and 2 side
  by side, brick by brick. A build that knows only version 1 refuses a finished brick, where it would
  otherwise add a second bank. The brick lists and the index keep their form.
- **Coarser levels** (16 m and 60 m) are made from the finished ground.

### Size

Pack 6, deflated as the bricks are.

| | Coast | Busa | Basis |
|---|---|---|---|
| Banks written into the 2 m heights | 0.65 MB | 0.41 MB | measured, with a simplified bank |
| Corners of the cut | 0.33 MB | 0.26 MB | measured |
| Faces of the cut | 0.29 to 0.58 MB | 0.23 to 0.47 MB | ESTIMATE: 2 faces a corner, 1 to 2 bytes each |
| **Together** | **1.3 to 1.6 MB** | **0.9 to 1.1 MB** | |
| Against today's scene file, deflated (47.8 and 55.5 MB) | 2.7 to 3.3 % | 1.6 to 2.1 % | |

Still to be counted: the cut at walls, tunnel mouths, level crossings and minor roads, and the second
layer. The budget is 5 %. It is measured once against today's scene files; after that each pack is
measured against the last released one.

## The baker's order

Lines are chosen first, then the ground is shaped, then things are placed. Every height of a thing is
read last, from the ground as stored.

1. **The measured ground**, with the baker's carving.
2. **Wall lines and their tops**, since the ground behind a wall needs them.
3. **Each road's own surface.** A road wins over another road's bank.
4. **Two surfaces of one rank** over the same ground: the road type decides; the same type blends by the
   distance to the two centre lines.
5. **Banks**, from the road's edge to the ground: slope 0.65, near vertical at a retaining wall, giving
   way to every made surface.
6. **Minor roads** over banks, the railway's bed over minor roads, roads over the bed.
7. **Junctions** over the roads, fading over 6 m into the road they lie on.
8. **Under decks and over bores:** the ground stays below a deck and above a tunnel's roof.
9. **Earth behind walls**, 2.4 m wide.
10. **The cut:** the surface that is cut takes the height of the one that cuts it.
11. **Pavement slabs and platforms.**
12. **Things:** walls' feet, rails, signs, posts, trees. A sign first gets a spot clear of walls.

The slopes, widths and fades are the game's present ones (`terrain.rs`, `backfill.rs`), moved.

This order should put right 36 of the 56 baked things that fail the standing test on pack 6 (by
reading, not run). Three of the rest are right as they are, and 11 stand in a wall and are cured by the
sign's spot or its counterpart for a rail. Sign 275 at the Busa and five walls 4 to 15 cm in the air
have no known cause yet; the standing test names what is left.

## What one change touches

| Change | Reaches | Basis |
|---|---|---|
| A bank, junction or wall rule at one place | bricks within about 150 m | 24 m of bank beyond the 128 m of ground a brick keeps past its edge |
| A road or a house added or removed | bricks within about 1 km | 2 m ground is kept within 500 m of a road, a house or a minor road, in 256 m squares |

- **Baking chosen bricks:** the baker takes a list of bricks, reads the whole map and the heights
  up to 1.3 km beyond them, keeps the roads, bridges, tunnels, railway and lakes that reach them whole, and writes those bricks into a folder that already
  holds their neighbours.
- **Proof:** a brick baked alone has the same bytes as in the bake of the whole scene. On the coast, 9
  bricks 1 km inside two separate bakes agreed to the byte (22 December); seven bricks baked alone, three at
  the Busa and four on the coast, had the bytes of the whole scenes with 25 to 79 % of the ground read (24
  December).
- **The same bytes from any window** take three rules in the cut: surfaces of one rank are cut in the
  order of the map's own numbers; corners within 1 mm are joined counting from a fixed place; every
  corner is rounded, to 1/8192 m. The cut runs over the whole window at once, so it has no borders
  inside to repair.
- **Where a new brick meets an old one**, roads join as before, and a bank across the border can step (20 to
  30 cm in the worst 1 %, ESTIMATE). Once both are baked there is none: both store the same heights.
- **At the Busa** the two bricks of the stretch meet their unbaked neighbours along about 910 m of road, none
  of it nearer than 2.4 km to the stretch (measured, pack 6). With `478213c`, `478216c` and `4782174` baked
  too, every Busa brick that has a road is new, and no step is left there.

## What the game reads, and what leaves it

- It reads the stored surface: which face or square is under a point, its height, slope and surface.
  Wheels, car body, picture and placement ask the same question.
- For finished bricks it computes no bank and makes no cut. That code goes once no brick or file needs
  it: about 230 lines in `terrain.rs` and up to 60 in `road_view.rs` (counted by reading).
- The one-ground trial has the making of the faces (about 390 lines) and the cut (about 600). Both come
  into the baker from there, with the three rules above. About 300 lines of reading come into the game,
  used where a square holds cut faces; everywhere else it reads the 2 m heights.

## Places, G and the lot

- **Places:** each pack carries one small list per level-5 cell beside that cell's brick list: name,
  kind, position, heading, starting brick, and whether G stops there. The baker writes it from the map,
  with a hand-edited file to add, move, rename or hide a place. G goes from place to place, and a place
  is offered when its starting brick is there. Challenges add their own start boxes from their data
  files as the game runs.
- **The lot** becomes a place like any other, from an overrides file: a rectangular industrial platform
  in the Adriatic with an open edge a car can drive off. It stands in the middle of brick `477d1ac`
  (44.6992 N, 13.2202 E) and takes one brick. The loop, the yard and the training area stand on it.
- **The platform's shape** is our own, after a real offshore platform. The deck is as large as the lot
  needs, 800 m by 410 m, and stands 90 m above the water. The legs and the boom follow the deck's height
  in the proportions read off a photo, to about a tenth: legs 0.04 of the height thick, a lattice boom
  rising 1.3 times the height above the deck. The legs stand 0.4 of the deck's 410 m side apart:

  | | |
  |---|---|
  | Deck above the water | 90 m |
  | Legs | about 4 m thick, 160 m apart |
  | Boom | about 120 m above the deck, 100 m out from its corner |

- **The lot's kerbs and shaped pieces are finer than any grid** (kerb faces 12 mm wide), so the overrides
  file gives them as exact shapes and lattices, and the brick stores them so, with obstacles and cones
  in their written order.
- **The self-test stays the same to the bit:** it reads that record in the lot's own metres. The
  roadster's trace runs on ground of its own and is not affected. The lot's brick ships inside the
  program, so the lot is there with no pack.
- The platform's brick has its own level-5 cell and so its own metres; it is a pack folder of its own.

## Stages

Each stage merges and ships alone, with main, the release and the online bricks working together.
Machine minutes are single runs; lines are ESTIMATES.

| | Stage | Lines | Machine |
|---|---|---|---|
| 1a | **Chosen bricks, and things placed last.** The baker takes a list of bricks and gives the same bytes from any window; every height is read last; signs stand clear of walls. Bricks keep version 1 | +350 to 500 | full round 30 min |
| 1b | **The finished ground.** The bank rule, the order above, the cut, version 2, and the game reading both versions | +1,100 to 1,400, about 1,300 lines of the trial as the start | full round 30 min |
| 2 | **The Busa bricks:** the two of the stretch alone (`478210c`, `4782114`), then their three neighbours with roads, into a new folder beside the old | none | 3 to 5 min for the two; 10 min for the whole Busa, the proof |
| 3 | **The check** (below) | +100, tests | 20 min |
| 4 | **Every v11 brick baked again** | none | coast 11, Busa 10, Etna 2, cutting 1: about 25 min |
| 5 | **Packs as brick zips**, read by the game beside the scene file | +200 to 300 | full round 30 min |
| 6 | **The places list and G** | +300 to 400 | full round 30 min |
| 7 | **Releases, the fetch script and the browser version** on the zips | +150 to 300 | full round, and one release run |
| 8 | **The scene file goes:** edit loop, tools and tests move one at a time, then its reader and the game's bank rules are removed | -600 to -900 | full round 30 min |
| 9 | **The lot as a platform:** the lot first, then training area, loop and yard | about 5,600 lines leave the game or move to the baker; new code to be sized | full round for each |

- **Beside the one rendering pipeline** (`2026-12-23-one-pipeline-design.md`), which reworks the drawing in
  `road_view.rs`, `stream.rs` and `world_view.rs`: 1a goes before it, 1b after it and on top of it.
- **Near and mid pictures (1b):** near draws the stored faces, on every quality level. Mid, which `low`
  uses from 50 m on, draws the plain 2 m heights, and the faces too where those heights would stand over
  the road's edge. Checks: no ground through a road in the distance; where near meets mid, the skirts
  cover the height difference; `low`'s triangles against the 400,000 target and the 450,000 limit.
- Stages 1a to 4 show in the world scene with v11 bricks. The game starts with the scenes it has today,
  and the online default stays v10 until it is switched.
- **Why 1a and 1b, and no finer cut:** 1a is useful by itself, since things stand right in every brick
  baked after it. In 1b the version and the cut go together: a brick with finished heights and no cut
  would be more than 5 cm off at a third of the points along its road edges, worse than today.
- **What the trial's cut still lacks, and where it is done.** All of it is new work, and the lines of 1a
  and 1b include it:

  | | Stage |
  |---|---|
  | Two surfaces of one rank (rule 4) | 1b, with a test of two roads of one type side by side |
  | A junction's fade into its road (rule 7) | 1b; simulated so far: 74 points put right at the Busa, 9 on the coast |
  | A deck ranks below the roads (rule 8) | 1b, with a test at a bridge |
  | The same bytes from any window: map order, a fixed start, every corner rounded | 1b, with a test of one place in two windows; proven at the Busa in 2 |
  | Open edges: 12.9 m at the Busa, 55.1 m on the coast | 1b: none in the two bricks by 3, none in either scene before 4 |

- Before stage 4, the comparison of packs and v11 bricks is finished, since the ground then differs on
  purpose.
- The zip stores its files as they are: bricks are deflated already, and deflating 80 of them again
  saved nothing. Each pack has its own folder.
- In stage 7 the browser version reads a zip in memory without threads. It is the least known part and
  starts with a trial.
- The bakes run on the build machine.

### The check of stage 3

- The stretch driven both ways, with no lean or sag of the road.
- Two pictures before and after, from the same spots: 101460.9, -8945.3 facing -43 and
  101586.6, -8814.8 facing 92.
- Guard rail 31 stands on the ground.
- Inside a junction, a lane keeps its road's own surface wherever no other road's asphalt overlaps it. The
  case: Via Giacomo Matteotti beside a road up to 3.6 m higher, 101598.7, -8781.2 to 101623.5, -8761.5,
  where the junction's paving lifts the left lane by up to 1.18 m today. The rule is the junction's
  (`bake/junction.rs`), and it is in before the Busa bricks of stage 2.
- The ground stands at a retaining wall's foot on its low side and at its head on the high side. The cases:
  the walls beside Via Giacomo Matteotti (101592, -8864 to 101624, -8763, and at 101553, -8902) and beside
  the SS113 (-67632, -36274), where the felt ground stands up to 1.3 m over them today.
- A mapped retaining wall is stood on the finished ground: at (101593.2, -8855.3) beside Via Matteotti the
  mapped wall's top (207.85) and the made wall's (204.85) meet with a step of 3 m today, the ground under
  the mapped one being too high. Where a mapped wall holds a higher road, its head is at least at that
  road's edge, whatever the ground at its foot.
- Whether a bank fits is asked with the ground between the two verges, where the bank starts
  (`terrain::bank_fits`), by the wall rule and by the ground alike.
- The ground beside Via Candeloro at Cefalù (-88561.4, -40097.3) falls away from the street's edge
  (`village_ground_beside_streets`), with a pedestrian street 0.5 m higher beside it.
- The same check at Via Torrazza (-68415.4, -36168.5), where the ground stands 0.3 m over the street today.
- The standing test at 4 cm, pointed at bricks.
- The joins: no step on or beside a road between the five Busa bricks. After stage 4 the border report is
  empty of steps everywhere.
- The two bricks baked alone, before their neighbours, against the same two from the whole Busa, byte for byte.
- Frame rate, and the time to make a brick ready (0.35 s today), before and after.

## Decided (23 December 2026)

- The platform's deck stands 90 m above the water.
- A car that falls in the water makes a splash and is put back on the deck. This is new: the game has
  nothing for a car in water today.
- G stops at towns, villages and challenge starts. Hamlets are on the globe and reached by name.

## Non-goals

- Every triangle of the ground stored as faces (39 to 40 million a scene).
- Uploading anything, or changing what the game starts with: each is a decision of its own.
