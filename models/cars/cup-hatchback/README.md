# The cup hatchback

`start.glb` gives the steering wheel, the lever, the rev counter's needle, the five shift lamps and the cabin trim (724 of 2,841 triangles), where the wheels and the driver's eye stand, and the materials.

```sh
mkdir -p target/models/cup-hatchback
blender -b --python-exit-code 1 --python models/cars/cup-hatchback/build/001-build.py -- models/cars/cup-hatchback/start.glb target/models/cup-hatchback -
```

The faces it is known to leave open are listed as `KNOWN` in the script.
