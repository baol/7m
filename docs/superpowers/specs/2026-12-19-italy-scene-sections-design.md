# Italy as one scene, in sections

A design note for the owner's review. Nothing here is built, baked, downloaded or
measured anew: the figures of today come from the docs, the data folder's notes and the
files on disk (main `e22c2a9`, scene pack 3); the figures for Italy are scaled from them
or are public figures quoted from memory, and are flagged as estimates. This note is also
the note on the scene format in sections that `docs/scene-pipeline.md` leaves to be
written.

## 1. Today

- One scene is one window of one UTM zone, baked whole into one `.m7scene` file (format
  version 8; the Cefalù town branch is at 9), read whole by the game.
- `tusa-cefalu`: window 27 x 5 km (135 km2, UTM 33N), 29.0 km of route and 5.5 km of
  village streets; file 69.9 MB; inputs 292 MB (52 lidar tiles, 4 elevation tiles); bake
  about a minute, 5.2 GB of memory; the loaded game process about 505 MB.
- `busa`: window 9 x 9 km (81 km2, UTM 32N), about 28 km of ribbons (10.1 route, 11.1
  arms, 6.7 streets); file 86.1 MB; inputs 4.6 GB (0.5 m lidar as text); bake 125 s,
  1.9 to 2.5 GB; loaded 552 to 668 MB.
- So today costs **0.5 to 1.1 MB per km2 of window, 2 to 3 MB per km of driven road,
  0.4 to 1.5 s of bake per km2**, and memory of six to eight times the file.
- Coordinates are metres from the scene's own origin in its UTM zone (X east, Z south),
  f64 in the physics; the UTM scale error (0.04 % short) is ignored and said so.
- Already in pieces inside: 256 m chunks streamed round the car (`stream.rs`), the 2 m
  height lattice in 256 m pieces with one node numbering (`lattice.rs`), the ground set
  per chunk (`ground.rs`), a render origin that follows the car (`origin.rs`).
- Still whole: the file, the loading (`scene.rs`, `Scene::from_bytes`), `SceneTerrain`
  (built over the whole scene), and the baker, which fits each road from end to end.
