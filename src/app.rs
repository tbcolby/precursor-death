//! Game of Death shell: keys, pump speed, drawing and the rule lab. The engine,
//! rule parser, presets and the cabinet of kept rules are in `death-core`.

use death_core::{number, star, Automaton, Cabinet, Preset, Pulse, Rule, Start, GRID_H, GRID_W, PRESETS, SHELVES};
use gam::menu::Point;
use gam::{GlyphStyle, PixelColor};
use precursor_appkit::date::Date;
use precursor_appkit::entropy::SimRng;
use precursor_appkit::keys::Key;
use precursor_appkit::rng::Trng;
use precursor_appkit::screen::{Screen, MARGIN};
use precursor_appkit::store::Store;

/// Pixels per cell edge, and the board in pixels.
const CELL: isize = 4;
const BOARD_W: isize = GRID_W as isize * CELL;
const BOARD_H: isize = GRID_H as isize * CELL;
/// Milliseconds a frame and generations a frame, slow to fast.
const SPEEDS: [(usize, u32); 9] =
    [(1000, 1), (500, 1), (250, 1), (150, 1), (100, 1), (60, 1), (60, 2), (60, 4), (60, 8)];
const USUAL_SPEED: usize = 4;
/// Generations of one key press that jumps ahead.
const LEAP: u32 = 100;
/// On the opening screen and in the lab: how fast; after how many ticks without a
/// key it moves on to the next rule by itself, and after how many it rests.
const SHOW_MS: usize = 120;
const SHOW_NEXT: u32 = 200;
const SHOW_REST: u32 = 5000;
/// With this many cells the ghosts start switched off.
const CROWD: u32 = 1200;
/// The population chart under the board.
const CHART_W: usize = 132;
const CHART_H: isize = 16;
/// Changes in the editor that can be undone.
const UNDO: usize = 30;
/// Start used for any rule that isn't a preset.
const CUSTOM_START: Start = Start::Flake { size: 24, density: 40 };
/// PDDB dictionary, your own rule ("B3/S23"), and the rules you kept, one a line.
const DICT: &str = "death";
const RULE_KEY: &str = "rule";
const KEPT_KEY: &str = "kept";

#[derive(PartialEq, Eq)]
pub enum Action {
    Stay,
    Leave,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    /// The opening screen: one rule at a time, running.
    RuleSelect,
    /// The lab: the board above, the rule's eighteen switches below.
    RuleEdit,
    Running,
    Editor,
}

/// What the opening screen can show.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Surprise,
    Preset(&'static Preset),
    Kept(Rule),
    Yours,
}

pub struct App {
    screen: Screen,
    trng: Trng,
    auto: Automaton,
    view: View,
    /// Which rule the opening screen shows: see [`App::entry`].
    choice: usize,
    /// Ticks since the last key on the opening screen or in the lab.
    quiet: u32,
    /// Name, one line about, and start of the rule being run.
    name: String,
    about: &'static str,
    start: Start,
    /// Random boards grow from this.
    seed: u32,
    /// Today's number, the same on every device; `None` if the clock isn't set.
    today: Option<u32>,
    paused: bool,
    speed: usize,
    pulse: Pulse,
    /// Show where cells have died.
    trail: bool,
    cursor: (usize, usize),
    undo: Vec<Vec<u32>>,
    edited: bool,
    /// The user's own rule and the lab's cursor (0..9 birth, 9..18 survival).
    custom: Rule,
    edit_cursor: usize,
    /// The board as drawn by hand, if it was: R starts it again.
    drawing: Option<Vec<u32>>,
    kept: Cabinet,
    /// Shown once under the board, after a key that needs an answer.
    note: &'static str,
    store: Store,
    /// False if what is stored couldn't be read: then it isn't overwritten.
    can_save: bool,
    can_save_kept: bool,
}

