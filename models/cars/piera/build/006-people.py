# La Piera's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/piera/piera.blend --python models/cars/piera/build/006-people.py -- OUT.glb OUT.blend   (the game's export reads OUT.blend)
# Seat and feet as measured for the figure on 23 December 2026: the hip point 9.5 cm over the cushion (0.455 there) and 13 cm ahead of the seat back.
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
place_driver(seat=(.29, .175, .55), feet=((.38, -.52, .26), (.22, -.52, .26)), outfit="suit", lean=5)
write(sys.argv[sys.argv.index("--") + 1:])
