# The hatchback 4x4

`start.glb` gives the steering wheel and the rear axle (400 of 2,372 triangles), where the wheels and the driver's eye stand, and the materials.

```sh
mkdir -p target/models/hatchback-4x4
blender -b --python-exit-code 1 --python models/cars/hatchback-4x4/build/001-build.py -- models/cars/hatchback-4x4/start.glb target/models/hatchback-4x4 -
T=target/models/hatchback-4x4
blender -b --python-exit-code 1 $T/before-lever.blend --python models/cars/hatchback-4x4/build/002-gear-lever.py -- $T/hatchback-4x4.blend $T/hatchback-4x4.glb -
```

`001` makes the car, with `trim.py` and `offroad-wheels.py`; `002` takes the gear lever out of the cabin as a part of its own. La Codamozza's and la Scatoletta's builds read the finished `hatchback-4x4.glb`, so build this car first.
