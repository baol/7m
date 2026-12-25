# Figures in the cars: a driver in every driven car

Every driven car carries a driver, drawn from a figure's file at the place the car's file
gives: in racing overalls and a helmet in la Scheggia and la Peperina, in a suit in the
others, whichever figure and outfit the car's file names. The code holds two things: the
**figure contract**, a table of the pieces a figure has and the least and most of each
measure, and the **rule** that brings a figure's joints to a car's markers. Which figures
exist, their sizes and outfits, who sits in which seat, where hips, hands, feet and the wheel
are, and so every pose, are read from the figures' and the cars' files.

## Where each datum comes from

| Datum | Comes from |
|---|---|
| Which figures exist | the game's own, `assets/models/people/`, compiled in with the cars' files (`model_files::PEOPLE`); a models folder's `people/NAME.glb` over the one of that name, or beside them |
| A figure's pieces and joints | the file's nodes: `torso`, `head`, `upper_arm_*`, `forearm_*`, `thigh_*`, `shin_*`; a joint is a node's own pivot, a limb's end its reference (`grip`, `sole`) |
| Its outfits and colours | the figure's root properties (`m7_outfits`) and each outfit part's `m7_follows` |
| How far its elbows and knees turn out | the figure's root properties (`m7_elbow_out_deg`, `m7_knee_out_deg`) |
| How far its hands go with a turning wheel | the figure's root property `m7_hands_fixed_deg` |
| How they shuffle beyond that (step 5) | the figure's root properties `m7_hands_reach_deg`, `m7_hand_lift` |
| Where a figure sits and how it leans | the car's `seat_<who>` marker, a node without faces: its place and its turn |
| Which figure and outfit sit there | the marker's `m7_figure` and `m7_outfit`; where it says nothing, the figure every car shares, the one named `figure`, in its first outfit in name order; a name that is not there is refused |
| Where its feet rest | the car's `foot_l`, `foot_r` (`foot_l_<who>` for another seat) |
| Where its hands hold | the car's `hand_l`, `hand_r`, children of `steering_wheel`, as they hold with the wheel straight |
| The wheel's turn | the game's steering angle, as for the wheel itself |
| What a figure may measure | the contract table in code, each limit set by the tightest driven car and named with it |

The file of a driven car has `seat_driver`: one without is refused when it is read. Parked cars
are empty.

## The contract

One `const` table in `figure_contract.rs`, read by the reader, the tests and the docs:

- **Pieces**: each with the node it hangs on, whether it comes as a left and a right
  one, its end reference, and the range of its length (pivot to pivot, or to the end
  reference), its width and its depth (the mesh's whole extent across it, gloves and
  shoes included, since that is what can touch a car).
- **Limbs**, which the rule poses: the arm (`upper_arm`, `forearm`) towards `hand`, idle
  at `rest`, bending down; the leg (`thigh`, `shin`) towards `foot`, bending up.
- **Whole-figure ranges**: seated height (hip point to the top of whatever follows the
  head in any outfit), shoulder width, hip width and the turn-out angles, and how far
  the hands go with the wheel; with step 5 the two figures of the hands' shuffle.
- **Clearances** (step 6) a seated figure keeps from a car's own meshes: head to roof, shoulder to
  door, knee to wheel, thigh to cushion.

