# La Scheggia, the roadster

`start.glb` gives no shape: it holds where the wheels, wings and the driver's eye stand, and the materials.

```sh
mkdir -p target/models/scheggia
blender -b --python-exit-code 1 --python models/cars/scheggia/build/001-build.py -- models/cars/scheggia/start.glb target/models/scheggia
```

The end of the build does not run `shared/check.py` yet: the screen's edges stand 22 to 25 mm off the body, which the check takes for a gap. The game reads this car as `cars/scheggia.glb`, with `scheggia` on its root. It does not know the seat, hand and foot markers yet, so a last step writes the file without them, and `models/build.sh scheggia` puts it in `assets/models/cars/`:

```sh
blender -b --python-exit-code 1 target/models/scheggia/scheggia.blend --python models/cars/scheggia/build/002-game-export.py -- OUT.glb
```
