# Trimming a car to its parked budget without a visible loss. Loaded by 001-build.py after helpers.py; any car's build
# script that uses helpers.py can load it the same way.
# 1. `hide(part, first, test)`: faces of a proud part that look into the body are marked (`hidden`). Which of them an
#    eye outside can reach is found on the whole car (`seen_from_outside`): those stay, the others are left out.
# 2. `thin(bm, tol)`: takes points out of a cut shell wherever the surface moves by less than `tol`, on one half of the
#    car, before it is mirrored. Edges between two colours and the middle line keep their course within `tol` too.
import bpy, bmesh, math
from mathutils import Vector as V, geometry
HIDDEN = "HIDDEN"
SOFT = set(); LOOSE = .008   # [m] materials of the dark lining, and how far `thin` and `even` may move it
def hidden(m):
    """The mark of a face that may be left out, with its own colour `m` kept in it."""
    if m.startswith(HIDDEN): return m
    NEW_MATS[HIDDEN + "/" + m] = ((1, 0, 1), 0.0, .5); return HIDDEN + "/" + m

def hide(part, first, test):
    """Mark the faces of `part` from index `first` on for which test(middle, normal) is true; the normal points
    away from the middle of the points of these faces, so this is for convex pieces."""
    F = part.f[first:]; pts = [part.v[i] for i in {i for idx, _ in F for i in idx}]; mid = sum(pts, V()) / len(pts)
    for k, (idx, m) in enumerate(F):
        p = [part.v[i] for i in idx]; c = sum(p, V()) / len(p); n = newell(p)
        if n.dot(c - mid) < 0: n = -n
        if test(c, n): part.f[first + k] = (idx, hidden(m))

def fill_mesh(me, part, tri=False, marked=False):         # as in helpers.py; marked: the marked faces stay (`finish` decides on them)
    names = []
    for _, m in part.f:
        if m not in names: names.append(m)
    names.sort(key=lambda m: m.startswith(HIDDEN))        # the marks last, so that leaving them out moves no other colour
    bm = bmesh.new(); vs = [bm.verts.new(p) for p in part.v]
    for idx, m in part.f:
        try: f = bm.faces.new([vs[i] for i in idx])
        except ValueError: continue
        f.material_index = names.index(m)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-6)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    if not marked: bmesh.ops.delete(bm, geom=[f for f in bm.faces if names[f.material_index].startswith(HIDDEN)], context="FACES")
    if tri: bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")
    bm.to_mesh(me); bm.free()
    for n in names:
        if marked or not n.startswith(HIDDEN): me.materials.append(mat(n))

def seen_from_outside(body, others, least=.5e-4):
    """The middles of the marked triangles of `body` of which an eye outside sees more than `least` [m2], left and right
    alike. Eyes: 48 round the car at .3 to 4 m over the ground, 3 and 8 m away. `others`: what else stands in the way
    (the glass). The wheels are not counted on: they turn and travel."""
    from mathutils.bvhtree import BVHTree
    P = []; T = []; M = []
    for me in (body, *others):
        me.calc_loop_triangles(); b = len(P); P += [v.co.copy() for v in me.vertices]
        for t in me.loop_triangles: T.append(tuple(i + b for i in t.vertices)); M.append(me.materials[t.material_index].name)
    B = BVHTree.FromPolygons(P, T); eyes = []; N = 10; keep = set()
    for d, o in ((3, 0), (8, 3.75)):
        for h in (.3, .7, 1.2, 1.7, 2.6, 4):
            for a in range(48): w = math.radians(a * 7.5 + o); eyes.append(V((math.sin(w) * d * .85, -math.cos(w) * (d + .6), h)))
    for t, m in zip(T, M):
        if not m.startswith(HIDDEN): continue
        a, b, c = (P[i] for i in t); n = (b - a).cross(c - a); A = n.length / 2; n.normalize(); g = (a + b + c) / 3
        S = [g + (a * (i / N) + b * (j / N) + c * (1 - (i + j) / N) - g) * .98 for i in range(N + 1) for j in range(N + 1 - i)]
        for e in eyes:
            d = (e - g).normalized().dot(n)
            if d > .02 and A * d > least and sum(1 for p in S if B.ray_cast(p + n * 2e-4, (e - p).normalized(), (e - p).length)[0] is None) / len(S) * A * d > least: keep.add(spot(g)); break
    return keep
