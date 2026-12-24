# La Piera, the city car

`start.glb` gives the cabin and its trim, the steering wheel, lever and needle, the roof rack, the nose guard, and the roof's linings and opening rim (about 3,300 of 7,214 triangles), where everything stands, and the materials.

```sh
mkdir -p target/models/piera
T=target/models/piera; K=models/cars/piera
blender -b --python-exit-code 1 --python $K/build/001-rebuild-clean.py -- $K/start.glb $T/1.blend
blender -b --python-exit-code 1 $T/1.blend --python $K/build/002-folded-cloth.py -- $T/2.blend
blender -b --python-exit-code 1 $T/2.blend --python $K/build/003-trim.py -- $T/piera.blend
blender -b --python-exit-code 1 $T/piera.blend --python $K/build/004-export.py -- $T/piera.glb
```

`001` makes body, glass and wheels, `002` the folded roof, `003` (about 45 seconds) takes out the faces nobody can see, `004` runs the check and writes the export. The faces it is known to leave open are listed there as `KNOWN`. The game looks for this car's file as `cars/piera.glb`, with `piera` on its root, but does not read the finished one yet: it does not know the roof's parts and the nose's by these names.
