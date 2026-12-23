//! A board of cells, one bit each, stepped 32 cells at a time: the neighbours
//! of a whole word of cells are counted at once with a few additions of single
//! bits. A step also leaves behind which cells changed, as words, so drawing,
//! the population, the fingerprint and the history all work from the same few
//! words and nothing looks at cells one by one.

/// The cells, and the difference the last step made.
pub struct Grid {
    w: usize,
    h: usize,
    /// Words in a row.
    stride: usize,
    /// The cells of the last word of a row that exist.
    last: u32,
    cells: Vec<u32>,
    /// 1 where a cell changed in the last step.
    diff: Vec<u32>,
    /// For every word, each cell plus its two neighbours in the row (two bits).
    sums: Vec<(u32, u32)>,
}

/// Low and high bit of the sum of three bits.
fn add3(a: u32, b: u32, c: u32) -> (u32, u32) { (a ^ b ^ c, (a & b) | (c & (a ^ b))) }

impl Grid {
    pub fn new(w: usize, h: usize) -> Self {
        let stride = w.div_ceil(32);
        let n = stride * h;
        let last = if w % 32 == 0 { !0 } else { (1 << (w % 32)) - 1 };
        Self { w, h, stride, last, cells: vec![0; n], diff: vec![0; n], sums: vec![(0, 0); n] }
    }

    pub fn width(&self) -> usize { self.w }
    pub fn height(&self) -> usize { self.h }

    /// The cells as words, `x` 0 in the lowest bit, rows one after another.
    pub fn words(&self) -> &[u32] { &self.cells }

    pub fn get(&self, x: usize, y: usize) -> bool {
        x < self.w && y < self.h && self.cells[y * self.stride + x / 32] >> (x % 32) & 1 == 1
    }

    /// Flip one cell that is on the board. Returns its word, before and after.
    pub fn flip(&mut self, x: usize, y: usize) -> (usize, u32, u32) {
        let i = y * self.stride + x / 32;
        let old = self.cells[i];
        self.cells[i] ^= 1 << (x % 32);
        (i, old, self.cells[i])
    }

    pub fn clear(&mut self) {
        self.cells.fill(0);
        self.diff.fill(0);
    }

    /// One generation. Bit `n` of `birth` and `survive` says what happens to an
    /// empty and to a live cell with `n` neighbours.
    pub fn step(&mut self, birth: u16, survive: u16, wrap: bool) {
        let (s, top) = (self.stride, (self.w - 1) % 32);
        for (row, sums) in self.cells.chunks_exact(s).zip(self.sums.chunks_exact_mut(s)) {
            if row.iter().all(|&c| c == 0) {
                sums.fill((0, 0));
                continue;
            }
            let (first, end) = if wrap { (row[0] & 1, row[s - 1] >> top & 1) } else { (0, 0) };
            for i in 0..s {
                let left = row[i] << 1 | if i == 0 { end } else { row[i - 1] >> 31 };
                let right = row[i] >> 1 | if i + 1 == s { first << top } else { row[i + 1] << 31 };
                sums[i] = add3(left, row[i], right);
            }
        }
        let life = (birth, survive) == (1 << 3, 1 << 2 | 1 << 3);
        for y in 0..self.h {
            let up = if y > 0 { Some(y - 1) } else { wrap.then_some(self.h - 1) };
            let down = if y + 1 < self.h { Some(y + 1) } else { wrap.then_some(0) };
            for i in 0..s {
                let at = y * s + i;
                let row = |r: Option<usize>| r.map_or((0, 0), |r| self.sums[r * s + i]);
                let ((a0, a1), (b0, b1), (c0, c1)) = (row(up), row(down), self.sums[at]);
                let c = self.cells[at];
                let next = if a0 | a1 | b0 | b1 | c0 | c1 == 0 {
                    if birth & 1 == 1 { !0 } else { 0 }
                } else {
                    // Sum of all nine, the cell itself included.
                    let (n1, k) = add3(a0, b0, c0);
                    let (t, m) = add3(a1, b1, c1);
                    let (n2, m2) = (t ^ k, t & k);
                    let (n4, n8) = (m ^ m2, m & m2);
                    if life {
                        // Three in all, or four with the cell alive.
                        !n8 & ((n1 & n2 & !n4) | (c & !n1 & !n2 & n4))
                    } else {
                        let bit = |n: u32, v: u32| if n == 1 { v } else { !v };
                        let is = |n: u32| bit(n & 1, n1) & bit(n >> 1 & 1, n2) & bit(n >> 2 & 1, n4) & bit(n >> 3, n8);
                        let (mut born, mut stay) = (0, 0);
                        for n in 0..=8 {
                            if birth >> n & 1 == 1 {
                                born |= is(n);
                            }
                            if survive >> n & 1 == 1 {
                                stay |= is(n + 1);
                            }
                        }
                        (born & !c) | (stay & c)
                    }
                };
                self.diff[at] = (next ^ c) & if i + 1 == s { self.last } else { !0 };
            }
        }
        for (c, d) in self.cells.iter_mut().zip(&self.diff) {
            *c ^= d;
        }
    }