impl App {
    pub fn new(screen: Screen, trng: Trng) -> Self {
        let store = Store::open(DICT);
        let (custom, can_save) = match store.read_bytes(RULE_KEY) {
            Ok(None) => (PRESETS[0].rule(), true),
            Ok(Some(b)) => match Rule::parse(&String::from_utf8_lossy(&b)) {
                Ok(r) => (r, true),
                Err(e) => {
                    log::error!("stored rule: {e}; the next one replaces it");
                    (PRESETS[0].rule(), true)
                }
            },
            Err(e) => {
                log::error!("couldn't read the stored rule: {:?}", e);
                (PRESETS[0].rule(), false)
            }
        };
        let (kept, can_save_kept) = match store.read_bytes(KEPT_KEY) {
            Ok(b) => (Cabinet::parse(&String::from_utf8_lossy(&b.unwrap_or_default())), true),
            Err(e) => {
                log::error!("couldn't read the kept rules: {:?}", e);
                (Cabinet::default(), false)
            }
        };
        let today = llio::LocalTime::new().get_local_time_ms().map(|ms| Date::from_epoch_ms(ms).to_days() as u32);
        let mut app = Self {
            screen,
            trng,
            auto: Automaton::new(custom),
            view: View::RuleSelect,
            choice: 0,
            quiet: 0,
            name: String::new(),
            about: "",
            start: CUSTOM_START,
            seed: 0,
            today,
            paused: false,
            speed: USUAL_SPEED,
            pulse: Pulse::new(CHART_W),
            trail: true,
            cursor: (GRID_W / 2, GRID_H / 2),
            undo: Vec::new(),
            edited: false,
            custom,
            edit_cursor: 0,
            drawing: None,
            kept,
            note: "",
            store,
            can_save,
            can_save_kept,
        };
        app.preview(0);
        app
    }

    pub fn screen(&self) -> &Screen { &self.screen }

    /// True while generations are advancing (the pump runs only then).
    pub fn animating(&self) -> bool {
        match self.view {
            View::RuleSelect | View::RuleEdit => self.quiet < SHOW_REST,
            View::Running => !self.paused,
            View::Editor => false,
        }
    }

    pub fn interval_ms(&self) -> usize { if self.view == View::Running { SPEEDS[self.speed].0 } else { SHOW_MS } }

    // ---- choosing a rule ------------------------------------------------------

    fn entries(&self) -> usize { PRESETS.len() + self.kept.rules().len() + 2 }

    /// The opening screen goes round: a surprise, the presets, the rules you
    /// kept, your own rule.
    fn entry(&self, i: usize) -> Entry {
        match i.checked_sub(1) {
            None => Entry::Surprise,
            Some(i) if i < PRESETS.len() => Entry::Preset(&PRESETS[i]),
            Some(i) => self.kept.rules().get(i - PRESETS.len()).map_or(Entry::Yours, |&r| Entry::Kept(r)),
        }
    }

    fn new_seed(&mut self) -> u32 {
        // Cosmetic randomness: TRNG seeds a deterministic SimRng.
        self.trng.try_u32().unwrap_or(0x1234_5678)
    }

    /// A random rule that was tried on a small board first. The same for a seed.
    fn roll(&mut self, seed: u32, about: &'static str) {
        self.seed = seed;
        if let Some(rule) = death_core::surprise(&mut SimRng::new(seed)) {
            self.set("", rule, CUSTOM_START, about);
        }
    }

    /// Put a rule on the board, from its own kind of start.
    fn set(&mut self, name: &str, rule: Rule, start: Start, about: &'static str) {
        let known = PRESETS.iter().find(|p| p.rule() == rule).map_or("A rule with no name", |p| p.name);
        self.name = if name.is_empty() { known } else { name }.to_string();
        (self.about, self.start, self.drawing) = (about, start, None);
        self.auto.set_rule(rule);
        self.reset();
    }

