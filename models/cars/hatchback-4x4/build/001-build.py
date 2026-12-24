# The hatchback 4x4 modelled again from nothing, cleanly, on the lines of the first model.
# Run:  blender -b --python-exit-code 1 --python models/cars/hatchback-4x4/build/001-build.py -- models/cars/hatchback-4x4/start.glb target/models/hatchback-4x4 <render folder or ->
# Writes before-lever.blend, which 002-gear-lever.py finishes.
# Every figure of shape below was measured on the first model (sections every 10-30 cm, the outlines of its
# arches, flares, bumpers, lamps and glass); lengths ahead of the front axle and behind the rear one are
# set to the factory sheet's overhangs (0.585 / 0.635), which the first model exceeded by 5 cm in front.
# Helpers (solids, cuts, finishing, checks, pictures) come from models/shared/helpers.py.
import sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "helpers.py")).read())
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "trim.py")).read())
def shared(name):                                # the steps all cars share: models/shared
    return open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", name)).read()
exec(shared("start.py"))
exec(shared("check.py"))
TOL = .002    # [m] how far `thin` may move the shell
NEW_MATS["chrome"] = ((.80, .80, .82), 1.0, .5)     # the game draws a node with one roughness: the body's is 0.5

SOFT |= {LINING, RUBBER}
LEAN = True    # the trimmed build (body within 1,500 triangles); False gives the richer one it was cut down from
T = .035                       # wall of the shell
G = .010                       # groove
YF, YR = -1.075, 1.095         # wheel centres (the physics')
X_IN = .485                    # inner wall of the wheel housings
HUB = "c_A8ABAD"

def lerp(a, b, t): return a + (b - a) * t

# ------------------------------------------------------------------ the hull's rings
# half ring: 0 bottom centre, 1 sill, 2 side low, 3 side top, 4 waist, 5 roof edge low, 6 roof edge, 7 roof mid, 8 top centre
def deck(y, W, zb, zs, dx=0.0, cr=0.0, b=.06, h=.07):
    if LEAN: cr = 0.0                                                   # the bonnet's 8 mm crown is given up
    wa = V((W - b - dx, y, zs))
    return [V((0, y, zb)), V((W - .035 - dx, y, zb)), V((W - dx, y, zb + .07)), V((W - b / 3 - dx, y, zs - h)), wa, wa.copy(), wa.copy(), V((.35, y, zs + .8 * cr)), V((0, y, zs + cr))]
def roof(y, W, zb, zs, zr, cr, xr, c=.03):
    wa = V((W - .047, y, zs)); edge = V((xr, y, zr))
    return [V((0, y, zb)), V((W - .035, y, zb)), V((W, y, zb + .07)), V((W - .02, y, zs - .065)), wa, edge + (wa - edge).normalized() * (.8 * c), V((xr - c, y, zr)), V((xr * .5, y, zr + .75 * cr)), V((0, y, zr + cr))]

def rings():
    R = NS()
    R.ncap = deck(-1.600, .680, .38, .786, cr=.008, b=.015, h=.02)      # the nose is square in section (measured on the first model)                    # a square nose corner, as the first model's
    R.npre = deck(-1.586, .682, .38, .800, cr=.008, b=.015, h=.02)                    # with the cap ring: the bevelled brow over the lamps, as the first model's
    if LEAN:                                                            # the bevel is the brow only: below the lamps' top the bumper covers it
        for i in (0, 1, 2, 3): R.npre[i] = R.ncap[i].copy()
    R.B1 = deck(-1.280, .703, .26, .880, cr=.008)                       # the bonnet's kink
    R.S2 = deck(-.750, .722, .23, .939)                                 # scuttle
    R.r = [roof(-.220, .726, .23, .945, 1.395, .000, .545),            # roof: front edge
           roof(.050, .727, .23, .950, 1.417, .012, .556),
           roof(.447, .728, .23, .958, 1.433, .018, .570),             # at the pillar behind the door
           roof(.850, .723, .23, .966, 1.440, .020, .575),
           roof(1.235, .711, .23, .975, 1.441, .000, .570)]            # rear edge
    if LEAN: R.r = [R.r[0], R.r[2], R.r[4]]                             # the roof's two middle rings moved it by under 1 cm
    R.tpre = deck(1.625, .702, .40, 1.000)                              # the rear window's foot
    R.tcap = deck(1.665, .700, .40, 1.000, dx=.03)
    if LEAN:                                                            # the tail's lower edge ends behind the apron, not 1.5 cm below it
        for q in R.tpre[:2]: q.z = .4477              # on the line from the floor to the tail panel's foot: one flat face
        R.tcap[1] = R.tcap[2].copy(); R.tcap[0] = V((0, R.tcap[2].y, R.tcap[2].z))      # its panel stays upright; the fold lies behind the bumper
    R.all = [R.ncap, R.npre, R.B1, R.S2] + R.r + [R.tpre, R.tcap]
    R.mid = [R.B1, R.S2] + R.r + [R.tpre]
    return R

