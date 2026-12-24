# Helpers for building a car to the modelling rules (models/STYLE.md): solids, cuts, finishing, checks, pictures.
# Read by a car's 001-build.py (exec); arguments after --: <start.glb> <out folder> <render folder or ->
# Axes: nose to -Y, Z up, metres, +X the driver's side.
import bpy, bmesh, sys, math, os
from types import SimpleNamespace as NS
from mathutils import Vector as V

argv = sys.argv[sys.argv.index("--") + 1:]
SRC, OUT, REN = argv[0], argv[1], argv[2]
# ---------------------------------------------------------------- materials
NEW_MATS = {"chrome": ((.80, .80, .82), 1.0, .18)}
def mat(name):
    m = bpy.data.materials.get(name)
    if m: return m
    col, metal, rough = NEW_MATS[name]
    m = bpy.data.materials.new(name); m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*col, 1); b.inputs["Metallic"].default_value = metal; b.inputs["Roughness"].default_value = rough
    m.use_backface_culling = True
    return m
PAINT, DARK, LINING, RUBBER = "paint", "dark", "c_29292B", "c_131314"

# ---------------------------------------------------------------- solids
class Part:
    def __init__(s): s.v = []; s.f = []
    def add(s, verts, faces, m):
        o = len(s.v); s.v += [V(p) for p in verts]
        for f in faces:
            idx, fm = (f if isinstance(f, tuple) else (f, m))
            s.f.append(([o + i for i in idx], fm))
        return s
    def prism(s, outline, n, d0, d1, m, m_top=None):
        n = V(n).normalized(); k = len(outline)
        verts = [V(p) + n * d1 for p in outline] + [V(p) + n * d0 for p in outline]
        faces = [(list(range(k)), m_top or m), list(range(2 * k - 1, k - 1, -1))]
        faces += [[i, (i + 1) % k, k + (i + 1) % k, k + i] for i in range(k)]
        return s.add(verts, faces, m)
    def slab(s, c, n, u, w, h, proud, sink, m, m_top=None):
        c = V(c); n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized(); v = n.cross(u)
        return s.prism([c - u * w / 2 - v * h / 2, c + u * w / 2 - v * h / 2, c + u * w / 2 + v * h / 2, c - u * w / 2 + v * h / 2], n, -sink, proud, m, m_top)
    def box(s, lo, hi, m):
        return s.prism([(lo[0], lo[1], lo[2]), (hi[0], lo[1], lo[2]), (hi[0], hi[1], lo[2]), (lo[0], hi[1], lo[2])], (0, 0, 1), 0, hi[2] - lo[2], m)
    def disc(s, c, n, u, r, sides, proud, sink, m, m_top=None):
        c = V(c); n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized(); v = n.cross(u)
        return s.prism([c + (u * math.cos(a) + v * math.sin(a)) * r for a in [2 * math.pi * (i + .5) / sides for i in range(sides)]], n, -sink, proud, m, m_top)
    def prism_x(s, prof, x0, x1, m):
        return s.prism([(x0, y, z) for y, z in prof], (1, 0, 0), 0, x1 - x0, m)
    def loft(s, rings, m):
        k = len(rings[0]); verts = [p for r in rings for p in r]; faces = [list(range(k)), list(range(len(verts) - k, len(verts)))]
        for i in range(len(rings) - 1):
            for j in range(k):
                faces.append([i * k + j, i * k + (j + 1) % k, (i + 1) * k + (j + 1) % k, (i + 1) * k + j])
        return s.add(verts, faces, m)

def fill_mesh(me, part, tri=False):
    names = []
    for _, m in part.f:
        if m not in names: names.append(m)
    bm = bmesh.new(); vs = [bm.verts.new(p) for p in part.v]
    for idx, m in part.f:
        try: f = bm.faces.new([vs[i] for i in idx])
        except ValueError: continue
        f.material_index = names.index(m)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-6)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    if tri: bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")    # every face flat before a cut
    bm.to_mesh(me); bm.free()
    for n in names: me.materials.append(mat(n))

def to_obj(name, part, tri=False):
    me = bpy.data.meshes.new(name); fill_mesh(me, part, tri)
    o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); return o