    /// Show entry `i` on the opening screen.
    fn preview(&mut self, i: usize) {
        self.choice = i.min(self.entries() - 1);
        self.seed = self.new_seed();
        match self.entry(self.choice) {
            Entry::Surprise => match self.today {
                Some(day) => self.roll(day.wrapping_mul(0x9E37_79B1), "today's surprise, the same for everyone"),
                None => self.roll(self.seed, "a surprise, new every time"),
            },
            Entry::Preset(p) => self.set(p.name, p.rule(), p.start, p.about),
            Entry::Kept(r) => self.set("", r, CUSTOM_START, "one you kept"),
            Entry::Yours => self.set("Your rule", self.custom, CUSTOM_START, "choose who is born and who lives"),
        }
    }

    fn browse(&mut self, delta: isize) {
        let n = self.entries() as isize;
        self.preview((self.choice as isize + delta).rem_euclid(n) as usize);
    }

    /// Start again: your drawing if there is one, else the board this seed gives.
    fn reset(&mut self) {
        match &self.drawing {
            Some(cells) => self.auto.restore(cells),
            None => self.auto.seed(self.start, &mut SimRng::new(self.seed)),
        }
        self.pulse.restart(self.auto.population());
        self.trail = self.auto.population() < CROWD;
    }

    /// Keep this rule or let it go.
    fn keep(&mut self) {
        let rule = self.auto.rule();
        if !self.kept.toggle(rule) {
            self.note = "The cabinet is full. Let one go first.";
            return;
        }
        self.note = if self.kept.has(rule) { "Kept. You find it on the opening screen." } else { "Let go." };
        if self.can_save_kept {
            if let Err(e) = self.store.write_bytes(KEPT_KEY, self.kept.text().as_bytes()) {
                log::error!("couldn't save the kept rules: {:?}", e);
                self.note = "It couldn't be saved.";
            }
        }
    }

    /// A rule next door takes over the board as it is.
    fn mutate(&mut self) {
        let seed = self.new_seed();
        if let Some(r) = self.auto.rule().cousin(&mut SimRng::new(seed)) {
            self.auto.set_rule(r);
            self.name = PRESETS.iter().find(|p| p.rule() == r).map_or("A rule with no name", |p| p.name).to_string();
            self.start = CUSTOM_START;
        }
    }

    fn open_lab(&mut self) {
        self.custom = self.auto.rule();
        self.quiet = 0;
        self.view = View::RuleEdit;
        self.set("Your rule", self.custom, CUSTOM_START, "nobody knows what it does");
    }

    /// Remember your own rule for next time.
    fn save_custom(&mut self) {
        if self.can_save {
            if let Err(e) = self.store.write_bytes(RULE_KEY, self.custom.notation().as_bytes()) {
                log::error!("couldn't save the rule: {:?}", e);
            }
        }
    }

    /// Another app comes to the front.
    pub fn on_background(&mut self) {
        if self.view == View::RuleEdit {
            self.save_custom();
        }
    }

    // ---- the cell editor --------------------------------------------------------

    fn open_editor(&mut self) {
        self.edited = false;
        self.undo.clear();
        self.view = View::Editor;
    }

    /// Back to the running view. A changed board becomes a drawing: it starts
    /// at generation 0 and R brings it back.
    fn close_editor(&mut self) {
        if self.edited {
            self.drawing = Some(self.auto.snapshot());
            self.reset();
        }
        self.view = View::Running;
    }

    /// Before a change in the editor.
    fn remember(&mut self) {
        if self.undo.len() == UNDO {
            self.undo.remove(0);
        }
        self.undo.push(self.auto.snapshot());
        self.edited = true;
    }

