# La Piera, the city car: the trim. Same shape, same parts, same names; fewer triangles only where none can be seen.
#   blender -b --python-exit-code 1 target/models/piera/2.blend --python models/cars/piera/build/003-trim.py -- target/models/piera/piera.blend
# 1. Faces no eye can reach go (body, roof_steel): rays from 1,800 points round the car from 0.25 m over the
#    ground up, from the seats (both front heads, the rear bench) and with the front wheels turned 33 degrees
#    either way and the wheels 7 cm down and 5 cm up; roof as cloth, open and steel; the cabin away for the
#    views from outside (a parked car has none), in place for the seats. 46 points a triangle (a grid, to 1.5 % inside its edges); a triangle
#    one ray reaches stays. The nose bar, the band, the guard and the rack are taken away for the test, so a
#    face only they hide stays. Faces seen only from under 0.25 m (the belly) stay too: the body stays shut
#    for a car on its side.
# 2. Points of the body that miss their mirror twin by under 1 mm are put on it (the plate, the lid's handle,
#    the badge and the plate lamp were 0.2 to 0.4 mm off the centre line).
# Tried and left out, because it gained nothing: cutting flat faces into triangles again for fewer long thin
# ones (no flat patch came out better than it is).
# A face goes only whole: one with a triangle that can be seen stays as it is, so the faces keep their corners,
# their normals and their creases, and the file stays editable as before.
# Prints lines starting TRIM: what went and what stayed.
import bpy, bmesh, math, random, sys, collections
from mathutils import Vector, Matrix
from mathutils.bvhtree import BVHTree
OUT = sys.argv[sys.argv.index("--") + 1]
random.seed(7)
D = bpy.data.objects
WH = ["wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr"]

def tris(o, M=None):
    M = M or o.matrix_world; me = o.data; me.calc_loop_triangles()
    return [M @ v.co for v in me.vertices], [tuple(t.vertices) for t in me.loop_triangles]
def tree(parts):
    V = []; T = []
    for vs, ts in parts:
        b = len(V); V += vs; T += [(a + b, c + b, d + b) for a, c, d in ts]
    return BVHTree.FromPolygons(V, T)
def wheelM(n, steer, drop):
    M = D[n].matrix_world.copy(); p = M.translation.copy()
    R = Matrix.Rotation(math.radians(steer), 4, 'Z') if n in ("wheel_fl", "wheel_fr") else Matrix.Identity(4)
    return Matrix.Translation(p + Vector((0, 0, -drop))) @ R @ Matrix.Translation(-p) @ M

# ---------------------------------------------------------------- 1. what can be seen
out = []
for i in range(700):
    z = random.uniform(.02, 1); az = random.uniform(0, 2 * math.pi); r = math.sqrt(1 - z * z)
    for d in (2.2, 7.0):
        p = Vector((d * r * math.cos(az), d * r * math.sin(az), d * z))
        if p.z >= .25: out.append(p)
for i in range(500):
    az = random.uniform(0, 2 * math.pi); d = random.uniform(1.0, 1.9)
    out.append(Vector((d * math.cos(az) * .75, d * math.sin(az) * 1.25, random.uniform(.25, 1.9))))
below = []
for i in range(500):
    z = random.uniform(-1, .08); az = random.uniform(0, 2 * math.pi); r = math.sqrt(1 - z * z)
    below.append(Vector((4 * r * math.cos(az), 4 * r * math.sin(az), 4 * z + .2)))
seat = []
for ex in (.29, -.29):
    for i in range(80):
        seat.append(Vector((ex + random.uniform(-.14, .14), .17 + random.uniform(-.14, .14), 1.121 + random.uniform(-.12, .06))))
for i in range(60): seat.append(Vector((random.uniform(-.4, .4), random.uniform(.6, .85), random.uniform(.85, 1.05))))
def scen(steer, drop, roof, cabin):
    parts = [tris(D["body"])] + [tris(D[w], wheelM(w, steer, drop)) for w in WH]
    if roof == "cloth": parts.append(tris(D["roof_fabric"]))
    if roof == "steel": parts.append(tris(D["roof_steel"]))
    if cabin: parts += [tris(D[n]) for n in ("cabin", "cabin_trim", "steering_wheel")]
    return tree(parts)