def ring_at(R, y):
    m = R.mid; y = min(max(y, m[0][0].y), m[-1][0].y)
    for a, b in zip(m, m[1:]):
        if a[0].y <= y <= b[0].y:
            t = (y - a[0].y) / (b[0].y - a[0].y); return [lerp(p, q, t) for p, q in zip(a, b)]
    raise ValueError(y)
def side_pt(R, y, z):                       # on the body side between its low and top lines
    r = ring_at(R, y); a, b = r[2], r[3]; t = (z - a.z) / (b.z - a.z); q = lerp(a, b, t); return V((q.x, y, z))
def roof_z(R, x, y):
    r = ring_at(R, y); pts = [r[8], r[7], r[6]]
    for a, b in zip(pts, pts[1:]):
        if a.x <= x <= b.x: return lerp(a.z, b.z, (x - a.x) / (b.x - a.x))
    return pts[-1].z
def out_n(pts, hint):
    n = newell([V(p) for p in pts]); return n if n.dot(V(hint)) > 0 else -n

def arch_line(y, g=0.0):
    return [(y + .36 + g, .28), (y + .223 + .8 * g, .563 + g), (y + .08 + .4 * g, .613 + g), (y - .08 - .4 * g, .613 + g), (y - .223 - .8 * g, .563 + g), (y - .36 - g, .28)]
def arch_cut(y, g=0.0):
    l = arch_line(y, g); k = (l[0][0] - l[1][0]) / (l[1][1] - l[0][1]) * .48      # the arch's last slope goes on to below the sill (2.5 cm
    return [(l[0][0] + k, -.2)] + l[1:-1] + [(l[-1][0] - k, -.2)]                       # wider there), instead of a corner hidden behind the flare's foot
FLARE = [(.405, .28), (.33, .60), (.18, .715)]                       # outer edge of a flare, from the wheel centre