    fn editor_key(&mut self, key: Key) {
        let (w, h) = (self.auto.width(), self.auto.height());
        let (x, y) = &mut self.cursor;
        match key {
            Key::Up => *y = y.saturating_sub(1),
            Key::Down => *y = (*y + 1).min(h - 1),
            Key::Left => *x = x.saturating_sub(1),
            Key::Right => *x = (*x + 1).min(w - 1),
            Key::Enter | Key::Char(' ') => {
                self.remember();
                self.auto.toggle(self.cursor.0, self.cursor.1);
            }
            Key::Char('c' | 'C') => {
                self.remember();
                self.auto.clear();
            }
            Key::Char('u' | 'U') => {
                if let Some(b) = self.undo.pop() {
                    self.auto.restore(&b);
                }
            }
            // F1 runs; Backspace/F4 leave the editor keeping the pause state.
            Key::F(1) => {
                self.close_editor();
                self.paused = false;
            }
            k if k.is_back() => self.close_editor(),
            _ => {}
        }
    }

    // ---- keys --------------------------------------------------------------------

    pub fn on_key(&mut self, key: Key) -> Action {
        self.note = "";
        self.quiet = 0;
        match self.view {
            View::RuleSelect => match key {
                Key::Up | Key::Left => self.browse(-1),
                Key::Down | Key::Right => self.browse(1),
                Key::Enter if self.entry(self.choice) == Entry::Yours => self.open_lab(),
                Key::Enter | Key::Char(' ') => {
                    self.reset();
                    self.view = View::Running;
                    self.paused = false;
                }
                // An empty board under this rule.
                Key::Char('e' | 'E') => {
                    self.auto.clear();
                    self.drawing = Some(Vec::new());
                    self.paused = true;
                    self.open_editor();
                }
                Key::Char('x' | 'X') => self.surprise(),
                Key::Char('k' | 'K') => {
                    let (was, yours) = (self.entry(self.choice), self.entry(self.choice) == Entry::Yours);
                    self.keep();
                    // The round just grew or shrank by one.
                    if yours {
                        self.choice = self.entries() - 1;
                    } else if matches!(was, Entry::Kept(_)) {
                        let note = self.note;
                        self.preview(self.choice);
                        self.note = note;
                    }
                }
                Key::Char('l' | 'L') => self.open_lab(),
                k if k.is_back() => return Action::Leave,
                _ => {}
            },
            View::RuleEdit => match key {
                Key::Left => self.edit_cursor = (self.edit_cursor + 17) % 18,
                Key::Right => self.edit_cursor = (self.edit_cursor + 1) % 18,
                Key::Up | Key::Down => self.edit_cursor = (self.edit_cursor + 9) % 18,
                Key::Enter | Key::Char(' ') => {
                    let n = (self.edit_cursor % 9) as u8;
                    if self.edit_cursor < 9 {
                        self.custom.toggle_birth(n);
                    } else {
                        self.custom.toggle_survive(n);
                    }
                    self.set("Your rule", self.custom, CUSTOM_START, "nobody knows what it does");
                }
                Key::Char('r' | 'R') => {
                    self.seed = self.new_seed();
                    self.reset();
                }
                Key::Char('x' | 'X') => {
                    let seed = self.new_seed();
                    self.roll(seed, "nobody knows what it does");
                    self.custom = self.auto.rule();
                }
                Key::Char('k' | 'K') => self.keep(),
                Key::F(1) => {
                    self.save_custom();
                    self.reset();
                    self.view = View::Running;
                    self.paused = false;
                }
                k if k.is_back() => {
                    self.save_custom();
                    self.view = View::RuleSelect;
                    self.preview(self.entries() - 1);
                }
                _ => {}
            },
            View::Running => match key {
                Key::Char(' ') => self.paused = !self.paused,
                Key::Left if self.paused => {
                    for _ in 0..self.auto.stride() {
                        self.auto.back();
                    }
                }
                Key::Right | Key::Enter if self.paused => self.advance(1),
                Key::Up => self.advance(LEAP),
                Key::Right => self.speed = (self.speed + 1).min(SPEEDS.len() - 1),
                Key::Left => self.speed = self.speed.saturating_sub(1),
                // A new random start for this rule, or your drawing.
                Key::Char('r' | 'R') => {
                    self.seed = self.new_seed();
                    self.reset();
                }
                Key::Char('e' | 'E') => self.open_editor(),
                Key::Char('t' | 'T') => self.trail = !self.trail,
                Key::Char('m' | 'M') => self.mutate(),
                Key::Char('k' | 'K') => self.keep(),
                Key::Char('l' | 'L') => self.open_lab(),
                Key::Char('x' | 'X') => self.surprise(),
                k if k.is_back() => self.view = View::RuleSelect,
                _ => {}
            },
            View::Editor => self.editor_key(key),
        }
        Action::Stay
    }

