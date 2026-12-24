# La Scheggia as the game reads it today: the finished car without the seat, hand and foot markers of the
# figures, which the game does not know yet; nothing else is changed. scheggia.blend and scheggia.glb stay.
# Not needed once the game reads the markers.
# Run:  blender -b --python-exit-code 1 target/models/scheggia/scheggia.blend --python models/cars/scheggia/build/002-game-export.py -- OUT.glb
import bpy, sys
out = sys.argv[sys.argv.index("--") + 1]
ob = bpy.data.objects
for o in list(ob):                      # the camera is no empty and stays; the root has no parent and stays
    if o.type == "EMPTY" and o.parent is not None: print("OUT left out", o.name); ob.remove(o)
bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_cameras=True, export_extras=True)
