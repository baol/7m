# Il Camoscio's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/camoscio/camoscio.blend --python models/cars/camoscio/build/003-people.py -- OUT.glb OUT.blend   (OUT.blend is for looking: models/build.sh --open)
# Seat and feet as measured for the figure on 23 December 2026: the hip point 9 cm over the cushion (0.54 there); the seat back is 18 cm behind it at that height.
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
place_driver(seat=(.33, .24, .63), feet=((.42, -.40, .34), (.24, -.40, .34)), outfit="suit", lean=5)
write(sys.argv[sys.argv.index("--") + 1:])