    /// Roll a random rule and run it.
    fn surprise(&mut self) {
        let seed = self.new_seed();
        self.roll(seed, "a surprise, new every time");
        self.view = View::Running;
        self.paused = false;
    }

    pub fn on_foreground(&mut self) { self.screen.refresh_size(); }

    /// Generations by the pump or by hand.
    fn advance(&mut self, n: u32) {
        let (mut fresh, pulse) = (false, &mut self.pulse);
        self.auto.advance(n, |g, alive| fresh |= pulse.set(g, alive));
        if fresh {
            self.draw_chart();
        }
    }

    /// One frame, drawing only the cells that changed.
    pub fn on_tick(&mut self) {
        if !self.animating() {
            return;
        }
        if self.view != View::Running {
            self.quiet += 1;
            if self.view == View::RuleSelect && self.quiet % SHOW_NEXT == 0 {
                self.browse(1);
                return self.draw();
            }
            let before = self.auto.outcome();
            self.advance(1);
            self.draw_changes();
            if self.view == View::RuleEdit && self.auto.outcome() != before {
                self.draw_lab();
            }
        } else {
            let before = self.auto.outcome();
            self.advance(SPEEDS[self.speed].1);
            self.draw_changes();
            if self.auto.outcome() != before {
                self.draw_panel();
            } else {
                self.draw_counters();
            }
        }
        self.screen.flush();
    }

    // ---- the board ---------------------------------------------------------

    fn cell(&self) -> isize { CELL }

    fn origin_x(&self) -> isize { ((self.screen.size().x - BOARD_W) / 2).max(0) }

    /// `len` cells from `(x, y)` to the right.
    fn run_rect(&self, x: usize, y: usize, len: usize) -> (Point, Point) {
        let c = self.cell();
        let tl = Point::new(self.origin_x() + x as isize * c, y as isize * c);
        (tl, Point::new(tl.x + len as isize * c - 1, tl.y + c - 1))
    }

    /// The footprint an empty cell keeps if something lived there.
    fn print_rect(&self, x: usize, y: usize) -> (Point, Point) {
        let ((tl, _), c) = (self.run_rect(x, y, 1), self.cell());
        let a = Point::new(tl.x + c / 2 - 1, tl.y + c / 2 - 1);
        (a, Point::new(a.x + c / 8, a.y + c / 8))
    }

    fn draw_changes(&self) {
        for y in 0..self.auto.height() {
            let rects = |alive| self.auto.changed_runs(y, alive).map(|(x, n)| self.run_rect(x, y, n));
            self.screen.fill_rects(rects(false), PixelColor::Light);
            if self.trail {
                let died = self.auto.changed_runs(y, false).flat_map(|(x, n)| x..x + n);
                self.screen.fill_rects(died.map(|x| self.print_rect(x, y)), PixelColor::Dark);
            }
            self.screen.fill_rects(rects(true), PixelColor::Dark);
        }
    }

