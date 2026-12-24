# Faces of the body no eye can reach are left out (STYLE.md, rule 6). Read by 001-build.py (exec).
# Rays run from each triangle to eyes round the car (from 0.25 m over the ground up) and to eyes at the two front
# seats and the rear bench, with the front wheels straight and turned 33 degrees either way and the wheels at rest,
# 7 cm down and 5 cm up. For the eyes outside the glass is shut (a parked car's is dark); from the seats it is open
# and the cabin stands in place. A triangle one ray reaches stays, and so does one seen only from under the car
# (the belly): the body stays shut for a car on its side. The parts some colours wear and the door mirrors are not
# in the way, so a face only they hide stays. The left half decides for its twin on the right.
import random
from mathutils import Matrix
from mathutils.bvhtree import BVHTree
def drop_straight(P, F, off=.001):
    # A point in the middle of a straight open edge, all its faces in one plane and one colour, held a face that has
    # left: it slides onto its neighbour along that edge (nothing moves by more than 1 mm). Left and right together.
    key = lambda i, sg=1: (round(sg * P[i].x, 4) + 0.0, round(P[i].y, 4), round(P[i].z, 4))
    def tryit(F, v, a):                                                      # the faces with v slid onto a, or None
        out = []; na = None; thin = min((P[t[1]] - P[t[0]]).cross(P[t[2]] - P[t[0]]).length / max((P[t[i]] - P[t[i - 1]]).length for i in range(3)) for t in (f[0] for f in F if v in f[0]))      # no thinner a face than was there
        for f in F:
            if v in f[0] and a in f[0]: na = f[3][f[0].index(a)]
        for f in F:
            if v not in f[0]: out.append(f); continue
            if a in f[0]: continue
            t = [a if i == v else i for i in f[0]]; n0 = (P[f[0][1]] - P[f[0][0]]).cross(P[f[0][2]] - P[f[0][0]]); n1 = (P[t[1]] - P[t[0]]).cross(P[t[2]] - P[t[0]])
            L = max((P[t[i]] - P[t[i - 1]]).length for i in range(3))
            if n1.length < 1e-9 or n0.dot(n1) <= 0 or n1.length / L < min(.004, thin): return None
            out.append([t, f[1], f[2], [na if i == v else n for i, n in zip(f[0], f[3])]])
        return out if len(out) < len(F) else None
    again = True
    while again:
        again = False; cnt = {}; by = {}
        for f in F:
            for k in range(3): e = (f[0][k], f[0][k - 1]); cnt[frozenset(e)] = cnt.get(frozenset(e), 0) + 1; by.setdefault(f[0][k], []).append(f)
        rim = {}
        for e, c in cnt.items():
            if c == 1:
                for i in e: rim.setdefault(i, []).append(next(j for j in e if j != i))
        at = {}
        for i in by: at.setdefault(key(i), []).append(i)
        def free(v):
            if len(rim.get(v, ())) != 2 or len(at[key(v)]) != 1 or len({f[1] for f in by[v]}) != 1: return False
            a, b = rim[v]; d = (P[b] - P[a])
            if d.length < 1e-6 or (P[v] - P[a]).cross(d).length / d.length > off or (P[a] - P[v]).dot(P[b] - P[v]) >= 0: return False
            big = max(by[v], key=lambda f: (P[f[0][1]] - P[f[0][0]]).cross(P[f[0][2]] - P[f[0][0]]).length); n = (P[big[0][1]] - P[big[0][0]]).cross(P[big[0][2]] - P[big[0][0]]).normalized()
            return all(abs((P[i] - P[v]).dot(n)) <= off for f in by[v] for i in f[0])
        for v in sorted(by, key=lambda i: key(i)):
            if P[v].x < -1e-5 or not free(v): continue
            w = at.get(key(v, -1), [None])[0]
            for a in rim[v]:
                G = tryit(F, v, a)
                if G is None: continue
                if w is not None and w != v and free(w):
                    b = at.get(key(a, -1), [None])[0]; G = tryit(G, w, b) if b is not None and b in rim[w] else None
                    if G is None: continue
                elif w != v: continue                                        # its twin has to stay, so it stays
                F = G; again = True; break
            if again: break
    return F
