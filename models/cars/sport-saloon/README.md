# The sports saloon

It takes materials from the saloon's `start.glb`, no shape. The shape is provisional: it was built without a drawing.

```sh
mkdir -p target/models/sport-saloon
blender -b --python-exit-code 1 --python models/cars/sport-saloon/build/001-build.py -- models/cars/saloon/start.glb target/models/sport-saloon -
blender -b --python-exit-code 1 target/models/sport-saloon/sport-saloon.blend --python models/cars/sport-saloon/build/002-export.py
```

The game does not read the finished file yet: it looks for this car under `parked/sport_saloon.glb`, with that name on its root.
