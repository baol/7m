# The world scene: fetching and publishing

Steps 6 and 7 of the world scene's plan (`docs/superpowers/plans/2026-12-19-world-scene.md`;
its design, `docs/superpowers/specs/2026-12-19-world-scene-design.md`, sections 8.7 and
10.4, says what is asked). This document says what was built for them, where it departs
from that design and why, what it was checked with, and what the owner still has to decide.

Status: the game side and the publishing script are built and tested locally. The bucket
is `rattonero-gt` on Cloudflare R2, read by players at `https://bricks.gt.rattonero.com`
(`packaging/world.txt`). The game reads the scene bricks, `v11/` (1.0, 2.6); `v10/` holds the
older objects, which games before it read, and what is said below of directories and pictures
is theirs. The world store (`world_store::read_object`) calls
`world_fetch::Fetcher::get`.

Figures marked *(measured)* were taken on 19-20 December 2026 on an Apple M5 Max, with the
Busa baked from commit `7a94968` (3,121 objects, 1,592 MB). Since `15a1d52` on
`feat/world-scene` (meshfile version 2: the ground, trees, shrubs and masonry stored as
records) the Busa is 610 MB; section 3's cost is from that figure, reported by that
branch. Objects baked before it are version 1, which the game refuses: the first upload is
a new bake.

## 1. In the game: `world_fetch`

One entry point, `world_fetch::Fetcher::get(rel) -> Result<Vec<u8>, String>`: an object's bytes by
its name under the folder of the map format (1.0): a scene brick's (2.6), or in a `v10/` folder
one of the older objects' (`5/<token>.m7t`, `9/<token>.<sum>.far.m7m`, `11/...mid.m7m`,
`13/<token>.<sum>.m7t`, `15/...low.m7m` and `.full.m7m`; the pictures from above,
`9|11|13/<token>.<sum>.top.m7p`, and a directory's list of them, `5/<token>.top.m7l`; the
sum is 16 hexadecimal digits).
A name that is not one of these is refused before anything is read: no other folder, no
`..`.

### 1.0 One folder per map format, every area in it

The scene bricks are at `<base>/v11/` (`m7_scene::bricks::FOLDER`), and an address or a folder
of another version (`.../v10`) is refused up front with the version this build reads. The older
objects were laid out the same way:

The objects live under one folder per map format: `<base>/v10/<level>/<name>`, where 10 is
the world objects' version (`m7_scene::world::WORLD_VERSION`); the folder's name is made
from that constant (`m7_scene::world::version_folder`), so a build reads the folder of its
own format, and a later format's objects go beside it in `v11/`. The version goes up when
the bytes of any kind of object in the folder change: the scene cut into tiles and
directories (the scene format, `m7_scene::format::VERSION`, 10 today as well), the
meshfile, the pictures from above and their lists, the areas' parts and the index. A
folder or an address naming another version (`.../v9`) is refused up front with the
version a build reads. Every area of a format is
in that one folder (the coast road `tusa-cefalu`, the Busa, Etna next), and the game and
the globe show them together. The objects of the earlier layout (`f1/`) are not read.

Below the directories every object is named by its checksum, so two areas' objects never
collide, and their names and bytes are the same as before (`v10/<level>/<token>.<sum>...`).
Only the two objects with fixed names are shared by the areas that reach their level-5
cell (two areas in Sicily share one): a directory (`5/<token>.m7t`) and its list of
pictures from above (`5/<token>.top.m7l`). Each holds one part per area
(`m7_scene::world::AreaParts`): `M7AREAS\0`, `u32` 1, the count, then per part, sorted by
area, the area's name and the part's bytes (a directory: the area's world object, a scene
file holding its frame, start, places and far objects' checksums; a list: a
`topview::TopList`), and the FNV-1a 64 of all before it. Publishing an area merges its
parts into the bucket's (2.2). A bare directory or list (one area's alone, no parts: as the
first areas were uploaded) is read as its area's one part, the area a directory's cell
record names, a list's its directory's (`AreaParts::any`); the next merge into it writes
it with parts.

Beside the levels' folders, `v10/index.m7i` names every directory of the folder
(`m7_scene::world::WorldIndex`: `M7INDEX\0`, `u32` 1, the count, each directory's cell
token, sorted, then the FNV-1a 64): a reader over HTTP, which cannot list the bucket, reads
it first and then the directories it names, so a new area shows on the globe with no new
build of the game. Without an index (a 404) the directories are found as before, from the
places the game knows (`seeds`) and their neighbours. Every merge writes the index again,
after the directories; `7m --check-world` checks that it names every directory there.