def body():
    R = rings()
    b = to_obj("body_new", Part().loft([full(r) for r in R.all], PAINT), True)
    a = Part()
    for y in (YF, YR): a.prism_x(arch_cut(y), X_IN, .95, DARK); a.prism_x(arch_cut(y), -.95, -X_IN, DARK)
    boolean(b, a)
    # the room inside: the hull's rings moved inward
    zf = .29; cr = []
    def inner(r, dy, flat=None):
        q = [V((0, 0, zf)), V((r[2].x - T, 0, zf)), V((r[3].x - T, 0, r[3].z)), V((r[4].x - T, 0, r[4].z)), V((r[5].x - T, 0, r[5].z - .5 * T)), V((r[6].x - .5 * T, 0, r[6].z - T)), V((r[7].x, 0, r[7].z - T)), V((0, 0, r[8].z - T))]
        q[5] = V(((q[5].x + q[4].x) / 2, 0, q[5].z)); q[4] = q[5].copy()                   # one fold where wall and headlining meet, not two 3 cm apart
        if LEAN and flat is None:                                        # the headlining meets the window frames' inner edges, with no 2-3 cm ledge between them
            for i in (4, 5): q[i].z -= .022
            for i in (6, 7): q[i].z -= .024
        if flat is not None:
            for p in q[3:]: p.z = flat
            q[4].x = q[5].x = q[3].x
        for p in q: p.y = r[0].y + dy
        return q
    cr.append(inner(R.S2, .072, flat=R.S2[4].z - T))      # level with the front wheel housings: no 2 cm step
    cr.append(inner(R.r[0], .010 if LEAN else .035))
    for r in R.r[1:-1]: cr.append(inner(r, 0))
    cr.append(inner(R.r[-1], -.011 if LEAN else -.035))
    cr.append(inner(R.tpre, -.069, flat=.993) if LEAN else inner(R.tpre, -.045, flat=R.tpre[4].z - T))      # up to the rear window's frame
    cav = to_obj("cavity", Part().loft([full(r) for r in cr], LINING), True)
    g = Part()
    hb = lambda y: [(y + .395, -.2), (y + .395, .65), (y - .395, .65), (y - .395, -.2)] if LEAN else arch_cut(y, .035)
    for y in (YF, YR): g.prism_x(hb(y), X_IN - .035, .95, LINING); g.prism_x(hb(y), -.95, -X_IN + .035, LINING)
    boolean(cav, g)
    boolean(cav, Part().prism_x([(1.287, -.2), (1.80, -.2), (1.80, .90), (1.43, .90), (1.43, .39), (1.287, .28)], -.95, .95, LINING))      # the luggage space below the shelf, behind the rear seat: closed, nobody can look into it; under the seat the room's floor rises with the tail's underside, 2 to 5 cm above it
    cp = Part().add([v.co for v in cav.data.vertices], [list(q.vertices) for q in cav.data.polygons], LINING); bpy.data.objects.remove(cav)
    boolean(b, cp)

    # shut lines
    def groove(path, n, ext=None):
        path = [V(q) for q in path]; n = V(n).normalized(); e = G / 2 if ext is None else ext; m = len(path); L = []; Rr = []
        for i in range(m):
            dp = (path[i] - path[i - 1]).normalized() if i > 0 else None
            dn = (path[i + 1] - path[i]).normalized() if i < m - 1 else None
            if dp is None: q = path[i] - dn * e; v = n.cross(dn)
            elif dn is None: q = path[i] + dp * e; v = n.cross(dp)
            else:
                vp, vn = n.cross(dp), n.cross(dn); q = path[i]; v = (vp + vn) / (1 + vp.dot(vn))
            L.append(q + v * G / 2); Rr.append(q - v * G / 2)
        if m == 2:                                                      # a straight line: a groove with a V section, the same width and depth
            A = [L[0] + n * .03 + (L[0] - Rr[0]) * 1.5, Rr[0] + n * .03 + (Rr[0] - L[0]) * 1.5, (L[0] + Rr[0]) / 2 - n * G]; s = L[1] - L[0]
            boolean(b, Part().add(A + [q + s for q in A], [[0, 1, 2], [5, 4, 3], [0, 3, 4, 1], [1, 4, 5, 2], [2, 5, 3, 0]], DARK)); return
        boolean(b, Part().prism(L + Rr[::-1], n, -G, .03, DARK))
    yd0, yd1 = -.607, .447
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        r0, r1 = ring_at(R, yd0), ring_at(R, yd1)
        door = [r0[3], side_pt(R, yd0, .300), side_pt(R, yd1, .300), r1[3]]; dn = out_n([f(q) for q in door], (sg, 0, 0))
        if LEAN:
            for a, c in ((door[0], door[1]), (door[3], door[2])): groove([f(a), f(c)], dn, ext=0)
        else:
            groove([f(q) for q in door], dn, ext=0)
            for r in (r0, r1): groove([f(r[3]), f(r[4])], f(V((r[4].z - r[3].z, 0, r[3].x - r[4].x))))          # over the shoulder
            groove([f(r1[4]), f(r1[5])], f(V((r1[5].z - r1[4].z, 0, r1[4].x - r1[5].x))))                        # up the pillar
    xb = .45; bz = lambda y: roof_z(R, xb, y) if y >= -.75 else lerp(ring_at(R, y)[7].z, ring_at(R, y)[4].z, (xb - .35) / (ring_at(R, y)[4].x - .35))
    nr = out_n([R.B1[8], R.S2[8], V((.3, R.S2[8].y, R.S2[8].z)), V((.3, R.B1[8].y, R.B1[8].z))], (0, 0, 1))
    nf = out_n([R.ncap[8], R.B1[8], V((.3, R.B1[8].y, R.B1[8].z)), V((.3, R.ncap[8].y, R.ncap[8].z))], (0, 0, 1))
    if LEAN:
        for sg in (1, -1): groove([(sg * xb, -1.28, bz(-1.28)), (sg * xb, -.80, bz(-.80))], nr)
    else: groove([(xb, -1.28, bz(-1.28)), (xb, -.80, bz(-.80)), (-xb, -.80, bz(-.80)), (-xb, -1.28, bz(-1.28))], nr)   # the bonnet
    for sg in (() if LEAN else (1, -1)): groove([(sg * xb, -1.28, bz(-1.28)), (sg * xb, -1.615, lerp(bz(-1.28), R.ncap[7].z, (1.615 - 1.28) / .32))], nf)
    xg, xgt, zg = .555, .515, .695
    tb = V((xg, 1.625, 1.0)); tt = V((xgt, 1.235, R.r[-1][6].z)); nW = out_n([mx(tb), tb, tt, mx(tt)], (0, 1, 1))
    if not LEAN: groove([(xg, 1.665, .99), (xg, 1.665, zg), (-xg, 1.665, zg), (-xg, 1.665, .99)], (0, 1, 0))                # the tailgate
    if not LEAN:
        for sg in (1, -1): groove([(sg * xg, 1.625, 1.0), (sg * xgt, 1.235, tt.z)], nW)

    # windows
    glass = Part(); wins = {}; glass_pillars = []
    def window(name, pts, margins, hint):
        pts = [V(q) for q in pts]; n = out_n(pts, hint); c = sum(pts, V()) / len(pts); pts = [q - n * (q - c).dot(n) for q in pts]   # flat
        o, n = inset(pts, margins, hint); wins[name] = (o, n)
        boolean(b, Part().prism(o, n, -.11, .06, RUBBER))
        o2, _ = inset(pts, [m - .012 for m in margins], hint); k = len(glass.f); glass.prism(o2, n, -.020, -.014, "glass"); hide(glass, k, lambda c, q: q.dot(n) < .5)      # one sheet: its rim sits in the frame (the game closes it on a parked car: 8 triangles a pane), and the game draws no glass that faces the driver
    e2, e3 = R.S2[4], R.r[0][6]
    window("screen", [mx(e2), e2, e3, mx(e3)], [.03, .045, .03, .045], (0, -1, 1))
    window("rear", [mx(tb), tb, tt, mx(tt)], [.04, .03, .04, .03], (0, 1, 1))
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        ra, rb, rc = ring_at(R, .40), ring_at(R, .494), R.r[-1]
        window("door%+d" % sg, [f(R.S2[4]), f(ra[4]), f(ra[5]), f(R.r[0][5])], [.02, 0, .022, .055], (sg, 0, 0))
        window("quarter%+d" % sg, [f(rb[4]), f(rc[4]), f(rc[5]), f(rb[5])], [.025, .04, .022, 0], (sg, 0, 0))
        pil = [f(ra[4]), f(rb[4]), f(rb[5]), f(ra[5])]; pn = out_n(pil, (sg, 0, 0)); pil, _ = inset(pil, [.02, 0, .022, 0], (sg, 0, 0))
        glass_pillars.append((pil, pn) if sg > 0 else ([mx(q) for q in glass_pillars[0][0]], mx(glass_pillars[0][1])))      # the right one is the left one mirrored
    # sills and underside are trim
    me = b.data; names = [m.name for m in me.materials]; di, pi = names.index(DARK), names.index(PAINT)
    for q in me.polygons:
        if q.material_index == pi and ((q.normal.z < -.3 and q.center.z < .47) or q.center.z < .285): q.material_index = di

    # ---------------------------------------------- what stands proud
    d = Part()
    for pil, pn in glass_pillars: k = len(d.f); d.prism(pil, pn, -.02, .004, DARK); hide(d, k, lambda c, q: q.dot(pn) < -.5 or abs(q.z) > .8)          # its back and ends lie in the body; the pillar behind the door, dark as on the first model
    def plan(pts_half, inner_half, z0, z1, m=DARK):
        pts = [(-x, y) for x, y in pts_half[::-1] if x > 0] + list(pts_half) + list(inner_half) + [(-x, y) for x, y in inner_half[::-1] if x > 0]
        d.prism([(x, y, z0) for x, y in pts], (0, 0, 1), 0, z1 - z0, m)
    def bar(o, i, z0, z1):                                              # a bumper bar: its face and the lips above and below, up to 1.5 cm inside the body
        n = len(o); O = [(-x, y) for x, y in o[::-1]] + o; I = [(-x, y) for x, y in i[::-1]] + i; m = 2 * n
        vs = [(x, y, z) for z in (z0, z1) for L in (O, I) for x, y in L]; fs = []; at = lambda t, l, j: 2 * m * t + m * l + j
        for j in range(m - 1):
            fs.append(([at(0, 0, j), at(0, 0, j + 1), at(1, 0, j + 1), at(1, 0, j)], DARK))
            same = I[j] == I[j + 1]
            for t in (0, 1): fs.append(([at(t, 0, j), at(t, 0, j + 1), at(t, 1, j + 1)] + ([] if same else [at(t, 1, j)]), DARK))
            if not same: fs.append(([at(0, 1, j), at(0, 1, j + 1), at(1, 1, j + 1), at(1, 1, j)], hidden(DARK)))
        for j in (0, m - 1): fs.append(([at(0, 0, j), at(0, 1, j), at(1, 1, j), at(1, 0, j)], hidden(DARK)))
        d.add(vs, fs, DARK)
    yf = -1.66                                                           # bumpers: a bar above a set-back apron, bowed in plan
    if LEAN:
        bar([(.60, yf), (.705, yf + .070), (.726, -1.36)], [(.66, -1.585), (.66, -1.585), (.69, -1.36)], .50, .605)
        k = len(d.f); plan([(.655, yf + .036), (.704, yf + .072), (.7195, -1.415)], [], .30, .50); hide(d, k, lambda c, q: q.z > .5 or q.y > .9)        # the apron is a plain block: it ends ahead of the arch
    else:
        plan([(.27, yf), (.56, yf + .019), (.665, yf + .041), (.702, yf + .098), (.726, -1.36)], [(.666, -1.36), (.666, -1.575), (.64, -1.585)], .50, .605)
        plan([(.27, yf + .021), (.55, yf + .037), (.655, yf + .058), (.697, yf + .103), (.722, -1.44)], [(.662, -1.44), (.662, -1.56), (.63, -1.57)], .30, .50)
    yr = 1.715
    if LEAN:
        bar([(.65, yr), (.715, yr - .070), (.728, 1.37)], [(.65, 1.650), (.65, 1.650), (.685, 1.37)], .56, .675)
        k = len(d.f); plan([(.66, yr - .030), (.711, yr - .080), (.7215, 1.425)], [], .415, .56); hide(d, k, lambda c, q: q.z > .5 or q.y < -.9)
    else:
        plan([(.27, yr), (.62, yr - .018), (.695, yr - .043), (.712, yr - .105), (.728, 1.37)], [(.668, 1.37), (.668, 1.63), (.64, 1.64)], .56, .675)
        plan([(.27, yr - .025), (.61, yr - .040), (.688, yr - .063), (.708, yr - .115), (.724, 1.455)], [(.664, 1.455), (.664, 1.63), (.64, 1.64)], .415, .56)
    def stuck(c, n, *a, also=None):                                      # a slab whose back lies in the body, and is left out
        k = len(d.f); d.slab(c, n, *a); m = V(n).normalized(); hide(d, k, lambda c, q: q.dot(m) < -.9 or (also is not None and also(c, q)))
    stuck((0, yf + .021, .40), (0, -1, 0), (1, 0, 0), .52, .11, .015, .020, "plate")
    stuck((0, yr, .617), (0, 1, 0), (1, 0, 0), .52, .09, .015, .012, "plate")
    for sg in (1, -1): stuck((sg * .50, yf + .029, .4625), (0, -1, 0), (1, 0, 0), .08, .045, .015, .02, DARK, "lamp")
    # the lamp band
    yn = -1.60
    stuck((0, yn, .6915), (0, -1, 0), (1, 0, 0), .80, .183, .004, .012, DARK, also=lambda c, q: q.z < -.9 or abs(q.x) > .9)      # the grille's dark panel, between the lamps, down to the bumper   # the lamp band, to the corners and nearly flush
    for z in (.650, .695, .740): stuck((0, yn, z), (0, -1, 0), (1, 0, 0), .72, .014, .008, .012, 'c_38383E', also=lambda c, q: abs(q.z) > .9 or abs(q.x) > .9)      # 4 mm proud of the panel: the front only
    for sg in (1, -1):
        if LEAN:                                                             # lamp and turn light as one block with two faces
            # the lamp on the nose and the turn light round the corner onto the body side, no frame
            xs = sorted((sg * .380, sg * .593, sg * .686), key=abs); y1, z0, z1 = yn - .007, .605, .770
            vs = [(x, y, z) for x, y0 in zip(xs, (yn + .012, yn + .012, -1.548)) for y, z in ((y0, z0), (y1, z0), (y1, z1), (y0, z1))]
            fs = [([0, 1, 2, 3], "lamp"), ([8, 9, 10, 11], "amber")]
            for i, m in enumerate(("lamp", "amber")): fs += [([4 * i + j, 4 * i + (j + 1) % 4, 4 * i + 4 + (j + 1) % 4, 4 * i + 4 + j], m) for j in range(4)]
            k = len(d.f); d.add(vs, fs, DARK)
            for i in (0, 2, 5, 6, 9): d.f[k + i] = (d.f[k + i][0], hidden(d.f[k + i][1]))               # the inner end (3 mm), the backs, and the undersides, which stand on the bumper
        else:
            d.slab((sg * .465, yn, .708), (0, -1, 0), (1, 0, 0), .20, .135, .032, .012, DARK, "lamp")
            d.slab((sg * .602, yn, .708), (0, -1, 0), (1, 0, 0), .055, .135, .028, .012, DARK, "amber")
    # bonnet vent, wipers
    cv = V((-.0775, -.94, roof_z(R, .08, -.94) if False else lerp(R.B1[8].z, R.S2[8].z, (-.94 + 1.28) / .53)))
    stuck(cv, nr, (1, 0, 0), .265, .20, .015, .012, DARK)
    so, sn = wins["screen"]; a, c2 = so[0], so[1]
    if a.x > c2.x: a, c2 = c2, a
    u = (c2 - a).normalized(); v = sn.cross(u); v = v if v.z > 0 else -v; mid = (a + c2) / 2
    def ridge(c, n, u, v, w, h, top, foot, back=True):                                # a wiper: a wedge, its upper side square to the glass as before
        k = len(d.f); d.prism([c - u * w / 2 - v * h / 2 - n * foot, c - u * w / 2 + v * h / 2 + n * top, c - u * w / 2 + v * h / 2 - n * foot], u, 0, w, DARK); hide(d, k, lambda c, q: not back and q.dot(n) < -.9)
    for off in (-.05, .40): ridge(mid + u * (off - .12) + v * .035, sn, u, v, .36, .030, .016, .013)
    ro, rn = wins["rear"]; a, c2 = ro[0], ro[1]; u = (c2 - a).normalized(); v = rn.cross(u); v = v if v.z > 0 else -v
    ridge((a + c2) / 2 + u * .10 + v * .035, rn, u, v, .30, .030, .016, .013, back=False)      # on the glass; its back would show only from the rear seat
    # tail lamps round the corners
    for sg in (1, -1):
        if LEAN:                                                             # one block, three bands
            zs = (.700, .754, .860, .936); k = len(d.f)                              # the side runs into the body, so no back shows
            vs = [(sg * x, y, z) for z in zs for x, y in ((.57, 1.635), (.690, 1.610), (.716, 1.682), (.57, 1.682))]
            d.add(vs, [[0, 1, 2, 3]], hidden("white")); d.add(vs, [[12, 13, 14, 15]], "amber")
            for i, m in enumerate(("white", "red", "amber")): d.add(vs, [([4 * i + j, 4 * i + (j + 1) % 4, 4 * i + 4 + (j + 1) % 4, 4 * i + 4 + j], m if j else hidden(m)) for j in range(4)], m)
        else:
            for z0, z1, m in ((.700, .752, "white"), (.756, .858, "red"), (.862, .936, "amber")):
                x0, x1 = sorted((sg * .57, sg * .716)); d.box((x0, 1.635, z0), (x1, 1.682, z1), m)
    # sides
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        nx = f(V((1, 0, .033)))
        stuck(f(V((.7425, .01, .58))), nx, (0, 1, 0), 1.37, .15, 0, .040, DARK)                               # the rubbing band
        hp = side_pt(R, .355, .835); stuck(f(hp), nx, (0, 1, 0), .11, .04, .018, .012, DARK)
        k = len(d.f)
        if LEAN: d.slab((sg * .7225, -.58, .995), (0, 1, 0), (1, 0, 0), .165, .09, .03, .03, DARK, "c_9EADBD"); hide(d, k, lambda c, q: q.x * sg < -.9)                                  # mirror, its glass to the rear
        else: d.prism([(sg * x, y, .95) for x, y in ((.64, -.602), (.72, -.602), (.725, -.61), (.805, -.61), (.805, -.55), (.72, -.568), (.64, -.568))], (0, 0, 1), 0, .09, DARK)   # mirror
        for y in (YF, YR):                                                                                     # arch flares
            W = ring_at(R, y)[2].x; il = arch_line(y, -.004); ol = [(y + q[0], q[1]) for q in FLARE] + [(y - q[0], q[1]) for q in FLARE[::-1]]
            x0, x1 = W - .035, min(W + .022, .7425); vs = []; fs = []
            q = 3 if LEAN else 4                                               # trimmed: the lip's top face slopes into the body side
            for (iy, iz), (oy, oz) in zip(il, ol): vs += [(sg * x0, iy, iz), (sg * x1, iy, iz), (sg * x1, oy, oz), (sg * x0, oy, oz)][:q]
            for i in range(5):
                for j in range(q): fs.append([q * i + j, q * i + (j + 1) % q, q * i + q + (j + 1) % q, q * i + q + j])
            fs += [list(range(q)), list(range(6 * q - 1, 5 * q - 1, -1))]; k = len(d.f); d.add(vs, fs, DARK)
            for i in range(5): d.f[k + q * i + q - 1] = (d.f[k + q * i + q - 1][0], hidden(DARK))      # the flare's back, in the body side
            if LEAN:                                                       # the end seen from ahead or behind: closed down to the body
                e = 1 if y > 0 else -1; (oa, za), (ob_, zb) = [(y + e * q[0], q[1]) for q in FLARE[:2]]; g = 2e-4
                vs = [(sg * x, yy + t, z) for yy, z in ((oa, za), (ob_, zb)) for x, t in ((x1 - g, 0), (x0 + .02, 0), (x0 + .02, -.01 * e))]; k = len(d.f)
                d.add(vs, [([0, 1, 4, 3], DARK)] + [(f, hidden(DARK)) for f in ([0, 3, 5, 2], [1, 2, 5, 4], [0, 2, 1], [3, 4, 5])], DARK)
        x0, x1 = sorted((sg * .38, sg * .70)); k = len(d.f); d.box((x0, -.712, .09), (x1, -.692, .34), DARK); hide(d, k, lambda c, q: abs(q.z) > .9 or q.x * sg < -.9)      # their top is in the body; bottom and inner edge are 2 cm wide
                      # mud flaps
        x0, x1 = sorted((sg * .52, sg * .70)); k = len(d.f); d.box((x0, 1.458, .20), (x1, 1.478, .44), DARK); hide(d, k, lambda c, q: abs(q.z) > .9 or q.x * sg < -.9)
    for x in (-.39, -.13, .13, .39):                                                                           # roof ribs
        ys = (-.12, .447, 1.12)
        k = len(d.f); vs = [(x + e, y, roof_z(R, abs(x), y) + h) for y in ys for e, h in ((-.0175, -.002), (-.0175, .012), (.0175, .012), (.0175, -.002))]
        d.add(vs, [([4 * i + j, 4 * i + (j + 1) % 4, 4 * i + 4 + (j + 1) % 4, 4 * i + 4 + j], PAINT if j < 3 else hidden(PAINT)) for i in (0, 1) for j in range(4)] + [([0, 1, 2, 3], PAINT), ([8, 9, 10, 11], PAINT)], PAINT)      # no underside
    d.disc((-.44, 1.61, .375), (0, 1, 0), (0, 0, 1), .028, 6 if LEAN else 8, .095, 0, "chrome"); hide(d, len(d.f) - 8, lambda c, q: q.y < -.9)                               # exhaust
    R.width = 2 * max(abs(q.x) for q in d.v if not (-.62 < q.y < -.54 and .94 < q.z < 1.05))
    return b, d, glass, R

