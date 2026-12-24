# The clean-mesh steps of every car whose room belongs to its cabin: unseen faces left out, the shell finished as its
# left half and mirrored last, every flat panel cut into its best triangles, window frames cut at the glass, the
# room's faces apart from the shell's. One file for all of them; a car's build script sets what is its own first:
#   CLEAN = dict(crumb=, short=, glass_in=, frame=, middle=, ...)      (the names and their defaults: SET, below)
#   exec(open(.../shared/clean.py).read())                            after its materials and its Part
# Two guards on the line where the glass stands (the cut between a frame's outer part and the room's):
#   a crumb at a pane's corner is closed onto that corner, so the panes' corners stay on their frames;
#   nothing is joined across it, so the shell keeps the outer part and the cabin the inner one.
SET = dict(crumb=1.2e-4,     # [m2] a cut's triangle smaller than this is closed on its shortest side ...
           short=.01,        # [m] ... when that side is shorter than this
           keep=(),          # colours whose points stay when crumbs are closed
           glass_in=.014,    # [m] the glass stands this far behind the skin
           frame=None,       # the colour of a window frame's walls
           middle=(),        # colours that keep their points on the centre line where they face up; empty: every colour does, everywhere
           up=.3,            # how far up such a face has to look (its normal's height)
           angle=30,         # [degrees] an edge is hard over this
           line=False,       # keep the centre line's point where the glass stands too
           blade=4)          # a piece of fewer faces is a flat blade and keeps its own triangles
if set(CLEAN) - set(SET) or "frame" not in CLEAN: raise SystemExit("CLEAN: unknown %s, or no `frame`" % sorted(set(CLEAN) - set(SET)))
SET.update(CLEAN); GLASS_IN = SET["glass_in"]
if "back" not in Part.prism.__code__.co_varnames:      # the helpers' Part closes every solid: here a face can be left out
    def prism(s, outline, n, d0, d1, m, m_top=None, back=True, top=True, skip=()):
        """back=False leaves out the face at d0, top=False the one at d1, skip the side faces of those numbers:
        for faces sunk in another solid, which are never seen. The solid is made whole, so that its faces are
        turned outwards as one, and the unseen faces are taken out after that (fill_mesh)."""
        n = V(n).normalized(); k = len(outline)
        verts = [V(p) + n * d1 for p in outline] + [V(p) + n * d0 for p in outline]
        faces = [(list(range(k)), m_top or m), list(range(2 * k - 1, k - 1, -1))]
        faces += [[i, (i + 1) % k, k + (i + 1) % k, k + i] for i in range(k)]
        f0 = len(s.f); s.unseen |= {f0 + i for i in ([] if top else [0]) + ([] if back else [1]) + [2 + j for j in skip]}
        return s.add(verts, faces, m)

    _init0 = Part.__init__
    def _init(s): _init0(s); s.backs = True; s.unseen = set()
    def _slab(s, c, n, u, w, h, proud, sink, m, m_top=None):
        c = V(c); n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized(); v = n.cross(u)
        return s.prism([c - u * w / 2 - v * h / 2, c + u * w / 2 - v * h / 2, c + u * w / 2 + v * h / 2, c - u * w / 2 + v * h / 2], n, -sink, proud, m, m_top, back=s.backs)
    def _disc(s, c, n, u, r, sides, proud, sink, m, m_top=None):
        c = V(c); n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized(); v = n.cross(u)
        return s.prism([c + (u * math.cos(a) + v * math.sin(a)) * r for a in [2 * math.pi * (i + .5) / sides for i in range(sides)]], n, -sink, proud, m, m_top, back=s.backs)
    def _prism_x(s, prof, x0, x1, m, skip=(), back=True, top=True): return s.prism([(x0, y, z) for y, z in prof], (1, 0, 0), 0, x1 - x0, m, skip=skip, back=back, top=top)
    def _box(s, lo, hi, m, back=True, top=True, skip=()):
        return s.prism([(lo[0], lo[1], lo[2]), (hi[0], lo[1], lo[2]), (hi[0], hi[1], lo[2]), (lo[0], hi[1], lo[2])], (0, 0, 1), 0, hi[2] - lo[2], m, back=back, top=top, skip=skip)
    Part.__init__ = _init; Part.prism = prism; Part.slab = _slab; Part.disc = _disc; Part.prism_x = _prism_x; Part.box = _box

