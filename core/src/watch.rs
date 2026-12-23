//! Notices when a board has run its course: everything died, or the board is
//! back in a state it was in up to [`Watch::MEMORY`] generations ago and will
//! now repeat for ever. Each board is reduced to a 64-bit fingerprint that the
//! engine updates from the changed words, so watching costs almost nothing.

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// No live cells since generation `at`.
    Died { at: u32 },
    /// From generation `at` the board repeats every `period` generations
    /// (1 = nothing moves any more).
    Settled { at: u32, period: u32 },
}

impl Outcome {
    /// Generations the run lasted.
    pub fn lasted(self) -> u32 {
        match self {
            Outcome::Died { at } | Outcome::Settled { at, .. } => at,
        }
    }

    /// One line for the player.
    pub fn text(self) -> String {
        match self {
            Outcome::Died { at } => format!("Everything died at generation {at}."),
            Outcome::Settled { at, period: 1 } => format!("Still since generation {at}: nothing moves now."),
            Outcome::Settled { at: 0, period } => format!("Repeats every {period} generations, for ever."),
            Outcome::Settled { at, period } => format!("Settled at generation {at}, repeats every {period}."),
        }
    }
}

/// Fingerprint of the live cells and the recent past.
#[derive(Default)]
pub struct Watch {
    print: u64,
    /// Ring of the last fingerprints; `past[(n - 1) % MEMORY]` is the newest.
    past: Vec<u64>,
    n: usize,
    outcome: Option<Outcome>,
}

impl Watch {
    /// Longest period recognised.
    pub const MEMORY: usize = 64;

    pub fn outcome(&self) -> Option<Outcome> { self.outcome }

    /// Word `i` of the board went from `old` to `new`.
    pub fn change(&mut self, i: usize, old: u32, new: u32) {
        let by = (new as u64).wrapping_sub(old as u64);
        self.print = self.print.wrapping_add(by.wrapping_mul(mix(i as u64 + 1) | 1));
    }

    /// The board or its rules were changed by hand: the past no longer counts.
    pub fn forget(&mut self) {
        self.past.clear();
        self.n = 0;
        self.outcome = None;
    }

    /// The board was emptied.
    pub fn clear(&mut self) {
        self.print = 0;
        self.forget();
    }

    /// Call before the flips of a step, so the starting board is remembered.
    pub fn before_step(&mut self) {
        if self.n == 0 {
            self.remember();
        }
    }

    /// Call after the flips of a step.
    pub fn after_step(&mut self, generation: u32, population: u32) {
        if self.outcome.is_none() {
            if population == 0 {
                self.outcome = Some(Outcome::Died { at: generation });
            } else if let Some(p) = (1..=self.past.len()).find(|&p| self.past[(self.n - p) % Self::MEMORY] == self.print) {
                self.outcome = Some(Outcome::Settled { at: generation - p as u32, period: p as u32 });
            }
        }
        self.remember();
    }

    fn remember(&mut self) {
        let slot = self.n % Self::MEMORY;
        if slot < self.past.len() {
            self.past[slot] = self.print;
        } else {
            self.past.push(self.print);
        }
        self.n += 1;
    }
}

/// SplitMix64's finaliser: a well-spread value per word index.
fn mix(i: u64) -> u64 {
    let z = i.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