- A region bake (`bake/region.rs`) already bakes a box of a scene in its frame on cropped
  inputs; its header lists what then differs (stations, far field, anything seeded by
  an element's place in a list).
- Per scene by hand: `bake/spec.rs` (route number, ends, areas, arms), `window.json`,
  OSM extracts, orthophoto measurements, feature files, `packaging/scenes.txt`, the scene
  list in `scene.rs`, parked cars, and test records keyed by the file's checksum.

## 2. What "Italy as one scene, in sections" means

**Proposed definition.** One world the car can drive across without a loading screen,
stored as square scene sections, in three levels, each section saying which level it has:

| Level | What it holds | Where |
| --- | --- | --- |
| Far | 30 m heights, land cover, coast, main road lines; drawn only | the whole country |
| Road | today's content along numbered roads (motorways, state, regional and provincial): ribbons, junctions, structures, 2 m ground in a corridor, buildings and walls beside them | grows region by region |
| Town | every street of a place, with its rules and hand-made overrides | places chosen one by one |

**Order of magnitude** (Italy: 301,340 km2, public figure; road lengths are estimates
from memory, to be replaced by a count from the OSM extract: motorways about 7,000 km,
state roads about 30,000 km, regional and provincial about 150,000 km, municipal roads
and streets about 650,000 km):

| | Basis | Figure |
| --- | --- | --- |
| Sections | 4,096 m squares (16 x 16 chunks, 16.8 km2) | about 18,000 on land, 20,000 with coasts |
| Far level, whole country | 1,111 nodes per km2, 3 bytes each | about 1 GB, 50 kB a section |
| Road level, numbered roads | 187,000 km at 2 to 3 MB per km | **0.4 to 0.6 TB**, 5 to 30 MB a section |
| Town level, every street | 650,000 km more at the same rate | 1.3 to 2 TB more |
| Bake, road level | 1.7 to 4.5 s per km (today's two bakes) | 90 to 240 hours of one process; four at once (memory) is 1 to 2.5 days of a hot machine |

**Out of reach**, said plainly: every street of the roughly 7,900 municipalities to
today's standard (Castel di Tusa took eleven hand rounds, Cefalù weeks); national 2 m
lidar (the ministry's survey covers coasts and river corridors, not the country, and is
downloaded by hand in carts of 20 tiles); orthophoto measurement nationwide (no licence,
one regional service); half a terabyte on GitHub releases or a laptop bake of it.
Where there is no lidar, a road's gradient would come from a 10 or 30 m model: such
sections must carry that grade openly, not pass as measured.

**A first useful step** is not the corridor between the two places: Riva to Castel di
Tusa is about 1,500 km (estimate), crosses the zone seam at 12° E and a ferry. It is
the coast road grown section by section in the zone and from the sources it already uses:
the SS113 east of Castel di Tusa towards Sant'Agata (decision 1).

## 3. The architectural changes

**World tiling and coordinates.** *What:* two sheets, UTM 32N and UTM 33N (33 stretched
east over the Salento, 0.07 % scale error there), each cut into 4,096 m sections on the
zone's metre grid; a section id is sheet, column, row. A world position is a sheet plus
f64 metres. Heights stay metres above sea level as f32 (0.5 mm steps at 4,800 m).
Geometry in a section is stored and built relative to the section's corner, so f32 never
sees more than 4 km (today's static meshes are built in f32 world coordinates: 2 mm steps
at 16 km, 12 cm at 1,200 km). Crossing 12° E means a change of frame for the running car
(the two grids are turned about 4° against each other): an overlap band baked in both
sheets and one rigid change of the car's state; left until a drive reaches the seam.
*Why:* both scenes and all lidar are already in these zones, so nothing is resampled and
today's bytes can stay. The alternative, one national projection, has no seam but 0.16 %
scale error and rebakes everything. *Touches:* `geo.rs`, `format.rs`, `origin.rs`,
`sim.rs` (positions), `meshes`/`road_view` (building relative to the section). *Cost:*
small without the seam; the seam is a stage of its own.

**Scene format: a section store.** *What:* an index file (version, sheets, per section:
id, level, pack and byte range, checksum, bake id, terrain grade; places and start
points; courses) and pack files of 8 x 8 sections (32.8 km squares, about 350 for Italy,
under 1 GB each). A section holds the parts of today's file cut to its square, plus a
table of what crosses each edge (road ids, wall and rail ends) by which the game joins
neighbours. Each section carries its own format version, so old and new sections mix; a
version 8 or 9 single file is read as a world of one piece during the change-over, and
`m7-bake` converts one. *Why:* load, download and rebake by the piece. *Touches:*
`format.rs` (new `store` module beside it), `scene.rs`. *Cost:* medium; the format change
the owner's packs and the Cefalù branch must be timed around.

**The baker: section by section, repeatable.** *What:* bake one section from its inputs
plus a margin wider than anything reaches (embankment blends, junction patches, earth
behind walls, graded minor roads; about 500 m, to be measured). Each thing belongs to the
section holding its anchor point and is built from inputs within a fixed distance only,
so two neighbours compute the same road edge, wall and height node to the bit. That ends
three habits: road profiles fitted from one end of a road to the other (they become fits
between fixed anchors: junction nodes and way ids), stations counted from the scene's
start (a road's own id and distance), and looks seeded by list position (seeded by the
OSM id or the position). `spec.rs`'s route, arms and areas become data per region:
"numbered roads are built" is a rule, a town is an entry. A manifest records per section
the code version, every input's checksum and the output's; a section whose inputs did not
change is not baked, and baked again gives the same bytes. Sections bake side by side,
limited by memory. *Why:* without this a country is one bake that never finishes.
*Touches:* most of `bake/` (`mod.rs`, `network.rs`, `road.rs`, `junction.rs`,
`features.rs`, `region.rs`, `input.rs`, `spec.rs`). *Cost:* the largest item; today's two
scenes get new bytes once, so their records are taken again.

**Source data.** *What:* inputs filed per section under `~/Developer/data/maps/` (never
overwriting), listed in the manifest. On disk now: elevation tiles for Sicily and Garda
(8 of about 100), lidar for the two windows, OSM extracts of the two windows,
orthophotos of the coast road. National sources: Copernicus 30 m (free licence, in
use); the INGV 10 m model of Italy (believed CC BY 4.0, to confirm); ministry lidar
where flown (CC BY 4.0, by hand); regional lidar, each with its own licence; the OSM
extract of Italy (ODbL; reading it needs a converter or one new dependency, with its
reason). Orthophoto measurement stays a per-town aid. *Cost:* downloads and licence
checks, each the owner's word (decisions 2 and 3).

**The game.** *What:* a world in place of a loaded scene: the sections within reach of
the car (at most four at 4 km, about what one scene costs in memory today) are read on
worker threads, each with its own `SceneTerrain`; height and road queries go to the
section under the point and follow the edge tables across. Chunk streaming, the ground
set and the render origin stay as they are, fed per section. The far field draws from the
far level. Start points and `--at` names come from the index; `--scene tusa-cefalu`
stays as a name for a start in the world. The minimap draws resident sections and the
far level's road lines. A timed run names its course and the bake ids of its sections; a
saved position is a sheet and metres. Parked vehicles are placed per section from stable
ids. A section not yet on disk is fetched, and the road ends in a barrier until it is
there. 60 fps is the floor: a section's read and index build must stay off the frame
(the ground index alone takes 0.2 s today), measured per stage. *Touches:* `scene.rs`,
`stream.rs`, `sim.rs`, `terrain.rs`, `minimap`, `road_course`, `road_records`,
`parking`, `cli.rs`. *Cost:* medium to large.

**Distribution.** Packages carry a starter region (today's two places, about 160 MB);
the rest is fetched by the pack or the section into the user folder and checked against
the index. GitHub releases allow 2 GiB a file and, as far as I know, 1,000 files a
release: a region fits, half a terabyte is not what they are for, so sections go to a paid
host (decision 4). The
web build today ships one 69 MB file with the page; sections need a host that allows
ranged requests from a page, which GitHub's downloads may not (unverified). The iPad
build needs downloads into its own folder and a size cap.

**Tests and records.** Checks keyed by section and bake id, not by scene file: the
geometric sweep and the drawn-against-felt survey run at bake time on each changed
section and gate it, their result kept in the manifest; the every-street drive runs on
changed Town sections only. The workspace's tests use the starter region and a small
fixed set of sections; GitHub's jobs never bake. One new check: neighbours agree to the
bit along every shared edge.

## 4. Stages

| | Stage | A player gains | Checked by | Effort (rough) |
| --- | --- | --- | --- | --- |
| 1 | Section ids and world positions under today's two scenes; meshes built relative to their section | nothing visible | same bytes, same pictures, self-test lines unchanged | 1 week |
| 2 | The section store; the two scenes converted to sections; game reads sections and old files | faster start, less memory; both places in one scene list entry | converted sections answer every height and road query as the file does | 2 to 3 weeks |
| 3 | Repeatable baking, section by section, with the manifest | quicker scene fixes reaching players | two bakes equal; neighbours equal on edges; records taken again once | 4 to 6 weeks |
| 4 | The coast road grows east towards Sant'Agata: Road-level sections beyond today's window, fetched on demand from the paid host | a longer drive, new each release | sweep of each section; frame rate while sections arrive | 1 to 2 weeks per 50 km, after the data |
| 5 | The far level for the whole country | Italy on the horizon and the minimap | far field against today's panorama at both places | 1 to 2 weeks |
| 6 | The round of Lake Garda; then the sheet seam; wider | two regions joined | a scripted drive across the seam | open |

Each stage merges and can ship alone; stages 1 and 5 do not wait for the others.

## 5. The owner's decisions (19 December 2026)

1. **First region:** the coast road grows east, from Castel di Tusa towards Sant'Agata
   along the SS113. The second region is the round of Lake Garda from the Busa.
2. **National base data** (the OpenStreetMap extract of Italy, the remaining Copernicus
   30 m tiles, the INGV 10 m model): yes, but not yet. Nothing is fetched until the
   owner says when; the INGV licence is read first, and the sizes here are estimates.
3. **Roads where there is no lidar are driven too**, from the 10 m or 30 m model. Each
   section carries its terrain grade, so a gradient that is not measured is not shown as
   one.
4. **Sections go to a paid host.** Which one and its monthly cost are still to be
   proposed, with figures, before stage 4 needs it.
5. **No hand work per town at first.** Towns get what the rules give; hand-made detail
   comes later, crowdsourced or crowdfunded. The feature files and overrides of
   `docs/scene-pipeline.md` are therefore the form contributions will take, and the
   places finished by hand so far (Castel di Tusa, Cefalù, Riva) keep theirs.
6. **The two released scenes may change bytes at stage 3**; records are taken again.
7. **Long bakes run on the cheapest virtual machine** that holds one bake's memory
   (5 GB today). Its cost is estimated and said before the first wide bake.

8. **Host and machine chosen** (part 6 of this note): Cloudflare R2 for the sections, a
   Hetzner CAX41 rented by the hour for the bakes. The accounts, the payment method and
   the domain name are the owner's to create, when stage 3 or 4 first needs them.

Still open: the lidar download for the stretch to Sant'Agata (the ministry's survey, by
cart; about 4 MB a tile, the count from the route's length once the tiles are listed),
and the live prices, to be confirmed on the providers' pages before signing up.

## 6. Host and bake machine: what the prices say (looked up 19 December 2026)

List prices from the providers' pages and price notices, found by web search and not
yet confirmed on the live pages; no account was opened and nothing was bought.

**Host for the sections.** Monthly cost for a region (50 GB) and for the numbered roads of
Italy (500 GB), each with 5 TB downloaded a month (about a thousand players fetching a
5 GB region; an assumption):

| Host | Storage | Downloads | 50 GB | 500 GB |
| --- | --- | --- | --- | --- |
| Cloudflare R2 | $0.015 per GB, first 10 GB free | free | $0.60 | $7.35 |
| Backblaze B2 | $6.95 per TB | free up to three times what is stored, then $0.01 per GB | about $49 | about $38 |
| Hetzner Object Storage | €6.49 flat with 1 TB | 1 TB included, then €1 per TB | about €10.50 | about €10.50 |
| Bunny storage and CDN | $0.01 per GB | $0.01 per GB in Europe | about $50 | about $55 |

*Proposed: Cloudflare R2.* Its bill does not grow with the number of players, which is
the figure nobody can predict; it serves ranged requests and lets a web page fetch from
it, which the browser build needs; it speaks the common S3 protocol, so the sections can
be moved elsewhere with standard tools, and the index names the base address as
`packaging/scenes.txt` does today, so a move is one line. It needs a Cloudflare account
with a payment method and a domain name for the public address (about $10 a year,
estimate): both the owner's to create. Second choice: Hetzner, flat and cheap, but it
raised prices three times in 2026 and reviews report timeouts under load.

**Machine for the bakes.** One bake needs 5 GB today, so memory sets how many run at once.

| Machine | Size | Per hour | Italy's numbered roads (90 to 240 process-hours) |
| --- | --- | --- | --- |
| Hetzner CAX41 (Arm) | 16 cores, 32 GB, 320 GB disk | €0.0657 | six at once: 15 to 40 hours, **€1 to €3** |
| Hetzner CAX31 (Arm) | 8 cores, 16 GB, 160 GB disk | €0.0336 | three at once: 30 to 80 hours, €1 to €3 |
| Large cloud providers | 4 cores, 16 GB | about $0.19 | five to six times as much |
| Oracle's free Arm machine | cut to 2 cores, 12 GB in 2026; idle ones are taken back | free | not dependable |

*Proposed: Hetzner CAX41, rented by the hour and deleted after each bake.* A region is
cents, the country a few euros; the machine's price hardly matters, so the choice is by
memory and by having no contract. What costs more than the machine is the disk for the
source data if the lidar grows past the 320 GB included (extra volumes: price not looked
up). One design consequence: the baker's bytes differ between processor families and
systems (the project's hash checks already match one platform only), so "the same bytes
again" holds per platform. Released sections are then all baked on this one kind of
machine, never some on the laptop and some there, and the manifest records the platform.
