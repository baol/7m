# La Codamozza as the game reads it today, a parked car: the body, the glass, the four wheels, the door
# mirrors, and the parts that only some colours wear (trim_pinstripe, trim_fogs). The .blend is not saved.
# Not needed once the game finds this car's whole file.
# Run:  blender -b --python-exit-code 1 target/models/codamozza/codamozza.blend --python models/cars/codamozza/build/002-parked-export.py -- OUT.glb
import bpy, sys
out = sys.argv[sys.argv.index("--") + 1]
keep = {"codamozza", "body", "glass", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr", "mirror_l", "mirror_r", "trim_pinstripe", "trim_fogs"}
for o in list(bpy.data.objects):
    if o.name not in keep: bpy.data.objects.remove(o)
bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)
print("OUT nodes", sorted(o.name for o in bpy.data.objects), "triangles", sum(sum(len(p.vertices) - 2 for p in o.data.polygons) for o in bpy.data.objects if o.type == "MESH"))
bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_cameras=True, export_extras=True)