    fn draw_grid(&self) {
        for y in 0..self.auto.height() {
            self.screen.fill_rects(self.auto.row_runs(y).map(|(x, n)| self.run_rect(x, y, n)), PixelColor::Dark);
            if self.trail && self.view != View::Editor {
                let empty = (0..self.auto.width()).filter(|&x| self.auto.was_here(x, y) && !self.auto.get(x, y));
                self.screen.fill_rects(empty.map(|x| self.print_rect(x, y)), PixelColor::Dark);
            }
        }
    }

    // ---- under the board ----------------------------------------------------

    fn panel_top(&self) -> isize { BOARD_H + 1 }

    fn clear_panel(&self) {
        let (y, size) = (self.panel_top(), self.screen.size());
        self.screen.fill(Point::new(0, y), Point::new(size.x - 1, size.y - 1), PixelColor::Light);
        self.screen.line(Point::new(0, y), Point::new(size.x - 1, y));
    }

    fn draw_number(&self, n: u32, x: isize) {
        let y = self.panel_top() + 6;
        self.screen.fill(Point::new(x, y), Point::new(x + 59, y + 13), PixelColor::Light);
        let r = number(n, (x as i32, y as i32), 2);
        self.rects(r, PixelColor::Dark);
    }

    fn rects(&self, r: Vec<(i32, i32, i32, i32)>, ink: PixelColor) {
        let p = |x: i32, y: i32| Point::new(x as isize, y as isize);
        self.screen.fill_rects(r.into_iter().map(|(a, b, c, d)| (p(a, b), p(c, d))), ink);
    }

    /// Generation, population and the newest columns of the chart.
    fn draw_counters(&self) {
        self.draw_number(self.auto.generation(), 34);
        self.draw_number(self.auto.population(), 136);
        let (now, fresh) = (self.auto.generation() as usize, SPEEDS[self.speed].1 as usize);
        for g in (now + 1).saturating_sub(fresh)..=now {
            self.draw_column(g % CHART_W);
        }
        // A gap in front of the newest column.
        for g in now + 1..now + 4 {
            let (a, b) = self.column_box(g % CHART_W);
            self.screen.fill(a, b, PixelColor::Light);
        }
    }

    fn column_box(&self, x: usize) -> (Point, Point) {
        let (left, top) = (self.screen.size().x - MARGIN - CHART_W as isize, self.panel_top() + 5);
        (Point::new(left + x as isize, top), Point::new(left + x as isize, top + CHART_H - 1))
    }

    fn draw_column(&self, x: usize) {
        let (a, b) = self.column_box(x);
        self.screen.fill(a, b, PixelColor::Light);
        if let Some(n @ 1..) = self.pulse.column(x, CHART_H as usize) {
            self.screen.fill(Point::new(a.x, b.y + 1 - n as isize), b, PixelColor::Dark);
        }
    }

    fn draw_chart(&self) {
        if self.view == View::Running {
            (0..CHART_W).for_each(|x| self.draw_column(x));
        }
    }

    /// Small text lines from `y` on, one under the other.
    fn lines(&self, mut y: isize, lines: &[&str]) {
        for line in lines {
            y += self.screen.text(y, GlyphStyle::Small, line);
        }
    }

