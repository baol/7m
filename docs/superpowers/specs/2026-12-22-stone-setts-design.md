# Stone streets: setts laid in fans, seen and felt

Design note, approved 22 December 2026.

## What it is

A stone street is paved in small granite setts laid in fans, as in the owner's photo. One
description of that paving (`m7_scene::setts`: where every stone and joint lies) is read
by the picture, by the tyres and by the sound, so what is seen is what is felt.

```
 one fan                         one stone
 chord 1.2 m, rise 0.25 m        90 mm, joint 10 mm (pitch 100 mm)
   .-''''-.   .-''''-.           crown 3 mm, joint 6 mm deep
  /        \ /        \          lipping between neighbours 2 mm
 rows 100 mm apart along the street
```

| Figure | Value | Basis |
|---|---|---|
| Stone, pitch | 90 mm, 100 mm | published size class of small setts (8-10 cm) |
| Joint width | 10 mm | published 6-10 mm; 11 % of the pitch in the photo, by proportion |
| Fan chord, rise | 1.2 m, 0.25 m | published: three fans across 3-4 m, rise 24-27 cm |
| Joint depth | 6 mm | estimate from the photo (joints filled to just under the tops) |
| Crown of a stone | 3 mm | estimate (cleft, worn tops) |
| Lipping | 2 mm | estimate; a laying tolerance is read from a paving standard in the build |

## Look

The ground is flat-shaded vertex colour today, with no texture anywhere; a 1 m road quad
cannot show a 0.1 m stone. The pattern is generated in code from the paving's description
(stones in flat tones, earth in the joints) and drawn on the stone triangles that are
there: streets, junction pieces and squares paved in setts. The pictures are from a trial
on scene pack 6, 1600x900, 11:00, kept with the session's notes.

| | Way | Triangles added | Picture |
|---|---|---|---|
| today | grey with pale cross bands | | `today-high.png` |
| **A** | the pattern in colour, 1024 px for a 4.8 m tile | **0** | `A-high.png` |
| B | A with relief from the same description | 0 | `B-high.png` |
| **C** | A at a quarter of the size, for `low` | **0** | `C-low.png` |

**Approved on 22 December 2026: A on `medium` and `high`, C on `low`.**

- The setts' triangles are a draw group of their own with their own material: one more
  draw per chunk that has stone, no triangle added, and the pale bands' cuts through
  junctions on `high` go away. Cefalù's station on `low` keeps its count. Memory: 5.6 MB
  on `high`, 0.35 MB on `low`.
- A junction piece carries the fans of the street it belongs to, so the fans run on from
  each street and meet in a seam where two streets meet (`J1-close.png`, `C1-close.png`).
  Past a street's end its fans go straight on.
- Frame rate in the trial, offscreen, one run each on a shared machine: Via Castello on
  `high` 100-116 fps today and 80 with the pattern (sampled at 16x anisotropy); on `low`
  198 and 199. The build measures the filter settings and reports the frame rate.

## Feel

| | Today | With this |
|---|---|---|
| Height the tyres meet | 3 mm grooves on a straight 0.14 x 0.11 m grid, streets only | the fans' own stones: crown, lipping and joints, in junctions and squares too |
| Long waves | the asphalt's (ISO 8608 `Gd(n0)` 32e-6 m3) | a sett street's: class C, 256e-6 m3, 2.8 times the asphalt's amplitude |
| Sound | as asphalt | a ground of its own, `Feel::Setts`: the rubber's voice plus a rumble at speed / 0.1 m (83 Hz at 30 km/h, 139 Hz at 50) |
| Steering wheel | rack force | rack force, which now carries the stones: nothing is added by hand |
| Grip, dry | 0.85 of asphalt | 0.85 until a published figure for dry setts replaces it |

- The tyre's 63 contact rays stand 33 mm apart, wider than a joint. The terrain hands them
  the setts' surface averaged over that spacing, kept as a 4.8 m height tile beside the
  road roughness texture: what is left is each stone's crown and its lipping, about a
  millimetre at 0.1 m. The figure comes out of the geometry above and is reported.
- Class C is a choice: measured stone pavements fall in classes C to E (54 profiles: 20
  in C, 28 in D, 6 in E); a kept village street is taken at the smooth end.
- The rumble's pitch is derived; its level is set by ear and flagged so.
- A wet figure is recorded with its source for the day road scenes get rain.

## The same street everywhere

A stone's place is (station along the whole road, offset from the centre line), which a
scene pack and its bricks both hold for the same road (`SceneTerrain::sample_no`), in the
same metres since pack 6. A junction piece takes the street it belongs to. A square has no centre line: its fans run north, from latitude
and longitude on `scenery_view::point_key`'s grid. Tones come from the stone's own cell.

## Existing cars

The roadster's regression trace runs on m7-physics' own ground and the self-test on the
lot, which is built in code and never asks a road scene: both stay as they are, checked by
diff. Cars driving Castel di Tusa's and Cefalù's stone streets ride rougher there; the
village drive tests (speed floors, no underbody contact) are run first.

## Tests it adds

- `setts`: every point belongs to one stone; joints as wide and deep as stated; the tile
  repeats without a seam.
- The picture's pattern and the tyres' height come from the same stone at 1,000 points.
- A stone at one latitude and longitude is the same in a pack, in bricks and about
  another origin.
- Height spectrum on a stone street: class C in the long waves, the 0.1 m line present.
- A car at 30 km/h: wheel-load and rack-torque variation on setts above asphalt's,
  reported with the figures.
- `Feel::Setts` in the sound and marks tables; the low budget at Cefalù's station.

## Size

About 1,200 lines with tests, one pull request, after pack 6: `m7-scene` (the `setts`
module, the terrain's height, 300), the view (a stone layer with its material in
`road_view`, `junction_view` and `stream`, 400), feel and sound (150), tests (350). No
rebake and no change to the scene format. Docs: manual, `design.md`, `real-roads.md`,
`architecture.md`, a README picture.

## Not in this piece

Rain on road scenes; other pavings (slabs, river cobbles), which become further entries
beside the fans.
