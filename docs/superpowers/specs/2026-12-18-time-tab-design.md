# Time tab: design

Approved by the owner in conversation, 2026-12-18.

## Intent

Drive the coast at any day and hour (a June evening in December), and keep long sessions in
daylight. Today the sky's time is the computer's clock moved by a ±12 h slider hidden in
the Engine & setups tab; only `--time` picks another day, and it freezes the sky.

## What the player gets

A new drawer tab, **Time**, after Records:

- **Date**: day, month, year; **Time**: hour, minute (drag or type).
- **now**: back to the computer's clock.
- **runs (real speed)** checkbox: the clock moves at real speed from the chosen time; off,
  the sky stands still.
- **skip nights** checkbox: while the clock runs, half an hour after sunset it jumps to
  half an hour before the next sunrise (sunrise/sunset as `solar::rise_set` computes them
  for the scene's place). A time set inside that window with the box ticked jumps too.
- A line: shown date and time, real time, that day's sunrise and sunset.
- With `--time`, the fields are greyed and the tab says the time is fixed for this run.

The old Time of day row (shift slider) leaves Engine & setups.

## Rules

- Saved in `sky.json`: the shown time, `running`, `skip_nights`. On the next start the
  clock carries on from the saved shown time (it does not advance while the game is
  closed). Saved on every change and every 30 s while running.
- No `sky.json`: the computer's clock, running, skip nights on.
- An old `sky.json` with `shift_min`: the clock plus that shift, running, skip nights on.
- Tool runs (`--screenshot`, `--shots`, `--bench`, `--selftest`): unchanged: the clock (or
  `--time`), running, no skip, nothing read or saved.

## Also: a screenshot over the control port

`7m --control` gains a `screenshot` command (and the MCP server a `screenshot` tool): the
game saves its own window's frame to `screenshots/control-<time>.png` in its data folder
and answers with the path once the file is written. Purpose: an agent can show the owner
the game when the owner is away from the computer; nothing on the desktop changes.

## Approaches

1. **Own tab, absolute clock (picked by the owner).** The clock is an anchor (shown time at
   a wall-clock instant) plus a running flag; skip nights re-anchors.
2. Grow the Time of day row in Engine & setups: no new tab, but time stays hidden among car
   settings. Rejected by the owner.
3. Keep the shift model and add a date offset: two numbers to keep consistent and no clean
   way to stop the clock. Rejected.

## Left to the builder

Field widgets and their ranges (years 1950–2100), the save cadence, caching the
sunrise/sunset windows (a full `rise_set` is 1440 sun positions: not every frame), docs and
screenshots per AGENTS.md.