DIAL = (.085, -.003)                # the speedometer's middle on the instrument face

def needle_speed(root):
    """The speedometer's needle as its own node: origin on the dial's axis, the axis (the node's -Y here, glTF's
    local Z) towards the driver, the needle written straight up the dial (the node's Z): the game turns it."""
    yf = -.72; n = V((0, .13, .02)).normalized(); up = V((0, -.02, .13)).normalized()
    at = V((.33, yf + .28, .885)) + V((DIAL[0], 0, 0)) + up * DIAL[1] + n * .008
    me = bpy.data.meshes.new("needle_speed"); me.materials.append(mat("amber")); bm = bmesh.new()
    out = [(-.004, -.010), (.004, -.010), (.0015, .039), (-.0015, .039)]
    a = [bm.verts.new((x, -.003, z)) for x, z in out]; b = [bm.verts.new((x, -.006, z)) for x, z in out]
    bm.faces.new(a); bm.faces.new(b[::-1])
    for i in range(4): bm.faces.new([a[i], b[i], b[(i + 1) % 4], a[(i + 1) % 4]])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces); bmesh.ops.triangulate(bm, faces=bm.faces); bm.to_mesh(me); bm.free()
    o = bpy.data.objects.get("needle_speed") or bpy.data.objects.new("needle_speed", me); o.data = me
    if not o.users_collection: root.users_collection[0].objects.link(o)
    o.parent = root; o.rotation_mode = "QUATERNION"
    from mathutils import Matrix
    m = Matrix.Identity(4); x = (-n).cross(up)
    for i, col in enumerate((x, -n, up)):
        for j in range(3): m[j][i] = col[j]
    for j in range(3): m[j][3] = at[j]
    o.matrix_world = m
    return o

