# One rendering pipeline: rules by visibility

Design note, 23 December 2026.

**Goal.** There is one rendering pipeline. Rules in a settings file say which detail each
place is drawn in and what casts a shadow, by how visible it is to each view. A quality level
is a set of rules and has no code of its own.

The pieces are one world's (`2026-12-21-one-world-design.md`, branch `one-world`): three
details, near, mid and far; built bricks that never change, in one cache by place and detail,
shared by all views. This note adds how a view chooses among them. Until one world builds the
bricks, today's scene builder does: near as `high` draws it, mid as `low` does, far the far
field.

```
 settings ──▶ rules ──┐
 view's eye ─▶ visibility ──▶ choice, per view ──▶ cache of rendered bricks ──▶ picture
 sun ─────────────────┘                                                    └──▶ shadows
```

## Visibility

For each view and brick:

- **distance** from the car the view follows, for the detail, and from the camera, for how
  far each kind of thing is drawn;
- **line of sight** from the camera: whether the ground stands between it and the whole brick
  up to its highest point (`sight`). Only the ground hides. In doubt a brick is seen.

## The rules

| Rule | Says |
|---|---|
| Detail | near within so many metres, mid within so many, far beyond; a brick out of sight is not drawn |
| Shadows | per kind (ground, roads, buildings and walls, trees, props, parked cars): cast within so many metres, or never |

A thing out of sight can throw its shadow into sight, so for a shadow the line of sight is
asked for the ground the shadow falls on.

Near reaches past the wheels on every quality level: there the geometry is always the same.

## The cache

- **Key:** the scene as read, the place, the detail. A scene read again gets new bricks.
- **The detail is an input of the builder**, never read from a global: near and mid are built
  side by side.
- **The size of a place is one constant** beside the cache; the rules speak in metres.
- **Borders belong to the builder.** Today's hangs skirts; one world's shares the points.
- **What changes during a drive** (bent rails, marks, cones at rest) is not in a brick. It is
  drawn beside it, from the list of changes.
- **The physics never asks a view.** It has its own ground round every car, by distance alone.

What casts a shadow is asked by draw group today. With one world's bricks it is a column of
the material table: the rules keep their names.

## The sizes chosen

`low`: near to 50 m of the car, in bricks of 64 m; the mid detail in bricks to 150 m, in larger places
beyond. At worst 442,572 triangles on the coast's main road and 439,650 on the Busa's, at most 86
draws. 158 of 39,234 views are over the target of 400,000. The counts are in `docs/design.md`,
"Near and mid bricks".

## Steps

| | Step | Check |
|---|---|---|
| 1 | Count `low` with near as `high` draws it, by radius, brick size and line of sight | under the limit, 450,000, on every main-road view; the target, 400,000, reported |
| 2 | The settings file: shadows, lights, picture, draw distances | every value equal to today's |
| 3 | The cache by brick and detail, the choice per view | one detail a place in each view, no hole; borders closed; two views far apart |
| 4 | The shadow rules, per view | with today's values the same casters as today |
| 5 | The "is it `low`?" switch and the ring go | no builder asks for the quality level |

## Limits

- `low` changes its look: finer near the car.
- A brick is held in each detail some view shows or may soon show, which costs memory.
- A hill narrower than the readings along a line of sight (16 m) may not hide what is behind
  it; a gap at the brick narrower than 32 m may be missed.
- The stored pictures of the older world format (v10) are whole chunks: on `low` they stay mid.
- The scene is loaded round one car. Loading round several is the multiplayer plan's.
