# La Lepre as the game reads it today, a parked car: body, glass, wheels and the door mirror only. The .blend is not saved.
# Not needed once the game finds this car's whole file.
# Run:  blender -b --python-exit-code 1 target/models/lepre/lepre.blend --python models/cars/lepre/build/003-parked-export.py -- OUT.glb
import bpy, sys
out = sys.argv[sys.argv.index("--") + 1]
keep = {"lepre", "body", "glass", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr", "mirror_l"}
for o in list(bpy.data.objects):
    if o.name not in keep: bpy.data.objects.remove(o)
bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_extras=True)
print("OUT wrote", out)
