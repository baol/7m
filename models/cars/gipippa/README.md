# La Gipippa, the open 4x4

An open tub on two live axles, modelled from nothing: it reads no `start.glb`. Its figures and their bases are in
[the design note](../../../docs/superpowers/specs/2026-12-28-gipippa-design.md) and at the top of the script.

| Step | What it does |
|---|---|
| `build/001-build.py` | the body, cabin, wheels, axles, levers and the driver's eye; prints the size against the factory figures |
| `build/002-people.py` | the driver's place, the dial's and lever's scales, the leaf springs and shafts as rods, and the file |

```sh
models/build.sh gipippa          # into target/models/gipippa/
```

The body is 1,492 triangles, and its spare wheel 94 more, counted as a wheel; the cabin is 310, a wheel 94. Names the game's
contract does not have yet: `axle_front`, `transfer_lever`, and rods tied to `axle_front`.

The game does not have this car yet.
