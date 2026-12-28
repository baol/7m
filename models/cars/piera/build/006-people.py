# La Piera's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/piera/piera.blend --python models/cars/piera/build/006-people.py -- OUT.glb OUT.blend   (the game's export reads OUT.blend)
# Seat, feet and hands found on 25 December 2026 by seating the figure's own shape in the built car by the game's rule: legs clear
# of the steering wheel and the body, arms reaching over the 35 degrees the hands go with the wheel, soles 4 to 5 mm over the
# floor. Estimate, flagged: nothing but that geometry sets where along the floor the feet stand.
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "game.py")).read())
place_driver(seat=(.290, .154, .526), feet=((.314, -.625, .274), (.209, -.625, .273)), outfit="suit", lean=3)
# What the car says to the game (models/shared/game.py). The speedometer's 120 km/h is the drawn dial's own figure; the gate
# is an H of four with reverse back on the far left, its angles by eye. The glass is a quarter opaque, and 0.12 where the
# body is seen through, by eye.
say_dial("needle_speed", 120)
say_gate([-9, -14, 9, -7, -9, -7, 9, 7, -9, 7])
say_unshadowed("cabin", "cabin_trim")
say_see_through(.12)
# Her cloth roof as it slides, which the game draws from these figures: the roof's surface round the opening as curves read off
# the orthographic drawings she was first fitted to (crown, sill, the side glass over it, the half widths at the sill and at the
# roof's edge, the rounding between), and the folds, by eye.
say_cloth(
    crown=[(-0.8, 1.215), (-0.7, 1.255), (-0.6, 1.282), (-0.45, 1.303), (-0.3, 1.311), (-0.15, 1.318), (0.0, 1.318),
           (0.15, 1.31), (0.25, 1.301), (0.35, 1.285), (0.4, 1.258), (0.46, 1.215), (0.55, 1.12)],
    sill=[(-1.15, 0.765), (-1.1, 0.8), (-1.05, 0.83), (-0.95, 0.85), (0.6, 0.85), (0.75, 0.845), (1.0, 0.8), (1.2, 0.75)],
    glass=[(-0.8, 0.25), (-0.75, 0.275), (-0.65, 0.31), (-0.5, 0.335), (-0.3, 0.345), (0.36, 0.345), (0.46, 0.325),
           (0.55, 0.235), (0.65, 0.125)],
    sill_half=[(-1.25, 0.51), (-1.2, 0.54), (-1.1, 0.565), (-0.95, 0.574), (0.0, 0.578), (0.75, 0.574), (1.0, 0.56),
               (1.2, 0.53), (1.25, 0.51)],
    edge_half=[(-1.02, 0.555), (-0.95, 0.54), (-0.8, 0.513), (-0.65, 0.509), (-0.3, 0.511), (0.36, 0.511), (0.46, 0.52),
               (0.55, 0.535), (0.65, 0.555)],
    round=[(-1.425, 3.5), (-1.25, 3.5), (-1.0, 3.2), (-0.75, 3.0), (0.45, 3.0), (0.75, 2.5), (1.0, 2.3), (1.3, 2.6)],
    opening=(.34, -.42), stations=(.2, .03, -.14, -.3),
    roll=(-.41, -.2, 0, .2, .41), folds=(-.409, -.3, -.15, 0, .15, .3, .409),
    fold_x=(-.44, -.398), fold_length=(.03, .135), fold_height=(.016, .069),
    cloth=(.17, .17, .18), lining=(.86, .83, .74))
# What gives way, or only lies on the body, is a node of its own and does not count where the car touches things.
# (The mirror is its head and its stalk. The bright blade under the nose is the front bumper: it stays in the body.)
apart("mirror_l", "none", (.655, -.500, .925), (.615, -.500, .887))
apart("plate_rear", "none", (0, 1.403, .519))
write(sys.argv[sys.argv.index("--") + 1:])