### 1.1 Where objects come from

The first that is set:

1. `--baked-url`, then `M7_WORLD`: a folder, a zip of scene bricks (`7m --zip-bricks`), or an
   `http(s)://` address;
2. the scene bricks in `assets/world`, here or beside the program (the packages carry them):
   their `v11/`.

The `base = URL` line of `packaging/world.txt`, compiled into the game, is the bucket (in its
`v11/`). It is read only once the player sets the globe's switch to online: no run asks it on
its own.

An address or a folder given (1.) names the version folder or what holds it
(`world_fetch::version_url`, `version_root`): a bucket's base, or a folder holding `v11/`,
is read in its `v11/`; an address ending in `/v11`, or a folder that holds the bricks'
`index.m7i` itself, is read as given. Another version, `v10/` included, is refused with the
version this build reads (`wrong_version`); the bucket's `v10/` stays for the games that read it.

**A folder** is read as it is: it is the bake's, and the bake checked it (`7m --bake-world`
ends with `--check-world`). Nothing is copied. *Departs from a first reading of the design,
which checks every object: checking a felt tile means inflating it, up to 28 ms for the
largest (measured), and the store inflates it again to read it. Done on every read from a
folder, that would double the cost step 5 is measuring against its 50 ms budget.*

**Over HTTP** every object is checked where it enters the machine, once:

| Object | Checked |
|---|---|
| picture (`.m7m`) | its last 8 bytes are the FNV-1a 64 of the rest, and equal the sum in its name |
| felt tile (`.m7t`) | inflated (`world::object_scene_file`), the scene file's trailer is the FNV-1a 64 of the rest and equals the sum in its name |
| directory (`5/...m7t`) | whole (its last 8 bytes), and every area's part inflated, its scene file whole; its name carries no sum |
| picture from above (`.top.m7p`) | as a picture object: its last 8 bytes, equal to the sum in its name |
| list of pictures (`5/...top.m7l`) | whole (its last 8 bytes), every area's part a whole list; its name carries no sum, and it is asked for as a directory is |
| index (`index.m7i`) | whole (its last 8 bytes), every name a cell; asked for as a directory is |

Checking the whole Busa *(measured, the largest of each kind)*: a directory 0.1 ms, a far
object 0.3 ms, a mid 0.7 ms, a chunk 3.7 ms, a felt tile 27.8 ms.

### 1.1a Finding the directories, and an object's end

A bucket does not list (2.4); the folder's index (`index.m7i`, 1.0) names its directories.
`Fetcher::directories` reads the index first and then every directory it names (one
it cannot read is left out, logged). Without an index (a folder published before it, a
404), it finds the directories by name: from the places the game knows to be in the world
(`seeds`: the world areas' own points, `m7_scene::bake::spec::WORLD`), each one's level-5
cell is asked for, then the neighbours of every directory found, until none is new. A neighbour that is
not there answers 404 (checked on the bucket); any other failure of a neighbour is logged
and taken as none. Without the network (the first directory came from the cache), the
directories in the cache are used, as found before. From a folder: those in it.
*Without the index, the Busa: its two directories and their nine other neighbours, 11
requests a run. Limits of the walk, which the index lifts: a directory across a cube
face's edge is not a neighbour (`Cell::neighbours` gives none there; the Busa's is on such
an edge, 156 km from the nearest ground it has); an area that nothing the game knows leads
to is not found.*

`Fetcher::tail(rel, n)` gives an object's last bytes: of its file when it is at hand,
else by a range request (`Range: bytes=-n`, 206; checked on the bucket), unchecked and not
cached. The globe reads a far or mid object's list of children so (140 bytes of each).

`world_fetch::ready()` says whether this run has a world of its own to open: a folder with its
index, a zip that opens, or an address given to the run. The scene key offers the world then,
or once a world has been opened; else it says why there is none.

### 1.2 Downloads

Native builds use `ureq` 3 with rustls and the Mozilla root certificates compiled in
(`webpki-roots`), the same on every system. The crypto provider is ureq's default,
aws-lc-rs: rustls deprecated its ring provider in 0.23.48. *aws-lc-sys builds a C library;
it built here on macOS; the Linux container, the MinGW cross-build, Windows and iOS have not
been tried with it.*

