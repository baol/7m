# La Paciosa, the saloon

`start.glb` gives the rear axle (128 of 2,514 triangles), where the wheels, dials and lever stand, and the materials. La Lepre and la Zeppa take materials from it.

```sh
mkdir -p target/models/paciosa
blender -b --python-exit-code 1 --python models/cars/paciosa/build/001-build.py -- models/cars/paciosa/start.glb target/models/paciosa
```

The faces it is known to leave open are listed as `KNOWN` in the script. The game reads the finished file as `cars/paciosa.glb`, with `paciosa` on its root.