def boolean(target, part, op="DIFFERENCE"):
    cut = to_obj("cutter", part, True)
    m = target.modifiers.new("b", "BOOLEAN"); m.operation = op; m.object = cut; m.solver = "EXACT"; m.material_mode = "TRANSFER"
    dg = bpy.context.evaluated_depsgraph_get(); dg.update()
    me = bpy.data.meshes.new_from_object(target.evaluated_get(dg))
    target.modifiers.clear(); old = target.data; target.data = me; bpy.data.meshes.remove(old)
    cm = cut.data; bpy.data.objects.remove(cut); bpy.data.meshes.remove(cm)

def newell(pts):
    n = V((0, 0, 0))
    for i in range(len(pts)):
        a, b = pts[i], pts[(i + 1) % len(pts)]
        n += V(((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y)))
    return n.normalized()

def inset(pts, margins, hint):
    """Polygon pts (3D, planar, convex) moved inward by a margin per edge; returns points seen
    anticlockwise from outside (the side `hint` points to) and the outward normal."""
    pts = [V(p) for p in pts]; k = len(pts); n = newell(pts)
    if n.dot(V(hint)) < 0:
        pts = pts[::-1]; margins = [margins[(k - 2 - j) % k] for j in range(k)]; n = -n
    u = (pts[1] - pts[0]).normalized(); v = n.cross(u); o = pts[0]
    p2 = [((p - o).dot(u), (p - o).dot(v)) for p in pts]
    lines = []
    for i in range(k):
        a, b = p2[i], p2[(i + 1) % k]; dx, dy = b[0] - a[0], b[1] - a[1]; l = math.hypot(dx, dy)
        nx, ny = -dy / l, dx / l
        lines.append(((a[0] + nx * margins[i], a[1] + ny * margins[i]), (dx, dy)))
    out = []
    for i in range(k):
        (p, d), (q, e) = lines[i - 1], lines[i]
        den = d[0] * e[1] - d[1] * e[0]; t = ((q[0] - p[0]) * e[1] - (q[1] - p[1]) * e[0]) / den
        out.append(o + u * (p[0] + d[0] * t) + v * (p[1] + d[1] * t))
    return out, n

def mx(p): return V((-p.x, p.y, p.z))
def full(h): return h + [mx(q) for q in h[-2:0:-1]]
def finish(obj, extra=None, angle=30, mirror=False):
    """Tidy what the cuts left, make the two sides exact mirrors, add the proud parts, triangles,
    smooth within a panel and hard at a fold."""
    me = obj.data; bm = bmesh.new(); bm.from_mesh(me)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    if mirror:
        bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(0, 0, 0), plane_no=(1, 0, 0), clear_inner=True)
        bmesh.ops.mirror(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], axis="X", merge_dist=1e-4)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-4)
    bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(.3), verts=bm.verts, edges=bm.edges, delimit={"MATERIAL"})
    if extra is not None:
        tmp = bpy.data.meshes.new("tmp"); fill_mesh(tmp, extra)
        names = [m.name for m in me.materials]; remap = []
        for m in tmp.materials:
            if m.name not in names: me.materials.append(m); names.append(m.name)
            remap.append(names.index(m.name))
        old = set(bm.faces); bm.from_mesh(tmp)          # freed slots are reused, so new faces are not simply the last ones
        for f in bm.faces:
            if f not in old: f.material_index = remap[f.material_index]
        bpy.data.meshes.remove(tmp)
    bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")
    for f in bm.faces: f.smooth = True
    for e in bm.edges:
        fs = e.link_faces
        e.smooth = len(fs) == 2 and fs[0].material_index == fs[1].material_index and e.calc_face_angle(0) < math.radians(angle)
    bm.to_mesh(me); bm.free()
    for a in list(me.attributes):
        if a.name == "custom_normal": me.attributes.remove(a)
    m = obj.modifiers.new("wn", "WEIGHTED_NORMAL"); m.keep_sharp = True; m.mode = "FACE_AREA"; m.weight = 50
    dg = bpy.context.evaluated_depsgraph_get(); dg.update()
    new = bpy.data.meshes.new_from_object(obj.evaluated_get(dg)); obj.modifiers.clear()
    return new
