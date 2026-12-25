# La Peperina's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/peperina/peperina.blend --python models/cars/peperina/build/002-people.py -- OUT.glb OUT.blend   (OUT.blend is for looking: models/build.sh --open)
# Measured on the built car on 25 December 2026: the bucket's cushion is 0.448 high under the hip point and its back 0.46 behind the origin at that height; the floor ahead is at 0.24. Estimate, flagged: the feet's place along the floor (no pedal to stand on is measured).
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
place_driver(seat=(.36, .33, .54), feet=((.44, -.44, .29), (.28, -.44, .29)), outfit="racer", lean=5)
write(sys.argv[sys.argv.index("--") + 1:])