def fill_mesh(me, part, tri=False):
    names = []
    for _, m in part.f:
        if m not in names: names.append(m)
    bm = bmesh.new(); vs = [bm.verts.new(p) for p in part.v]; unseen = []
    for k, (idx, m) in enumerate(part.f):
        try: f = bm.faces.new([vs[i] for i in idx])
        except ValueError: continue
        f.material_index = names.index(m)
        if k in part.unseen: unseen.append(f)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-6)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bmesh.ops.delete(bm, geom=[f for f in unseen if f.is_valid], context="FACES")
    if tri: bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")
    bm.to_mesh(me); bm.free()
    for n in names: me.materials.append(mat(n))


def split_frames(bm, names, frames):
    """Each window's frame (the hole's walls) is cut where the glass stands: the part outside the glass is the
    shell's, the part behind it the room's (marked in the face layer "inner"). The shell then has corners where
    the pane's are, so the pane meets the body on its own edge."""
    lay = bm.faces.layers.int.new("inner")
    if SET["frame"] not in names: return lay
    ri = names.index(SET["frame"])
    for o, n in frames:
        u = (o[1] - o[0]).normalized(); v = n.cross(u); p2 = [V(((q - o[0]).dot(u), (q - o[0]).dot(v))) for q in o]
        def near(c):
            d = (c - o[0]).dot(n)
            if not -.15 < d < .07: return False
            c2 = V(((c - o[0]).dot(u), (c - o[0]).dot(v))); best = 1e9
            for i in range(len(p2)):
                a, b = p2[i], p2[(i + 1) % len(p2)]; t = max(0, min(1, (c2 - a).dot(b - a) / (b - a).length_squared))
                best = min(best, (c2 - (a + (b - a) * t)).length)
            return best < .006
        own = [f for f in bm.faces if f.material_index == ri and near(f.calc_center_median())]
        geom = list({e for f in own for e in f.edges}) + list({q for f in own for q in f.verts}) + own
        bmesh.ops.bisect_plane(bm, geom=geom, plane_co=o[0] - n * GLASS_IN, plane_no=n, dist=1e-5)
        for f in bm.faces:
            c = f.calc_center_median()
            if f.material_index == ri and near(c) and (c - o[0]).dot(n) < -GLASS_IN: f[lay] = 1
    return lay

def right_side(bm, names, frames, body):
    """Stops the build when a frame's face stands on the wrong side of the glass: behind it in the body, before it in the room."""
    wrong = 0
    for f in bm.faces:
        if names[f.material_index] != SET["frame"]: continue
        for o, n in frames:
            u = (o[1] - o[0]).normalized(); v = n.cross(u); p2 = [V(((q - o[0]).dot(u), (q - o[0]).dot(v))) for q in o]
            for sg in (1, -1):
                Q = [V((sg * q.co.x, q.co.y, q.co.z)) for q in f.verts]; c = sum(Q, V()) / len(Q); d = [(q - o[0]).dot(n) + GLASS_IN for q in Q]
                if not -.15 < (c - o[0]).dot(n) < .07: continue
                c2 = V(((c - o[0]).dot(u), (c - o[0]).dot(v)))
                off = min((c2 - (a + (b - a) * max(0, min(1, (c2 - a).dot(b - a) / (b - a).length_squared)))).length for a, b in zip(p2, p2[1:] + p2[:1]))
                if off < .012 and (min(d) < -1e-3 if body else max(d) > 1e-3): wrong += f.calc_area(); break
            else: continue
            break
    if wrong > 1e-4: raise SystemExit("OUT CHECK FAILED: %.0f square cm of window frame on the wrong side of the glass, in the %s" % (wrong * 1e4, "body" if body else "room"))

