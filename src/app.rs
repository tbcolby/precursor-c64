//! Screens, input, storage and drawing for the C64 shell. Emulation lives in
//! `c64-core`; this file never touches CPU or chip state except through `Machine`.

use c64_core::machine::{changed_cells, LaunchError, Machine, RomMode, RomSet, Start};
use c64_core::prg::Import;
use c64_core::programs::{valid_best, Builtin, BUILTINS};
use c64_core::vic::{FB_LEN, HEIGHT, ROW_BYTES, WIDTH};
use gam::menu::{PixelColor, Point};
use gam::GlyphStyle;
use precursor_appkit::keys::Key;
use precursor_appkit::layout::ListState;
use precursor_appkit::screen::Screen;
use precursor_appkit::store::Store;

use crate::import::{self, Importer};

#[derive(PartialEq, Eq)]
pub enum Action {
    Stay,
    Leave,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Menu,
    Running,
    Importing,
    /// Something went wrong: `notice` says what.
    Notice,
}

/// What a menu line does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    Builtin(usize),
    /// Index into `game_list`.
    Imported(usize),
    Import,
    Prompt,
}

/// Height of the border bands above and below the 200-line display.
const BAND: isize = 12;

pub struct App {
    screen: Screen,
    games: Store,
    roms: Store,
    importer: Importer,
    mode: Mode,
    list: ListState,
    visible_rows: usize,
    game_list: Vec<String>,
    status: String,
    /// Heading and text of the notice screen.
    notice: (String, String),
    /// Imported program that the next `d` deletes.
    deleting: Option<usize>,
    /// What the running machine was started with.
    running: Item,
    has_roms: bool,
    /// Best score as stored, for a program that has one.
    best: Option<[u8; 2]>,
    machine: Option<Box<Machine>>,
    /// Last framebuffer drawn, for changed-cell drawing.
    prev_fb: Vec<u8>,
    prev_border: Option<bool>,
    foreground: bool,
    /// The ending is on the screen.
    over_shown: bool,
}

/// Where the 320x200 display sits in the canvas.
fn origin(canvas_w: isize) -> Point { Point::new((canvas_w - WIDTH as isize) / 2, BAND) }

/// (basic, kernal, chargen) as read from the PDDB.
type RomBytes = (Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>);

impl App {
    pub fn new(screen: Screen, games: Store, roms: Store, importer: Importer) -> Self {
        let mut app = Self {
            screen,
            games,
            roms,
            importer,
            mode: Mode::Menu,
            list: ListState::default(),
            visible_rows: 6,
            game_list: Vec::new(),
            status: String::new(),
            notice: Default::default(),
            deleting: None,
            running: Item::Prompt,
            has_roms: false,
            best: None,
            machine: None,
            prev_fb: vec![0; FB_LEN],
            prev_border: None,
            foreground: true,
            over_shown: false,
        };
        app.reload();
        app
    }

    pub fn screen(&self) -> &Screen { &self.screen }

    /// Frames are pumped only while the machine runs in the foreground.
    pub fn wants_frames(&self) -> bool { self.mode == Mode::Running && self.foreground }

    /// Reload the game list (start, basis change, after an import).
    pub fn reload(&mut self) {
        match self.games.keys() {
            Ok(mut keys) => {
                keys.retain(|k| !k.starts_with('_'));
                keys.sort();
                self.game_list = keys;
            }
            Err(e) => {
                log::error!("couldn't list games: {:?}", e);
                self.game_list.clear();
                self.status = "Couldn't read the game list".into();
            }
        }
        self.deleting = None;
        let (b, k, _) = self.load_roms();
        self.has_roms = b.is_some_and(|b| b.len() == 8192) && k.is_some_and(|k| k.len() == 8192);
        let n = self.menu_len();
        self.list.clamp(n, self.visible_rows);
        self.draw(true);
    }

    pub fn on_foreground(&mut self) {
        self.foreground = true;
        self.screen.refresh_size();
        self.draw(true);
    }

    /// Stop everything that ticks; the shell stops the pump.
    pub fn on_background(&mut self) { self.foreground = false; }

    // ---- menu ------------------------------------------------------------------

    fn menu_len(&self) -> usize { BUILTINS.len() + self.game_list.len() + 2 }