    /// The text under the board while running.
    fn draw_panel(&self) {
        self.clear_panel();
        let top = self.panel_top();
        let label = |x: isize, w: isize, t: &str| {
            self.screen.text_in(Point::new(x, top + 7), Point::new(x + w, top + 22), GlyphStyle::Small, t);
        };
        label(MARGIN, 26, "gen");
        label(102, 32, "alive");
        self.draw_chart();
        self.draw_counters();
        let kept = self.kept.has(self.auto.rule());
        let news = match self.auto.outcome() {
            _ if !self.note.is_empty() => self.note.to_string(),
            Some(o) => o.text(),
            None if self.auto.population() == 0 && !self.auto.rule().born(0) => "Nobody here. Press e to draw.".into(),
            None => format!("{} · {}", self.name, self.auto.rule().notation()),
        };
        let starred = kept && self.note.is_empty() && self.auto.outcome().is_none();
        // A star in front, for a rule you kept.
        let x = if starred { MARGIN + 17 } else { MARGIN };
        let (y, h) = (top + 23, self.screen.line_height(GlyphStyle::Regular));
        self.screen.text_in(Point::new(x, y), Point::new(self.screen.size().x - MARGIN, y + h), GlyphStyle::Regular, &news);
        if starred {
            self.rects(star((MARGIN as i32 + 1, y as i32 + 2), 1), PixelColor::Dark);
        }
        let (ms, n) = SPEEDS[self.speed];
        let keys = if self.paused {
            "← back in time · → forward · space run on".to_string()
        } else {
            format!("space pause · ←→ speed ({} a second) · ↑ leap", 1000 * n as usize / ms)
        };
        let keep = if kept { "k let go" } else { "k keep" };
        self.lines(y + h, &[&keys, &format!("m mutate · {keep} · l lab · x surprise · r again · e draw")]);
    }

    /// The text under the board while drawing: what the rule will do to the
    /// cell under the cursor.
    fn draw_editor_panel(&self) {
        self.clear_panel();
        let (x, y) = self.cursor;
        let (alive, n) = (self.auto.get(x, y), self.auto.neighbours(x, y));
        let fate = match (alive, self.auto.rule().next(alive, n)) {
            (true, true) => "lives on",
            (true, false) => "will die",
            (false, true) => "will be born",
            (false, false) => "stays empty",
        };
        let here = format!("{} alive · {n} neighbour{} here: {fate}", self.auto.population(), if n == 1 { "" } else { "s" });
        let mut ty = self.panel_top() + 3;
        ty += self.screen.text(ty, GlyphStyle::Regular, &here);
        self.lines(ty, &[
            &format!("{} · {}", self.name, self.auto.rule().notation()),
            "arrows move · ⏎ cell · u undo · c clear",
            "F1 run · Backspace done",
        ]);
    }

    /// The text under the board on the opening screen.
    fn draw_choice(&self) {
        self.clear_panel();
        let (top, w) = (self.panel_top(), self.screen.size().x);
        let line = |y: isize, h: isize, style, text: &str| {
            self.screen.text_centered(Point::new(24, y), Point::new(w - 25, y + h), style, text);
        };
        line(top + 5, 20, GlyphStyle::Bold, &format!("{} · {}", self.name, self.auto.rule().notation()));
        line(top + 23, 14, GlyphStyle::Small, if self.note.is_empty() { self.about } else { self.note });
        // An arrow at each side, and where in the round this one is.
        for k in 0..8 {
            for x in [10 + k, w - 11 - k] {
                self.screen.fill(Point::new(x, top + 15 - k), Point::new(x, top + 15 + k), PixelColor::Dark);
            }
        }
        let n = self.entries() as isize;
        let step = if n > SHELVES as isize + 4 { 7 } else { 10 };
        for i in 0..n {
            let x = w / 2 - n * step / 2 + i * step + 3;
            let r = if i == self.choice as isize { 2 } else { 0 };
            self.screen.fill(Point::new(x - r, top + 42 - r), Point::new(x + r + 1, top + 43 + r), PixelColor::Dark);
        }
        line(top + 51, 14, GlyphStyle::Small, &self.meaning());
        let last = Point::new(MARGIN, top + 68);
        let keys = match self.entry(self.choice) {
            Entry::Yours => "←→ choose · ⏎ open the lab · Backspace leave",
            _ if self.kept.has(self.auto.rule()) => "←→ choose · ⏎ watch · k let go · Backspace leave",
            _ => "←→ choose · ⏎ watch · k keep · Backspace leave",
        };
        self.screen.text_in(last, Point::new(w - MARGIN, last.y + 16), GlyphStyle::Small, keys);
    }

