# La Lepre, the sports saloon

It takes materials from la Paciosa's `start.glb`, no shape. The shape is provisional: it was built without a drawing.

```sh
mkdir -p target/models/lepre
blender -b --python-exit-code 1 --python models/cars/lepre/build/001-build.py -- models/cars/paciosa/start.glb target/models/lepre -
blender -b --python-exit-code 1 target/models/lepre/lepre.blend --python models/cars/lepre/build/002-export.py
```

La Lepre is a parked car in the game, which looks for its file as `parked/lepre.glb`, with `lepre` on its root, as the build names both. The finished file has not been tried in the game under this name yet.
