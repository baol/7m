# La Scheggia, the roadster

`start.glb` gives no shape: it holds where the wheels, wings and the driver's eye stand, and the materials.

```sh
mkdir -p target/models/scheggia
blender -b --python-exit-code 1 --python models/cars/scheggia/build/001-build.py -- models/cars/scheggia/start.glb target/models/scheggia
```

The end of the build does not run `shared/check.py` yet: the screen's edges stand 22 to 25 mm off the body, which the check takes for a gap. The game looks for this car's file as `cars/scheggia.glb`, with `scheggia` on its root, but does not read the finished one yet: it does not know the seat, hand and foot markers.