    /// Words that changed in the last step: `(index, change)`.
    pub fn diff(&self) -> impl Iterator<Item = (usize, u32)> + '_ {
        self.diff.iter().enumerate().filter(|(_, &d)| d != 0).map(|(i, &d)| (i, d))
    }

    /// Put a change in, which is the same as taking it out again. It becomes the
    /// last step's difference.
    pub fn apply(&mut self, change: impl Iterator<Item = (usize, u32)>) {
        self.diff.fill(0);
        for (i, d) in change {
            self.cells[i] ^= d;
            self.diff[i] = d;
        }
    }

    /// Make the difference the one between `before` and now.
    pub fn diff_from(&mut self, before: &[u32]) {
        for ((d, c), b) in self.diff.iter_mut().zip(&self.cells).zip(before) {
            *d = c ^ b;
        }
    }

    /// Change row `y` counts as `x, length` runs of cells that changed the same way.
    pub fn changed_runs(&self, y: usize, alive: bool) -> Runs {
        self.runs(y, |i| self.diff[i] & if alive { self.cells[i] } else { !self.cells[i] })
    }

    /// Live cells of row `y`.
    pub fn live_runs(&self, y: usize) -> Runs { self.runs(y, |i| self.cells[i]) }

    fn runs(&self, y: usize, word: impl Fn(usize) -> u32) -> Runs {
        assert!(self.stride <= MAX_STRIDE);
        let mut bits = [0; MAX_STRIDE];
        for (i, b) in bits.iter_mut().enumerate().take(self.stride) {
            *b = word(y * self.stride + i);
        }
        Runs { bits, at: 0 }
    }
}

/// Widest board in words: 128 cells.
const MAX_STRIDE: usize = 4;

/// Runs of set bits in a row, as `(x, length)`.
pub struct Runs {
    bits: [u32; MAX_STRIDE],
    at: usize,
}

impl Runs {
    /// First bit at or after `at` that is `set`.
    fn seek(&self, at: usize, set: bool) -> usize {
        let flip = if set { 0 } else { !0 };
        let mut i = at / 32;
        let mut keep = !0u32 << (at % 32);
        while i < MAX_STRIDE {
            let v = (self.bits[i] ^ flip) & keep;
            if v != 0 {
                return i * 32 + v.trailing_zeros() as usize;
            }
            (i, keep) = (i + 1, !0);
        }
        MAX_STRIDE * 32
    }
}

impl Iterator for Runs {
    type Item = (usize, usize);

    fn next(&mut self) -> Option<(usize, usize)> {
        let start = self.seek(self.at, true);
        if start == MAX_STRIDE * 32 {
            return None;
        }
        self.at = self.seek(start, false);
        Some((start, self.at - start))
    }
}
