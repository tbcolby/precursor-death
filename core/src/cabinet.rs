//! Rules you chose to keep, newest first, saved as one line of text each.

use crate::Rule;

/// Rules the cabinet has room for.
pub const SHELVES: usize = 24;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Cabinet {
    rules: Vec<Rule>,
}

impl Cabinet {
    /// Lines that aren't rules, repeats and anything past the last shelf are left out.
    pub fn parse(text: &str) -> Self {
        let mut c = Self::default();
        for r in text.lines().take(10 * SHELVES).filter_map(|l| Rule::parse(l).ok()) {
            if !c.has(r) && c.rules.len() < SHELVES {
                c.rules.push(r);
            }
        }
        c
    }

    pub fn text(&self) -> String { self.rules.iter().map(|r| r.notation() + "\n").collect() }

    pub fn rules(&self) -> &[Rule] { &self.rules }

    pub fn has(&self, r: Rule) -> bool { self.rules.contains(&r) }

    /// Keep a rule, or let it go if it was kept. False if there is no room.
    pub fn toggle(&mut self, r: Rule) -> bool {
        if let Some(i) = self.rules.iter().position(|&k| k == r) {
            self.rules.remove(i);
        } else if self.rules.len() < SHELVES {
            self.rules.insert(0, r);
        } else {
            return false;
        }
        true
    }
}