def best_triangles(pts):
    """A flat polygon's triangles (corner numbers), chosen so that as few as can be are long and thin and the
    thinnest is as fat as can be: every way of cutting it is weighed (no points are added). pts: 2D, anticlockwise."""
    n = len(pts)
    def cross(o, a, b): return (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    def meet(a, b, c, d):                                   # the open lengths a-b and c-d cross, or one's end lies on the other
        d1, d2, d3, d4 = cross(c, d, a), cross(c, d, b), cross(a, b, c), cross(a, b, d); e = 1e-10
        return ((d1 > e and d2 < -e) or (d1 < -e and d2 > e)) and ((d3 > e and d4 < -e) or (d3 < -e and d4 > e))
    def on(a, b, q):                                        # q on the open length a-b
        if abs(cross(a, b, q)) > 1e-9: return False
        t = ((q[0] - a[0]) * (b[0] - a[0]) + (q[1] - a[1]) * (b[1] - a[1])) / ((b[0] - a[0]) ** 2 + (b[1] - a[1]) ** 2)
        return 1e-6 < t < 1 - 1e-6
    def inside(q):
        c = False
        for i in range(n):
            a, b = pts[i], pts[(i + 1) % n]
            if (a[1] > q[1]) != (b[1] > q[1]) and q[0] < a[0] + (q[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]): c = not c
        return c
    ok = {}
    def diag(i, j):
        if (j - i) % n in (1, n - 1): return True
        k = (min(i, j), max(i, j))
        if k not in ok:
            a, b = pts[i], pts[j]
            good = inside(((a[0] + b[0]) / 2, (a[1] + b[1]) / 2))
            for m in range(n):
                if not good: break
                if m not in (i, j) and on(a, b, pts[m]): good = False
                c, d = pts[m], pts[(m + 1) % n]
                if m not in (i, j) and (m + 1) % n not in (i, j) and meet(a, b, c, d): good = False
            ok[k] = good
        return ok[k]
    def cost(i, k, j):
        a, b, c = pts[i], pts[k], pts[j]; ar = cross(a, b, c) / 2
        if ar < 1e-9: return None
        L2 = max((a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2, (b[0] - c[0]) ** 2 + (b[1] - c[1]) ** 2, (c[0] - a[0]) ** 2 + (c[1] - a[1]) ** 2)
        asp = L2 / (2 * ar); return asp if asp <= 8 else 1000 + min(asp, 1e4)
    INF = float("inf"); dp = [[0.0] * n for _ in range(n)]; cut = [[-1] * n for _ in range(n)]
    for gap in range(2, n):
        for i in range(n - gap):
            j = i + gap; best = INF; bk = -1
            if diag(i, j):
                for k in range(i + 1, j):
                    if dp[i][k] == INF or dp[k][j] == INF or not diag(i, k) or not diag(k, j): continue
                    c = cost(i, k, j)
                    if c is None: continue
                    t = dp[i][k] + dp[k][j] + c
                    if t < best: best, bk = t, k
            dp[i][j] = best; cut[i][j] = bk
    if dp[0][n - 1] == INF: return None
    out = []; todo = [(0, n - 1)]
    while todo:
        i, j = todo.pop()
        if j - i < 2: continue
        k = cut[i][j]; out.append((i, k, j)); todo += [(i, k), (k, j)]
    return out

def triangulate(bm, faces):
    """Each flat face is cut the best way (best_triangles); one that cannot be is left to Blender's own."""
    left = []
    for f in list(faces):
        if len(f.verts) == 3: continue
        if len(f.verts) > 60: left.append(f); continue
        n = f.normal.copy(); vs = list(f.verts); o = vs[0].co
        u = max(((vs[i + 1].co - vs[i].co) for i in range(len(vs) - 1)), key=lambda d: d.length).normalized(); u = (u - n * u.dot(n)).normalized(); v = n.cross(u)
        tris = best_triangles([((q.co - o).dot(u), (q.co - o).dot(v)) for q in vs])
        if tris is None: left.append(f); continue
        mi, tags = f.material_index, {l: f[l] for l in bm.faces.layers.int.values()}
        bmesh.ops.delete(bm, geom=[f], context="FACES_ONLY")
        for i, k, j in tris:
            try: g = bm.faces.new((vs[i], vs[k], vs[j]))
            except ValueError: continue
            g.material_index = mi
            for l, x in tags.items(): g[l] = x
    left = [f for f in left if f.is_valid]
    if left: bmesh.ops.triangulate(bm, faces=left, quad_method="BEAUTY", ngon_method="BEAUTY")
    return len(left)

def twin_parts(bm):
    """A separate piece wholly on the right whose points are the mirror of a piece on the left (a lamp, a handle)
    takes the left one's triangles, mirrored. A piece with no twin (the door mirror, a wiper, the tailpipe) and
    one that crosses the middle (a bumper, a plate) stay as they are."""
    seen = set(); parts = []
    for f in bm.faces:
        if f in seen: continue
        grp = [f]; seen.add(f); i = 0
        while i < len(grp):
            for e in grp[i].edges:
                for h in e.link_faces:
                    if h not in seen: seen.add(h); grp.append(h)
            i += 1
        parts.append(grp)
    key = lambda c, sg=1: (round(sg * c.x, 4), round(c.y, 4), round(c.z, 4))
    left = {}
    for g in parts:
        vs = {v for f in g for v in f.verts}
        if all(v.co.x > 1e-4 for v in vs): left[frozenset(key(v.co, -1) for v in vs)] = g
    n = 0
    for g in parts:
        vs = {v for f in g for v in f.verts}
        if not all(v.co.x < -1e-4 for v in vs) or len(g) < SET["blade"]: continue
        src = left.get(frozenset(key(v.co) for v in vs))
        if src is None: continue
        at = {key(v.co): v for v in vs}; made = [(tuple(at[key(v.co, -1)] for v in reversed(f.verts)), f.material_index) for f in src]
        bmesh.ops.delete(bm, geom=g, context="FACES_ONLY")
        for q, mi in made: bm.faces.new(q).material_index = mi
        n += 1
    bmesh.ops.delete(bm, geom=[e for e in bm.edges if not e.link_faces], context="EDGES")
    print("OUT   pieces on the right given their left twin's triangles:", n)

def half_and_mirror(me):
    """The proud parts as their left half, cut into triangles, and its image: a part on the right is its left
    twin's image point for point and triangle for triangle, and one that crosses the middle (a bumper, a spoiler)
    is cut on the centre line."""
    bm = bmesh.new(); bm.from_mesh(me)
    bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(0, 0, 0), plane_no=(1, 0, 0), clear_inner=True)
    for q in bm.verts:
        if abs(q.co.x) < 1e-5: q.co.x = 0
    bm.normal_update(); triangulate(bm, bm.faces)
    tw = {q: (q if q.co.x == 0 else bm.verts.new((-q.co.x, q.co.y, q.co.z))) for q in list(bm.verts)}
    for f in list(bm.faces):
        try: g = bm.faces.new([tw[q] for q in reversed(f.verts)])
        except ValueError: continue
        g.material_index = f.material_index
    bm.to_mesh(me); bm.free()

def drop_sunk(me, shell):
    """Faces wholly inside the shell's own material (a lamp's foot, a bumper's inner side, a box's underside in
    the floor) are never seen and are left out. shell: the closed shell's mesh."""
    from mathutils.bvhtree import BVHTree
    bs = bmesh.new(); bs.from_mesh(shell); tree = BVHTree.FromBMesh(bs)
    dirs = [V((.31, .52, .795)).normalized(), V((-.42, .27, -.866)).normalized()]
    def hits(p, d):
        n = 0; o = V(p)
        for _ in range(64):
            h = tree.ray_cast(o, d)
            if h[0] is None: break
            n += 1; o = h[0] + d * 1e-5
        return n
    inn = lambda p: tree.find_nearest(p)[3] > 5e-4 and all(hits(p, d) % 2 == 1 for d in dirs)
    bm = bmesh.new(); bm.from_mesh(me)
    gone = [f for f in bm.faces if all(inn(q.co) for q in f.verts) and inn(f.calc_center_median())]
    n = sum(len(f.verts) - 2 for f in gone)
    bmesh.ops.delete(bm, geom=gone, context="FACES"); bm.to_mesh(me); bm.free(); bs.free()
    return n

def finish(obj, extra=None, angle=None, mirror=False, flats=None, only=None, drop=None, frames=None, lone=None, halves=False, inside=None):
    """mirror: the shell is finished as its left half (tidied, its window frames cut at the glass, every flat
    panel cut into its best triangles, the cuts' crumbs closed) and then mirrored, so that the right is the
    left's image point for point. Then the proud parts are added, and edges are smooth within a panel and hard
    at a fold. flats: (points, material, facing) faces added as they are."""
    angle = angle or SET["angle"]; me = obj.data; bm = bmesh.new(); bm.from_mesh(me); inner = None
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    if mirror:
        bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(0, 0, 0), plane_no=(1, 0, 0), clear_inner=True)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-4)
    bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(.3), verts=bm.verts, edges=bm.edges, delimit={"MATERIAL"})
    if mirror:
        inner = split_frames(bm, [q.name for q in me.materials], frames) if frames else None
        bm.normal_update(); fell = triangulate(bm, bm.faces)
        if fell: print("OUT   panels left to Blender's own triangles:", fell)
        ends = [q - n * GLASS_IN for o, n in frames or [] for q in o]                             # the panes' corners
        hold = lambda q: any((q.co - c).length < 1e-4 for c in ends)
        kept = lambda q: any(me.materials[f.material_index].name in SET["keep"] for f in q.link_faces)
        for _ in range(4):                 # the cuts' crumbs: a small triangle is closed on its shortest side
            es = {min(f.edges, key=lambda e: e.calc_length()) for f in bm.faces if f.calc_area() < SET["crumb"]}
            es = [e for e in es if e.calc_length() < SET["short"] and not (abs(e.verts[0].co.x) < 1e-5) != (abs(e.verts[1].co.x) < 1e-5)]
            es = [e for e in es if not any(kept(q) for q in e.verts) and not all(hold(q) for q in e.verts)]
            if not es: break
            first = [e for e in es if any(hold(q) for q in e.verts)]; busy = {q for e in first for q in e.verts}
            es = first + [e for e in es if not busy & set(e.verts)]        # what touches a crumb at a pane's corner waits for the next round
            for a, b in [sorted(e.verts, key=hold) for e in first]: a.co = b.co      # closed onto the corner, not half way to it
            bmesh.ops.collapse(bm, edges=es); bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-5)
        for q in bm.verts:
            if abs(q.co.x) < 1e-5: q.co.x = 0
        bmesh.ops.mirror(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], axis="X", merge_dist=1e-5)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        # A flat panel that crosses the middle keeps its points on the centre line where it is looked at (paint
        # facing up: bonnet, roof, boot lid, the screens' surrounds), so that its triangles are mirrored too. Underneath and on the dark and bright
        # parts those points are taken out and the panel is cut again as one: its points stay mirrored, its
        # middle triangles cannot be. With no colours in `middle` they are kept everywhere.
        names = [q.name for q in me.materials]; bm.normal_update()
        plain = lambda f: names[f.material_index] not in SET["middle"] or f.normal.z < SET["up"]
        one = lambda e: inner is None or len({f[inner] for f in e.link_faces}) == 1        # not across the glass's line
        mid = [e for e in bm.edges if (e.verts[0].co.x == 0 or e.verts[1].co.x == 0) and one(e) and all(plain(f) for f in e.link_faces)]
        if mid and SET["middle"]:
            bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(.3), verts=[q for q in bm.verts if q.co.x == 0 and all(plain(f) for f in q.link_faces) and not (SET["line"] and inner is not None and len({f[inner] for f in q.link_faces}) == 2)], edges=mid, delimit={"MATERIAL"})
            bm.normal_update(); triangulate(bm, [f for f in bm.faces if len(f.verts) > 3])
    if only or drop:                       # the room's faces apart from the shell's
        names = [q.name for q in me.materials]
        room = lambda f: names[f.material_index] in (drop or only) or (inner is not None and f[inner] == 1)
        gone = [f for f in bm.faces if room(f) == bool(drop)]
        bmesh.ops.delete(bm, geom=gone, context="FACES")
        if inner is not None: right_side(bm, names, frames, bool(drop))
    for part, half in ((extra, halves), (lone, False)):      # lone: the parts that are on one side on purpose
        if part is None: continue
        tmp = bpy.data.meshes.new("tmp"); fill_mesh(tmp, part)
        if half: half_and_mirror(tmp)
        if inside is not None: print("OUT   triangles of proud parts inside the shell, left out:", drop_sunk(tmp, inside))
        names = [m.name for m in me.materials]; remap = []
        for m in tmp.materials:
            if m.name not in names: me.materials.append(m); names.append(m.name)
            remap.append(names.index(m.name))
        old = set(bm.faces); bm.from_mesh(tmp)
        for f in bm.faces:
            if f not in old: f.material_index = remap[f.material_index]
        bpy.data.meshes.remove(tmp)
    for pts, m, facing in (flats or []):
        names = [q.name for q in me.materials]
        if m not in names: me.materials.append(mat(m)); names.append(m)
        f = bm.faces.new([bm.verts.new(p) for p in pts]); f.material_index = names.index(m); f.normal_update()
        if f.normal.dot(facing) < 0: f.normal_flip()
    bm.normal_update(); triangulate(bm, [f for f in bm.faces if len(f.verts) > 3])
    if mirror: twin_parts(bm)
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

