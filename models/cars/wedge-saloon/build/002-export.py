# Export the saved car as the GLB the game reads (cameras and custom properties included).
# Run:  blender -b --python-exit-code 1 target/models/wedge-saloon/wedge-saloon.blend --python models/cars/wedge-saloon/build/002-export.py
import bpy, os
out = os.path.splitext(bpy.data.filepath)[0] + ".glb"
for o in bpy.data.objects: o.select_set(False)
bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_cameras=True, export_extras=True)
print("OUT wrote", out)
