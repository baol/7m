# La Codamozza

The small hatchback with the cut-off black tail. `start.glb` gives no shape: it holds where the wheels stand, and materials. La Scatoletta starts from the same file.

```sh
mkdir -p target/models/codamozza
blender -b --python-exit-code 1 --python models/cars/codamozza/build/001-build.py -- models/cars/codamozza/start.glb target/models/codamozza -
```

Build il Camoscio, the hatchback 4x4, first: the driver's eye comes from its finished file. `unseen.py` leaves out the faces no eye reaches. The faces it is known to leave open are listed as `KNOWN` in the script. The game does not read the finished file yet: it looks for this car as `parked/codamozza.glb`, with `codamozza` on its root, as the build names both, but does not know the seat markers.