    fn item(&self, i: usize) -> Item {
        let games = BUILTINS.len() + self.game_list.len();
        match i {
            i if i < BUILTINS.len() => Item::Builtin(i),
            i if i < games => Item::Imported(i - BUILTINS.len()),
            i if i == games => Item::Import,
            _ => Item::Prompt,
        }
    }

    fn menu_labels(&self) -> Vec<String> {
        let mut v: Vec<String> = BUILTINS.iter().map(|b| b.name.to_string()).collect();
        v.extend(self.game_list.iter().cloned());
        v.push("Import a program or ROM".into());
        v.push(if self.has_roms { "BASIC" } else { "Start without a program" }.into());
        v
    }

    /// A few words on the selected line.
    fn menu_note(&self) -> String {
        match self.item(self.list.selected) {
            Item::Builtin(i) => BUILTINS[i].about.into(),
            Item::Imported(i) if self.deleting == Some(i) => {
                format!("Press d again to delete {}. Any other key keeps it.", self.game_list[i])
            }
            Item::Imported(_) => "A program you imported. d deletes it.".into(),
            Item::Import => format!("Send a .prg file from a computer on the same network (port {}).", import::PORT),
            Item::Prompt if self.has_roms => "The C64 as it starts, with your BASIC and KERNAL.".into(),
            Item::Prompt => "The C64's own BASIC isn't included. Import your ROM files to use it.".into(),
        }
    }

    /// Read user ROMs from the PDDB. BASIC and KERNAL are used only as a pair.
    fn load_roms(&self) -> RomBytes {
        let read = |k: &str| self.roms.read_bytes(k).ok().flatten();
        (read("basic"), read("kernal"), read("chargen"))
    }

    /// `plain` leaves out BASIC and KERNAL: the built-in programs don't need them.
    fn new_machine(&self, plain: bool) -> Box<Machine> {
        let (mut b, mut k, c) = self.load_roms();
        if plain {
            (b, k) = (None, None);
        }
        Box::new(Machine::with_roms(&RomSet { basic: b.as_deref(), kernal: k.as_deref(), chargen: c.as_deref() }))
    }

    fn rom_summary(&self) -> String {
        let (b, k, _) = self.load_roms();
        match (b.is_some(), k.is_some()) {
            (true, true) => "BASIC and KERNAL are both here.",
            (true, false) => "BASIC also needs rom:kernal.",
            (false, true) => "KERNAL also needs rom:basic.",
            (false, false) => "BASIC and KERNAL aren't here yet.",
        }
        .into()
    }

    fn best_key(b: &Builtin) -> String { format!("_best.{}", b.name) }

    fn fail(&mut self, heading: String, text: String) {
        self.notice = (heading, text);
        self.mode = Mode::Notice;
    }

    fn start_running(&mut self, item: Item) {
        self.status.clear();
        self.best = None;
        let mut machine = self.new_machine(matches!(item, Item::Builtin(_)));
        let (name, data) = match item {
            Item::Builtin(i) => (BUILTINS[i].name.to_string(), BUILTINS[i].prg.to_vec()),
            Item::Imported(i) => {
                let name = self.game_list[i].clone();
                match self.games.read_bytes(&name) {
                    Ok(Some(d)) => (name, d),
                    _ => {
                        self.fail(format!("Can't open {name}"), "It couldn't be read from storage. Import it again.".into());
                        return;
                    }
                }
            }
            _ => {
                machine.boot();
                (String::new(), Vec::new())
            }
        };
        if !data.is_empty() || !name.is_empty() {
            match machine.launch_prg(&data) {
                Ok(l) => {
                    self.status = match (&l.how, l.booted, machine.mode) {
                        (_, false, RomMode::Real) => "The READY prompt didn't appear. Started anyway.".into(),
                        (Start::Jump(a), _, _) => format!("Started at ${a:04X}."),
                        (Start::Run, _, _) => "Started with RUN.".into(),
                    };
                }
                Err(LaunchError::NeedsBasicRom) => {
                    self.fail(
                        format!("{name} needs BASIC"),
                        "This program is written in BASIC, and the C64's BASIC isn't included with this app.\n\n\
                         If you have the C64's ROM files, import them under the names rom:basic and rom:kernal. \
                         Then it will run.\n\nPrograms in machine code run without them."
                            .into(),
                    );
                    return;
                }
                Err(LaunchError::Prg(e)) => {
                    self.fail(format!("Can't run {name}"), e.text());
                    return;
                }
            }
        }
        if let Item::Builtin(i) = item {
            if let Some(at) = BUILTINS[i].best {
                let stored = self.games.read_bytes(&Self::best_key(&BUILTINS[i])).ok().flatten();
                let b = stored.and_then(|b| <[u8; 2]>::try_from(b).ok()).filter(|b| valid_best(*b)).unwrap_or([0, 0]);
                machine.bus.ram[at as usize..at as usize + 2].copy_from_slice(&b);
                self.best = Some(b);
            }
        }
        self.running = item;
        self.prev_fb.fill(0);
        self.prev_border = None;
        self.over_shown = false;
        self.machine = Some(machine);
        self.mode = Mode::Running;
    }