- 10 s to connect, 30 s for the whole object; objects over 64 MB are refused (the largest
  is 2.7 MB).
- Three tries, 1 and 2 s apart, for anything that may pass on a second try: no connection,
  a cut transfer, a 408, 429 or 5xx answer, bytes that fail their check. Any other answer
  (404: a listed child that is not there; 403) fails at once. A failed object is tried
  again when it is next asked for.
- At most four downloads at once (`DOWNLOADS`), whichever threads ask: the design's four
  download threads, kept as a limit because the store's own threads do the asking.
- A downloaded object is written beside its place as `<name>.<pid>-<n>.part` and renamed
  into place, so a file in the cache is always whole and checked; two threads fetching the
  same object each write their own part and the second rename puts the same bytes.

### 1.3 The cache

`<user data folder>/scenes/world/v11/<rel>`: one folder per map format, so a game of
another format keeps its own (an older game's `v10/` is left as it is, not deleted); the user data folder of `paths.rs` (on macOS
`~/Library/Application Support/7m/`; `M7_HOME` moves it).

- An object named by its checksum is taken from the cache without asking the network.
- The bricks' index and lists (fixed names) are asked for once a run. When one is not had after
  the three tries, the cache's copy is used, `world_fetch::out_of_date()` says so (the top right
  corner reads "offline: cached copy"), and the lists after it come from the cache at once.
- The limit below is each version folder's own: an older game's `v10/` beside `v11/` is neither
  counted nor trimmed.
- An older directory (fixed name) is asked for once a run, with the ETag it was last given
  (`If-None-Match`, kept beside it as `<name>.etag`). A 304 keeps the cached copy; a new
  one replaces it. Without an answer, or with an answer that fails its check, the cached
  copy is used, a warning is logged and `world_fetch::download_at` says so (the HUD's
  scene line shows it). With no answer and no cached copy, `get` fails.
