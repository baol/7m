# The saloon

`start.glb` gives the rear axle (128 of 2,514 triangles), where the wheels, dials and lever stand, and the materials. The sports and the wedge saloon take materials from it.

```sh
mkdir -p target/models/saloon
blender -b --python-exit-code 1 --python models/cars/saloon/build/001-build.py -- models/cars/saloon/start.glb target/models/saloon
```

The faces it is known to leave open are listed as `KNOWN` in the script.
