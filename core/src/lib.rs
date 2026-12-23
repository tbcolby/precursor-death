//! Game of Death: a Life-like cellular automaton engine for the Precursor
//! app. Rules are `B/S` bitmasks with a tested parser, each preset carries
//! its own starting pattern, and the grid tracks which cells changed so the
//! shell draws only those. No Xous dependencies; runs under `cargo test`.
//!
//! The grid is a torus (opposite edges are neighbours); this is the only edge
//! rule in this app.

use precursor_appkit_core::entropy::{below, Entropy};

mod cabinet;
mod grid;
mod history;
mod numerals;
mod pulse;
mod rule;
mod watch;
pub use cabinet::{Cabinet, SHELVES};
pub use grid::{Grid, Runs};
use history::History;
pub use numerals::{number, star, DIGIT_H};
pub use pulse::Pulse;
pub use rule::{ParseError, Rule};
pub use watch::{Outcome, Watch};

/// Default grid: 4x4-pixel cells, 336 x 416 px.
pub const GRID_W: usize = 84;
pub const GRID_H: usize = 104;

/// How a preset starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Random fill of the whole grid at this percent density.
    Soup(u32),
    /// Random fill at `density` percent inside a centred `size` x `size` square
    /// (rules that explode from anything bigger).
    Blob { size: usize, density: u32 },
    /// A centred random square mirrored left-right, top-bottom and across the
    /// diagonals. Rules treat all directions alike, so it stays symmetrical.
    Flake { size: usize, density: u32 },
}

/// A named rule with the start it behaves well from (audit: every rule used
/// to start from the same 25 % soup, which kills Anneal and Diamoeba and
/// floods Seeds and Replicator).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preset {
    pub name: &'static str,
    pub notation: &'static str,
    pub start: Start,
    /// What to watch for, one short line.
    pub about: &'static str,
}

impl Preset {
    /// The parsed rule. Presets are checked by `tests::presets_parse_and_round_trip`.
    pub fn rule(&self) -> Rule { Rule::parse(self.notation).expect("preset notation is valid") }
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Life",
        notation: "B3/S23",
        start: Start::Soup(25),
        about: "Conway's classic",
    },
    Preset {
        name: "HighLife",
        notation: "B36/S23",
        start: Start::Soup(25),
        about: "Life with a pattern that copies itself",
    },
    Preset {
        name: "Day & Night",
        notation: "B3678/S34678",
        start: Start::Soup(50),
        about: "dark and light play by the same rules",
    },
    Preset {
        name: "Seeds",
        notation: "B2/S",
        start: Start::Blob { size: 8, density: 50 },
        about: "every cell dies at once, yet it spreads",
    },
    Preset {
        name: "Diamoeba",
        notation: "B35678/S5678",
        start: Start::Soup(50),
        about: "great blobs that wander and split",
    },
    Preset {
        name: "Morley",
        notation: "B368/S245",
        start: Start::Soup(25),
        about: "busy, with fast little ships",
    },
    Preset {
        name: "Anneal",
        notation: "B4678/S35678",
        start: Start::Soup(50),
        about: "speckle melts into smooth islands",
    },
    Preset {
        name: "2x2",
        notation: "B36/S125",
        start: Start::Soup(25),
        about: "blocks that build blocks",
    },
    Preset {
        name: "Maze",
        notation: "B3/S12345",
        start: Start::Blob { size: 16, density: 30 },
        about: "grows a maze",
    },
    Preset {
        name: "Coagulations",
        notation: "B378/S235678",
        start: Start::Soup(30),
        about: "clots until little is left empty",
    },
    Preset {
        name: "Replicator",
        notation: "B1357/S1357",
        start: Start::Blob { size: 4, density: 75 },
        about: "makes copies of whatever it is given",
    },
    Preset {
        name: "Stains",
        notation: "B3678/S235678",
        start: Start::Blob { size: 12, density: 40 },
        about: "spreads like ink, then sets",
    },
];

/// A board that wraps around, its rule, how far it has come and the way back.
pub struct Automaton {
    grid: Grid,
    rule: Rule,
    generation: u32,
    /// The latest generation reached. Below it the run is being watched again.
    furthest: u32,
    population: u32,
    /// Cells that have been alive since this run began.
    trail: Vec<u32>,
    watch: Watch,
    history: History,
}

impl Automaton {
    pub fn new(rule: Rule) -> Self { Self::with_size(GRID_W, GRID_H, rule) }