def spot(c): return (round(abs(c.x), 3), round(c.y, 3), round(c.z, 3))

def _dist(p, tris): return min((p - geometry.closest_point_on_tri(p, *t)).length for t in tris)

def thin(bm, tol, turn=20.0, soft=(), loose=LOOSE):
    """Collapse points along edges, cheapest first, while no old point or edge middle ends further than `tol` from the
    new surface (and the other way round), no face turns by more than `turn` degrees or into a needle worse than before."""
    bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")
    def border(e): return len(e.link_faces) != 2 or e.link_faces[0].material_index != e.link_faces[1].material_index
    def shape(t):
        a, b, c = t; ar = (b - a).cross(c - a).length; L = max((a - b).length, (b - c).length, (c - a).length); return ar / (L * L) if L else 0
    def cost(v, u):
        """None if v may not go to u, else how far the surface moves."""
        sf = all(f.material_index in soft for f in v.link_faces); tol = loose if sf else base; bend = 60.0 if sf else turn          # the dark lining has its own
        nb = [e for e in v.link_edges if border(e)]
        e = next(x for x in v.link_edges if x.other_vert(v) is u)
        if nb:
            if len(nb) != 2 or e not in nb: return None
            o = [x.other_vert(v) for x in nb if x is not e][0]
            q, t = geometry.intersect_point_line(v.co, u.co, o.co)
            d0 = (v.co - q).length
            if d0 > tol or not 0 <= t <= 1: return None
        if len({w for x in v.link_edges for w in [x.other_vert(v)]} & {w for x in u.link_edges for w in [x.other_vert(u)]}) != len(e.link_faces): return None
        gone = set(e.link_faces); old = [[w.co for w in f.verts] for f in v.link_faces]; new = []
        for f in v.link_faces:
            if f in gone: continue
            t = [u.co if w is v else w.co for w in f.verts]; n = (t[1] - t[0]).cross(t[2] - t[0])
            if n.length < 1e-9: return None
            if n.angle(f.normal, 9) > math.radians(bend): return None
            if shape(t) < min(.02, .5 * shape([w.co for w in f.verts])): return None
            new.append((t, f.material_index))
        if not new: return None
        T = [t for t, _ in new]
        d = _dist(v.co, T)
        for x in v.link_edges:
            if x is not e: d = max(d, _dist((x.other_vert(v).co + v.co) / 2, T))
        for t in T: d = max(d, _dist((t[0] + t[1] + t[2]) / 3, old), *(_dist((t[i] + t[i - 1]) / 2, old) for i in range(3)))
        return d if d <= tol else None
    base = tol; n0 = len(bm.faces)
    while True:
        bm.normal_update(); best = []
        for v in bm.verts:
            for e in v.link_edges:
                u = e.other_vert(v); c = cost(v, u)
                if c is not None: best.append((round(c, 7), tuple(v.co), tuple(u.co), v, u))
        if not best: break
        best.sort(key=lambda t: t[:3]); used = set(); did = 0
        for c, _, _, v, u in best:                        # one sweep: neighbourhoods that do not touch
            ring = {v, u} | {e.other_vert(v) for e in v.link_edges} if v.is_valid and u.is_valid else None
            if ring is None or ring & used: continue
            used |= ring | {e.other_vert(w) for w in ring for e in w.link_edges}
            bmesh.ops.weld_verts(bm, targetmap={v: u}); did += 1
        if not did: break
    print("OUT thin: %d -> %d triangles in this half (%.1f mm)" % (n0, len(bm.faces), tol * 1000))

