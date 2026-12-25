# Il Camoscio's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/camoscio/camoscio.blend --python models/cars/camoscio/build/003-people.py -- OUT.glb OUT.blend   (OUT.blend is for looking: models/build.sh --open)
# Seat, feet and hands found on 25 December 2026 by seating the figure's own shape in the built car by the game's rule: legs clear
# of the steering wheel and the body, arms reaching over the 35 degrees the hands go with the wheel, soles 4 to 5 mm over the
# floor (models/check-seating.py). Estimate, flagged: nothing but that geometry sets where along the floor the feet stand.
# The hands hold 22 degrees up the rim, so that both dials read clear from the seat. At the full 35 degrees the hands go with the
# wheel the upper arm is 0.7 cm inside the figure's jacket and a forearm grazes the thigh (0.1 cm): accepted.
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
place_driver(seat=(.330, .287, .622), feet=((.395, -.410, .351), (.265, -.410, .351)), outfit="suit", lean=3, hands=22)
write(sys.argv[sys.argv.index("--") + 1:])
