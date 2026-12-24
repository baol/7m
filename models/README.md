# The cars' sources

Every car is made in [Blender](https://www.blender.org) by the scripts in its `build/` folder,
to the rules in [STYLE.md](STYLE.md). The scripts are the source. A `.blend` is what they make:
open it to look and to try things out, and write what is to stay into the script, because the
next build starts again from the scripts.

| Car | Folder |
|---|---|
| roadster | [`cars/roadster`](cars/roadster/README.md) |
| hatchback 4x4 | [`cars/hatchback-4x4`](cars/hatchback-4x4/README.md) |
| city car | [`cars/city-car`](cars/city-car/README.md) |
| cup hatchback | [`cars/cup-hatchback`](cars/cup-hatchback/README.md) |
| saloon | [`cars/saloon`](cars/saloon/README.md) |
| bus | [`cars/bus`](cars/bus/README.md) |
| la Codamozza | [`cars/codamozza`](cars/codamozza/README.md) |
| sports saloon | [`cars/sport-saloon`](cars/sport-saloon/README.md) |
| wedge saloon | [`cars/wedge-saloon`](cars/wedge-saloon/README.md) |
| la Scatoletta | [`cars/scatoletta`](cars/scatoletta/README.md) |

Seven cars also have a `start.glb`, the file their build opens first. It gives the places of the
wheels, the materials and, for five cars, some parts that no script makes yet; each car's README
says which. The plan is in
[the design note](../docs/superpowers/specs/2026-12-24-models-in-the-repository-design.md).

## Building a car

With Blender 5.3.1, from the repository's root, with the commands in the car's README. What is
built goes to `target/models/<car>/`, which git ignores. Build the hatchback 4x4 before la
Codamozza and la Scatoletta: they read its finished file. The game reads the finished
files of the hatchback 4x4, the cup hatchback, the saloon and the bus: copy one into `DIR/cars/` and
start with `--models DIR` ("Car models as GLB files" in
[docs/developing.md](../docs/developing.md)). The other cars' files wait for the reader to learn
their names and parts.

`shared/` holds the steps the cars have in common: `helpers.py` the solids, cuts and counts,
`start.py` opens the starting file, `clean.py` finishes the meshes of the bus, the cup hatchback,
the saloon and la Codamozza, and `check.py` ends a build by looking at the car from outside, where every
pane must meet its frame and no face may be seen from behind. The roadster, the sports saloon,
the wedge saloon and la Scatoletta do not run it in their build yet; on a finished file it runs as

```sh
blender -b target/models/wedge-saloon/wedge-saloon.blend --python models/shared/check.py -- check
```

No file here names a folder of the machine it was made on, and no `.blend` is kept, as Blender
writes such names into it; a test holds both
(`crates/m7-app/tests/model_sources.rs`).

## Licence

MIT or Apache 2.0, at your option, as the rest of the repository: see [LICENCE.md](LICENCE.md).