def even(bm, tol, soft=(), loose=LOOSE):
    """Turn edges inside a panel so that its triangles come out as even as they can: an edge is turned when the two
    diagonals pass each other within `tol` and the worse of the two triangles gets better."""
    def shape(a, b, c): L = max((a - b).length, (b - c).length, (c - a).length); return (b - a).cross(c - a).length / (L * L) if L else 0
    n = 0
    for _ in range(4000):
        bm.normal_update(); c = []
        for e in bm.edges:
            fs = e.link_faces
            if len(fs) != 2 or fs[0].material_index != fs[1].material_index: continue
            a, b = e.verts; p, q = ([v for v in f.verts if v not in e.verts][0] for f in fs)
            if bm.edges.get((p, q)): continue
            r = geometry.intersect_line_line(a.co, b.co, p.co, q.co)
            if r is None or (r[0] - r[1]).length > (loose if fs[0].material_index in soft else tol): continue
            t = (r[0] - a.co).dot(b.co - a.co) / (b.co - a.co).length_squared; u = (r[1] - p.co).dot(q.co - p.co) / (q.co - p.co).length_squared
            if not (.001 < t < .999 and .001 < u < .999): continue
            old = min(shape(a.co, b.co, p.co), shape(a.co, b.co, q.co)); new = min(shape(p.co, q.co, a.co), shape(p.co, q.co, b.co))
            if new > old * 1.05 + 1e-6: c.append((round(new - old, 7), tuple(a.co), tuple(b.co), e))
        if not c: break
        c.sort(key=lambda t: t[:3], reverse=True); used = set()
        for _, _, _, e in c:
            if not e.is_valid: continue
            fs = {f for v in e.verts for f in v.link_faces}
            if fs & used: continue
            a, b = e.verts; pq = [v for f in e.link_faces for v in f.verts if v not in e.verts]
            used |= fs | {f for v in pq for f in v.link_faces}
            bmesh.ops.rotate_edges(bm, edges=[e], use_ccw=False); n += 1
        used.clear()
    return n

def twins(bm):
    """Every proud part on the right that has a twin on the left becomes the left one's exact mirror, triangles too."""
    seen = set(); I = []
    for f in bm.faces:
        if f in seen: continue
        st = [f]; seen.add(f); g = []
        while st:
            a = st.pop(); g.append(a)
            for v in a.verts:
                for b in v.link_faces:
                    if b not in seen: seen.add(b); st.append(b)
        I.append(g)
    key = lambda g, s: frozenset((round(s * v.co.x, 4) + 0., round(v.co.y, 4) + 0., round(v.co.z, 4) + 0.) for f in g for v in f.verts)
    left = {key(g, 1): g for g in I if all(v.co.x > 0 for f in g for v in f.verts)}; n = 0
    for g in [g for g in I if all(v.co.x < 0 for f in g for v in f.verts)]:
        src = left.get(key(g, -1))
        if src is None: continue
        vs = {v for f in g for v in f.verts}; new = {}
        for f in src:
            for v in f.verts:
                if v not in new: new[v] = bm.verts.new((-v.co.x, v.co.y, v.co.z))
        for f in src: q = bm.faces.new([new[v] for v in reversed(f.verts)]); q.material_index = f.material_index
        bmesh.ops.delete(bm, geom=list(vs), context="VERTS"); n += 1
    return n

