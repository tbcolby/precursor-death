//! The way back: what every generation changed, newest last, in a fixed amount
//! of memory. A quiet pattern can go back a thousand generations, a full
//! random board about forty.

use std::collections::VecDeque;

/// Room in 16-bit units (64 KB). An app has 512 KB in all.
const ROOM: usize = 32 * 1024;

/// Each entry is its number of words `n`, then `n` times index, low half and
/// high half, then `n` again, so that it can be read from both ends.
#[derive(Default)]
pub struct History {
    ring: VecDeque<u16>,
    steps: usize,
}

impl History {
    /// Steps that can be taken back.
    pub fn steps(&self) -> usize { self.steps }

    pub fn clear(&mut self) {
        self.ring.clear();
        self.steps = 0;
    }

    pub fn push(&mut self, change: impl Iterator<Item = (usize, u32)>) {
        if self.ring.capacity() < ROOM {
            self.ring.reserve_exact(ROOM - self.ring.len());
        }
        self.make_room(1);
        self.ring.push_back(0); // the count, once it is known
        let mut n = 0u16;
        for (i, d) in change {
            self.make_room(3);
            self.ring.extend([i as u16, d as u16, (d >> 16) as u16]);
            n += 1;
        }
        self.make_room(1);
        self.ring.push_back(n);
        let front = self.ring.len() - 2 - 3 * n as usize;
        self.ring[front] = n;
        self.steps += 1;
    }

    /// Forget the oldest steps rather than grow: a ring that doubles doesn't fit
    /// in the app's memory. One step is far smaller than the room.
    fn make_room(&mut self, n: usize) {
        while self.ring.len() + n > ROOM && self.steps > 0 {
            let oldest = 2 + 3 * self.ring[0] as usize;
            self.ring.drain(..oldest);
            self.steps -= 1;
        }
    }

    /// The newest step, which is forgotten.
    pub fn pop(&mut self) -> Option<Vec<(usize, u32)>> {
        let n = self.ring.pop_back()? as usize;
        let from = self.ring.len() - 3 * n;
        let at = |i: usize| self.ring[from + i];
        let step = (0..n).map(|k| (at(3 * k) as usize, at(3 * k + 1) as u32 | (at(3 * k + 2) as u32) << 16)).collect();
        self.ring.truncate(from - 1);
        self.steps -= 1;
        Some(step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Regression: a full ring doubled its memory and the app died on the device.
    #[test]
    fn a_full_ring_never_grows() {
        let mut h = History::default();
        for k in 0..5000usize {
            h.push((0..k % 312).map(|i| (i, k as u32)));
            assert!(h.ring.capacity() < 2 * ROOM && h.ring.len() <= ROOM, "step {k}");
        }
        for k in (4990..5000usize).rev() {
            let step = h.pop().unwrap();
            assert_eq!(step.len(), k % 312);
            assert!(step.iter().all(|&(_, d)| d == k as u32));
        }
        while h.pop().is_some() {}
        assert_eq!((h.steps(), h.ring.len()), (0, 0));
    }
}
