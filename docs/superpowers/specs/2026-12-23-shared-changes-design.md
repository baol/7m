# What the drive changes: bent rails, tyre marks, cones

**Goal.** What a car does to the place stays there, is seen, and is the same for every car: a rail
stays bent where it was hit, a tyre leaves its mark, a cone lies where it came to rest.

Two stages, each merged and usable alone:

1. **Rails drawn bent.**
2. **One list of changes** for rails, marks and cones, written and read by any number of cars.

**The rail of this work: forces stay as they are, to the bit.**

Approved 23 December 2026.

## Today (main, ffbd8cb)

| | Kept in | Written by | Read by |
|---|---|---|---|
| Bent rails | `Sim::rails`: per rail piece, how far each node (every 0.5 m) is pushed | every car's contact | every car's contact; the picture draws the rail straight |
| Cones | `Sim::cones`, bodies | every car | every car, the picture, the runs |
| Tyre marks | the picture's `Skids` | the first car | the picture |

Rewind records the first car. Marks, cones and rails show as they are now.

## The data

One thing, a **change**: where, what kind, how much, and when.

```rust
pub struct Change { pub id: Id, pub seq: u64, pub tick: u64, pub at: [f64; 3], pub what: What }
pub enum What {
    /// A rail's node pushed `by` metres; `side`: +1 to the left of its piece from a to b, -1 right.
    Bend { by: f64, side: i8 },
    /// A cone lying or standing still.
    Rest { q: [f64; 4] },
    /// A strip of tyre mark, as `effects::Mark` has it.
    Mark(Mark),
}
```

`Id` names the thing: a rail piece and node, a cone, a mark. A later change of the same thing takes
the place of the earlier one. `Sim::changes` holds them all:

| Call | Answer |
|---|---|
| `add(change)` | the next `seq` |
| `since(n, area)` | the changes after `n` that touch the area, and the `n` to ask with next |
| `until(tick, area)` | each thing as it was at that time, for rewind |
| `bend(rail, node)` | how far it is pushed, for the contact |
| `clear()` | a new scene |

A reader keeps its own `n`. Nothing new costs one comparison.

**How long each is kept.** Bends: the drive. Cones: the last rest of each, and those of the last 5
minutes, which is what rewind holds. Marks: up to the quality level's count (800, 2,000, 3,000), oldest dropped
first, as today. A bend that grows during one hit is one change per 1/60 s, not one per step.

## Who writes, who reads

- **The contact** writes bends, car by car in the order of today, so the second car in a step meets
  the rail as the first left it. It reads only how far, never the side.
- **The effects** write marks for every car, each with its own four last points. A mark keeps the
  height of the drawn ground, as today, so one car's marks look the same to the bit.
- **The cones** stay bodies in `Sim`, met by every car. When one falls asleep somewhere new, or is
  put back on its spot, its rest is written.
- **The picture** reads all three. **The physics** reads bends and the cone bodies.

**The side of a bend** is the way the car pushes: against the contact's normal. It follows the dent
into the next piece of the rail, turned when that piece runs the other way. If a rail is hit from
both sides, the side is that of the hit that last pushed the node further.

## Rewind and resets

| Event | Bends | Marks | Cones |
|---|---|---|---|
| Rewind | shown as they were at that moment | shown as they were | shown at their last rest before it |
| Drive on after a rewind | all back as now | all | all |
| R, reset, another car or place | stay | stay | as today |
| A run or lap starts | stay | stay | its cones stand again |
| New scene, scene read again | cleared | cleared | new |

Rewind changes the picture only: the live drive waits where it stopped, as today. A cone rolling at
the moment shown jumps from one rest to the next, since its path is not recorded.

## Rails out of the fixed mesh

- The chunk builder gives a chunk's rails as data (two ends and their heights) in place of
  triangles. One function, `rail_mesh(pieces, changes)`, makes their mesh, one per chunk with rails.
- **Straight rails give today's triangles,** in the same colours, to the same distance.
- A chunk's rails are made again when a bend in it is new: at most ten times a second, the rest of
  the chunk untouched. A bent piece is split at its nodes; a post moves with its node.
- A drawn piece finds its bend through the obstacle with the same two ends, in every scene.
- **World scene:** with v11 bricks the game builds its pictures with the same chunk builder, so this
  works as it is. In v10 bricks the rails are part of the baked picture and stay straight there
  until those cells are baked without them.

**Cost in triangles.** A piece is about 1 m long and has 10, plus 12 for a post every 2 m.

| | More than today |
|---|---|
| All rails straight | 0 |
| A dent 1 m deep: 10 m of rail | about 110 |
| A hundred such dents in view | about 11,000, 2.7% of `low`'s 400,000 |
| The lot | 0: it has no rails |

One more draw per chunk with rails, and one more in each shadow pass. At most 569 m of rail is in
one chunk (Busa): about 9,100 triangles to make again. The time for it is to be measured; the limit
is 1 ms on this machine, and past it only the pieces near the bend are made again.

## What proves it

**Forces unchanged.** Before the change, save the printed results of these; after it, they are equal:

- `m7-physics` `regression` (the roadster's trace) and `7m --selftest`, all cars;
- `rail_tests`: side hits of every car, dropped across a rail, the coast road's rails, the wall at
  the Cefalù note;
- `impact_rail_20_to_30deg_100_to_160kmh` and `crash_sweep_angles`;
- `contact`: a rail pushes the car away, a body rests on a rail, the grid finds what a full search
  finds.

New for stage 1:

- after a crash the drawn beam at each node is where its bend says, within 1 mm, on the side away
  from the car;
- a dent that runs on into a piece built the other way round goes to the same side;
- a straight rail's triangles equal today's;
- `low`'s triangle tests with a hundred dents;
- pictures: a rail before and after a hit, from the car and from behind the rail; frame times during
  a crash, 60 a second as the floor.

New for stage 2:

- two cars: one bends a rail, the other meets it bent and its picture shows it; both leave marks;
  the same with three;
- one car's marks equal today's to the bit;
- at a rewound moment before a hit the rail is drawn straight, after it bent;
- the table of resets above, line by line.

## Size, estimated

| Stage | Tasks | Lines |
|---|---|---|
| 1 | the side of a bend; rails from the chunk builder to their own mesh | +250 -60 |
| 2 | the list with the bends; marks of every car; cones at rest and rewind | +350 -150 |

`docs/architecture.md`, the manual and a README picture of a bent rail go with the stage they show.

## What this leaves ready for one static world seen by each car

1. What moves is out of the scene: the built ground, rails and walls can be made once and shared.
2. The choice of detail per view (`2026-12-23-one-pipeline-design.md`, branch
   `claude/low-precise-ring-1c966f`) is the list's reader in the picture: each view keeps the bricks
   it shows and the `n` it has read up to. The cached bricks hold no change; bent rails and marks
   are drawn beside them.
3. A solid that bends later (a sign, a lamp) is one more thing with a `Bend`; no reader changes.

## Non-goals

A bent rail as a solid of its new shape: the car still meets the line it meets today, moved back by
the bend. Grip changed by a mark. Smoke of the other cars. Changes kept from one drive to the next.
