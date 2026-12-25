# The car models in the repository: sources and files

Design note, 24 December 2026. Measured on the models as they stand. "Train 6a" below is the planned
work that makes the Blender cars the ones the game draws by default.

The cars are made in Blender by scripts. The scripts, what they start from and the files the
game reads go into the repository, so a clone holds everything a car is made of, one command
makes it again, and a change to a car is reviewed like any other change.

```
 models/cars/bus/                        assets/models/cars/bus.glb
   build/001-build.py   ── build.sh ──▶    the one file: driven, parked,
   start.glb               (Blender)       on the desktop and on the web
   built.txt  ◀── checksums of both ──▶
```

## What is decided here, and why

| Question | Answer | Reason |
|---|---|---|
| Source of truth | the build scripts; until stage 5, also the starting file, for some parts of five cars | every car is already built that way; a script's change can be read in a review |
| The `.blend` | made by the build, in `target/models/`, not tracked | the build makes it again; it would be most of the history's weight |
| The `.glb` | tracked, one per car, in `assets/models/cars/` | the game compiles it in, and building the game needs no Blender |
| Storage | plain git | 50 changed car files add about 1.1 MB |
| Licence | MIT or Apache 2.0, at the user's choice, as the code | one rule for the whole repository |
| Does the `.glb` match its source? | `built.txt` beside the scripts, held by a test | no Blender in the paid jobs |

### The scripts are the source

Tested on 24 December 2026 with Blender 5.3.1 on macOS (ARM): each of the ten cars and the
figure, built again from its scripts, gives its `.glb` byte for byte. The `.blend` does not
come out the same twice, so it cannot be held to anything.

A car is still opened, looked at and tried out in Blender: `models/build.sh --open bus` builds
the `.blend` and opens it. What is kept of a change made there is written into the script: a
bumper dragged 2 cm down stays when the 2 cm are in `001-build.py`.

**The exception: the starting files.** Eight builds open an earlier state of their car, a mesh
file that no script here writes; the sports and the wedge saloon read the saloon's for its
materials. Compared part by part with the finished cars, this is what still comes from it:

| Car | Shape taken from the starting file | Triangles | Besides |
|---|---|---|---|
| city car | the cabin and its trim, partly reshaped; steering wheel, lever, speedometer needle, roof rack, nose guard, the roof's linings and opening rim | about 3,300 of 7,214 | places, materials |
| cup hatchback | steering wheel, lever, rev counter's needle, five shift lamps, cabin trim | 724 of 2,841 | places, materials |
| hatchback 4x4 | steering wheel, rear axle | 400 of 2,372 | places, materials |
| saloon | rear axle | 128 of 2,514 | places, materials |
| bus | speedometer dial and needle | 176 of 2,399 | places, materials |
| roadster, la Codamozza, la Scatoletta | none | 0 | places, materials |
| sports saloon, wedge saloon | none | 0 | ten and nine of their materials |

"Places" are where the wheels stand, with their camber and toe, and on most cars the driver's
eye, steering wheel, dials and lever. The figure is built from nothing.

So `start.glb` is tracked as a source, listed in `built.txt`, and each car's `README.md` names
what it holds. **Stage 5 ends the exception**: places and materials become numbers in the
scripts, and the steering wheels, dials, needles, lamps, levers and axles above are written by
script, in the shape they have now, within 0.01 mm. La Scatoletta then calls the 4x4's
steering-wheel function, and both cars that read the 4x4's eye have it as numbers. Then the
source of a car is its scripts, without a remainder. The city car's cabin is the large part of
that work and comes last; its accepted shape is the measure.

Seven files serve the ten cars: the saloon's also serves the sports and the wedge saloon, la
Codamozza's also la Scatoletta. Six are `.blend` files and become `.glb`, as the saloon's is.
Tried on all six: la Codamozza and la Scatoletta come out byte for byte, the other five cars
within 0.00003 mm, triangle for triangle.

**What one car reads from another.** From a `.blend` in the middle of the 4x4's build, la Codamozza takes the driver's eye, and la
Scatoletta the eye and the steering wheel (380 triangles). They read the 4x4's export in its
place. Tried: the same bytes, and within 0.00001 mm. Their `in` line for it must equal the
`out` line in the 4x4's `built.txt`; the test compares the two lines, so it holds from stage 2,
before the export itself is tracked.

| | Files | Size | In a git pack |
|---|---|---|---|
| Scripts and shared steps, without the picture scripts | 10 cars, 5,900 lines | 0.41 MB | 0.14 MB |
| Starting files, `.glb` | 7 | 1.50 MB | 0.33 MB |
| Exports: the 8 cars the game knows, and the figure | 9 | 1.25 MB | 0.30 MB |
| **Tracked in all** | | **3.2 MB** | **0.77 MB** |
| The `.blend` files, for comparison | 11 | 1.9 MB | 1.47 MB |

