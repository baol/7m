# What a finished car says to the game beside its shapes: custom properties of its nodes and of its glass, and the places
# its rods are tied to (models/README.md, "What a car says to the game"). Read by a car's script (exec) with the car's
# .blend open, before the file is written. The game refuses a needle without its scale and a lever without its gate.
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
