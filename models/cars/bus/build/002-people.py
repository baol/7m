# Il Bus's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/bus/bus.blend --python models/cars/bus/build/002-people.py -- OUT.glb OUT.blend   (OUT.blend is for looking: models/build.sh --open)
# Measured on the built car on 25 December 2026: the cushion is 0.846 high under the hip point and the seat back at -0.857 at that height; the cab floor is at 0.60 beside the column and 0.50 at the left foot. Estimate, flagged: the feet's place along the floor.
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
place_driver(seat=(.40, -.99, .94), feet=((.50, -1.62, .55), (.30, -1.62, .65)), outfit="suit", lean=5)
write(sys.argv[sys.argv.index("--") + 1:])
