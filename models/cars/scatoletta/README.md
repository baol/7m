# La Scatoletta

The small hatchback with the sloping hatch. It starts from la Codamozza's `start.glb`, which gives no shape: where the wheels stand, and materials.

```sh
mkdir -p target/models/scatoletta
blender -b --python-exit-code 1 --python models/cars/scatoletta/build/001-build.py -- models/cars/codamozza/start.glb target/models/scatoletta -
```

Build the hatchback 4x4 first: the driver's eye and the steering wheel come from its finished file. The root node is called `hatchback`. The game does not have this car yet.
