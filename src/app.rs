//! Game of Death shell: keys, pump speed, changed-cell drawing, and a B/S
//! rule editor. The engine, rule parser and presets are in `death-core`.

use death_core::{Automaton, Preset, Rule, Start, GRID_H, GRID_W, PRESETS};
use gam::menu::Point;
use gam::{GlyphStyle, PixelColor};
use precursor_appkit::keys::Key;
use precursor_appkit::layout::ListState;
use precursor_appkit::rng::Trng;
use precursor_appkit::screen::{Screen, MARGIN};
use precursor_appkit::store::Store;

/// Pixels per cell edge.
const CELL: isize = 4;
const SPEED_MIN: usize = 50;
const SPEED_MAX: usize = 1000;
const SPEED_STEP: usize = 50;
/// Start used for a custom rule.
const CUSTOM_START: Start = Start::Flake { size: 24, density: 40 };
/// PDDB dictionary and key for your own rule, stored as its notation ("B3/S23").
const DICT: &str = "death";
const RULE_KEY: &str = "rule";


#[derive(PartialEq, Eq)]
pub enum Action {
    Stay,
    Leave,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    RuleSelect,
    RuleEdit,
    Running,
    Editor,
}

pub struct App {
    screen: Screen,
    trng: Trng,
    auto: Automaton,
    view: View,
    list: ListState,
    visible: usize,
    /// Name and start of the rule being run.
    name: String,
    start: Start,
    paused: bool,
    speed_ms: usize,
    cursor: (usize, usize),
    /// The user's own rule and its editor cursor (0..9 birth, 9..18 survival).
    custom: Rule,
    edit_cursor: usize,
    /// What the text under the board says about this rule.
    about: &'static str,
    /// The board as drawn by hand, if it was: R starts it again.
    drawing: Option<Vec<u8>>,
    edited: bool,
    store: Store,
    /// False if the stored rule couldn't be read: then it isn't overwritten.
    can_save: bool,
}

impl App {
    pub fn new(screen: Screen, trng: Trng) -> Self {
        let store = Store::open(DICT);
        let (saved, can_save) = match store.read_bytes(RULE_KEY) {
            Ok(None) => (None, true),
            Ok(Some(b)) => match Rule::parse(&String::from_utf8_lossy(&b)) {
                Ok(r) => (Some(r), true),
                Err(e) => {
                    log::error!("stored rule: {e}");
                    (None, false)
                }
            },
            Err(e) => {
                log::error!("couldn't read the stored rule: {:?}", e);
                (None, false)
            }
        };
        let custom = saved.unwrap_or(PRESETS[0].rule());
        Self {
            screen,
            trng,
            auto: Automaton::new(custom),
            view: View::RuleSelect,
            list: ListState::default(),
            visible: 1,
            name: PRESETS[0].name.to_string(),
            start: PRESETS[0].start,
            paused: false,
            speed_ms: 100,
            cursor: (GRID_W / 2, GRID_H / 2),
            custom,
            edit_cursor: 0,
            about: PRESETS[0].about,
            drawing: None,
            edited: false,
            store,
            can_save,
        }
    }

    pub fn screen(&self) -> &Screen { &self.screen }

    /// True while generations are advancing (the pump runs only then).
    pub fn animating(&self) -> bool { self.view == View::Running && !self.paused }

    pub fn interval_ms(&self) -> usize { self.speed_ms }

    /// The list is "Surprise me", the presets, then your own rule.
    fn selected_preset(&self) -> Option<&'static Preset> { PRESETS.get(self.list.selected.checked_sub(1)?) }

    fn entries() -> usize { PRESETS.len() + 2 }

    /// Start again: your drawing if there is one, else a new random board.
    fn seed(&mut self) {
        if let Some(cells) = &self.drawing {
            self.auto.restore(cells);
            return;
        }
        // Cosmetic randomness: TRNG seeds a deterministic SimRng.
        let seed = self.trng.try_u32().unwrap_or(0x1234_5678);
        self.auto.seed(self.start, &mut precursor_appkit::entropy::SimRng::new(seed));
    }