    /// Store a better score as soon as the program has written it.
    fn keep_best(&mut self) {
        let (Some(old), Some(m), Item::Builtin(i)) = (self.best, self.machine.as_ref(), self.running) else { return };
        let Some(at) = BUILTINS[i].best else { return };
        let now = [m.peek(at), m.peek(at + 1)];
        if now != old && valid_best(now) {
            self.best = Some(now);
            if let Err(e) = self.games.write_bytes(&Self::best_key(&BUILTINS[i]), &now) {
                log::error!("couldn't save the best score: {:?}", e);
            }
        }
    }

    fn delete(&mut self, i: usize) {
        if self.deleting != Some(i) {
            self.deleting = Some(i);
            return;
        }
        let name = self.game_list[i].clone();
        let done = self.games.delete(&name);
        self.reload();
        self.status = match done {
            Ok(()) => format!("Deleted {name}."),
            Err(e) => {
                log::error!("delete failed: {:?}", e);
                format!("Couldn't delete {name}.")
            }
        };
    }

    fn key_menu(&mut self, key: Key) -> Action {
        let n = self.menu_len();
        let item = self.item(self.list.selected);
        if let (Key::Char('d' | 'D'), Item::Imported(i)) = (key, item) {
            self.status.clear();
            self.delete(i);
            return Action::Stay;
        }
        if self.deleting.take().is_some() && !matches!(key, Key::Up | Key::Down) {
            return Action::Stay; // the key that said no
        }
        match key {
            Key::Up | Key::Down => {
                self.status.clear();
                self.list.step(if key == Key::Up { -1 } else { 1 }, n, self.visible_rows);
            }
            k if k.is_back() => return Action::Leave,
            Key::Enter if item == Item::Import => {
                self.status.clear();
                self.importer.arm();
                self.mode = Mode::Importing;
            }
            Key::Enter => self.start_running(item),
            _ => {}
        }
        Action::Stay
    }

    // ---- running ---------------------------------------------------------------

    fn stop_running(&mut self) {
        self.mode = Mode::Menu;
        self.machine = None; // frees the ~100 KB of machine state
        self.status.clear();
    }

    fn key_running(&mut self, key: Key) {
        // F4 leaves the emulator. Backspace is the C64's DEL key here, so this
        // screen's "back" is F4 only.
        if key == Key::F(4) {
            self.stop_running();
            return;
        }
        let Some(m) = self.machine.as_mut() else { return };
        match key {
            Key::F(n) => {
                m.press_function(n);
            }
            Key::Enter => {
                m.press_char('\r');
            }
            Key::Backspace => {
                m.press_char('\u{8}');
            }
            Key::Up => {
                m.press_char('\u{2191}');
            }
            Key::Down => {
                m.press_char('\u{2193}');
            }
            Key::Left => {
                m.press_char('\u{2190}');
            }
            Key::Right => {
                m.press_char('\u{2192}');
            }
            Key::Char(c) => {
                m.press_char(c);
            }
        }
    }

    pub fn on_frame(&mut self) {
        let Some(m) = self.machine.as_mut() else { return };
        m.frame();
        self.keep_best();
        self.draw_frame(false);
    }

    // ---- import ----------------------------------------------------------------