A figure file is read against the table and refused with one line per miss, naming file,
piece and limit ("people/tall.glb: thigh_l is 0.52 m long, the contract allows 0.38 to
0.47"), and the run stops, as for a car's file.

The first ranges are the one figure there is with 15 % either way, an assumption.

**Step 6 measures the ranges, per car, from the cars' files.** A tool in the test code reads
every driven car's file and prints, with the car that sets each: the arm's least and most
(shoulder to the hand's place over its own arc on the rim), the leg's (hip joint to
`foot_*`), the seated height (seat marker to the roof or the roll bar), the widths (seat
marker to the door and to the tunnel or the other seat), the knee's room under the rim
and the dashboard, the thigh's depth over the cushion. Its printed figures are the
table's numbers, and each number's comment names its car and the day measured.

## The rule

`figure.rs`, the same for every figure and car:

1. The trunk on the seat marker, turned as the marker.
2. What follows the head at the neck's top, level in the car's frame.
3. Each limb of the contract as two rigid parts between its root joint and its marker:
   the middle joint on the circle the two lengths allow, bent the contract's way (the
   car's up or down, square to the limb's line) and turned out by the figure's degrees.
   A part's long axis runs joint to joint and its side axis is the car's left made
   square to that. A limb at its full length or beyond is drawn straight; a limb
   without its marker goes to its idle point.
4. Legs first, then arms (the arms' idle points ride on the thighs).
5. Trunk and legs are placed when the car is put down. The arms are placed each frame:
   a hand's place is its marker's place in the steering wheel's frame, and goes round with
   the wheel for the figure's first degrees each way and holds there beyond, by the angle the
   wheel is drawn at, so the replay and a ghost show it from what they already record. With
   the rest of step 5 the shuffle's angle for the wheel's turn is taken off that, and a hand is
   lifted off the rim while it slides.
6. From the seat the driver's own head, and what follows it, is not drawn.

## Checks

- **The figure code names no car and no figure**: a test reads `figure.rs` and
  `figure_contract.rs` and fails on any car's key or name from the car table, any figure
  file's or outfit's name in the models folder, and any place or angle written as a
  number outside the contract's table and the solution's tolerance.
- **Every figure file against the contract**; a test holds the folder to the files compiled
  in. A miss names file, piece and limit.
- **Every car's own file seats its driver**: each hand within 2 cm of the steering wheel's rim
  on its own side, the hip point behind the wheel's centre with the cushion 3 to 12 cm
  under it, the floor or a pedal under each foot, every limb long enough with the wheel
  straight and at the hands' fixed angle each way, no leg in the steering wheel.
- **Every car against the contract's extremes** (step 6): two figures made in the test from the
  table alone, every measure at its least and every measure at its most, are seated at
  every seat of every driven car's file; each limb reaches and bends over the wheel's
  whole turn and every clearance holds. A miss names car, seat and limb or clearance.
- **The rule against reference values** worked out apart from the game's code: hip point, lean and
  head top of the seated figure, and with step 5 the shuffle's angles at a written list of wheel angles
  (both directions, each branch, each boundary), agree within a millimetre and a hundredth of
  a degree.
- **Pictures from hidden runs**, la Scheggia first: each car with its driver from
  outside, from the seat, and at each lock; the figure's triangles and the frame rate
  with and without it.
- The cars built in code, their mesh hashes and the self-test's lines stay as they are.

## Steps

Each ends with targeted checks; the full list runs once before review.

1. The contract table and the figure file's reader, with the game's figure.
2. Markers in the car file's reader and the naming contract.
3. The rule: trunk, head, legs and resting arms, drawn in a driven car from its file.
4. A driver in every car: the markers in every driven car's file, asked for by the reader, and
   the hands on the rim, turning with the wheel.
5. The hands on a wheel that turns far: first they hold at the figure's fixed angle and the rim
   slides through them; then the shuffle beyond it.
6. The measuring tool and the two extreme figures in every car.

The passenger in the other front seat, with its weight, and the player's choice of
figure and outfit follow as steps 7 and 8.

## Files

New: `figure.rs`, `figure_contract.rs`, `assets/models/people/`. Changed: the car file's
reader and `model_contract.rs` (markers), `model_files.rs` and `models.rs` (the figures' files,
the refusal), the spawn of a driven car from its file, `car_view.rs` (the arms on the wheel, the
hidden head), `views.rs` (the shadow of what a view does not draw), the cars' build scripts in
`models/` (the markers), `docs/developing.md`, `docs/architecture.md`, `models/README.md`.
