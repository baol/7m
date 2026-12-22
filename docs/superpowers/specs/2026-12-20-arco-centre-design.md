# Arco's centre, drivable (the Busa)

## Intent

The Busa scene drives round Arco on its bypass, across the Sarca from the town; Arco's
centre has houses and no streets (the side roads stop 260 m from the route). The owner
wants the centre drivable as Riva's is, and **every pedestrian lane of the old town
drivable too** (owner, 20 December 2026), though they are closed to traffic in life.

## Goals

- A drivable area round Arco's centre: the old town under the castle hill, the streets
  round it down to Via Roma / Via Marconi and Via Pomerio, to the Sarca, joined to the
  route on the bypass.
- Inside it, every linear `highway=pedestrian` way is a street, whatever its access tags
  (Via Giovanni Segantini is tagged `motor_vehicle=no`; it is built too).
- (dropped: a start point of its own and a region bake; `--at` and a globe jump reach it,
  and the world bake takes about 90 s)

## Non-goals

- Pedestrian ways elsewhere (Riva, Castel di Tusa, Cefalù) stay as they are.
- Footways, steps and paths stay out (the castle's steps, Vicolo scale).
- No hand-placed features (squares, walls, parking) in this change; no orthophoto (the
  Busa has none).

## Anti-goals

- Anything outside the world's Busa changing: the `busa` scene of the scene pack and the
  other scenes bake to the same bytes as before (decided 21 December 2026: the work goes
  into the tiled world only, then `spec::BUSA_WORLD`; the `busa` scene keeps Riva alone).
- Changes reaching beyond the area: footprints change at most the clearance beyond its
  outline, barriers only inside it; a lane crossing its edge is opened whole and built to
  its next junction, as every street leaving an area is.

## Approaches

1. **A per-area switch** (chosen): `Area` gets a field saying its pedestrian ways are
   streets; only Arco's area sets it. The rule lives beside `network::is_street`, inert
   for every other area.
2. Listing the ~70 way ids in `Spec::streets`: no code, but a long brittle list, and a
   named street is kept wherever it is, not only inside the area.
3. Making pedestrian ways streets everywhere: changes Riva and Cefalù. Ruled out.

## Decided

- 21 December 2026 (the owner, after the first drives: "a bit of space so that a car can
  drive through when necessary"): a second switch, `room` (`bake::room`): house footprints
  lose what lies within 1.45 m (the street builder's clearance) of a driven street's
  centre line, by polygon subtraction (concave footprints fall into valid pieces, a
  street through a footprint splits it); walls, gates and fences lose that strip inside
  the area. Lanes mapped as tunnels under a house are left to pass under it.
- 21 December 2026: the work goes into the world (tiled) scene only.

- The area is a drawn outline (`Outline::Drawn`), not a circle: a circle large enough to
  reach the bypass would take in the whole plain. It reaches out along the road over the
  bridge (Viale Arciprete Francesco Santoni) far enough for the 260 m reach from the
  route to meet it; the bake's report shows it joined.
- Pedestrian *areas* (`area=yes`, the old town's street surfaces) are not made squares;
  the ribbons along the lanes' centre lines carry the car.
- Short pieces under houses mapped `tunnel=yes` (arches: Vicolo Scuro, Via Ferrera, Via
  Bettinazzi, Vicolo del Portico, Vicolo Tortuoso) are built as streets, as the rest of
  the lane; `tunnel=building_passage` stays out, as everywhere.

## Left to the builder

- The outline's points (drawn on the OSM streets in the scene's frame, then to latitude /
  longitude, as `CEFALU_OUTLINE`).
- How the narrow lanes fare against the façades and the 3 m minimum width, and how steep
  the castle lanes come out: reported, fixed where a rule allows, otherwise listed.
- What the houses over the arches look like with a street through them.

## Checks

The street drives (`village_near_a_place_every_street_both_ways`) through the centre, with
the failures that remain listed as open; the `busa` scene's bake compared with the
published one, the self-test unchanged, pictures from the street and
from above shown to the owner, docs (`real-roads.md` Busa section and round log in
`building-a-town.md`, manual's Busa paragraph, CHANGELOG).
