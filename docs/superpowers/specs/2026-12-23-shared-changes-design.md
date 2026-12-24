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

One thing, a **change**: of what, from when, and how it is (`changes.rs`).

```rust
pub enum Id { Node(RailId, u32), Cone([u64; 2]), Mark(u64) }
pub enum What {
    /// How far a rail's node is pushed [m]: + to the left of its piece from a to b, - to the right.
    Bend(f64),
    /// A cone lying or standing still: the middle of its base, and its turn.
    Rest(Rest),
    /// A strip of tyre mark, as `effects::Mark` has it.
    Mark(Mark),
}
```

`Id` names the thing by its place. A rail is named by its two end points as the scene stores them,
first and second, and its height range, so its name is the same on every machine that holds the scene
(its obstacle number follows the order in which bricks were read). A cone is named by its spot, a mark
by its number in the drive. A later change of the same thing takes the place of the earlier one.
`Sim::changes` holds them all:

| Call | Answer |
|---|---|
| `put(id, what)`, `lay(mark)`, `grow(mark, to)` | write a change, stamped with the tick |
| `seq()`, `since(n)` | how many changes so far; the things changed after `n`, or that the list was cleared |
| `get(id, at)`, `bend(rail, node, at)`, `marks(at)` | how a thing is now, or was after a tick, for a replay |
| `clear()` | a new scene |

A reader keeps its own `n`. Nothing new costs one comparison.

**How long each is kept.** Bends and rests: the drive; how they were before, for the last 5 minutes,
which is what rewind holds. Marks: up to the quality level's count (800, 2,000, 3,000), oldest dropped
first, as today. A bend that grows during one hit is one change per 1/60 s, not one per step.

## Who writes, who reads

- **The contact** writes bends, car by car in the order of today, so the second car in a step meets
  the rail as the first left it. It reads only how far, never the side.
- **The effects** write marks for every car, each with its own four last points. A mark keeps the
  height of the drawn ground, as today, so one car's marks look the same to the bit.
- **The cones** stay bodies in `Sim`, met by every car. When one has lain still for 0.4 s, or is
  put back on its spot, its rest is written.
- **The picture** reads all three. **The physics** reads bends and the cone bodies.

**The side of a bend** is the way the car pushes: against the contact's normal. It follows the dent
into the next piece of the rail, turned when that piece runs the other way. If a rail is hit from
both sides, the side is that of the hit that last pushed the node further.

## Rewind and resets

| Event | Bends | Marks | Cones |
|---|---|---|---|
| Rewind | shown as they were at that moment | shown as they were, of those still kept | shown at their last rest before it |
| A pause | as they are | as they are | as they are, in the air too |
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
- **Bricks:** the rails are one mesh beside a chunk's bricks and in none of them, the same in near
  and mid. A place drawn near in one view and farther off in another shows the same bend, made once,
  and a brick never changes. The numbers behind it are under "One mesh of rails a chunk".
- **The world scene** has the same mesh, one for each level-15 cell. Its pieces come from the rail
  lines of the world tile in memory, the ones its obstacles are made of. In a v10 folder baked
  before this the rails are part of the stored picture and stay straight.
- **A change of quality level** makes chunks and bricks anew. The bend is the world's, so the new
  rails are drawn bent as soon as their chunk is there.

**One mesh of rails a chunk.** Counted on `low` along both main roads both ways, every 2 m
(39,234 views), on scene pack 6 with every rail straight:

| The rails are | coast: worst view, most draws, mean draws | Busa: worst view, most draws, mean draws |
|---|---|---|
| in each brick's structures | 441,454, 89, 52.6 | 439,650, 78, 51.1 |
| a mesh of their own in each brick | 441,454, 91, 54.4 | 439,650, 78, 51.5 |
| **one mesh a chunk, beside its bricks (chosen)** | 442,572, 86, 49.7 | 439,650, 77, 49.8 |

With the rails out of them, a brick's structures share a mesh with whatever has the same rules, so
one mesh of rails a chunk costs up to 1,100 triangles in the worst view and saves about two draws in
a mean one. In the structures, a bend would also have to be made in each detail and size a view may
pick, with a copy of the structures kept in memory to make it from.

**`low` with bent rails** (limit 450,000): with every rail of the scene bent the worst view is 445,042
on the coast and 439,650 on the Busa. So no number of dents takes a main road's view over the limit, and nothing is
given up for them.

A rail's end points are the same numbers whichever brick it is read from: every brick stores a rail's
line whole. No two rails of either scene share a name (`every_rail_has_a_name_of_its_own`).

**Cost in triangles.** A piece is about 1 m long and has 10, plus 12 for a post every 2 m.

| | More than today |
|---|---|
| All rails straight | 0 |
| A dent 1 m deep: 10 m of rail | about 110 |
| A hundred such dents in view | about 11,000, 2.7% of `low`'s 400,000 |
| The lot | 0: it has no rails |

One more draw per chunk with rails, and one more in each shadow pass. At most 569 m of rail is in
one chunk (Busa): 8,860 triangles, made again in 0.4 ms on an Apple laptop, against a limit of 1 ms;
past it only the pieces near the bend are made again.

## What proves it

**Forces unchanged.** Before the change, save the printed results of these; after it, they are equal:

- `m7-physics` `regression` (the roadster's trace) and `7m --selftest`, all cars;
- `rail_tests`: side hits of every car, dropped across a rail, the coast road's rails, the wall at
  the Cefalù note;
- `impact_rail_20_to_30deg_100_to_160kmh` and `crash_sweep_angles`;
- `contact`: a rail pushes the car away, a body rests on a rail, the grid finds what a full search
  finds.

New for stage 1:

- after a crash the drawn beam at each node inside a piece is where its bend says, within 1 mm, on the
  side away from the car; the end two pieces share lies between what the two say, up to 2.5 cm from each;
- the beam has no slit where it kinks;
- a dent that runs on into a piece built the other way round goes to the same side;
- a straight rail's triangles equal today's;
- `low`'s triangles with every rail bent;
- pictures: a rail before and after a hit, from the car and from behind the rail; frame times during
  a crash, 60 a second as the floor.

New for stage 2:

- two cars: one bends a rail, the other meets it bent and its picture shows it; both leave marks;
  the same with three;
- one car's marks equal those of the build before to the bit: a test holds them, two cars on five
  surfaces; and a car's marks are the same alone and beside another;
- at a rewound moment before a hit the rail is drawn straight, after it bent;
- the table of resets above, line by line.

## Size, estimated

| Stage | Tasks | Lines |
|---|---|---|
| 1 | the side of a bend; rails from the chunk builder to their own mesh | +250 -60 |
| 2 | the list with the bends; marks of every car; cones at rest and rewind | +350 -150 |

`docs/architecture.md` and the manual go with the stage they show, and with stage 1 the README's picture of a
bent rail.

## What this leaves ready for one static world seen by each car

1. What moves is out of the scene: the built ground, rails and walls can be made once and shared.
2. The choice of detail per view (`2026-12-23-one-pipeline-design.md`) is the list's reader in the
   picture: each view keeps the bricks it shows and the `n` it has read up to. The cached bricks
   hold no change; bent rails and marks are drawn beside them.
3. A solid that bends later (a sign, a lamp) is one more thing with a `Bend`; no reader changes.

## Non-goals

A bent rail as a solid of its new shape: the car still meets the line it meets today, moved back by
the bend. Grip changed by a mark. Smoke of the other cars. Changes kept from one drive to the next.
