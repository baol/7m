# La Piera's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/piera/piera.blend --python models/cars/piera/build/006-people.py -- OUT.glb OUT.blend   (the game's export reads OUT.blend)
# Seat, feet and hands found on 25 December 2026 by seating the figure's own shape in the built car by the game's rule: legs clear
# of the steering wheel and the body, arms reaching over the 35 degrees the hands go with the wheel, soles 4 to 5 mm over the
# floor. Estimate, flagged: nothing but that geometry sets where along the floor the feet stand.
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
place_driver(seat=(.290, .154, .526), feet=((.314, -.625, .274), (.209, -.625, .273)), outfit="suit", lean=3)
write(sys.argv[sys.argv.index("--") + 1:])
