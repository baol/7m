# La Scheggia, the roadster

`start.glb` gives no shape: it holds where the wheels, wings and the driver's eye stand, and the materials.

```sh
mkdir -p target/models/scheggia
blender -b --python-exit-code 1 --python models/cars/scheggia/build/001-build.py -- models/cars/scheggia/start.glb target/models/scheggia
```

The end of the build does not run `shared/check.py` yet: the screen's edges stand 22 to 25 mm off the body, which the check takes for a gap. The game reads this car as `cars/scheggia.glb`, with `scheggia` on its root. The seat, hand and foot markers its script places say where the driver sits; `models/build.sh scheggia` puts the file in `assets/models/cars/`.

The four wings are nodes of their own, marked as their wheels' corners for what the car touches things with (`models/README.md`, `m7_contact`); the rear ones stand still.