    /// The rule in words: "Born with 3 neighbours, live on with 2 or 3."
    fn meaning(&self) -> String {
        let rule = self.auto.rule();
        let list = |on: &dyn Fn(u8) -> bool| {
            let v: Vec<String> = (0..9).filter(|&n| on(n)).map(|n| n.to_string()).collect();
            match v.split_last() {
                None => "no".to_string(),
                Some((one, [])) => one.clone(),
                Some((last, rest)) => format!("{} or {last}", rest.join(" ")),
            }
        };
        format!("Born with {} neighbours, live on with {}.", list(&|n| rule.born(n)), list(&|n| rule.survives(n)))
    }

    /// The lab: eighteen switches under the board that shows what they do.
    fn draw_lab(&self) {
        self.clear_panel();
        let top = self.panel_top() + 4;
        let (left, box_w, box_h) = (62, 29, 20);
        for (row, label) in ["born with", "live with"].into_iter().enumerate() {
            let y = top + row as isize * (box_h + 3);
            self.screen.text_in(Point::new(MARGIN, y + 4), Point::new(left - 2, y + box_h), GlyphStyle::Small, label);
            for n in 0..9u8 {
                let on = if row == 0 { self.custom.born(n) } else { self.custom.survives(n) };
                let tl = Point::new(left + n as isize * (box_w + 1), y);
                let br = Point::new(tl.x + box_w - 2, y + box_h - 2);
                let here = self.edit_cursor == row * 9 + n as usize;
                if on {
                    self.screen.fill(tl, br, PixelColor::Dark);
                } else {
                    self.screen.frame(tl, br, 1);
                }
                let ink = if on { PixelColor::Light } else { PixelColor::Dark };
                self.rects(number(n as u32, (tl.x as i32 + 9, tl.y as i32 + 2), 2), ink);
                if here {
                    self.screen.frame(Point::new(tl.x - 1, tl.y - 1), Point::new(br.x + 1, br.y + 1), 3);
                    if on {
                        // A light line inside the dark, or the cursor wouldn't show.
                        self.ring(Point::new(tl.x + 2, tl.y + 2), Point::new(br.x - 2, br.y - 2), PixelColor::Light);
                    }
                }
            }
        }
        let y = top + 2 * box_h + 7;
        let note = if !self.note.is_empty() {
            self.note.to_string()
        } else if self.custom.flashes() {
            "Birth on 0 would flash, so it shows every second step.".into()
        } else {
            match self.auto.outcome() {
                Some(o) => o.text(),
                None => format!("{} · neighbours that bring or keep life", self.custom.notation()),
            }
        };
        self.lines(y, &[&note, "arrows · ⏎ switch · F1 run · k keep · x roll · Backspace"]);
    }

    /// A dark frame with a light one around it, so it shows on any board.
    fn draw_cursor(&self) {
        let (tl, br) = self.run_rect(self.cursor.0, self.cursor.1, 1);
        for (d, colour) in
            [(1, PixelColor::Light), (2, PixelColor::Dark), (3, PixelColor::Dark), (4, PixelColor::Light)]
        {
            self.ring(Point::new(tl.x - d, tl.y - d), Point::new(br.x + d, br.y + d), colour);
        }
    }

    /// An outline one pixel thick, in either colour.
    fn ring(&self, a: Point, b: Point, colour: PixelColor) {
        let sides = [
            (a, Point::new(b.x, a.y)),
            (Point::new(a.x, b.y), b),
            (a, Point::new(a.x, b.y)),
            (Point::new(b.x, a.y), b),
        ];
        self.screen.fill_rects(sides, colour);
    }

    pub fn draw(&mut self) {
        self.screen.clear();
        self.draw_grid();
        match self.view {
            View::RuleSelect => self.draw_choice(),
            View::RuleEdit => self.draw_lab(),
            View::Running => self.draw_panel(),
            View::Editor => {
                self.draw_cursor();
                self.draw_editor_panel();
            }
        }
        self.screen.flush();
    }
}