    pub fn on_import_done(&mut self) {
        let Some(result) = self.importer.take_result() else { return };
        if self.mode != Mode::Importing {
            return; // user cancelled; discard
        }
        self.mode = Mode::Menu;
        match result {
            Err(e) => self.fail("Nothing was imported".into(), e),
            Ok(Import::Game { name, file }) => match self.games.write_bytes(&name, &file) {
                Ok(()) => {
                    self.reload();
                    if let Some(i) = self.game_list.iter().position(|g| *g == name) {
                        self.list.selected = BUILTINS.len() + i;
                        self.list.clamp(self.menu_len(), self.visible_rows);
                    }
                    self.status = format!("Imported {name}, {} bytes. ⏎ runs it.", file.len());
                }
                Err(e) => {
                    log::error!("import save failed: {:?}", e);
                    self.fail("Nothing was imported".into(), format!("{name} couldn't be saved."));
                }
            },
            Ok(Import::Rom { kind, data }) => match self.roms.write_bytes(kind.key(), &data) {
                Ok(()) => {
                    self.reload();
                    self.status = format!("Stored {}. {}", kind.key(), self.rom_summary());
                }
                Err(e) => {
                    log::error!("rom save failed: {:?}", e);
                    self.fail("Nothing was imported".into(), "The ROM couldn't be saved.".into());
                }
            },
        }
    }

    // ---- input -----------------------------------------------------------------

    pub fn on_key(&mut self, key: Key) -> Action {
        match self.mode {
            Mode::Menu => return self.key_menu(key),
            Mode::Running => self.key_running(key),
            Mode::Notice => {
                if key.is_back() || key == Key::Enter {
                    self.mode = Mode::Menu;
                }
            }
            Mode::Importing => {
                if key.is_back() {
                    self.importer.disarm();
                    self.mode = Mode::Menu;
                }
            }
        }
        Action::Stay
    }

    // ---- drawing ---------------------------------------------------------------

    pub fn draw(&mut self, full: bool) {
        if !self.foreground {
            return;
        }
        match self.mode {
            Mode::Menu => self.draw_menu(),
            Mode::Importing => self.draw_importing(),
            Mode::Notice => self.draw_notice(),
            Mode::Running => self.draw_frame(full),
        }
    }

    fn draw_menu(&mut self) {
        self.screen.clear();
        let top = self.screen.header("Commodore 64");
        let bottom = self.screen.footer("↑↓ pick · ⏎ run · ⌫ leave");
        let lh = self.screen.line_height(GlyphStyle::Small);
        let notes = bottom - 6 * lh;
        let labels = self.menu_labels();
        self.visible_rows = self.screen.list(top, notes - 4, &labels, &self.list);
        self.screen.line(Point::new(0, notes), Point::new(self.screen.size().x - 1, notes));
        self.screen.para(notes + 6, bottom - 2 * lh, GlyphStyle::Small, &self.menu_note());
        if !self.status.is_empty() {
            self.screen.para(bottom - 2 * lh, bottom, GlyphStyle::Small, &self.status);
        }
        self.screen.flush();
    }

    fn draw_notice(&mut self) {
        self.screen.clear();
        let top = self.screen.header(&self.notice.0);
        let bottom = self.screen.footer("⌫ or ⏎ back to the menu");
        self.screen.para(top + 8, bottom, GlyphStyle::Regular, &self.notice.1);
        self.screen.flush();
    }

    /// Why nothing more will happen, if the program has stopped.
    fn ending(&self) -> Option<String> {
        let m = self.machine.as_ref()?;
        let done = m.finished() && matches!(self.running, Item::Imported(_));
        m.halt_reason().or_else(|| done.then(|| "The program has finished.".into()))
    }

