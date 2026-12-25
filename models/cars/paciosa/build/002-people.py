# La Paciosa's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/paciosa/paciosa.blend --python models/cars/paciosa/build/002-people.py -- OUT.glb OUT.blend   (OUT.blend is for looking: models/build.sh --open)
# Seat, feet and hands found on 25 December 2026 by seating the figure's own shape in the built car by the game's rule: legs clear
# of the steering wheel and the body, arms reaching over the 35 degrees the hands go with the wheel, soles 4 to 5 mm over the
# floor. Estimate, flagged: nothing but that geometry sets where along the floor the feet stand.
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
place_driver(seat=(.370, .058, .571), feet=((.460, -.766, .334), (.300, -.766, .334)), outfit="suit", lean=3)
write(sys.argv[sys.argv.index("--") + 1:])