def furniture2(R):
    c = Part(); zf = .29; seat = "c_333336"; hard = "c_141416"
    sp = [(-.10, zf - .02), (.42, zf - .02), (.50, zf + .20), (.62, zf + .72), (.53, zf + .74), (.40, zf + .26), (-.10, zf + .23)]
    for x in (.33, -.33):
        c.prism_x(sp, x - .23, x + .23, seat); c.prism_x([(.55, zf + .72), (.63, zf + .72), (.66, zf + .92), (.58, zf + .93)], x - .12, x + .12, seat)
    xb = .44
    c.prism_x([(.80, zf - .02), (1.22, zf - .02), (1.31, zf + .24), (1.42, zf + .66), (1.33, zf + .68), (1.22, zf + .28), (.80, zf + .24)], -xb, xb, seat)
    xd = .66; yf = -.72
    c.prism_x([(yf, .56), (yf + .26, .60), (yf + .30, .78), (yf + .20, .895), (yf, .90)], -xd, xd, hard)
    # the instrument binnacle, its face leaning back towards the driver's eye, and the instruments on it:
    # a speedometer (its needle is the node needle_speed), a small fuel gauge, a switch block.
    c.prism_x([(yf + .10, .86), (yf + .29, .82), (yf + .27, .95), (yf + .12, .97)], .33 - .17, .33 + .17, hard)
    n = V((0, .13, .02)).normalized(); up = V((0, -.02, .13)).normalized(); C = V((.33, yf + .28, .885))
    P = lambda sx, t, h=0.0: C + V((sx, 0, 0)) + up * t + n * h          # sx to the driver's left, t up the face, h towards the driver
    def mark(pts, m):                                                   # a flat mark on a dial, facing the driver
        pts = [V(q) for q in pts]
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(n) < 0: pts = pts[::-1]
        c.add(pts, [list(range(len(pts)))], m)
    def ray(cx, ct, h, deg, r0, r1, hw, m):                             # a radial mark; deg clockwise from straight up, as the driver sees it
        a = math.radians(deg); d = V((-math.sin(a), math.cos(a))); p = V((d.y, -d.x))
        mark([P(cx + d.x * r + p.x * w, ct + d.y * r + p.y * w, h) for r, w in ((r0, -hw), (r0, hw), (r1, hw), (r1, -hw))], m)
    c.slab(C, n, (1, 0, 0), .30, .11, .004, .012, "c_060608")
    c.disc(P(*DIAL), n, (1, 0, 0), .046, 8, .008, .004, "c_1A1A1B")
    for k in range(9): ray(DIAL[0], DIAL[1], .0095, -135 + 33.75 * k, .031, .043, .003, "white")      # every 20 km/h of 160 over 270 degrees
    c.disc(P(-.008, .020), n, (1, 0, 0), .022, 8, .008, .004, "c_1A1A1B")
    for deg in (-50, 0, 50): ray(-.008, .008, .0095, deg, .019, .027, .002, "white")
    ray(-.008, .008, .0095, -25, .002, .024, .0015, "amber")                                          # the fuel gauge's hand, fixed
    c.slab(P(-.092, -.003), n, (1, 0, 0), .085, .062, .010, .004, "c_1A1A1B")
    mark([P(-.092 + a, -.003 + b, .0115) for a, b in ((-.012, -.009), (.012, -.009), (.012, .009), (-.012, .009))], "red")
    c.prism([(.31, -.50, .80), (.35, -.50, .80), (.35, -.50, .84), (.31, -.50, .84)], (0, .93, .12), -.12, .18, hard)
    for x, y, h, top in ((.02, -.18, .30, .05), (-.07, -.02, .22, .04)):
        c.prism([(x - .012, y - .012, zf - .02), (x + .012, y - .012, zf - .02), (x + .012, y + .012, zf - .02), (x - .012, y + .012, zf - .02)], (0, -.25, 1), 0, h, hard)
        t = V((x, y - .25 * h / 1.03, zf - .02 + h)); c.box((t.x - top / 2, t.y - top / 2, t.z - .01), (t.x + top / 2, t.y + top / 2, t.z + top), "c_060608")
    c.prism([(-.02, .10, zf - .02), (.02, .10, zf - .02), (.02, .13, zf - .02), (-.02, .13, zf - .02)], (0, -1, .45), 0, .26, hard)
    c.box((-.09, -.40, zf - .02), (.09, .40, zf + .07), hard)
    for x, z, w in ((.47, .44, .06), (.36, .44, .07), (.24, .40, .05)):
        c.slab((x, -.60, z), (0, 1, .5), (1, 0, 0), w, .08, .02, .0, "c_333336"); c.prism([(x - .01, -.69, z), (x + .01, -.69, z), (x + .01, -.69, z + .02), (x - .01, -.69, z + .02)], (0, 1, 0), 0, .10, hard)
    c.box((-xb, 1.36, zf + .64), (xb, 1.565, zf + .66), hard)
    return c