(The repository's own pack is 237 MB.)

### What the history costs

Measured by committing the kept states of six cars one after the other and packing them:

| | A change costs (average; range) | 50 changes |
|---|---|---|
| `.glb` | 23 KB; 9 to 43 | 1.1 MB |
| `.blend` | 147 KB; 110 to 239 | 7.3 MB |

A `.glb` packs well because its unchanged parts keep their bytes. A `.blend` is compressed by
Blender, so git stores it nearly whole each time. 50 is a year of about one changed car a
week, an assumption; so far a car has had three or four kept states.

To keep it small, a `.glb` goes in when the car is accepted: trials stay outside, and one pull
request brings one new state of a car.

**Large-file storage (Git LFS)** would cost nothing at this size: GitHub includes 10 GiB of
storage and 10 GiB of downloads a month, then asks $0.07 per GiB a month and $0.0875 per GiB
downloaded. 1,000 checkouts of 1.25 MB are 1.2 GiB, $0.10 if nothing were included. It would
cost convenience: every clone and every job needs its extension, and without it the game
compiles in a pointer in place of a car. It is worth its price from hundreds of megabytes up.

### How a file is known to match its source

`models/build.sh bus` runs the car's scripts in order, then the shared check (windows on their
frames, no face seen from behind from outside), and only when all has passed writes the `.glb`
and `built.txt`:

```
blender 5.3.1
in   <sha256>  models/cars/bus/build/001-build.py
in   <sha256>  models/cars/bus/start.glb
in   <sha256>  models/shared/clean.py
in   <sha256>  models/shared/check.py
out  <sha256>  assets/models/cars/bus.glb
```

Every file the build reads is an `in` line, those of other cars too. `build.sh` lists every
script of the car's `build/` and of `shared/`, so none is forgotten, builds the cars in the
order the lines ask for.

`built.txt` takes the place of `packaging/models.txt`, whose test and checksum function it
uses; no dependency is added.

**Known open backs.** The shared check passes the faces an accepted car is known to leave open,
listed one by one in its script: bus 54, cup hatchback 36, city car 12, la Codamozza 6,
saloon 6. The hatchback 4x4, the sports saloon, the wedge saloon and la Scatoletta pass with no
list. The roadster is the one still to settle: its windscreen's edges stand 22 to 25 mm off the
body, which the check takes for a gap; a screen in a thin frame of its own needs its own rule.

| Where | What it finds | Cost |
|---|---|---|
| `cargo test`, in the jobs and locally: the checksums of `built.txt` | a script changed and the car not built again; a script not listed; a `.glb` replaced by hand | under a second (estimate) |
| `cargo test`: the reader and the contract, as now | a wrong name, a wheel off its place, too many triangles | as now |
| `cargo test`: windows flat and their corners on the body | a hairline gap | a few seconds (estimate) |
| locally, `models/build.sh --check`: builds every car and compares | a `built.txt` edited by hand; a new Blender that builds otherwise | 1 to 8 s a car, the city car 48 s; needs Blender |

The view from outside (144 eyes, thousands of lines of sight each) stays in the build:
`built.txt` is written only after it has passed. On another system the last digits may differ,
so there `--check` compares part by part within 0.01 mm, as the model tests do today.

The tests run in the existing Linux job, at $0.005 a minute: well under $0.001 a run. No
workflow is added.

## Layout

```
models/
  README.md            the table of cars, how to build, the Blender version
  STYLE.md             how the cars are modelled
  LICENCE.md           see "Licence"
  build.sh             build.sh [CAR...] | --check | --open CAR
  shared/              helpers.py, start.py, clean.py, check.py
  cars/<car>/          README.md, build/NNN-what.py, built.txt, and start.glb where it is
                       the car's own (la Lepre reads ../paciosa/start.glb)
  people/              the figure, the same form
assets/models/
  cars/<car>.glb       one file per car, driven and parked
  people/figure.glb
```

The exports stay in `assets/models/`, apart from their scripts, because that is the folder the
game's `builtin` files are in already:

| | Today | After stage 3 |
|---|---|---|
| the game as it starts | the models built in code | the files of `assets/models/`, compiled in |
| `--models builtin` | the files of `assets/models/`, written from the code's models | the same files as the start |
| `--models DIR`, `M7_MODELS=DIR` | `DIR/parked/KIND.glb` first, then `DIR/cars/<car>.glb`; a kind that cannot be driven (la Codamozza's, the sports saloon) from `parked/` alone; what has no file there is drawn from code | `DIR/cars/<car>.glb` for every kind, a car without a file there being the built-in one; so `--models assets/models` tries a new export without building the game |

`parked/` goes: a parked car is drawn from the car's own file (body, glass, wheels, mirrors,
trim), as the reader does today for the five kinds that can be driven.

