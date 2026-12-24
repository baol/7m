"""La Piera, the city car, step 002, after 001-rebuild-clean.py: the folded cloth reshaped to a period poster (side view and "roof open" detail).

    blender -b --python-exit-code 1 target/models/piera/1.blend --python models/cars/piera/build/002-folded-cloth.py -- target/models/piera/2.blend

Measured on the poster (9.3 mm a pixel, so within 1 to 2 cm): the folded cloth is a bundle of rolls 0.21 m long
(0.31 to 0.52 behind the car's middle) standing 0.12 m over the roof, with the pleated cloth lying ahead of it as
a wedge from 0.06, 3 cm thick at its front and 8 cm where it meets the bundle. Before: one stack 0.135 long and
0.08 high just behind the opening. Built here as three pleats (staggered slabs) and three eight-sided rolls, two
below and one on top, across the opening's width, following the roof's crown. Replaces the mesh of `roof_folded`."""
import bpy, sys, math
from mathutils import Vector as V
from mathutils.bvhtree import BVHTree
out = sys.argv[sys.argv.index("--") + 1]
body = bpy.data.objects["body"]; body.data.calc_loop_triangles()
tree = BVHTree.FromPolygons([v.co.copy() for v in body.data.vertices], [tuple(t.vertices) for t in body.data.loop_triangles])
def roof(x, y):
    h = tree.ray_cast(V((x, y, 3)), V((0, 0, -1)))[0]; return h.z
ACROSS = [-.409, -.25, 0, .25, .409]
crown = [roof(x, .44) for x in ACROSS]                       # just behind the opening
def fall(y): return roof(.43, y) - roof(.43, .44)            # the roof's slope along the car, read beside the opening
verts, faces, mats = [], [], []
def tube(section, k):
    """section: (y, height over the roof) round the part; lofted across the car, ends closed."""
    f0 = len(verts); n = len(section)
    for i, x in enumerate(ACROSS):
        for y, up in section: verts.append((x, y, crown[i] + fall(y) + up))
    at = lambda i, s: f0 + n * i + s % n
    for i in range(len(ACROSS) - 1):
        for s in range(n): faces.append([at(i, s), at(i, s + 1), at(i + 1, s + 1), at(i + 1, s)]); mats.append(k)
    faces.append([at(0, s) for s in reversed(range(n))]); faces.append([at(len(ACROSS) - 1, s) for s in range(n)]); mats.extend([k, k])
# pleats: three slabs, each starting further back, 2.5 cm thick
for k, y0 in enumerate((.06, .14, .22)):
    z0 = .004 + .025 * k; tube([(y0, z0), (.335, z0), (.335, z0 + .025), (y0 + .012, z0 + .025)], k)
# rolls: two below, one on top
for k, (yc, zc, r) in enumerate(((.360, .047, .045), (.475, .047, .045), (.428, .089, .034))):
    tube([(yc + r * math.cos(t), zc + r * math.sin(t)) for t in [math.tau * (i + .5) / 8 for i in range(8)]], (k + 1) % 3)
o = bpy.data.objects["roof_folded"]; old = o.data; names = ["c_232325", "c_2B2B2E", "c_262628"]
me = bpy.data.meshes.new("roof_folded"); me.from_pydata(verts, [], faces)
for nme in names: me.materials.append(bpy.data.materials[nme])
me.polygons.foreach_set("material_index", mats); me.update(); o.data = me
if old.users == 0: bpy.data.meshes.remove(old)
me.calc_loop_triangles(); ys = [v[1] for v in verts]; zs = [v[2] for v in verts]
print("OUT roof_folded", len(me.loop_triangles), "triangles; y %.3f to %.3f, top %.3f, roof under it %.3f" % (min(ys), max(ys), max(zs), crown[2]))
bpy.ops.wm.save_as_mainfile(filepath=out)