def main():
    open_start(SRC); ob = bpy.data.objects
    b, det, glass, R = body()
    tmp = bpy.data.objects.new("t", b.data.copy()); bpy.context.scene.collection.objects.link(tmp); tmp.data = finish(tmp, mirror=True, tol=TOL); sh = checks(tmp); bpy.data.objects.remove(tmp)
    print("OUT shell alone: %d triangles, open edges %d, points without a mirror twin %d" % (sh["tris"], sh["open_edges"], sh["unmirrored_verts"]))
    # The room (the lining) is the cabin's: the body is the shell, as a parked car is drawn (STYLE.md, rule 6).
    copy = lambda n: (lambda o: (bpy.context.scene.collection.objects.link(o), o)[1])(bpy.data.objects.new(n, b.data.copy()))
    room = copy("room"); room.data = finish(room, mirror=True, tol=TOL, only={LINING})
    probe = copy("probe"); go = to_obj("glass_probe", glass); me = finish(probe, det, mirror=True, tol=TOL, drop={LINING}); SEEN = seen_from_outside(me, [go.data])
    for o in (probe, go): bpy.data.objects.remove(o)
    nb = finish(b, det, mirror=True, tol=TOL, drop={LINING}, seen=SEEN); bpy.data.objects.remove(b)
    for name, new in (("body", nb),):
        old = ob[name].data; ob[name].data = new; bpy.data.meshes.remove(old); new.name = name
    for name, part in (("glass", glass), ("cabin", furniture2(R))):
        o = to_obj("n", part)
        if name == "cabin":                                              # the flat marks on the dials face the driver
            bm = bmesh.new(); bm.from_mesh(o.data); pn = V((0, .13, .02))
            bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if all(e.is_boundary for e in f.edges) and f.normal.dot(pn) < 0])
            bm.to_mesh(o.data); bm.free()
        new = finish(o); bpy.data.objects.remove(o); old = ob[name].data; ob[name].data = new; bpy.data.meshes.remove(old); new.name = name
    cb = ob["cabin"]; room.data.transform(cb.matrix_world.inverted() @ room.matrix_world); room.matrix_world = cb.matrix_world; print("OUT room, now in the cabin:", tris_of(room))
    with bpy.context.temp_override(active_object=cb, selected_editable_objects=[cb, room], selected_objects=[cb, room]): bpy.ops.object.join()
    needle_speed(ob['hatchback-4x4'])
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'offroad-wheels.py')).read(), {'__name__': 'wheels'})   # the off-road wheels, the same as the first model's
    bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)
    lo = [1e9] * 3; hi = [-1e9] * 3
    for n in ("body", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr"):
        o = ob[n]
        for v in o.data.vertices:
            w = o.matrix_world @ v.co
            for i in range(3): lo[i] = min(lo[i], w[i]); hi[i] = max(hi[i], w[i])
    print("OUT size: length %.3f (sheet 3.390; nose %.3f, tail %.3f)  width with mirrors %.3f, without %.3f (sheet 1.485)  height %.3f (sheet 1.461)" % (hi[1] - lo[1], lo[1], hi[1], hi[0] - lo[0], R.width, hi[2]))
    bm = bmesh.new(); bm.from_mesh(ob["body"].data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    for e in bm.edges:
        if len(e.link_faces) != 2: print("OUT open edge", [tuple(round(c, 3) for c in v.co) for v in e.verts], len(e.link_faces))
    bm.free()
    print("OUT proud parts: %d triangles" % (tris_of(ob["body"]) - sh["tris"]))
    for n in ("body", "glass", "cabin", "wheel_fl"): print("OUT %-9s %s" % (n, checks(ob[n])))
    print("OUT materials:", sorted(m.name for m in bpy.data.materials if m.users))
    if LEAN: bpy.context.view_layer.update(); check_car()        # stops here, before anything is written, when the car has a gap
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, "before-lever%s.blend" % ("" if LEAN else "-full")), copy=True)
    if REN != "-":
        sun = rig()
        for v in VIEWS: shoot(v, os.path.join(REN, "%s-%s.png" % ("clean" if LEAN else "full", v)), sun)
        open_start(SRC); sun = rig()
        for v in VIEWS: shoot(v, os.path.join(REN, "first-%s.png" % v), sun)
main()