- The cache is kept under `CACHE_LIMIT` (4 GB, the owner's choice): after each
  object is stored, if the cache is over the limit, the files used longest ago are deleted
  until it is at 95 % of it. A file's modification time is set when it is used. Never
  deleted: an object used in this run (asked for, from the network or the cache), which is
  this layer's reading of "never one in use": it does not know what the store still holds.
  When everything left was used in this run, the next trim waits until the cache has grown
  by another 5 % of the limit, so a long drive past the limit does not rescan the cache for
  every object.
- `.part` files an hour old, left by a run that stopped, are deleted when the cache is
  counted.

### 1.4 The web build

`get` cannot wait for the network in a browser. There it never blocks: it hands over an
object that has arrived, otherwise asks for it (`fetch`, with the browser's HTTP cache, which
follows the bucket's Cache-Control) and fails with an error that `world_fetch::is_pending`
recognises: ask again on a later frame. Objects are checked as on native builds. The source
is `packaging/world.txt` only (no environment in a browser). *Compiled for wasm32; never
run: the world store uses threads and does not run in the browser yet, and the browser's `get`
still knows the older objects' names only.*

### 1.5 Tests

`cargo test --release -p m7-app world_fetch`, against a small HTTP server inside the tests
(it can cut a transfer, answer 304/403/404, count requests and connections, and be switched
off):

| Test | Passes when |
|---|---|
| names | the five kinds are read; 14 malformed names, `..` and other folders are refused |
| checks | whole objects pass; another object's bytes, a byte changed inside, a truncation fail; a directory whose area's part is damaged inside, or of the old form (no parts), fails |
| source | `--baked-url` / `M7_WORLD` (folder, http, empty) before the list; a bucket's base and a folder holding `v11/` read in their `v11/`, an address ending in `/v11` and a folder holding the index as given; `v10` refused, its cache untouched; a list with no base gives none |
| clean start | downloaded, checked, cached, no `.part` left; asked again (this run and the next), the network is not asked |
| server off | cached objects and the directory come from the cache, the world is said to be out of date; an uncached object fails; with no cache nothing is written |
| cut transfer | tried again and passes; always cut: three tries, nothing cached, tried again when asked again |
| wrong checksum | refused, not cached |
| missing | a 404 or 403 fails after one request; a name that is not an object's is not asked for |
| directory | asked once a run; the next run sends its ETag and keeps its copy on 304; a new one replaces it; a damaged one is refused and the cached one used |
| cache limit | the oldest unused objects go; one used in this run is spared although it is the oldest |
| concurrent trims | 400 objects stored by 16 threads into a cache of 1 byte: none of them is deleted |
| four at once | 12 threads asking: at most four connections open |
| folder | read as it is, nothing copied, only objects' names |

The concurrent-trim test came from the run below: a trim in one thread deleted an object
another thread had just renamed into place but not yet marked as used (813 objects lost
out of 3,121). Objects are now marked before they are renamed into place.

`M7_WORLD_BAKED=OUT_DIR cargo test --release -p m7-app world_fetch::tests::a_baked_world --
--ignored --nocapture` fetches every object of a baked folder from a local server into an
empty cache (cache limit 1 GiB, so trimming runs), compares every byte, then reads them all
again with the server off. The Busa *(measured)*: 3,121 objects, 1,591.8 MB, fetched and
checked in 2.2 s by 8 threads (4 downloads at once), read again from the cache in 0.2 s.

## 2. In the bucket

### 2.1 Layout and headers

As the design's 10.4, in the folder of the map format (1.0): `<base>/v10/LICENCE.txt`,
`v10/5/<token>.m7t`, and every other object under its level, named by its checksum. The
pictures from above (`m7_scene::topview`, the globe's map) are objects like the others,
beside those of their level: `v10/<9|11|13>/<token>.<sum>.top.m7p`; which there are, a list
beside each directory says, under a fixed name as the directory's: `v10/5/<token>.top.m7l`.
Cache-Control comes from `packaging/world/cache-control.txt` (first matching pattern):

| Keys | Cache-Control |
|---|---|
| `v*/5/*` (directories, lists of pictures), `v*/LICENCE.txt`, `v*/index.m7i` | `public, max-age=300` |
| everything else under `v*/` | `public, max-age=31536000, immutable` |

Content-Type is `application/octet-stream` for objects. `packaging/world/LICENCE.txt` is
`SCENE-LICENCE.md`'s text for the world (OpenStreetMap, ODbL; the Province of Trento's
lidar, CC BY 4.0; Copernicus DEM), with the same open point.

### 2.2 Publishing: `scripts/publish-world.sh`

```
scripts/publish-world.sh [--dry-run [--public]] [--no-check] DIR
```

Scene bricks: 2.6. A bake of the older objects:

An area is published on its own, as it is ready: `OUT_DIR` is one area's bake
(`7m --bake-world ... --bake-out OUT_DIR` writes `OUT_DIR/v10/`), and it goes into the
bucket's `v10/` beside the areas already there.

1. The folder is checked (`7m --check-world OUT_DIR`; `--no-check` skips it).
2. The bucket's keys under `v10/` are listed (paged).
3. The bucket's level-5 objects (directories and lists) are fetched whole **through the S3
   endpoint**, not the public address (whose copies may be five minutes old), into a
   staging folder, and `7m --merge-world OUT_DIR --merge-into STAGE --directories-only`
   merges the area's into them: its parts replace that area's parts, the other areas'
   parts stay as they are, and a directory the area no longer reaches loses its part
   there. A bucket's directory that is not whole stops the run before any upload.
4. An object the bucket holds under the same name must have the same size, or the run
   stops before uploading anything; one it holds is not uploaded again. Objects it does not
   hold are uploaded children first, one level at a time (15, 13, 11, 9), eight at once,
   and each is read back **through the public address**, as a player would read it,
   compared byte for byte (SHA-256) and with its Cache-Control. A level must be whole
   before the next begins.
5. Only then, one at a time and in this order, the licence, the merged directories, their
   lists, then the index the merge wrote (every directory of the staging folder: the
   bucket's and the area's), each when its bytes differ from what the bucket holds (the
   listing's ETag is the MD5 of a single upload) or when the bucket's copy has another
   Cache-Control (its headers asked of the S3 endpoint, `HEAD`), each read back **through the S3 endpoint**:
   their names are fixed, so the public address may serve an older copy for a while, and
   Cloudflare's cache takes no notice of a request's `Cache-Control: no-cache`. A
   directory goes up only after every object it names: a player sees the old world or the
   new one.
6. Nothing is deleted. Objects no longer listed stay (removing them is a later tool).

`--dry-run` lists the bucket, fetches and merges the directories, and prints what would go
up; nothing is written to the bucket.

One publisher at a time: two runs at once would each merge the directories as they found
them, and the second to upload would leave out the first's area.

**Locally**, `7m --merge-world DIR --merge-into OUT` does the same into a folder: DIR's
objects copied into `OUT/v10/` (one already there must have the same size), then the
merged directories and lists written last (each written beside its place and renamed
into it), the objects no directory reaches any more deleted (an area's earlier bake), and
`OUT` checked whole. DIR is only read. DIR may also be a bake of the earlier layout (a
folder holding `f1/`): its objects are the same bytes under the same names, and its
directory and list, which have no parts, are taken as the one area's their cell record
names. `7m --check-world` takes a folder holding several
areas and names them.

**Tools**: objects go up with `curl --aws-sigv4` (curl 7.75 or later) against R2's S3
endpoint (signing region `auto`), so nothing else is installed.

**Credentials**: an R2 API token's S3 key (access key ID and secret), with write access to
the bucket. The script takes `R2_ACCESS_KEY_ID` and `R2_SECRET_ACCESS_KEY` (or, where those
are absent, `S3_ACCESS_KEY_ID` and `S3_SECRET_ACCESS_KEY`) from the environment, or else from a file on the uploading machine (`M7_WORLD_KEYS`, default
`~/dev/7m/.r2-upload.env`, lines `NAME=value`, mode 600, never in git), which it reads as
text and never runs. It passes the key to curl on its standard input, never on a command
line, and never prints it. It warns when the file can be read by others.

**Public access and CORS** are set on the bucket in Cloudflare's dashboard, not by the
script: the public address above (a custom domain on the bucket), and CORS rules allowing
`GET` and `HEAD` from any origin with `ETag` and `Content-Length` exposed (for the web
build). Listing stays private: R2's public address serves objects by key only.

### 2.3 Tests

`tools/test-publish-world.sh` runs the script against `tools/s3-stand-in.py`, a local
stand-in for the part of the S3 API it uses (standard-library Python). The stand-in checks
every request's SigV4 signature and the payload hash of every upload, pages its listings
five keys at a time (or as many as a test asks), and quotes ETags as `&#34;`, as some S3
services do; the listing's fields in R2's order, Size before ETag, which
the script reads in any order. Checked: the order (each level whole, then the licence and
the directories, then their lists, then the index), every key under `v10/`, Cache-Control by key, the licence's bytes, the fixed names read back through the
endpoint and the other objects through the public address, a fixed name held with the
right bytes but another Cache-Control uploaded again alone, nothing uploaded twice (three
pages listed), a new chunk and a changed directory uploaded with the chunk first, a damaged
read-back stopping the run before the directories, a held object of another size stopping
it before any upload, `--dry-run` writing nothing, a wrong secret refused at the listing and
not printed, a bucket of 2,500 keys listed in pages of 1,000 within 30 s, no storage class
asked for, and the keys read from a keys file when the environment has none (the file not
run, the secret not printed, a warning when others can read it; the keys under the names
`S3_ACCESS_KEY_ID` and `S3_SECRET_ACCESS_KEY` too, in the file or the environment; no file,
or half the keys, refused). Two areas in turn: a second area sharing the first's
directory and with one of its own goes up objects first, then the directories (the shared
one holding both areas' parts), then the merged list, the bucket's directories fetched
through the endpoint; the index naming both areas' directories; the first published again with a changed
directory replaces its own part only; the second published again without its own directory leaves it (the dry run
says so and writes nothing), the shared one untouched; a damaged directory in the bucket
stops the run before any upload. Scene bricks: only what the lists name goes up, then the licences, the places, the lists and
the index; a second run uploads nothing; the dry run through the public address needs no keys and
writes nothing; a set without a brick the bucket holds, or with a listed object missing, is
refused before any upload. The last line is `PUBLISH TEST PASSED`. It needs the
built `7m` for the merge (`M7_BIN`, default `target/release/7m`).

The ETag and paging checks came from the first publication to an earlier bucket: it quoted
ETags as `&#34;`, which the script did not strip, so the licence and the directories would
have gone up again on every run; and splitting a page of 1,000 keys with bash's own
replacement took minutes (the stand-in's pages of five hid it). Both fixed; the old script
fails each check.

The whole Busa through the script into the stand-in *(measured)*: the folder's check, then
3,119 objects (1,591.8 MB) uploaded and read back in 87 s, then the licence and the two
directories; every stored object equal to the folder's; a second run uploaded nothing.

### 2.4 The bucket

`rattonero-gt` on Cloudflare R2, endpoint
`https://7ad8be97d9e8197aa41097f9dfe2f775.r2.cloudflarestorage.com`, public address
`https://bricks.gt.rattonero.com`. As of 20 December 2026 its `v10/` held the coast road
(`tusa-cefalu`), the Busa and Etna, with their merged directories and lists, the index
naming every directory, and the licence: 11,861 objects. On 21 December 2026 the Busa was
published again with Arco's centre (from `feat/arco-roads` before its
merge, at the owner's word): 1,864 objects (634.4 MB) up and read back in 4 min 33 s, then
the licence, the two merged directories, the list and the index; the objects of the
earlier bake stay (nothing is deleted). The public address answers 404
for keys not there, which `Fetcher::directories` takes as no directory.

Read through the public address on 20 December 2026 (`curl -sI`, twice each: the index, a
directory, a list, the licence, a felt brick): every answer said `cf-cache-status:
DYNAMIC`, so Cloudflare's edge does not keep these objects today and every read comes
from the bucket. The index answered `Cache-Control: public, max-age=31536000, immutable`,
not the five minutes of the rules above; the publication of 21 December 2026 uploaded it
again with the right one (2.2, step 5), and it answers `public, max-age=300` since. The game itself asks for
the index once a run with its ETag and does not go by its Cache-Control; a browser (the
web build) would. To check still: `Access-Control-Allow-Origin: *` on a request from
another origin, and anonymous listing refused.

### 2.5 Published before

The script and the game were tried end to end on an earlier bucket (20 December 2026):
the Busa, baked from `0565a03` (meshfile version 2), 3,119 objects (632.7 MB), then the
licence and the two directories, every one read back through the public address and equal,
in 4 min 53 s; a second run (`--dry-run`) found nothing to upload (44 s). The pictures from
above, 123 of them (46.2 MB) and one list, went up the same way in 59 s. From an empty
cache the globe listed 111 bricks and 123 pictures and showed the Busa's map. These have to
be published again to `rattonero-gt`.

### 2.6 Scene bricks, `v11/`

The scene bricks (design note `docs/superpowers/specs/2026-12-20-scene-bricks-v11.md`) go
beside `v10/` in `v11/`, written by `7m --bake-world FILE --world-format v11`, in two sets
of files, one per licence, each with its `LICENCE.txt`:

| Path | What |
|---|---|
| `v11/osm/11/<token>.<sum>.brick.m7z` | a scene brick (about 4.5 km): its cut of the scene, 32 m beyond its cell (roads, structures, buildings, trees, props, parked vehicles, land cover; no heights), the carving of its 2 m ground, the parked vehicles as drawn, the look of its pictures |
| `v11/open/11/<token>.<sum>.heights.m7z` | the brick's 2 m ground as measured |
| `v11/osm/11/...coarse.m7z`, `v11/open/11/...coarseheights.m7z` | round a level-11 cell: the far field's carving, its land cover and the water cells; the far field as measured |
| `v11/osm/9/...coarse.m7z`, `v11/open/9/...coarseheights.m7z` | round a level-9 cell: the panorama's carving and the scene's header (frame, credits, start, sea level, waters, places); the panorama as measured |
| `v11/osm/5/<token>.list` | the brick list of a level-5 cell: one row per object under it (cell number, kind, checksum), sorted by cell number |
| `v11/osm/5/<token>.places` | the places of a level-5 cell (JSON, `m7_scene::places`), written with the bricks; asked for once as the bricks are opened, and an address that answers 404 has none: the places of the headers |
| `v11/osm/<9\|11\|13>/<token>.<sum>.top.m7p` | the globe's pictures from above: of each felt tile, each brick and each level-9 cell; a JPEG, or without loss (`7m --bake-top DIR`, 2.7) |
| `v11/osm/5/<token>.top.m7l` | which pictures there are in a level-5 cell, and how they were made; asked for once, and an address that answers 404 has none: its bricks are shown plain on the globe |
| `v11/index.m7i` | the level-5 cells that have a list |
| `v11/osm/LICENCE.txt`, `v11/open/LICENCE.txt` | each set's credits (`packaging/world/v11/`): every source whose content is in the set, so the elevation data in both; a test holds them to `SCENE-LICENCE.md`'s list |

Every object (`m7_scene::bricks::Object`) is deflated and named by its payload's
checksum, so an unchanged brick keeps its name. Publishing writes the objects first, then
the licences, the places, the pictures' lists, the lists and the index, which take the short Cache-Control
(`v*/5/*` reaches `v11/osm/5/` too: a shell pattern's `*` passes a `/`).

`scripts/publish-world.sh DIR` publishes them when DIR is the bricks' folder or holds it as
`v11/`. It is checked first (`7m --check-bricks DIR`: the index, the lists, every object they name
under its own checksum, the places, the pictures and the licences). That does not look at what the bricks show:
before a set goes up, `M7_WORLD=DIR cargo test --release -p m7-scene --test buildings` holds it to
the recorded number of buildings of every brick. DIR is the whole set to be online: what its lists name goes up, an object no list
names stays behind, and a cell the bucket's lists hold and DIR's do not stops the run before
any upload. `--dry-run --public` asks the public address about each file instead of the S3
endpoint and needs no credentials.

The game reads `v11/` from the bucket, or from what `M7_WORLD` or `--baked-url`
gives (1.1); downloads go into the cache's `v11/` (each object checked against the checksum in
its name and kept; the index and the lists asked once a run, the cache's copies used when
the address does not answer).

### 2.7 The globe's pictures of scene bricks

`7m --bake-top DIR` draws them into a folder of bricks and touches nothing else there. A
tile's picture comes from its brick and the coarse cells round it (`Bricks::draw_from_above`):
the brick's own pieces, the middle view's coarse ground where the brick has no 2 m ground,
the lakes and the sea, and the lot's deck, which the game draws and no brick stores. A
brick's picture is its sixteen tiles' made smaller; a level-9 cell's is put together from up
to sixteen bricks. So it is run last, on the finished folder, and again after any brick is baked anew: it
writes every picture and list and removes the older ones. The list keeps the checksum of the
brick list it was made for: `--check-bricks` names pictures of other bricks, and
`publish-world.sh` stops when the bucket has pictures and DIR has none. The bricks do not
need them: a folder without pictures passes the check, and
they can be uploaded later when the bucket has none of its cells yet.

`--top-picture HOW` says how they are written; the list keeps it (`topview::Made`), and each
picture's file says how to read it, so the game needs no setting.

| `HOW` | Pictures of the coast, the Busa, Etna and the lot (124 MB of bricks) |
|---|---|
| `lossless` | 169.9 MB |
| `lossless,256` | 48.5 MB |
| `jpeg:75,512` (default) | 17.4 MB |
| `jpeg:75,256` | 5.0 MB |

Measured on 25 December 2026, drawn in 50 s on an M5 Max; with the lot's deck and the far
ground's colours of the same day the default makes 17.9 MB. From 6 km up a 256-pixel side is
plainly softer; JPEG 75 is not told apart from `lossless` from 6 and from 40 km. So the
default, JPEG 75 at full resolution, is the setting the scene's pictures are made with.

## 3. What it costs

Cloudflare's R2 price list (Standard storage), read on 20 December 2026:

| | Price | Free each month |
|---|---|---|
| Storage | $0.0185 per GB a month ($0.015 for subscriptions begun before 2027, until 15 March 2027) | 10 GB |
| Writes and listings (class A) | $4.50 per million | 1 million |
| Reads (class B) | $0.36 per million | 10 million |
| Egress | free | |

For the Busa at 610 MB (full chunks 372 MB, `low` 168 MB, tiles 68 MB, distant view
24 MB; as reported for `15a1d52`) with its 3,246 objects:

- **Storage**: inside the free 10 GB.
- **Publishing**: a full publication is about 3,300 writes and a few listings, and the
  same number of reads back; well inside the free requests.
- **Players**: no egress charge. A player who drives everywhere reads each object once
  (about 3,000 reads), after which the cache serves it; the free 10 million reads a month
  are about 3,000 such players.

So: nothing a month while the world stays under 10 GB and the reads under 10 million.

## 4. Decided and open

Decided: uploads with curl, the bucket `rattonero-gt` on Cloudflare R2 read at
`https://bricks.gt.rattonero.com` (`packaging/world.txt`), the keys in a file on the
uploading machine, and a cache limit of 4 GB (1.3: how much of a player's disk the game may
fill with world objects before it deletes the oldest).

Published: the coast road, the Busa and Etna in `v10/` (2.4). `v11/` goes up before a game that
reads it by default is released.

## 5. The game and the bucket

Built (20 December 2026, on `feat/world-scene-viewer`, which holds this branch).

- `world_store::read_object(root, rel)` fetches (`Fetcher::get`) when `root` is a
  download's cache, and reads a baked folder as it is otherwise. `World::open` finds the
  directories by name (1.1a) and reads the far objects side by side.
- `--baked-url` and `M7_WORLD` mean the same everywhere (1.1): a folder or an http(s)
  address, read in its version folder, or a zip of scene bricks. The user data folder's world is the cache,
  `scenes/world/v11/`.
- A world in the game is one area of the folder, on that area's own frame
  (`world_store::World::open(folder, area)`): its directories' parts of that area, its far
  objects, the ground round its start. `--scene world` opens the first area of
  `m7_scene::bake::spec::WORLD` the folder holds, else the first by name: of scene bricks,
  whose regions are named by their cells, the index's first (Sicily before the Busa). A jump
  from the globe to a place of another area (`globe_jump::area_for`: the region of scene
  bricks whose bricks hold the place's level-11 cell, however far from its frame's origin;
  of format v10, the area whose frame's point is nearest, within the 16 km one frame
  reaches) opens that area as a scene
  switch does: its frame, its ground and obstacles; the globe lists every area's bricks,
  places and pictures.
- Bricks of one level-5 cell share one frame, so a bake into a folder that already holds
  bricks in a level-5 cell uses the frame the folder has there, and its bricks join that
  region. The lot's platform (`7m --bake-lot`, `lot_brick::frame_for`) is baked that way:
  into an empty folder, or one with nothing in its cell, it is a region of its own in its
  cell's frame (area `lot`). Into the coast-and-Busa pack, whose Busa region holds bricks
  in the lot's cell 477c in cell 4784's frame, it is one more brick of the Busa's region,
  in that frame: the region keeps its name, the lot is one of its places (G stops there),
  and the deck lies 311 km from that frame's origin. Heights are above the geoid in every
  frame (the earth's curve is not baked), so the deck is as level there and its ground the
  same to the bit (`lot_brick_in_a_joined_frame_is_the_same_deck`). Its sea is its own
  header's: each level-9 header keeps the sea level its bake gave it. The "out at sea"
  refusal reads the sea of the far cell at the point; only the sea surface round the car
  uses a reach: it is drawn at the highest sea of the far cells within its 60 km
  (`World::sea_within`). So the Busa stays without a sea (`lot_brick_keeps_its_sea_to_itself`).
  The lot is baked last: a scene baked into a folder where the lot's platform is already a
  region of its own in 477c, and whose far field reaches there, is refused (one frame per
  level-5 cell), with words that say so. A
  region whose far cells lie in more than one level-5 cell has a directory for each
  (`Bricks::directories`, the start's cell first), so `World` lists and reads its ground
  in all of them: the deck's in 477c as the Busa's in 4784.
- The globe reads the world through the same source, in the background
  (`globe_world::Run`): a tile is on this disk when its object is in the folder or the
  cache; a tile that is not is fetched when it is driven to.

*Tried on the earlier bucket from an empty cache (M5 Max, a home line): `7m --scene world`
opened the world in 4.9 s (2 directories, 33 far objects, 16 mid objects and 24 bricks round
the start) and drove at Riva with 54 MB in the cache; the globe then listed 111 bricks, 24
of them on disk, in under 4 s for the whole run; a jump to Arco, whose bricks were not on
disk, put the car on its road 10.2 s after Enter, the cache then 90 MB.*

**The pictures from above** (2.5): `7m --bake-world` makes them now and
`7m --bake-top DIR` adds them to a folder baked before; `scripts/publish-world.sh DIR`
uploads them with their levels and the list with the directories.

Open:
- An offline start with nothing cached waits out the tries of the first directory
  (10 s to connect, three tries) before it says no.
- The store has two reading threads: of a download, the tiles round a place come two at a
  time (the 10 s of the jump above).
- Not run: the full check round, the web build in a browser, a reviewer.