    /// A board of 3 to 128 cells across.
    pub fn with_size(w: usize, h: usize, rule: Rule) -> Self {
        let grid = Grid::new(w.clamp(3, 128), h.max(3));
        Self {
            trail: vec![0; grid.words().len()],
            grid,
            rule,
            generation: 0,
            furthest: 0,
            population: 0,
            watch: Watch::default(),
            history: History::default(),
        }
    }

    pub fn width(&self) -> usize { self.grid.width() }
    pub fn height(&self) -> usize { self.grid.height() }
    pub fn generation(&self) -> u32 { self.generation }
    pub fn population(&self) -> u32 { self.population }
    pub fn rule(&self) -> Rule { self.rule }

    /// Change the rule without touching the cells.
    pub fn set_rule(&mut self, rule: Rule) {
        self.rule = rule;
        self.forget();
    }

    /// What was known about this run no longer holds.
    fn forget(&mut self) {
        self.watch.forget();
        self.history.clear();
        self.furthest = self.generation;
    }

    /// How this run ended, once it has died out or started to repeat.
    pub fn outcome(&self) -> Option<Outcome> { self.watch.outcome().filter(|_| self.generation == self.furthest) }

    /// Generations [`back`](Automaton::back) can go.
    pub fn can_go_back(&self) -> usize { self.history.steps() }

    /// Cells whose state changed in the last step, as `(x, y, now_alive)`.
    pub fn changed(&self) -> impl Iterator<Item = (usize, usize, bool)> + '_ {
        (0..self.height()).flat_map(move |y| {
            [true, false].into_iter().flat_map(move |alive| {
                self.changed_runs(y, alive).flat_map(move |(x, n)| (x..x + n).map(move |x| (x, y, alive)))
            })
        })
    }

    /// Cells of row `y` that were just born (`alive`) or just died, as `(x, length)` runs.
    pub fn changed_runs(&self, y: usize, alive: bool) -> Runs { self.grid.changed_runs(y, alive) }

    /// Alive cells in row `y` as `(start_x, len)` runs.
    pub fn row_runs(&self, y: usize) -> Runs { self.grid.live_runs(y) }

    /// Has this cell been alive since the run began?
    pub fn was_here(&self, x: usize, y: usize) -> bool {
        let stride = self.trail.len() / self.height();
        self.trail[y * stride + x / 32] >> (x % 32) & 1 == 1
    }

    pub fn get(&self, x: usize, y: usize) -> bool { self.grid.get(x, y) }

    pub fn set(&mut self, x: usize, y: usize, alive: bool) {
        if x < self.width() && y < self.height() && self.get(x, y) != alive {
            let (i, old, new) = self.grid.flip(x, y);
            self.watch.change(i, old, new);
            self.population = if alive { self.population + 1 } else { self.population - 1 };
            self.trail[i] |= new;
            self.forget();
        }
    }

    pub fn toggle(&mut self, x: usize, y: usize) { self.set(x, y, !self.get(x, y)); }

    pub fn clear(&mut self) {
        self.grid.clear();
        self.trail.fill(0);
        self.generation = 0;
        self.furthest = 0;
        self.population = 0;
        self.history.clear();
        self.watch.clear();
    }

    /// A copy of the cells, for [`restore`](Automaton::restore) on a board of this size.
    pub fn snapshot(&self) -> Vec<u32> { self.grid.words().to_vec() }

    /// Put a [`snapshot`](Automaton::snapshot) back as generation 0.
    pub fn restore(&mut self, cells: &[u32]) {
        self.clear();
        let stride = self.trail.len() / self.height();
        for y in 0..self.height() {
            for x in 0..self.width() {
                if cells.get(y * stride + x / 32).is_some_and(|w| w >> (x % 32) & 1 == 1) {
                    self.set(x, y, true);
                }
            }
        }
    }

    /// Live neighbours, opposite edges touching.
    pub fn neighbours(&self, x: usize, y: usize) -> u8 {
        let (w, h) = (self.width(), self.height());
        let around = (0..3).flat_map(|dy| (0..3).map(move |dx| (dx, dy))).filter(|&d| d != (1, 1));
        around.filter(|(dx, dy)| self.get((x + w + dx - 1) % w, (y + h + dy - 1) % h)).count() as u8
    }

    /// Advance one generation.
    pub fn step(&mut self) {
        let new = self.generation == self.furthest;
        if new {
            self.watch.before_step();
        }
        self.grid.step(self.rule.birth_mask(), self.rule.survive_mask(), true);
        self.history.push(self.grid.diff());
        self.generation += 1;
        self.account();
        if new {
            self.furthest = self.generation;
            self.watch.after_step(self.generation, self.population);
        }
    }

    /// Bring the population and the fingerprint up to date with the grid's change.
    fn account(&mut self) {
        for (i, d) in self.grid.diff() {
            let now = self.grid.words()[i];
            self.population = self.population + (now & d).count_ones() - (!now & d).count_ones();
            self.watch.change(i, now ^ d, now);
            self.trail[i] |= now;
        }
    }

    /// Generations that go together. With B0 every empty cell is born at once, so
    /// the whole screen would strobe between dark and light; every second
    /// generation is calm.
    pub fn stride(&self) -> u32 { if self.rule.flashes() { 2 } else { 1 } }

    /// Up to `n` generations at once, a whole number of [`stride`](Automaton::stride)s, less if the run ends on the way.
    /// [`changed_runs`](Automaton::changed_runs) then covers all of them. `note` gets
    /// every generation's number and population.
    pub fn advance(&mut self, n: u32, mut note: impl FnMut(u32, u32)) {
        let n = n.next_multiple_of(self.stride());
        if n == 1 {
            self.step();
            return note(self.generation, self.population);
        }
        let before = self.snapshot();
        for k in 1..=n {
            let known = self.outcome().is_some();
            self.step();
            note(self.generation, self.population);
            if !known && self.outcome().is_some() && k % self.stride() == 0 {
                break;
            }
        }
        self.grid.diff_from(&before);
    }

    /// One generation back. False if the way back is no longer known.
    pub fn back(&mut self) -> bool {
        let Some(change) = self.history.pop() else { return false };
        self.grid.apply(change.into_iter());
        self.generation -= 1;
        self.account();
        true
    }

    /// Clear and fill according to `start`. A failing entropy source leaves
    /// the grid empty.
    pub fn seed<E: Entropy>(&mut self, start: Start, rng: &mut E) {
        self.clear();
        let (x0, y0, x1, y1, density) = match start {
            Start::Flake { size, density } => return self.seed_flake(size, density, rng),
            Start::Soup(d) => (0, 0, self.width(), self.height(), d),
            Start::Blob { size, density } => {
                let (sw, sh) = (size.min(self.width()), size.min(self.height()));
                let (x0, y0) = ((self.width() - sw) / 2, (self.height() - sh) / 2);
                (x0, y0, x0 + sw, y0 + sh, density)
            }
        };
        for y in y0..y1 {
            for x in x0..x1 {
                if below(rng, 100).map(|v| v < density).unwrap_or(false) {
                    self.set(x, y, true);
                }
            }
        }
    }
}

