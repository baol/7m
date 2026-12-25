# La Paciosa's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/paciosa/paciosa.blend --python models/cars/paciosa/build/002-people.py -- OUT.glb OUT.blend   (OUT.blend is for looking: models/build.sh --open)
# Seat and feet as measured for the figure on 23 December 2026: the hip point 5 cm over the cushion's drawn top (0.52 there; the soft bench gives), 12 cm ahead of the seat back.
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
place_driver(seat=(.37, .015, .57), feet=((.46, -.55, .32), (.30, -.55, .32)), outfit="suit", lean=5)
write(sys.argv[sys.argv.index("--") + 1:])
