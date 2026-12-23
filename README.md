# precursor-death

Game of Death: a Life-like cellular automaton explorer for [Precursor](https://precursor.dev). It opens on a rule nobody has named, already running: today's surprise, the same on every device with its clock set. Change a switch in the lab and see at once what it does. Keep the rules you like. On an 84x104 torus of 4-pixel cells.

## Rules

A rule is written `B<counts>/S<counts>`: a dead cell with that many live neighbours is born (B), a live cell with that many survives (S). Counts are 0 to 8.

| Name | Rule | Starts from |
|---|---|---|
| Life | B3/S23 | 25 % soup |
| HighLife | B36/S23 | 25 % soup |
| Day & Night | B3678/S34678 | 50 % soup |
| Seeds | B2/S | 8x8 blob, 50 % |
| Diamoeba | B35678/S5678 | 50 % soup |
| Morley | B368/S245 | 25 % soup |
| Anneal | B4678/S35678 | 50 % soup |
| 2x2 | B36/S125 | 25 % soup |
| Maze | B3/S12345 | 16x16 blob, 30 % |
| Coagulations | B378/S235678 | 30 % soup |
| Replicator | B1357/S1357 | 4x4 blob, 75 % |
| Stains | B3678/S235678 | 12x12 blob, 40 % |

Each rule starts from the density or blob it behaves well from (the old app used a 25 % soup for all of them, which collapses Anneal and Diamoeba and floods Seeds and Replicator). `tests::every_preset_start_is_viable` checks that every preset is still alive after 30 generations and has not filled the grid.

The rule parser (`Rule::parse`, in `core/src/rule.rs`) accepts `B3/S23`, `b36/s23`, `B2/S` and surrounding whitespace, and rejects: empty text, a missing `B`, `/` or `S`, any character other than a digit 0-8, the digit 9, a repeated digit, and trailing text. Presets are parsed from their notation at startup, so a typo in the table fails a test instead of silently vanishing (the old code dropped digits of 9 or more). The app has no text-entry screen for rules; you build your own in the lab.

## What you can do

- **Watch.** The opening screen plays the surprise, the twelve rules above, the rules you kept and your own, and says each one in words ("Born with 3 neighbours, live on with 2 or 3"). Left alone for about 24 seconds it moves on; after ten minutes it rests.
- **Surprise (X)**: rolls a random rule, tries it on a small board first and passes over those that die, freeze, flood or only make noise. It starts from a patch mirrored eight ways, so the pattern unfolds symmetrically.
- **The lab (L)**: eighteen switches, nine for birth and nine for survival, under a live board. Every switch starts the same patch again, so what you see is the difference that switch makes.
- **Mutate (M)**: one count changes, and the rule next door takes over the board as it is.
- **Keep (K)**: up to 24 rules in your cabinet. They come round on the opening screen.
- **Ghosts (T)**: an empty square where a cell has died keeps a small dot.
- **Go back in time**: pause, then Left. **Leap**: Up jumps a hundred generations.
- A cell editor that says what the rule will do to the cell under the cursor, with 30 changes to undo. Leaving it keeps your pause state; R brings your drawing back.
- It notices the end: when everything has died, or the board starts repeating (any period up to 64), it says so and at which generation.
- Rules with birth on 0 (and no survival on 8) would make the whole screen flash, so for those two generations are shown at a time.

## Keys

| Screen | Keys |
|---|---|
| Opening screen | Left/Right (or Up/Down) choose, Enter watch (on your own rule: open the lab), K keep or let go, L lab, X surprise, E empty board under this rule, Backspace or F4 leave |
| Running | Space pause/run, Right/Left faster and slower (1 to 133 generations a second), Up a hundred generations ahead, M mutate, K keep or let go, L lab, X surprise, R again (a new random board, or your drawing), T ghosts, E cell editor, Backspace or F4 back |
| Paused | Left back, Right or Enter forward, the rest as above |
| Lab | Arrows move, Enter or Space switch, F1 run, K keep, X roll another, R another patch, Backspace or F4 back |
| Cell editor | Arrows move, Enter or Space toggle, U undo, C clear, F1 run, Backspace or F4 done (pause state kept) |

The menu key (centre of the D-pad) is consumed by Xous and never reaches the app.

## How it stays quick

32 cells are stepped at once: neighbours are counted with a few additions of single bits, and the rule's eighteen switches are applied to whole words (`core/src/grid.rs`). Only the cells that changed are painted, as joined runs. The numbers and the chart are rectangles, not text. The pump runs only while the app is in front and something moves.

## Storage

PDDB dictionary `death`: `rule`, your own rule in B/S notation (as in earlier versions), and `kept`, the rules you kept, one a line. Lines that make no sense are skipped. Boards are not saved.

## Limitations

- **Not tested on a real device.** It has been run on Xous in an emulator, with host tests for everything in `core/`.
- Torus only (`precursor-life` has a dead-edge option).

## Building

```bash
bin/integrate --xous-root ~/xous-core --grade ~/Dev/precursor/precursor-death
```

Host tests alone: `cd core && cargo test`.

## Layout

```
core/src/rule.rs    B/S rule masks and the parser
core/src/lib.rs     the board, presets with per-rule starts, seeding, going back
core/src/cabinet.rs the rules you kept
core/src/grid.rs    the word-at-a-time engine (this and the next three are the same files as in precursor-life)
core/src/history.rs what each generation changed, in a fixed amount of memory
core/src/pulse.rs   the population chart
core/src/numerals.rs digits and a star made of rectangles
core/src/tests.rs   parser accept/reject table, round trips, Life/Seeds/HighLife behaviour, seeding, viability
core/src/watch.rs   notices when a board has died or repeats
src/main.rs, app.rs GAM registration, pump speed and focus control, keys, drawing, rule editor
capture.py          Renode capture sequence (not yet run)
```

## Author

Tyler Colby, [Colby's Data Movers, LLC](https://colbysdatamovers.com). Licensed under the Apache License, Version 2.0 (see [LICENSE](LICENSE)).
