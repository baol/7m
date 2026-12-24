# The hatchback 4x4's gear lever as a node of its own, so that the game can move it.
# Run, with T=target/models/hatchback-4x4:
#   blender -b --python-exit-code 1 $T/before-lever.blend --python models/cars/hatchback-4x4/build/002-gear-lever.py -- $T/hatchback-4x4.blend $T/hatchback-4x4.glb <picture folder or ->
# Takes the clean model as it stands and changes nothing but this: the stick and knob of the gear lever (24 triangles)
# leave `cabin` and become the node `gear_lever`, where they stood. The needle (`needle_speed`) is there already.
# The shorter lever beside it (the 4x4 selector) and the handbrake stay in `cabin`.
import bpy, bmesh, sys, os, math
from mathutils import Vector as V, Matrix
from mathutils.bvhtree import BVHTree
OUT_BLEND, OUT_GLB, PICS = sys.argv[sys.argv.index("--") + 1:]
ob = bpy.data.objects; root, cabin = ob["hatchback-4x4"], ob["cabin"]

# The pivot: on the stick's axis, 1 cm inside the console's top (0.36), as the roadster's. The stick goes on 8 cm below
# it, hidden in the console. Stick as built: foot (0.020, -0.180, 0.270), leaning 14 degrees towards the nose.
FOOT = V((.020, -.180, .270)); AXIS = V((0, -.25, 1)); TOP = .36
PIVOT = FOOT + AXIS * ((TOP - .01 - FOOT.z) / AXIS.z)
# The gate, `m7_gate_deg`: two angles a place in degrees, towards the nose then towards the car's right, reverse first,
# then gears 1 to 5. ESTIMATE by look, no source: a five-speed gate, neutral in the plane of 3 and 4, 1 and 2 on the
# driver's side (left), 5 ahead on the right, reverse behind it. 10 and 7 degrees are chosen so that this lever's knob,
# 25 cm from the pivot, travels 4 cm fore and aft and 3 cm to the side.
F, S = 10., 7.
PLACES = ["reverse", "1", "2", "3", "4", "5"]
GATE = [-F, S,  F, -S,  -F, -S,  F, 0.,  -F, 0.,  F, S]
def lean(nose, right): return Matrix.Rotation(math.radians(-right), 4, "Y") @ Matrix.Rotation(math.radians(nose), 4, "X")

def islands(bm):
    seen = set(); out = []
    for v in bm.verts:
        if v in seen: continue
        seen.add(v); st = [v]; c = []
        while st:
            a = st.pop(); c.append(a)
            for e in a.link_edges:
                b = e.other_vert(a)
                if b not in seen: seen.add(b); st.append(b)
        out.append(c)
    return out
def is_lever(c):
    x = [v.co.x for v in c]; y = [v.co.y for v in c]
    return min(x) > -.01 and max(x) < .05 and min(y) > -.29 and max(y) < -.16
def keep(me, lever):
    bm = bmesh.new(); bm.from_mesh(me)
    drop = [v for c in islands(bm) if is_lever(c) != lever for v in c]
    bmesh.ops.delete(bm, geom=drop, context="VERTS"); bm.to_mesh(me); bm.free()

n0 = len(cabin.data.polygons)
me = cabin.data.copy(); me.name = "gear_lever"
keep(me, True); keep(cabin.data, False)
assert len(me.polygons) == 24 and len(cabin.data.polygons) == n0 - 24, (len(me.polygons), n0, len(cabin.data.polygons))
for m in (me, cabin.data):                                     # material slots nothing uses any more
    used = sorted({p.material_index for p in m.polygons}); mats = [m.materials[i] for i in used]
    idx = [used.index(p.material_index) for p in m.polygons]; m.materials.clear()
    for x in mats: m.materials.append(x)
    m.polygons.foreach_set("material_index", idx)