impl Automaton {
    fn seed_flake<E: Entropy>(&mut self, size: usize, density: u32, rng: &mut E) {
        let half = (size / 2).min(self.width() / 2).min(self.height() / 2);
        let (cx, cy) = (self.width() / 2, self.height() / 2);
        for a in 0..half {
            for b in a..half {
                if !below(rng, 100).map(|v| v < density).unwrap_or(false) {
                    continue;
                }
                for (dx, dy) in [(a, b), (b, a)] {
                    for x in [cx + dx, cx - 1 - dx] {
                        for y in [cy + dy, cy - 1 - dy] {
                            self.set(x, y, true);
                        }
                    }
                }
            }
        }
    }
}

/// A random rule that does something worth watching: tried on a small board
/// first, and passed over if it dies, freezes, floods or only makes noise.
/// Gives up and returns the last one after `TRIES` rules.
pub fn surprise<E: Entropy>(rng: &mut E) -> Option<Rule> {
    const TRIES: usize = 24;
    const SIDE: usize = 32;
    let mut rule = Rule::random(rng)?;
    for _ in 0..TRIES {
        let mut a = Automaton::with_size(SIDE, SIDE, rule);
        a.seed(Start::Flake { size: 12, density: 40 }, rng);
        for _ in 0..24 {
            a.step();
        }
        let area = (SIDE * SIDE) as u32;
        let (alive, moved) = (a.population(), a.changed().count() as u32);
        if a.outcome().is_none() && (area / 25..area / 2).contains(&alive) && (area / 60..area / 4).contains(&moved) {
            break;
        }
        rule = Rule::random(rng)?;
    }
    Some(rule)
}

#[cfg(test)]
mod tests;
