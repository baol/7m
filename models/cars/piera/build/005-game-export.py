"""La Piera: a GLB the game as it is today can read, from the one model. Changes no file but OUT.

    blender -b --python-exit-code 1 target/models/piera/piera.blend --python models/cars/piera/build/005-game-export.py -- OUT.glb [part ...]

Today's game knows neither the variant parts' names nor `m7_variant`, and wants the cabin
twice. This puts the model back into the nodes it reads:

  body               body + the named ones of nose_bar, nose_guard, slot_band, roof_steel,
                     roof_rack (without names: nose_bar, slot_band, the red car as it was)
  cabin_closed       cabin + roof_headlining (or + roof_open_lining when the headlining is marked for the steel
                     roof only and that roof is not worn)      cabin_closed_trim   cabin_trim
  cabin_open         cabin + roof_open_lining         cabin_open_trim     cabin_trim
  cabin_open_2       roof_open_rim

and leaves the other variant parts and `roof_folded` (the game's code draws it) out. Not needed once the game reads the marks.
"""
import sys
import bpy

args = sys.argv[sys.argv.index("--") + 1 :]
out, wear = args[0], set(args[1:] or ["nose_bar", "slot_band"])
obj = bpy.data.objects
for col in bpy.data.collections:
    col.hide_viewport = False
for o in obj:
    o.hide_viewport = False
    o.hide_set(False)


def join(target, parts):
    bpy.ops.object.select_all(action="DESELECT")
    for p in parts:
        p.select_set(True)
    target.select_set(True)
    bpy.context.view_layer.objects.active = target
    if parts:
        bpy.ops.object.join()


def copy(src, name):
    new = src.copy()
    new.data = src.data.copy()
    new.name = new.data.name = name
    bpy.context.scene.collection.objects.link(new)
    return new


bpy.data.objects.remove(obj["roof_folded"])  # the game's code draws the folded cloth
for name in ("nose_bar", "nose_guard", "slot_band", "roof_steel", "roof_rack"):
    if name not in wear:
        bpy.data.objects.remove(obj[name])
join(obj["body"], [obj[n] for n in sorted(wear)])
opened, opened_trim = copy(obj["cabin"], "cabin_open"), copy(obj["cabin_trim"], "cabin_open_trim")
# the closed cabin wears the full headlining, unless the model's marks say the headlining is the steel roof's only
# and the steel roof is not worn: then the lining with the opening in it, so the cloth shows from the seat
full = "cloth" in obj["roof_headlining"].get("m7_variant", "roof:cloth,steel") or "roof_steel" in wear
ring = None if full else copy(obj["roof_open_lining"], "tmp_lining")
under = None
if not full:  # and the cloth as seen from the seat (all of it but its top faces), which the game's own cloth lacks
    import bmesh
    under = copy(obj["roof_fabric"], "tmp_cloth")
    bm = bmesh.new(); bm.from_mesh(under.data)
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.normal.z > 0.3], context="FACES")
    bm.to_mesh(under.data); bm.free()
    for i, m in enumerate(under.data.materials):  # the game draws a node with one roughness: the cabin's
        m = m.copy(); m.name = m.name.split(".")[0] + "_r45"
        m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 0.45
        under.data.materials[i] = m
join(opened, [obj["roof_open_lining"]])
join(obj["cabin"], [obj["roof_headlining"]] if full else [ring, under])
if not full:
    bpy.data.objects.remove(obj["roof_headlining"])
for old, new in (("cabin", "cabin_closed"), ("cabin_trim", "cabin_closed_trim"), ("roof_open_rim", "cabin_open_2")):
    obj[old].name = new
for o in obj:
    for k in ("m7_variant", "m7_hidden"):
        if k in o:
            del o[k]
for name in ("cabin_open", "cabin_open_2", "cabin_open_trim", "roof_lining"):
    obj[name]["m7_hidden"] = True
bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_cameras=True, export_extras=True)
