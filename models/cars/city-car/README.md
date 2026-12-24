# The city car

`start.glb` gives the cabin and its trim, the steering wheel, lever and needle, the roof rack, the nose guard, and the roof's linings and opening rim (about 3,300 of 7,214 triangles), where everything stands, and the materials.

```sh
mkdir -p target/models/city-car
T=target/models/city-car; K=models/cars/city-car
blender -b --python-exit-code 1 --python $K/build/001-rebuild-clean.py -- $K/start.glb $T/1.blend
blender -b --python-exit-code 1 $T/1.blend --python $K/build/002-folded-cloth.py -- $T/2.blend
blender -b --python-exit-code 1 $T/2.blend --python $K/build/003-trim.py -- $T/city-car.blend
blender -b --python-exit-code 1 $T/city-car.blend --python $K/build/004-export.py -- $T/city-car.glb
```

`001` makes body, glass and wheels, `002` the folded roof, `003` (about 45 seconds) takes out the faces nobody can see, `004` runs the check and writes the export. The faces it is known to leave open are listed there as `KNOWN`. The game does not read the finished file yet: it does not know the roof's parts and the nose's by these names.
