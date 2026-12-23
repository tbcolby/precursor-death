# Death build notes

- `core/src/rule.rs`: `Rule` is two `u16` masks (bit n = n neighbours). `Rule::parse` is strict B/S notation (see its error enum); `Rule::new` rejects counts above 8. Presets are strings parsed on use.
- `core/src/grid.rs` steps any B/S rule 32 cells at a time; `lib.rs` adds history, fingerprint and ghosts around it. `grid.rs`, `history.rs`, `watch.rs`, `pulse.rs` and `numerals.rs` are shared with `precursor-life` by copy: change both.
- `Start::{Soup, Blob, Flake}` per preset, seeding via `Entropy` (a failing source leaves the grid empty). Rules that flash advance in strides of two.
- Shell: `View::RuleSelect` is the opening screen and animates, like the lab, until `quiet` reaches `SHOW_REST`. The lab's cursor is 0..9 birth, 9..18 survival.
- Backspace/F4 leave every screen; the cell editor returns to Running with the prior pause state, F1 runs.
- Tests: `cd core && cargo test`.