    /// Run your own rule, and keep it for next time.
    fn run_custom(&mut self) {
        if self.can_save {
            if let Err(e) = self.store.write_bytes(RULE_KEY, self.custom.notation().as_bytes()) {
                log::error!("couldn't save the rule: {:?}", e);
            }
        }
        self.run("Your rule", self.custom, CUSTOM_START, "nobody knows what it does");
    }

    /// Roll a random rule and run it.
    fn surprise(&mut self) {
        let seed = self.trng.try_u32().unwrap_or(0x1234_5678);
        if let Some(rule) = death_core::surprise(&mut precursor_appkit::entropy::SimRng::new(seed)) {
            self.custom = rule;
            self.run_custom();
        }
    }

    /// Back to the running view. A changed board becomes a drawing: it starts
    /// at generation 0 and R brings it back.
    fn close_editor(&mut self) {
        if self.edited {
            self.drawing = Some(self.auto.snapshot());
            self.seed();
        }
        self.view = View::Running;
    }

    fn open_editor(&mut self) {
        self.edited = false;
        self.view = View::Editor;
    }

    fn run(&mut self, name: &str, rule: Rule, start: Start, about: &'static str) {
        self.drawing = None;
        self.about = about;
        self.name = name.to_string();
        self.start = start;
        self.auto.set_rule(rule);
        self.seed();
        self.paused = false;
        self.view = View::Running;
    }