def finish(obj, extra=None, angle=30, mirror=False, tol=0.0, only=None, drop=None, seen=None):              # as in helpers.py, with `thin` and `even` on the half
    """Tidy what the cuts left, lay the triangles out on one half and mirror them, add the proud parts,
    smooth within a panel and hard at a fold. only / drop: the shell's faces of these colours alone, or without them (the
    room's lining is the cabin's). seen: the middles of the marked faces that stay (None: all stay, still marked)."""
    me = obj.data; bm = bmesh.new(); bm.from_mesh(me)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    if mirror:
        bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(0, 0, 0), plane_no=(1, 0, 0), clear_inner=True)
        bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-4)
        bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(.3), verts=bm.verts, edges=bm.edges, delimit={"MATERIAL"})
        bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")
        if tol:
            soft = {i for i, m in enumerate(me.materials) if m.name in SOFT}
            for _ in range(4):
                a = len(bm.faces); even(bm, tol, soft); thin(bm, tol, soft=soft)
                if len(bm.faces) == a: break
            even(bm, tol, soft)
        for v in bm.verts:
            if abs(v.co.x) < 1e-4: v.co.x = 0
        bmesh.ops.mirror(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], axis="X", merge_dist=1e-4)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        mid = [e for e in bm.edges if all(abs(v.co.x) < 1e-6 for v in e.verts)]                 # flat panels that cross the middle need no edge there
        flat = [e for e in mid if len(e.link_faces) == 2 and e.link_faces[0].material_index == e.link_faces[1].material_index and e.calc_face_angle(9) < math.radians(.3)]
        bmesh.ops.dissolve_edges(bm, edges=flat, use_verts=False, use_face_split=False)
        bmesh.ops.dissolve_verts(bm, verts=[v for v in bm.verts if abs(v.co.x) < 1e-6 and len(v.link_edges) == 2 and abs(v.link_edges[0].other_vert(v).co.z - v.co.z) < 1e-5 and abs(v.link_edges[0].other_vert(v).co.y - v.co.y) < 1e-5])
    else:
        bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-4)
        bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(.3), verts=bm.verts, edges=bm.edges, delimit={"MATERIAL"})
    bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 3], quad_method="BEAUTY", ngon_method="BEAUTY")
    if only or drop:
        gone = [f for f in bm.faces if (me.materials[f.material_index].name in (only or drop)) == bool(drop)]
        bmesh.ops.delete(bm, geom=gone, context="FACES")
    if extra is not None:
        tmp = bpy.data.meshes.new("tmp"); fill_mesh(tmp, extra, marked=True)
        names = [m.name for m in me.materials]; remap = []
        for m in tmp.materials:
            if m.name not in names: me.materials.append(m); names.append(m.name)
            remap.append(names.index(m.name))
        x = bmesh.new(); x.from_mesh(tmp)
        bmesh.ops.dissolve_limit(x, angle_limit=math.radians(.3), verts=x.verts, edges=x.edges, delimit={"MATERIAL"})
        bmesh.ops.triangulate(x, faces=x.faces, quad_method="BEAUTY", ngon_method="BEAUTY"); even(x, 1e-4)
        print("OUT proud parts mirrored: %d pairs" % twins(x))
        if seen is not None:
            hid = [i for i, m in enumerate(tmp.materials) if m.name.startswith(HIDDEN)]; own = {i: tmp.materials.find(tmp.materials[i].name[len(HIDDEN) + 1:]) for i in hid}
            x.normal_update(); marked = [f for f in x.faces if f.material_index in own]; gone = [f for f in marked if spot(f.calc_center_median()) not in seen]
            print("OUT faces that look into the body: %d, seen from outside and kept: %d" % (len(marked), len(marked) - len(gone)))
            for f in marked: f.material_index = own[f.material_index]
            bmesh.ops.delete(x, geom=gone, context="FACES")
        for f in x.faces: f.material_index = remap[f.material_index]
        x.to_mesh(tmp); x.free(); bm.from_mesh(tmp); bpy.data.meshes.remove(tmp)
    for f in bm.faces: f.smooth = True
    for e in bm.edges:
        fs = e.link_faces
        e.smooth = len(fs) == 2 and fs[0].material_index == fs[1].material_index and e.calc_face_angle(0) < math.radians(angle)
    bm.to_mesh(me); bm.free()
    if seen is not None or only or drop:
        used = {q.material_index for q in me.polygons}
        for i in reversed(range(len(me.materials))):
            if i not in used: me.materials.pop(index=i)
    for a in list(me.attributes):
        if a.name == "custom_normal": me.attributes.remove(a)
    m = obj.modifiers.new("wn", "WEIGHTED_NORMAL"); m.keep_sharp = True; m.mode = "FACE_AREA"; m.weight = 50
    dg = bpy.context.evaluated_depsgraph_get(); dg.update()
    new = bpy.data.meshes.new_from_object(obj.evaluated_get(dg)); obj.modifiers.clear()
    return new