**Packages and the web build** take the files as they do now, compiled in on every platform:
today's thirteen files (2.33 MB) become the eight cars' (1.22 MB), and the figure's 0.03 MB
comes with the figures. The scripts and starting files are in no package.

**The working folder outside the checkout** keeps what is not a source: trials,
proposals, reports, pictures and earlier states. Its `cars/` gives way to the repository, so
each car has one place.

**What is tracked is text and plain meshes.** Scripts state each measurement with its basis
("dimension sheet", "photo, by eye") and take their paths from where they stand; reference
pictures and measurement reports stay outside; no `.glb` holds an image. A test holds every
tracked file under `models/` and `assets/models/` free of absolute home and temporary paths.

## Licence

The models, their build scripts, their starting files and their exports are under MIT or
Apache 2.0, at the user's choice, as the code. `models/LICENCE.md` and a line in the README's
licence paragraph say so.

## Stages

Each merges alone. Lines are estimates.

| Stage | Delivers | Size |
|---|---|---|
| 1. Sources | `models/` with the scripts, starting files, `STYLE.md` and licence. Six builds learn to start from a `.glb`, two read the 4x4's `.glb`; comments (also in `STYLE.md`) and run lines put right for their new place; the path test. The game is as before | 5,900 lines moved in, about 200 changed; 1.5 MB |
| 2. One command | `build.sh`, and `built.txt` for every car. The exports go to `target/models/`, so the test holds the `in` lines and `--check` the `out` lines; the roadster's rule in the shared check | +400 lines |
| 3. The files in the game | the exports take the place of the code-built files; the game starts from them; `parked/` goes, and the reader finds la Codamozza and the sports saloon in `cars/`; `built.txt` replaces `packaging/models.txt`, its `out` lines tested; the window test. This is train 6a's stage 6 | +550 lines; 1.22 MB in, 2.33 MB out |
| 4. The figure's source | its script and `built.txt` in the same form | +200 lines |
| 5. Scripts alone | the parts and places held by `start.glb` written by script, one car at a time, each within 0.01 mm of the car as it was; every `start.glb` goes | +900 lines, more than half of them the city car's cabin; a guess until the first car is done; 1.5 MB out |

`AGENTS.md` ("Adding a car": script, build, export), `docs/developing.md` and
`docs/architecture.md` change with the stage they describe.

The wedge saloon and la Scatoletta come in with their sources in stage 1; their exports follow
when the game has those cars, as the reader takes only names it knows.

### As built on 25 December 2026

Stage 2 and the first half of stage 3 came together, ahead of the figures: `build.sh`, a
`built.txt` for each car the game has, and the built files in `assets/models/`, which every
run draws: the option's `builtin` word is gone, and `--models DIR` puts a folder's files
over the game's. Three cars get there by
a last script that writes the file as today's reader takes it (la Piera's roof states
joined, la Codamozza and la Lepre their outside only); those scripts go as the reader
learns the whole files. The driver's markers are in every car's file: la Scheggia's script
places hers, the other cars' `people` scripts theirs. Still to come from stage 3:
la Codamozza and la Lepre found in `cars/`, and
`packaging/models.txt` giving way to `built.txt` (it stays while the van's file is written
from its builder). La Codamozza's `built.txt` lists il Camoscio's sources, as its build
makes il Camoscio's file anew. La Zeppa and la Scatoletta get a `built.txt` with their file
in the game.

### With train 6a and the figures

The order is: stages 1 and 2, the figures, 6a's stages 4 and 5 (eye, dial scales, roof states),
stage 3, 6a's removal of the builders in code. Stage 4 fits anywhere after the figures. Stage 5
starts after stage 2, and is best done while the builders in code are still there to read: they
made the steering wheels, needles, levers and axles first.

- **Stages 1 and 2 are independent of 6a**: they add files the game does not read yet.
- **The figures come before stage 3.** The roadster's file carries seat, hand and foot markers
  and la Codamozza's its seat markers, and the reader learns those names with the figures. That
  work also puts markers into the other cars; they are written as numbers in each car's script,
  where three of the cars have them in `.blend` files today and the bus and the cup hatchback
  get their first.
- **Stage 3 replaces the test** that holds `assets/models/` to the models built in code.
- **The new car names** rename folders, files, root nodes and the paths between cars. After
  stage 2, `models/build.sh` builds all ten again in about a minute and a half, and the tests
  name any path left behind.
- **`.for-main` and `.with-lever` exports**, made for older readers, are left out: the
  repository's game and its files change together.

## Non-goals

Blender in the paid jobs; Git LFS; pictures, trials and earlier states in the repository; an
editor for cars inside the game.
