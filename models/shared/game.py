# What a finished car says to the game beside its shapes: custom properties of its nodes and of its glass, and the places
# its rods are tied to (models/README.md, "What a car says to the game"). Read by a car's script (exec) with the car's
# .blend open, before the file is written; `apart` gives a piece of the body a node of its own. The game refuses a needle without its scale and a lever without its gate.
# Axes as the cars': nose to -Y, Z up, metres, +X the car's left. The names are those of crates/m7-app/src/model_extras.rs.
import bpy
from mathutils import Vector as V, Matrix

def say_dial(needle, top, bottom=0, sweep=(-135, 135)):
    """The scale the needle turns on: from `bottom` to `top` (km/h or rpm), and the angles it has there, in degrees
    clockwise from straight up as the driver sees it."""
    o = bpy.data.objects[needle]
    o["m7_dial_values"] = [float(bottom), float(top)]
    o["m7_dial_deg"] = [float(a) for a in sweep]

def say_gate(degrees):
    """The lever's lean towards the nose and to the car's right in each place, in degrees: reverse, then each gear."""
    bpy.data.objects["gear_lever"]["m7_gate_deg"] = [float(a) for a in degrees]

def say_transfer_gate(degrees):
    """The 4x4 lever's lean towards the nose and to the car's right in each place, in degrees: two-wheel drive, four-wheel
    drive, and its low range if there is one."""
    bpy.data.objects["transfer_lever"]["m7_gate_deg"] = [float(a) for a in degrees]

def say_unshadowed(*cabins):
    """These cabin nodes, and all that moves or sits in the cabin, are lit as if the roof cast no shadow into it."""
    for name in cabins: bpy.data.objects[name]["m7_unshadowed"] = True

def say_see_through(opacity):
    """The glass' opacity where the body is drawn see-through, if it is not the game's share of the glass' own."""
    for m in bpy.data.materials:
        if m.name == "glass": m["m7_see_through"] = float(opacity)

def _root():
    return next(o for o in bpy.data.objects if o.parent is None and o.type == "EMPTY")

def say_springs_hidden(*wheels):
    """The wheels whose springs the car does not show: the game draws no rod for them."""
    _root()["m7_springs_hidden"] = " ".join(wheels)

def say_links(**looks):
    """How the links of the suspension look where they are not all alike: groups by any name, each `look(...)`. The game
    draws a link that no group has as every other car's."""
    _root()["m7_links"] = looks

def look(radius, colour, roughness, metallic=0, links=None, between=None):
    """One group's look: `links` by their places among the physics', or `between` two wheels by name, a tube from the one's
    middle to the other's. Radius in metres, colour in sRGB."""
    d = {"radius": float(radius), "colour": [float(c) for c in colour], "roughness": float(roughness), "metallic": float(metallic)}
    if links: d["links"] = [int(k) for k in links]
    if between: d["between"] = between
    return d

def say_cloth(**figures):
    """What the cloth of a roof that opens is like, on `roof_fabric`: the figures of the game's `ClothRoof`
    (crates/m7-app/src/cloth_roof.rs), in the game's axes (X to the nose, Y up, Z right), metres. A curve is a list of
    (x, value) from the tail forwards."""
    flat = lambda v: [float(x) for k in v for x in (k if isinstance(k, (tuple, list)) else (k,))]
    bpy.data.objects["roof_fabric"]["m7_cloth"] = {k: flat(v) for k, v in figures.items()}

def say_rod(name, body, end, radius, to="axle_rear"):
    """A round rod from `body`, a place on the car, to `end`, a place in the frame of the node `to`, which moves."""
    root = _root(); e = bpy.data.objects.get("rod_" + name)
    if e is None: e = bpy.data.objects.new("rod_" + name, None); root.users_collection[0].objects.link(e)
    e.empty_display_size = .06; e.parent = root; bpy.context.view_layer.update()
    e.matrix_world = Matrix.Translation(V(body))
    x, y, z = end
    e["m7_tied_to"] = to
    e["m7_tied_at"] = [float(x), float(z), float(-y)]  # in the file's axes: X left, Y up, Z to the nose
    e["m7_radius"] = float(radius)

def say_contact(mark, *nodes):
    """What these nodes are to the outline the car touches things with (docs/developing.md, "The contact outline"): "body",
    "corner" (a wing beside a wheel) or "none" (what gives way). A node says nothing where its name does: `body` counts, the
    others do not."""
    for name in nodes: bpy.data.objects[name]["m7_contact"] = mark

def apart(name, mark, *places):
    """Loose pieces of `body` as a node of their own, `name`, marked `mark` for the contact outline. A piece is told by the
    middle of the box round it, in the car's axes, within 5 mm (an assumption: smaller than any two pieces' distance): a
    piece that has moved further stops the build, and its place is written anew here. The same faces, corners and normals,
    in the body's frame."""
    import bmesh
    b = bpy.data.objects["body"]; me = b.data; bpy.context.view_layer.update()
    if name in bpy.data.objects: raise SystemExit("apart: there is a node %s already" % name)
    if len(me.loops) == 0: raise SystemExit("apart: the body has no faces")
    # pieces: faces joined by their corners' places
    at = [tuple(round(c, 5) for c in v.co) for v in me.vertices]; up = {p: p for p in at}
    def first(p):
        while up[p] != p: up[p] = up[up[p]]; p = up[p]
        return p
    for q in me.polygons:
        for i in q.vertices[1:]: up[first(at[i])] = first(at[q.vertices[0]])
    pieces = {}
    for q in me.polygons: pieces.setdefault(first(at[q.vertices[0]]), []).append(q)
    middle = {}
    for k, faces in pieces.items():
        w = [b.matrix_world @ me.vertices[i].co for q in faces for i in q.vertices]
        middle[k] = V([(min(p[i] for p in w) + max(p[i] for p in w)) / 2 for i in range(3)])
    taken = set()
    for p in places:
        near = [k for k, m in middle.items() if max(abs(c) for c in m - V(p)) < .005]
        if len(near) != 1: raise SystemExit("apart: %d pieces of the body at %s for %s" % (len(near), tuple(p), name))
        taken |= {q.index for q in pieces[near[0]]}
    normals = {side: [me.corner_normals[l].vector.copy() for q in me.polygons if (q.index in taken) == side for l in q.loop_indices] for side in (True, False)}
    o = b.copy(); o.data = me.copy(); o.name = o.data.name = name
    for k in list(o.keys()): del o[k]
    b.users_collection[0].objects.link(o)
    for x, side in ((o, True), (b, False)):
        bm = bmesh.new(); bm.from_mesh(x.data); bm.faces.index_update()
        bmesh.ops.delete(bm, geom=[f for f in bm.faces if (f.index in taken) != side], context="FACES")
        bm.to_mesh(x.data); bm.free(); x.data.update()
        # (Whole pieces go, so no corner loses a neighbour that its normal is kept relative to.)
        turned = max((n - c.vector).length for n, c in zip(normals[side], x.data.corner_normals, strict=True))
        if turned > 1e-4: raise SystemExit("apart: %s: a normal has turned by %.5f" % (x.name, turned))
    o["m7_contact"] = mark
    print("OUT apart %-12s %3d faces, %d stay in the body" % (name, len(o.data.polygons), len(b.data.polygons)))