SC = [(scen(st, dr, "cloth", False), out) for st in (0, 33, -33) for dr in (0, .07, -.05)]
SC += [(scen(0, 0, "cloth", True), seat), (scen(0, 0, "open", True), out + seat), (scen(0, 0, "steel", True), out + seat),
       (scen(0, 0, "open", False), out), (scen(0, 0, "cloth", False), below)]
def seen(A, B, C):
    n = (B - A).cross(C - A)
    if n.length < 1e-12: return False
    n.normalize(); g = (A + B + C) / 3
    pts = [g]                                          # 46 points: a grid over the triangle, 1.5 % inside its edges
    for i in range(9):
        for j in range(9 - i):
            p = A * (i / 8) + B * (j / 8) + C * ((8 - i - j) / 8); pts.append(g + (p - g) * .985)
    for bvh, views in SC:
        for v in views:
            for p in pts:
                d = v - p; L = d.length; d /= L
                if d.dot(n) > .002 and bvh.ray_cast(p + n * 3e-4 + d * 1e-4, d, L)[0] is None: return True
    return False

def sliver(p):
    s = [(p[i] - p[(i + 1) % 3]).length for i in range(3)]; L = max(s); h = (p[1] - p[0]).cross(p[2] - p[0]).length / L if L else 0
    return h > 1e-5 and L / h > 8
def count(me):
    me.calc_loop_triangles()
    return len(me.loop_triangles), sum(sliver([me.vertices[i].co for i in t.vertices]) for t in me.loop_triangles)

def trim(name, mirror):
    o = D[name]; me = o.data; M = o.matrix_world; n0, s0 = count(me)
    hid = collections.defaultdict(list)
    for t in me.loop_triangles: hid[t.polygon_index].append(not seen(*[M @ me.vertices[i].co for i in t.vertices]))
    whole = [i for i, h in hid.items() if all(h)]; part = sum(sum(h) for h in hid.values() if any(h) and not all(h))
    gone = set(whole)                                  # each kept corner's own normal, in the faces' order
    keep_n = [tuple(me.corner_normals[l].vector) for p in me.polygons if p.index not in gone for l in p.loop_indices]
    bm = bmesh.new(); bm.from_mesh(me); bm.faces.ensure_lookup_table()
    bmesh.ops.delete(bm, geom=[bm.faces[i] for i in whole], context="FACES")
    moved = 0; worst = 0.0
    if mirror:
        cell = collections.defaultdict(list)
        for v in bm.verts: cell[tuple(round(c * 200) for c in v.co)].append(v)
        for v in bm.verts:
            p = v.co
            if p.x <= 1e-6: continue
            q = Vector((-p.x, p.y, p.z)); k0 = tuple(round(c * 200) for c in q); best = None
            for dx in (-1, 0, 1):
                for dy in (-1, 0, 1):
                    for dz in (-1, 0, 1):
                        for w in cell.get((k0[0] + dx, k0[1] + dy, k0[2] + dz), ()):
                            d = (w.co - q).length
                            if d < 1e-3 and (best is None or d < best[0]): best = (d, w)
            if best and best[0] > 2e-6:
                w = best[1]; mid = (p + Vector((-w.co.x, w.co.y, w.co.z))) / 2
                v.co = mid; w.co = Vector((-mid.x, mid.y, mid.z)); moved += 2; worst = max(worst, best[0])
    bm.to_mesh(me); bm.free(); me.update()
    assert len(keep_n) == len(me.loops)
    me.normals_split_custom_set(keep_n); me.update(); n1, s1 = count(me)   # Blender keeps a normal relative to its neighbours: set again as they were
    print("TRIM %-11s triangles %d -> %d; long thin ones (over 8:1) %d -> %d; %d faces never seen taken out; %d more unseen triangles stay, in faces partly seen; mirror: %d points moved, each by up to %.2f mm; own normals kept: %s"
          % (name, n0, n1, s0, s1, len(whole), part, moved, worst * 500, me.has_custom_normals))

trim("body", True)
trim("roof_steel", False)
bpy.ops.wm.save_as_mainfile(filepath=OUT)
print("TRIM saved", OUT)