    pub fn on_key(&mut self, key: Key) -> Action {
        match self.view {
            View::RuleSelect => match key {
                Key::Up => self.list.step(-1, Self::entries(), self.visible),
                Key::Down => self.list.step(1, Self::entries(), self.visible),
                Key::Enter => {
                    if self.list.selected == 0 {
                        self.surprise();
                    } else if let Some(p) = self.selected_preset() {
                        self.run(p.name, p.rule(), p.start, p.about);
                    } else {
                        self.view = View::RuleEdit;
                    }
                }
                Key::Char('e' | 'E') => {
                    // An empty board under the rule the marker is on.
                    let (name, rule, start, about) = match self.selected_preset() {
                        Some(p) => (p.name, p.rule(), p.start, p.about),
                        None => ("Your rule", self.custom, CUSTOM_START, "nobody knows what it does"),
                    };
                    self.run(name, rule, start, about);
                    self.auto.clear();
                    self.drawing = Some(Vec::new());
                    self.paused = true;
                    self.open_editor();
                }
                Key::Char('x' | 'X') => self.surprise(),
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
                }
                Key::F(1) => self.run_custom(),
                Key::Char('x' | 'X') => self.surprise(),
                k if k.is_back() => self.view = View::RuleSelect,
                _ => {}
            },
            View::Running => match key {
                Key::Char(' ') => self.paused = !self.paused,
                Key::Enter if self.paused => self.auto.advance(),
                Key::Right => self.speed_ms = self.speed_ms.saturating_sub(SPEED_STEP).max(SPEED_MIN),
                Key::Left => self.speed_ms = (self.speed_ms + SPEED_STEP).min(SPEED_MAX),
                // New random start for this rule.
                Key::Char('r' | 'R') => self.seed(),
                Key::Char('e' | 'E') => self.open_editor(),
                Key::Char('x' | 'X') => self.surprise(),
                k if k.is_back() => self.view = View::RuleSelect,
                _ => {}
            },
            View::Editor => {
                let (w, h) = (self.auto.width(), self.auto.height());
                let (x, y) = &mut self.cursor;
                match key {
                    Key::Up => *y = y.saturating_sub(1),
                    Key::Down => *y = (*y + 1).min(h - 1),
                    Key::Left => *x = x.saturating_sub(1),
                    Key::Right => *x = (*x + 1).min(w - 1),
                    Key::Enter | Key::Char(' ') => {
                        self.auto.toggle(*x, *y);
                        self.edited = true;
                    }
                    Key::Char('c' | 'C') => {
                        self.auto.clear();
                        self.edited = true;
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
        }
        Action::Stay
    }

    pub fn on_foreground(&mut self) { self.screen.refresh_size(); }

    /// One generation, drawing only the cells that changed.
    pub fn on_tick(&mut self) {
        if !self.animating() {
            return;
        }
        let before = self.auto.outcome();
        self.auto.advance();
        let (dark, light): (Vec<_>, Vec<_>) = self.auto.changed().partition(|&(_, _, alive)| alive);
        self.screen.fill_rects(dark.iter().map(|&(x, y, _)| self.cell_rect(x, y)), PixelColor::Dark);
        self.screen.fill_rects(light.iter().map(|&(x, y, _)| self.cell_rect(x, y)), PixelColor::Light);
        if self.auto.outcome() != before {
            self.draw_panel();
        } else {
            self.draw_count();
        }
        self.screen.flush();
    }

    fn origin_x(&self) -> isize { ((self.screen.size().x - GRID_W as isize * CELL) / 2).max(0) }

    fn cell_rect(&self, x: usize, y: usize) -> (Point, Point) {
        let tl = Point::new(self.origin_x() + x as isize * CELL, y as isize * CELL);
        (tl, Point::new(tl.x + CELL - 1, tl.y + CELL - 1))
    }

    /// Top of the text area under the board.
    fn panel_top(&self) -> isize { GRID_H as isize * CELL + 2 }

    /// The line that changes every generation.
    fn draw_count(&self) {
        self.screen.text(
            self.panel_top() + 2,
            GlyphStyle::Regular,
            &format!("{} · gen {} · {} alive", self.name, self.auto.generation(), self.auto.population()),
        );
    }

    /// The text under the board while running.
    fn draw_panel(&self) {
        self.clear_panel();
        self.draw_count();
        let news = match self.auto.outcome() {
            Some(o) => o.text(),
            None if self.auto.population() == 0 && !self.auto.rule().born(0) => "Nobody here. Press e to draw.".into(),
            None => format!("{} · {} · {} ms", self.auto.rule().notation(), self.about, self.speed_ms),
        };
        let go = if self.paused { "space run · ⏎ one step" } else { "space pause · ← slower → faster" };
        let mut y = self.panel_top() + 2 + self.screen.line_height(GlyphStyle::Regular);
        for line in [news.as_str(), go, "r start over · e draw · x random rule · Backspace rules"] {
            y += self.screen.text(y, GlyphStyle::Small, line);
        }
    }

    fn clear_panel(&self) {
        let (y, size) = (self.panel_top(), self.screen.size());
        self.screen.fill(Point::new(0, y), Point::new(size.x - 1, size.y - 1), PixelColor::Light);
        self.screen.line(Point::new(0, y), Point::new(size.x - 1, y));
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
        let mut ty = self.panel_top() + 2;
        ty += self.screen.text(ty, GlyphStyle::Regular, &format!("edit ({x},{y}) · {} alive", self.auto.population()));
        let here = format!("{} · {n} neighbour{} · {fate}", if alive { "alive" } else { "empty" }, if n == 1 { "" } else { "s" });
        let rule = format!("{} · {}", self.name, self.auto.rule().notation());
        for line in [here.as_str(), &rule, "arrows move · ⏎ cell · c clear · F1 run · Backspace done"] {
            ty += self.screen.text(ty, GlyphStyle::Small, line);
        }
    }

    /// A dark frame with a light one around it, so it shows on any board.
    fn draw_cursor(&self) {
        let (tl, br) = self.cell_rect(self.cursor.0, self.cursor.1);
        let ring = |d: isize, colour| {
            let (a, b) = (Point::new(tl.x - d, tl.y - d), Point::new(br.x + d, br.y + d));
            let sides = [
                (a, Point::new(b.x, a.y)),
                (Point::new(a.x, b.y), b),
                (a, Point::new(a.x, b.y)),
                (Point::new(b.x, a.y), b),
            ];
            self.screen.fill_rects(sides, colour);
        };
        for (d, colour) in
            [(1, PixelColor::Light), (2, PixelColor::Dark), (3, PixelColor::Dark), (4, PixelColor::Light)]
        {
            ring(d, colour);
        }
    }

    fn draw_grid(&self) {
        let x0 = self.origin_x();
        let rects: Vec<(Point, Point)> = (0..GRID_H)
            .flat_map(|y| self.auto.row_runs(y).into_iter().map(move |(x, len)| (x, y, len)))
            .map(|(x, y, len)| {
                let tl = Point::new(x0 + x as isize * CELL, y as isize * CELL);
                (tl, Point::new(tl.x + len as isize * CELL - 1, tl.y + CELL - 1))
            })
            .collect();
        self.screen.fill_rects(rects, PixelColor::Dark);
    }

    fn draw_rule_editor(&self) {
        self.screen.header(&format!("Your rule: {}", self.custom.notation()));
        let bottom = self.screen.footer("arrows move · ⏎ switch · F1 run · x random · Backspace back");
        let w = self.screen.size().x - 2 * MARGIN;
        let cell = w / 9;
        let row_h = self.screen.line_height(GlyphStyle::Regular) + 10;
        let mut y = self.screen.line_height(GlyphStyle::Bold) + 30;
        for (row, label, on) in [
            (0usize, "Birth: a dead cell with this many live neighbours comes alive", (0..9u8).map(|n| self.custom.born(n)).collect::<Vec<_>>()),
            (1, "Survival: a live cell with this many neighbours stays alive", (0..9u8).map(|n| self.custom.survives(n)).collect()),
        ] {
            y = self.screen.para(y, bottom, GlyphStyle::Small, label);
            for (n, &set) in on.iter().enumerate() {
                let tl = Point::new(MARGIN + n as isize * cell, y);
                let br = Point::new(tl.x + cell - 1, y + row_h - 1);
                let text = if set { format!("[{n}]") } else { n.to_string() };
                self.screen.text_centered(Point::new(tl.x, tl.y + 5), br, GlyphStyle::Regular, &text);
                if self.edit_cursor == row * 9 + n {
                    self.screen.frame(tl, br, 2);
                }
            }
            y += row_h + 24;
        }
        let note = if self.custom.flashes() {
            "Birth on 0 fills the empty board and empties it again, so two generations are shown at a time."
        } else {
            "[n] is on. Run it and see: most rules flood or die, a few do something lovely."
        };
        self.screen.para(y, bottom, GlyphStyle::Small, note);
    }

    pub fn draw(&mut self) {
        self.screen.clear();
        match self.view {
            View::RuleSelect => {
                let top = self.screen.header("Game of Death");
                let bottom = self.screen.footer("↑↓ pick · ⏎ start · e draw · x random · Backspace quit");
                let notes = bottom - 5 * self.screen.line_height(GlyphStyle::Small);
                let mut items = vec![String::from("Surprise me")];
                items.extend(PRESETS.iter().map(|p| format!("{} · {}", p.name, p.notation)));
                items.push(format!("Your rule · {}", self.custom.notation()));
                self.visible = self.screen.list(top, notes - 4, &items, &self.list);
                self.screen.line(Point::new(MARGIN, notes), Point::new(self.screen.size().x - MARGIN, notes));
                let about = match self.selected_preset() {
                    Some(p) => p.about,
                    None if self.list.selected == 0 => "a random rule, new every time",
                    None => "choose who is born and who lives",
                };
                let y = self.screen.para(notes + 4, bottom, GlyphStyle::Regular, about);
                self.screen.para(
                    y,
                    bottom,
                    GlyphStyle::Small,
                    "B: how many neighbours bring an empty square to life. S: how many keep a living cell alive.",
                );
            }
            View::RuleEdit => self.draw_rule_editor(),
            View::Running => {
                self.draw_grid();
                self.draw_panel();
            }
            View::Editor => {
                self.draw_grid();
                self.draw_cursor();
                self.draw_editor_panel();
            }
        }
        self.screen.flush();
    }
}
