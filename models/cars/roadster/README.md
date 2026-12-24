# The roadster

`start.glb` gives no shape: it holds where the wheels, wings and the driver's eye stand, and the materials.

```sh
mkdir -p target/models/roadster
blender -b --python-exit-code 1 --python models/cars/roadster/build/001-build.py -- models/cars/roadster/start.glb target/models/roadster
```

The end of the build does not run `shared/check.py` yet: the screen's edges stand 22 to 25 mm off the body, which the check takes for a gap. The game does not read the finished file yet: it does not know the seat, hand and foot markers.
