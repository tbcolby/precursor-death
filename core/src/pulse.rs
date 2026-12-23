//! The population over the last generations, as the columns of a small chart
//! that is drawn like a heart monitor: each generation writes one column and
//! starts again at the left when the chart is full.

pub struct Pulse {
    /// Population by generation, modulo the width.
    past: Vec<u16>,
    /// Columns written so far, no more than the width.
    len: usize,
    /// What a full column stands for.
    top: u16,
}

impl Pulse {
    pub fn new(width: usize) -> Self { Self { past: vec![0; width.max(1)], len: 0, top: 1 } }

    pub fn width(&self) -> usize { self.past.len() }

    /// Start again with this population as generation 0.
    pub fn restart(&mut self, population: u32) {
        self.len = 0;
        self.top = 1;
        self.set(0, population);
    }

    /// Note the population of a generation. True if the scale changed, so the
    /// whole chart has to be drawn again.
    pub fn set(&mut self, generation: u32, population: u32) -> bool {
        let n = self.past.len();
        let v = population.min(u16::MAX as u32) as u16;
        self.past[generation as usize % n] = v;
        self.len = self.len.max((generation as usize + 1).min(n));
        // At the start of every round the scale fits what the chart shows, so a
        // crowd at the beginning doesn't flatten the rest for ever.
        let round = generation as usize % n == 0 && self.len == n;
        if v <= self.top && !round {
            return false;
        }
        let most = if round { self.past.iter().copied().max().unwrap_or(v) } else { v };
        // With headroom, so that it doesn't change every generation.
        let top = most.saturating_add(most / 4).max(8);
        let changed = top != self.top;
        self.top = top;
        changed
    }

    /// Height of column `x` out of `full`, or `None` if nothing is there yet.
    /// Life of any size shows at least one pixel.
    pub fn column(&self, x: usize, full: usize) -> Option<usize> {
        let v = *self.past.get(x).filter(|_| x < self.len)? as usize;
        Some((v * full).div_ceil(self.top as usize).min(full))
    }
}
