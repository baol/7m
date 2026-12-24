# La Peperina, the cup hatchback

`start.glb` gives the steering wheel, the lever, the rev counter's needle, the five shift lamps and the cabin trim (724 of 2,841 triangles), where the wheels and the driver's eye stand, and the materials.

```sh
mkdir -p target/models/peperina
blender -b --python-exit-code 1 --python models/cars/peperina/build/001-build.py -- models/cars/peperina/start.glb target/models/peperina -
```

The faces it is known to leave open are listed as `KNOWN` in the script. The game reads the finished file as `cars/peperina.glb`, with `peperina` on its root.
