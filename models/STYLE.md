# How the cars are modelled

Twenty rules. Each car's build script prints the counts they ask for (size, triangles, open edges,
mirror twins); `shared/check.py` looks at the finished car from outside.

## Surfaces
1. **A panel is flat or one curve.** A surface that twists is split along a fold chosen on purpose.
2. **Smooth within a panel, hard at a fold.** Panels meeting at more than 30 degrees get a hard edge;
   everything else shades as one surface.
3. **Curves in few, even steps**, the same counts everywhere: 12 sides for a wheel, 8 for a wheel
   arch or a round lamp, 3 for a roof crown, 1 or 2 for a body corner.
4. **Compact triangles.** A triangle is at most eight times as long as it is wide. The two halves
   of a straight strip (a groove, a rail, a window frame, a chamfer) are the exception.
5. **Triangles go to the outline.** Arches, pillars, nose and tail get them; the middle of a door
   gets none.

## Construction
6. **Every part is complete wherever it can be seen.** Faces that no eye reaches may be left out
   (inside the body, sunk into the skin, the back of a lamp), so a part may be open there. The body
   is the outside: the skin with its window frames. The room inside it (lining, headlining, floor)
   belongs to the cabin.
7. **Parts meet on an edge or sink in at least 1 cm.**
8. **Details stand proud.** Lamps, bumpers, handles, mirrors and wipers are small solids at least
   1.5 cm deep.
9. **Shut lines are grooves**, 1 cm wide and deep, in the trim colour.
10. **Glass sits in a frame.** Each pane is flat or one curve, 1 cm behind the body surface.
11. **Everything is at least 2 cm.** A smaller feature is left out.

## Character
12. **True size, bolder details.** Length, width, height, wheelbase, track and wheel size follow the
    published figures within 1 cm, proud parts included (mirrors aside). Charm comes from details
    made a little bolder.
13. **One signature feature per car**, built with extra care and up to a tenth of the triangles.
14. **One wheel construction for all cars:** a 12-sided tyre with a chamfered shoulder and a dished
    hub of the car's own design.

## Colour
15. **Three colours per car:** body (`paint`), trim (`dark`), one accent, plus glass, tyre and lamps.
    The light does the shading.
16. **Chrome and lamps are the sparkle:** small, bright, smooth.

## Cabin
17. **The cabin is a closed room.** From inside, only glass is open; from outside, seats, wheel and
    dashboard read clearly through the windows.
18. **What the driver touches is modelled:** wheel, levers, pedals, dials. The rest is simple volumes.

## Housekeeping
19. **Budget per part:** body 1,500 triangles, cabin 400, each wheel 100; a cabin that carries the
    room (rule 6) has 700, its trim included. The count is reported with every change. (700: la
    Paciosa, the saloon, the first built that way, has 690.)
20. **Mirrored exactly, named by the contract**, with pivots where things turn. One-sided on
    purpose: wipers, filler flap, exhaust, the driver's controls.

## Marks on a dial

The marks of a dial (its ticks, a fixed hand, the colour of a button) are flat faces 1.5 mm proud of the dial, facing the driver, and may be smaller than 2 cm: the one place where rules 6, 8 and 11 give way, so a dial can be read within the cabin's budget. A needle the game turns is a part of its own on its own node, seen from every side.

## Flat parts, and parts that stand off the body

Only needles and wipers may be flat and stand slightly off the surface they belong to (a needle over its dial, a wiper over its glass). Every other part has its depth and meets its neighbour on an edge or sinks into it (rules 6 and 7). The marks of a dial, above, are flat but lie on the dial; they are not a licence for other flat or floating parts.