def drop_unseen(ob, seats, bench):
    rnd = random.Random(7); WH = ("wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr")
    def tris(o, M):
        o.data.calc_loop_triangles(); return [M @ v.co for v in o.data.vertices], [tuple(t.vertices) for t in o.data.loop_triangles]
    def tree(parts):
        P = []; T = []
        for vs, ts in parts: b = len(P); P += vs; T += [(i + b, j + b, k + b) for i, j, k in ts]
        return BVHTree.FromPolygons(P, T)
    def wheel_at(n, steer, drop):
        M = ob[n].matrix_world.copy(); p = M.translation.copy(); R = Matrix.Rotation(math.radians(steer if n in WH[:2] else 0), 4, "Z")
        return Matrix.Translation(p + V((0, 0, -drop))) @ R @ Matrix.Translation(-p) @ M
    def scene(steer, drop, inside=False):
        parts = [tris(ob["body"], ob["body"].matrix_world)] + [tris(ob[w], wheel_at(w, steer, drop)) for w in WH]
        return tree(parts + [tris(ob[n], ob[n].matrix_world) for n in (("cabin", "steering_wheel") if inside else ("glass",))])
    def ball(n, d, lo, hi):
        out = []
        for _ in range(n):
            z = rnd.uniform(lo, hi); a = rnd.uniform(0, 2 * math.pi); r = math.sqrt(1 - z * z); out.append(V((d * r * math.cos(a), d * r * math.sin(a), d * z)))
        return out
    far = [p for d in (2.4, 7.0) for p in ball(260, d, .02, 1) if p.z >= .25]
    for _ in range(260):
        a = rnd.uniform(0, 2 * math.pi); d = rnd.uniform(1.05, 1.9); far.append(V((d * math.cos(a) * .85, d * math.sin(a) * 1.25 + (YF + YR) / 2, rnd.uniform(.25, 1.9))))
    far = [p for p in far if abs(p.x) > .85 or p.z > 1.5 or not YNOSE - .06 < p.y < YTAIL + .06]      # clear of the car itself
    below = [p + V((0, 0, .2)) for p in ball(200, 4, -1, .08)]
    sit = [V(e) + V((rnd.uniform(-.14, .14), rnd.uniform(-.14, .14), rnd.uniform(-.12, .06))) for e in seats for _ in range(60)]
    sit += [V(bench) + V((rnd.uniform(-.4, .4), rnd.uniform(-.12, .12), rnd.uniform(-.1, .1))) for _ in range(60)]
    SC = [(scene(0, 0), far), (scene(33, .07), far), (scene(-33, .07), far), (scene(33, -.05), far), (scene(-33, -.05), far), (scene(0, 0, True), sit), (scene(0, 0), below)]
    grid = [(1 / 3, 1 / 3)] + [(i / 5, j / 5) for i in range(6) for j in range(6 - i)]
    def seen(A, B, C):
        n = (B - A).cross(C - A)
        if n.length < 1e-12: return False
        n.normalize(); g = (A + B + C) / 3; pts = [g + (A * a + B * b + C * (1 - a - b) - g) * .985 + n * 3e-4 for a, b in grid]
        for bvh, eyes in SC:
            for e in eyes:
                if (e - g).dot(n) <= 0: continue
                for p in pts:
                    d = e - p; L = d.length; d /= L
                    if d.dot(n) > .002 and bvh.ray_cast(p + d * 1e-4, d, L)[0] is None: return True
        return False
    near = [V((sx * x, y, z)) for sx in (1, -1) for x, y in ((1.6, -2.4), (.9, -3.2), (.3, -3.0), (2.4, -1.2), (2.6, .2), (2.4, 1.4), (1.6, 2.6), (.9, 3.2), (.3, 3.0)) for z in (.25, .6, .95, 1.4, 2.2)]
    def slit(A, B, C):                                                       # a face that seems hidden is asked again, point by point every 1 cm: a strip of 6 mm may show between two parts
        n = (B - A).cross(C - A)
        if n.length < 1e-12: return False
        n.normalize(); L = sorted(((B - A).length, (C - B).length, (A - C).length)); h = (B - A).cross(C - A).length / L[2]; k = min(60, max(4, int(L[2] / .01))); m = min(60, max(4, int(h / .005)))
        q = max(((A, B, C), (B, C, A), (C, A, B)), key=lambda t: (t[1] - t[0]).length); pts = []
        for j in range(m):
            t = (j + .5) / m; a = q[0].lerp(q[2], t); b = q[1].lerp(q[2], t); r = max(1, int(k * (1 - t))); pts += [a.lerp(b, (i + .5) / r) + n * 3e-4 for i in range(r)]
        for bvh, eyes in [(SC[0][0], near), (SC[1][0], near), (SC[2][0], near), (SC[5][0], sit[::12])]:
            for e in eyes:
                if (e - A).dot(n) <= .01: continue
                for p in pts:
                    d = e - p; D = d.length; d /= D
                    if bvh.ray_cast(p + d * 1e-4, d, D)[0] is None: return True
        return False
    o = ob["body"]; me = o.data; M = o.matrix_world; key = lambda f, sg: frozenset((round(sg * me.vertices[i].co.x, 4) + 0.0, round(me.vertices[i].co.y, 4), round(me.vertices[i].co.z, 4)) for i in f.vertices)
    twin = {key(f, 1): f.index for f in me.polygons}; gone = set(); done = set()
    for f in me.polygons:
        if f.center.x < -1e-6 or f.index in done: continue
        q = [M @ me.vertices[i].co for i in f.vertices]
        if seen(*q) or slit(*q): done.add(f.index); done.add(twin.get(key(f, -1))); continue
        gone.add(f.index); t = twin.get(key(f, -1))
        if t is not None: gone.add(t)
    for f in me.polygons:                                                    # what has no twin decides for itself
        if f.center.x < -1e-6 and f.index not in gone and f.index not in done and key(f, -1) not in twin and not seen(*[M @ me.vertices[i].co for i in f.vertices]) and not slit(*[M @ me.vertices[i].co for i in f.vertices]): gone.add(f.index)
    # what is left, as plain lists: corner points, material, smooth flag and the shading each corner had
    P = [v.co.copy() for v in me.vertices]; F = [[list(p.vertices), p.material_index, p.use_smooth, [me.corner_normals[l].vector.copy() for l in p.loop_indices]] for p in me.polygons if p.index not in gone]
    area = sum(me.polygons[i].area for i in gone); mats = list(me.materials); n0 = len(F); F = drop_straight(P, F)
    used = sorted({i for f in F for i in f[0]}); at = {i: k for k, i in enumerate(used)}; new = bpy.data.meshes.new(me.name + "_seen")
    for m in mats: new.materials.append(m)
    new.from_pydata([P[i] for i in used], [], [[at[i] for i in f[0]] for f in F])
    for p, f in zip(new.polygons, F): p.material_index = f[1]; p.use_smooth = f[2]
    new.update(); new.normals_split_custom_set([tuple(n) for f in F for n in f[3]]); new.update(); name = me.name; o.data = new; bpy.data.meshes.remove(me); new.name = name      # each corner keeps the shading it had
    print("OUT faces of the body no eye reaches, left out: %d (%.2f m2); points on a straight open edge taken out: %d triangles fewer" % (len(gone), area, n0 - len(F)))
