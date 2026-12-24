# The wedge saloon

It takes materials from the saloon's `start.glb`, no shape.

```sh
mkdir -p target/models/wedge-saloon
blender -b --python-exit-code 1 --python models/cars/wedge-saloon/build/001-build.py -- models/cars/saloon/start.glb target/models/wedge-saloon -
blender -b --python-exit-code 1 target/models/wedge-saloon/wedge-saloon.blend --python models/cars/wedge-saloon/build/002-export.py
```

The game does not have this car yet.