    /// Name, what it is and the keys, in the space under the C64's screen.
    fn draw_info(&self) {
        let (name, about, keys) = match self.running {
            Item::Builtin(i) => (BUILTINS[i].name, BUILTINS[i].about, BUILTINS[i].keys),
            Item::Imported(i) => (
                self.game_list.get(i).map_or("Program", |g| g.as_str()),
                self.status.as_str(),
                "Letters, digits and arrows are the C64's own. F1 F2 F3 are its F1 F3 F5. ` is RUN/STOP. ⌫ is DEL.",
            ),
            _ if self.has_roms => (
                "BASIC",
                "Type a line and press ⏎. For a start: 10 PRINT \"HELLO \"; then 20 GOTO 10 and RUN.",
                "F1 F2 F3 are the C64's F1 F3 F5. ` is RUN/STOP. ⌫ is DEL.",
            ),
            _ => ("Commodore 64", "Nothing is running.", ""),
        };
        let mut y = 2 * BAND + HEIGHT as isize + 6;
        let bottom = self.screen.footer("F4 back to the menu");
        y += self.screen.text(y, GlyphStyle::Bold, name) + 4;
        let lh = self.screen.line_height(GlyphStyle::Small);
        let over = self.ending();
        y = self.screen.para(y, y + 4 * lh, GlyphStyle::Small, over.as_deref().unwrap_or(about)) + 6;
        self.screen.para(y, bottom, GlyphStyle::Small, keys);
    }

    fn draw_importing(&mut self) {
        self.screen.clear();
        let top = self.screen.header("Import");
        let bottom = self.screen.footer("⌫ cancel");
        let text = format!(
            "Waiting for a connection on TCP port {}.\n\nFrom a computer on the same network:\n\
             printf 'name.prg\\n' | cat - game.prg | nc <device-ip> {}\n\n\
             ROMs: use the name rom:basic, rom:kernal or rom:chargen (exact sizes 8192, 8192, 4096 bytes).\n\
             Limit 64 KB; the connection is read for at most 30 s.",
            import::PORT,
            import::PORT
        );
        self.screen.para(top, bottom, GlyphStyle::Small, &text);
        self.screen.flush();
    }

    /// Draw the emulator screen. `full` repaints everything; otherwise only
    /// 8x8 cells that changed since the last frame are redrawn.
    fn draw_frame(&mut self, full: bool) {
        if !self.foreground {
            return;
        }
        let Some(m) = self.machine.as_ref() else { return };
        let size = self.screen.size();
        let o = origin(size.x);
        let border_lit = m.bus.vic.border_lit();
        let full = full || self.prev_border != Some(border_lit);

        if full {
            self.screen.clear();
            // Border bands (and side margins) in the border colour, lit = white.
            let colour = if border_lit { PixelColor::Light } else { PixelColor::Dark };
            let bottom = BAND + HEIGHT as isize + BAND;
            self.screen.fill(Point::new(0, 0), Point::new(size.x - 1, bottom - 1), colour);
        }

        let fb = m.framebuffer();
        let mut darks: Vec<(Point, Point)> = Vec::new();
        let mut lights: Vec<(Point, Point)> = Vec::new();
        let cells: Vec<(usize, usize)> = if full {
            darks.push((o, Point::new(o.x + WIDTH as isize - 1, o.y + HEIGHT as isize - 1)));
            (0..25 * 40).map(|i| (i % 40, i / 40)).collect()
        } else {
            changed_cells(&self.prev_fb, fb).collect()
        };
        for &(cx, cy) in &cells {
            let (x, y) = (o.x + cx as isize * 8, o.y + cy as isize * 8);
            if !full {
                darks.push((Point::new(x, y), Point::new(x + 7, y + 7)));
            }
            for r in 0..8usize {
                let byte = fb[(cy * 8 + r) * ROW_BYTES + cx];
                // Horizontal runs of lit pixels.
                let mut bit = 0u32;
                while bit < 8 {
                    if byte & (0x80 >> bit) == 0 {
                        bit += 1;
                        continue;
                    }
                    let start = bit;
                    while bit < 8 && byte & (0x80 >> bit) != 0 {
                        bit += 1;
                    }
                    let py = y + r as isize;
                    lights.push((Point::new(x + start as isize, py), Point::new(x + bit as isize - 1, py)));
                }
            }
        }
        self.screen.fill_rects(darks, PixelColor::Dark);
        self.screen.fill_rects(lights, PixelColor::Light);

        // Drawn on full repaints and when the program stops on an error.
        let over = self.ending().is_some();
        if full || (over && !self.over_shown) {
            if !full {
                let top = 2 * BAND + HEIGHT as isize;
                self.screen.fill(Point::new(0, top), Point::new(size.x - 1, size.y - 1), PixelColor::Light);
            }
            self.draw_info();
            self.over_shown = over;
        }
        self.prev_fb.copy_from_slice(fb);
        self.prev_border = Some(border_lit);
        self.screen.flush();
    }
}