me.transform(Matrix.Translation(-PIVOT))
gl = bpy.data.objects.new("gear_lever", me); root.users_collection[0].objects.link(gl)
gl.parent = root; gl.location = PIVOT; gl["m7_gate_deg"] = GATE
bpy.context.view_layer.update()

# what the knob and stick come near in each place
vs, fs = [], []
for o in ob:
    if o.type == "MESH" and o is not gl:
        k = len(vs); vs += [o.matrix_world @ v.co for v in o.data.vertices]; fs += [[k + i for i in q.vertices] for q in o.data.polygons]
tree = BVHTree.FromPolygons(vs, fs)
local = [v.co.copy() for v in me.vertices]; knob = [p for p in local if (p + PIVOT).z > .5601]; mid = sum(knob, V()) / len(knob)
line = [mid * t for t in (.25, .5, .75)]
for i, name in enumerate(["neutral"] + PLACES):
    a = tuple(GATE[2 * i - 2:2 * i]) if i else (0., 0.); m = Matrix.Translation(PIVOT) @ lean(*a); c = m @ mid
    low = [m @ p for p in local if (p + PIVOT).z < .30]
    print("OUT %-8s lean %-13s knob (%.3f, %.3f, %.3f)  nearest other part: knob %.3f, stick's axis %.3f;  hidden foot x %.3f..%.3f z %.3f"
          % (name, a, *c, min(tree.find_nearest(m @ p)[3] for p in knob), min(tree.find_nearest(m @ p)[3] for p in line[1:]),
             min(p.x for p in low), max(p.x for p in low), min(p.z for p in low)))
print("OUT pivot", [round(x, 4) for x in PIVOT], "knob from pivot %.3f" % mid.length)

bpy.ops.wm.save_as_mainfile(filepath=OUT_BLEND, copy=True)
bpy.ops.export_scene.gltf(filepath=OUT_GLB, export_format="GLB", export_cameras=True, export_extras=True)

if PICS != "-":
    sc = bpy.context.scene; sc.render.engine = "BLENDER_EEVEE"; sc.render.resolution_x, sc.render.resolution_y = 1600, 900
    w = bpy.data.worlds.new("w"); w.use_nodes = True; w.node_tree.nodes["Background"].inputs[0].default_value = (.75, .82, .9, 1); w.node_tree.nodes["Background"].inputs[1].default_value = 1.1; sc.world = w
    s = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN")); s.data.energy = 3; s.rotation_euler = (math.radians(40), 0, math.radians(35)); sc.collection.objects.link(s)
    l = bpy.data.objects.new("fill", bpy.data.lights.new("fill", "POINT")); l.data.energy = 6; l.data.shadow_soft_size = .3; l.location = (0, .1, 1.3); sc.collection.objects.link(l)
    eye = ob["camera_forward"]; cam = eye.copy(); cam.data = eye.data.copy(); cam.parent = None; sc.collection.objects.link(cam); cam.data.clip_start = .02
    at = eye.matrix_world.translation.copy(); sc.camera = cam
    def aim(target, deg):
        cam.matrix_world = Matrix.Translation(at) @ (V(target) - at).to_track_quat("-Z", "Y").to_matrix().to_4x4(); cam.data.angle = math.radians(deg)
    for name in ("neutral", "1", "reverse", "5"):
        i = (["neutral"] + PLACES).index(name); a = GATE[2 * i - 2:2 * i] if i else (0, 0)
        gl.matrix_world = Matrix.Translation(PIVOT) @ lean(*a)
        aim((.05, -.30, .60), 60); sc.render.filepath = os.path.join(PICS, "lever-%s.png" % name); bpy.ops.render.render(write_still=True)
    gl.matrix_world = Matrix.Translation(PIVOT); cam.matrix_world = eye.matrix_world.copy(); cam.data = eye.data
    sc.render.filepath = os.path.join(PICS, "eye-ahead-neutral.png"); bpy.ops.render.render(write_still=True)