# ---------------------------------------------------------------- checks
def tris_of(o): return sum(len(q.vertices) - 2 for q in o.data.polygons)
def checks(o):
    me = o.data; bm = bmesh.new(); bm.from_mesh(me); bm.edges.ensure_lookup_table()
    open_e = sum(1 for e in bm.edges if len(e.link_faces) != 2)
    sliver = 0; twist = 0; worst = 0; bent = 0
    for f in bm.faces:
        L = max(e.calc_length() for e in f.edges); h = 2 * f.calc_area() / L if L > 0 else 0
        if h <= 0 or L / h > 8:
            sliver += 1
            if any(e.smooth and len(e.link_faces) == 2 and e.calc_face_angle(0) > math.radians(1) for e in f.edges): bent += 1
    for e in bm.edges:
        if e.smooth and len(e.link_faces) == 2:
            a = math.degrees(e.calc_face_angle(0)); worst = max(worst, a)
            if a > 12: twist += 1
    xs = sorted((round(v.co.x, 4), round(v.co.y, 4), round(v.co.z, 4)) for v in bm.verts); S = set(xs)
    lone = [q for q in xs if (round(-q[0], 4) + 0.0, q[1], q[2]) not in S and (-q[0], q[1], q[2]) not in S]; asym = len(lone)
    bm.free()
    return dict(tris=tris_of(o), open_edges=open_e, long_thin=sliver, long_thin_on_a_curve=bent, soft_folds_over_12deg=twist, worst_soft_fold=round(worst, 1), unmirrored_verts=asym)

# ---------------------------------------------------------------- pictures
def rig(bg=(.62, .66, .70)):
    sc = bpy.context.scene
    bpy.ops.mesh.primitive_plane_add(size=120, location=(0, 0, -.002)); g = bpy.context.object
    gm = bpy.data.materials.new("ground"); gm.use_nodes = True; b = gm.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (.50, .52, .54, 1); b.inputs["Roughness"].default_value = .9; g.data.materials.append(gm)
    sc.world = bpy.data.worlds.new("w"); sc.world.use_nodes = True
    wb = sc.world.node_tree.nodes["Background"]; wb.inputs[0].default_value = (*bg, 1); wb.inputs[1].default_value = 1.1
    sd = bpy.data.lights.new("sun", "SUN"); sd.energy = 3.4; sd.angle = math.radians(4)
    sun = bpy.data.objects.new("sun", sd); sc.collection.objects.link(sun); sun.rotation_euler = (math.radians(48), 0, math.radians(-130))
    sc.render.engine = "BLENDER_EEVEE" if "BLENDER_EEVEE" in [e.identifier for e in type(sc.render).bl_rna.properties["engine"].enum_items] else "BLENDER_EEVEE_NEXT"
    sc.view_settings.view_transform = "Standard"; sc.render.image_settings.file_format = "PNG"
    try: sc.eevee.taa_render_samples = 32
    except Exception: pass
    return sun

VIEWS = {"front": ((-4.2, -5.4, 2.3), (0, .05, .66), 70, -130), "rear": ((4.2, 5.6, 2.3), (0, -.05, .66), 70, 55),
         "side": ((-11.5, 0.03, 1.0), (0, .03, .74), 105, -150), "nose": ((-1.6, -4.4, 1.15), (0, -.9, .66), 70, -150), "tailq": ((2.2, 4.6, 1.5), (.2, 1.0, .85), 70, 55),
         "top": ((-2.6, -3.2, 5.4), (0, 0, .6), 70, -130)}
def shoot(name, path, sun, res=(960, 600), label=None):
    sc = bpy.context.scene; eye, at, lens, sunz = VIEWS[name]
    cd = bpy.data.cameras.new("rc"); cd.lens = lens; cam = bpy.data.objects.new("rc", cd); sc.collection.objects.link(cam)
    cam.location = eye; cam.rotation_euler = (V(eye) - V(at)).to_track_quat("Z", "Y").to_euler(); sc.camera = cam
    sun.rotation_euler = (math.radians(48), 0, math.radians(sunz))
    t = None
    if label:
        td = bpy.data.curves.new("t", "FONT"); td.body = label; td.size = .075 * 70 / lens
        t = bpy.data.objects.new("t", td); sc.collection.objects.link(t); t.parent = cam; t.location = (-.50 * 70 / lens, .26 * 70 / lens, -2); t.visible_shadow = False
        tm = bpy.data.materials.new("ink"); tm.use_nodes = True; tm.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0, 0, 0, 1); td.materials.append(tm)
    sc.render.resolution_x, sc.render.resolution_y = res; sc.render.resolution_percentage = 100; sc.render.filepath = path
    bpy.ops.render.render(write_still=True)
    if t: bpy.data.objects.remove(t)
    bpy.data.objects.remove(cam)
