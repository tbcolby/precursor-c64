//! Screens, input, storage and drawing for the C64 shell. Emulation lives in
//! `c64-core`; this file never touches CPU or chip state except through `Machine`.

use std::cell::Cell;

use c64_core::basic::lessons::{self, Guide};
use c64_core::basic::{samples, Trouble};
use c64_core::art::No;
use c64_core::easel::{self, Easel, Press};
use c64_core::maker::{self, Maker, Tune};
use c64_core::disk::{Disk, DiskError, Entry};
use c64_core::inside::{self, Glance};
use c64_core::joystick::{Feel, FIRE};
use c64_core::calm::Calm;
use c64_core::keyboard::{function_key, EXTRA_KEYS};
use c64_core::machine::{LaunchError, Machine, RomMode, RomSet, Start, FRAME_US, HEIGHT, WHOLE, WIDTH};
use c64_core::memory::joy;
use c64_core::pace::Pace;
use c64_core::pages::{self, Look, Page, Sheet, ROWS};
use c64_core::paint::Painter;
use c64_core::past::{self, Past, SMALL_H, SMALL_W};
use c64_core::prg::{file_kind, FileKind, Import};
use c64_core::programs::{self, Builtin, By, Licence, BUILTINS, GAMES, MENU, MIT};
use c64_core::room;
use c64_core::sound::{Loud, Speaker};
use c64_core::tones::Style;
use c64_core::vault::{self, Shelf};
use c64_core::watch::Hit;
use c64_core::xfer::{MAX_ATTEMPTS, TIMEOUT_SECS};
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
    /// Who made the games by others, and their licences.
    Credits,
}

/// A list on top of the menu or of a running program, which then waits.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Overlay {
    None,
    Pause,
    /// Back in time.
    Rewind,
    /// Drawing sprites, letters and a screen.
    Draw,
    /// The notes of a tune, while it plays.
    Tune,
    Save,
    Load,
    /// C64 keys that the Precursor doesn't have.
    Keys,
    /// The programs on a disk.
    Files,
}

/// What a menu line does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    Builtin(usize),
    /// Index into `game_list`.
    Imported(usize),
    Import,
    Prompt,
    /// Thirty short programs, and what to do with them.
    Learn,
    /// Go on with what was running last.
    Continue,
    /// To the games by others, who made them, and back.
    Games,
    Credits,
    Back,
}

/// A line of the pause menu.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pause {
    Resume,
    Rewind,
    Inside,
    Draw,
    Tune,
    Save,
    Load,
    Arrows,
    Feel,
    Autofire,
    Key,
    Files,
    Warp,
    Sound,
    Picture,
    Size,
    Below,
    Flashes,
    Reset,
    Restart,
    Leave,
}

const NO_ROOM: &str = "Storage may be full: delete a program.";
const SLOTS: usize = 9;
/// Before 0.6 there were this many.
const SLOTS_ONCE: usize = 4;
/// The list of saved moments: three pictures to a row, each with a line under it.
const CELL: usize = SMALL_H + 18;
/// A moment on the tape is a tenth of a second. Winding goes one and a half times as fast.
const ROLL_EACH_MS: u64 = 66;
/// How long r winds, and an arrow until it repeats again.
const ROLL_R_MS: u64 = 550;
const ROLL_HELD_MS: u64 = 180;
/// Under the picture: the height of a line, and how long the bar of a voice is.
const ROW: isize = 17;
const BAR: isize = 190;
/// How the greys are stored. The first was "lines" once, which most programs still get.
const LOOKS: [Option<Style>; 4] = [None, Some(Style::Solid), Some(Style::Dots), Some(Style::Lines)];
/// Pages of the credits.
const CREDITS: usize = 2;
/// How many times as fast `f` makes a long walk, where the computer can keep up.
const HURRY: u64 = 8;
/// The longest wait for a picture on such a walk.
const HURRY_WAIT_MS: u64 = 200;
/// This many programs at the start of the menu are games.
const OWN_GAMES: usize = 6;
/// Names the import that is being written.
const HALF: &str = "_import";
/// The voices and sprites under the picture are looked at this often.
const GLANCE_MS: u64 = 100;
/// While a program runs, a page of its insides is drawn this often.
const LOOK_MS: u64 = 333;
/// Where the names of the pages begin across the screen.
const TABS: [isize; 8] = [0, 44, 87, 141, 200, 248, 294, 336];
const STOPS: usize = 8;
/// The graphics server ignores a redraw that comes less than 33 ms after one.
const PICTURE_MS: u64 = 34;
/// Without a picture for this long, one is painted even if the program is late.
const LONGEST_WAIT_MS: u64 = 700;
/// Longest time to spend emulating before looking for keys again.
const MOST_WORK_MS: u64 = 120;

/// What is remembered about one program.
#[derive(Clone, Copy)]
struct Setup {
    /// None until the user has chosen: then the emulator guesses.
    stick: Option<Stick>,
    feel: Feel,
    autofire: bool,
    /// Seconds played when each slot was saved, plus one. 0: empty.
    slots: [u32; SLOTS],
}

/// What the arrow keys are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stick {
    Port2,
    Port1,
    Keys,
}

impl Stick {
    fn port(self) -> Option<usize> {
        match self {
            Stick::Port1 => Some(0),
            Stick::Port2 => Some(1),
            Stick::Keys => None,
        }
    }

    fn of(port: Option<usize>) -> Stick {
        match port {
            Some(0) => Stick::Port1,
            Some(_) => Stick::Port2,
            None => Stick::Keys,
        }
    }

    fn next(self) -> Stick {
        match self {
            Stick::Port2 => Stick::Port1,
            Stick::Port1 => Stick::Keys,
            Stick::Keys => Stick::Port2,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Stick::Port1 => "joystick 1",
            Stick::Port2 => "joystick 2",
            Stick::Keys => "the C64's cursor keys",
        }
    }
}

impl Setup {
    fn new(feel: Feel) -> Self { Setup { stick: None, feel, autofire: false, slots: [0; SLOTS] } }

    fn to_bytes(self) -> Vec<u8> {
        let stick = self.stick.map_or(0, |s| s as u8 + 1);
        let mut v = vec![1, stick, self.feel as u8, self.autofire as u8];
        self.slots.iter().for_each(|s| v.extend_from_slice(&s.to_le_bytes()));
        v
    }

    fn from_bytes(b: &[u8]) -> Option<Self> {
        if ![SLOTS, SLOTS_ONCE].contains(&(b.len().saturating_sub(4) / 4)) || b.len() % 4 != 0 || b[0] != 1 {
            return None;
        }
        let stick = [None, Some(Stick::Port2), Some(Stick::Port1), Some(Stick::Keys)];
        let mut slots = [0; SLOTS];
        for (s, c) in slots.iter_mut().zip(b[4..].chunks_exact(4)) {
            *s = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        }
        Some(Setup { stick: *stick.get(b[1] as usize)?, feel: Feel::from_index(b[2]), autofire: b[3] != 0, slots })
    }
}

/// A list as it is on the screen, to redraw only what changes.
struct Shown {
    title: String,
    labels: Vec<String>,
    list: ListState,
    note: String,
    status: String,
}

/// The PDDB as a place for `vault`, with the pages that may still be used.
struct Kept<'a>(&'a Store, &'a Cell<usize>);

impl Shelf for Kept<'_> {
    fn read(&self, key: &str) -> Option<Vec<u8>> { self.0.read_bytes(key).ok().flatten() }

    fn write(&self, key: &str, data: &[u8]) -> bool {
        // Tiny ones share a page, and there is always one.
        let pages = if data.len() < 256 { 0 } else { room::pages(data.len()) };
        if pages > self.1.get() {
            log::warn!("no room for {}: {} pages of {}", key, pages, self.1.get());
            return false;
        }
        let done = self.0.write_bytes(key, data);
        if let Err(e) = &done {
            log::error!("couldn't write {}: {:?}", key, e);
            self.0.delete(key).ok(); // not half of it
        }
        self.1.set(self.1.get().saturating_sub(pages));
        done.is_ok()
    }

    fn delete(&self, key: &str) { self.0.delete(key).ok(); }
}

pub struct App {
    screen: Screen,
    games: Store,
    roms: Store,
    importer: Importer,
    clock: ticktimer_server::Ticktimer,
    mode: Mode,
    overlay: Overlay,
    list: ListState,
    /// The selection in the overlay.
    over: ListState,
    visible_rows: usize,
    /// Pages of storage left for this app, as last counted.
    left: Cell<usize>,
    count: Option<fn() -> Option<usize>>,
    /// The list on the screen, if that is what's on it.
    on_screen: Option<Shown>,
    game_list: Vec<String>,
    status: String,
    /// Heading and text of the notice screen.
    notice: (String, String),
    /// Imported program that the next `d` deletes.
    deleting: Option<usize>,
    /// What the running machine was started with.
    running: Item,
    /// The file on a disk that is running.
    file: Option<Entry>,
    has_roms: bool,
    /// What `Continue` goes on with.
    last: Option<Item>,
    /// Best score as stored, for a program that has one.
    best: Option<Vec<u8>>,
    machine: Option<Box<Machine>>,
    setup: Setup,
    /// What the arrow keys are now.
    stick: Stick,
    warp: bool,
    /// Seconds played before the machine's own count.
    played: u32,
    /// Greys as the user wants them, or None for what suits the program.
    style: Option<Style>,
    tall: bool,
    /// The menu shows the games by others.
    games_open: bool,
    /// Page of the credits.
    page: usize,
    calm: Calm,
    /// The setting: programs may flash as they like.
    flashes: bool,
    /// The last picture would have flashed. The one before it, in color, if somebody asks for those.
    held: bool,
    before: (Vec<u8>, (usize, usize)),
    /// False if there wasn't memory for disk images.
    roomy: bool,
    painter: Painter,
    /// Frames to run at once, while a game unpacks itself.
    hurry: u32,
    /// C64 time that is due, and whether the machine is held.
    pace: Pace,
    /// When the last picture was shown, and how long painting it took.
    shown: u64,
    painting: u64,
    /// A picture is painted but not shown yet.
    pending: bool,
    foreground: bool,
    /// The ending is on the screen.
    over_shown: bool,
    /// The trouble that BASIC had, as it is on the screen.
    told: Option<(Trouble, Option<u16>)>,
    /// Where the sound goes, how loud, and whom to tell when it starts or stops.
    speaker: Speaker,
    loud: Loud,
    playing: bool,
    /// Show what the chips do under the picture; what is there now, and since when.
    below: bool,
    glance: Option<Glance>,
    /// The picture on the screen has the border in it.
    wide: bool,
    glanced: u64,
    tell: Option<Box<dyn Fn(bool)>>,
    /// Looking inside: held, or while it runs. What is drawn, when, and under it.
    look: Option<Look>,
    sheet: Option<Sheet>,
    looked: u64,
    under: Vec<String>,
    hit: Option<Hit>,
    /// What was, if there is memory for it. How it is being wound: which way, until
    /// when, since when, and which arrow did it.
    past: Option<Past>,
    roll: isize,
    roll_until: u64,
    rolled: u64,
    arrow: isize,
    /// The picture on the screen isn't the one of this moment yet.
    stale: bool,
    /// The small pictures of the saved moments, while they are shown.
    small: Vec<Option<Vec<u8>>>,
    /// What is being drawn, and what to do with it, under the program's name.
    easel: Option<Box<Easel>>,
    /// The tune screen, and the stored program that its tune is.
    maker: Option<Box<Maker>>,
    tune_key: Option<String>,
    /// What to do next with a program to learn from.
    guide: Option<Guide>,
    tip: String,
    /// The moment that the next `d` deletes.
    dropping: Option<usize>,
    /// Somebody wants the picture in colour. The page always does.
    colours: Cell<bool>,
}

/// (basic, kernal, chargen) as read from the PDDB.
type RomBytes = (Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>);

impl App {
    pub fn new(screen: Screen, games: Store, roms: Store, importer: Importer) -> Self {
        let mut app = Self {
            screen,
            games,
            roms,
            importer,
            clock: ticktimer_server::Ticktimer::new().unwrap(),
            mode: Mode::Menu,
            overlay: Overlay::None,
            list: ListState::default(),
            over: ListState::default(),
            visible_rows: 6,
            left: Cell::new(usize::MAX),
            count: None,
            on_screen: None,
            game_list: Vec::new(),
            status: String::new(),
            notice: Default::default(),
            deleting: None,
            running: Item::Prompt,
            file: None,
            has_roms: false,
            last: None,
            best: None,
            machine: None,
            setup: Setup::new(Feel::Hold),
            stick: Stick::Keys,
            warp: false,
            played: 0,
            style: None,
            tall: false,
            games_open: false,
            page: 0,
            calm: Calm::new(),
            flashes: false,
            held: false,
            before: Default::default(),
            roomy: true,
            painter: pages::painter(),
            hurry: 0,
            pace: Pace::default(),
            shown: 0,
            painting: 0,
            pending: false,
            foreground: true,
            over_shown: false,
            told: None,
            speaker: Speaker::default(),
            loud: Loud::Normal,
            playing: false,
            below: true,
            glance: None,
            wide: false,
            glanced: 0,
            tell: None,
            look: None,
            sheet: None,
            looked: 0,
            under: Vec::new(),
            hit: None,
            past: None,
            roll: 0,
            roll_until: 0,
            rolled: 0,
            arrow: 0,
            stale: false,
            small: Vec::new(),
            easel: None,
            maker: None,
            tune_key: None,
            guide: None,
            tip: String::new(),
            dropping: None,
            colours: Cell::new(cfg!(target_arch = "wasm32")),
        };
        // Before 0.2 there was nothing about sound in it.
        if let Some([style, tall, loud @ ..]) = vault::load(&app.kept(), "_look").as_deref() {
            (app.style, app.tall) = (LOOKS.get(*style as usize).copied().flatten(), *tall != 0);
            app.loud = loud.first().map_or(Loud::Normal, |&l| Loud::from_index(l));
            app.below = loud.get(1).is_none_or(|&b| b != 0);
        }
        app.clear_half_import();
        app.reload();
        app
    }

    /// How to count the pages of storage that this app may still use.
    #[allow(dead_code)]
    pub fn count_with(&mut self, count: fn() -> Option<usize>) {
        self.count = Some(count);
        self.count_room();
    }

    fn count_room(&self) {
        if let Some(n) = self.count.and_then(|count| count()) {
            self.left.set(n);
        }
    }

    fn kept(&self) -> Kept<'_> { Kept(&self.games, &self.left) }

    /// Say that memory is short, so disk images are refused instead of failing.
    #[allow(dead_code)]
    pub fn short_of_memory(&mut self) { self.roomy = false; }

    /// The sound, for the thread that has the loudspeaker.
    #[allow(dead_code)]
    pub fn speaker(&self) -> Speaker { self.speaker.clone() }

    /// Whom to tell that there is something to play, or that it will soon be quiet.
    #[allow(dead_code)]
    pub fn sound_with(&mut self, tell: impl Fn(bool) + 'static) { self.tell = Some(Box::new(tell)); }

    /// Sound only while the program runs, at its own speed.
    fn hear(&mut self) {
        let on = self.wants_frames() && self.overlay != Overlay::Rewind && !self.warp && self.hurry == 0 && self.loud != Loud::Off;
        {
            let mut s = self.speaker.synth();
            s.loud = self.loud;
            s.play(on);
        }
        if core::mem::replace(&mut self.playing, on) != on {
            self.tell.iter().for_each(|t| t(on));
        }
    }

    /// What the chip was told in the last frame goes to the loudspeaker.
    fn pass_on(m: &mut Machine, speaker: &Speaker) {
        if let Some(l) = &mut m.bus.sid.log {
            speaker.synth().frame(l);
        }
    }

    pub fn screen(&self) -> &Screen { &self.screen }

    /// Frames are pumped only while the machine runs in the foreground.
    pub fn wants_frames(&self) -> bool {
        let runs = matches!(self.overlay, Overlay::None | Overlay::Tune) && !self.pace.held();
        let winds = self.overlay == Overlay::Rewind && (self.roll_until > 0 || self.stale);
        self.mode == Mode::Running && self.foreground && (runs || winds)
    }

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
        self.last = vault::load(&self.kept(), "_last").and_then(|b| self.item_of(&b));
        let n = self.menu_len();
        self.list.clamp(n, self.visible_rows);
        if self.mode == Mode::Menu {
            self.draw(true);
        }
    }

    pub fn on_foreground(&mut self) {
        self.foreground = true;
        self.screen.refresh_size();
        self.go_on();
        self.hear();
        self.draw(true);
    }

    /// Stop everything that ticks (the shell stops the pump) and keep what is running.
    pub fn on_background(&mut self) {
        let was = core::mem::replace(&mut self.foreground, false);
        self.hear();
        if was {
            self.autosave();
        }
    }

    // ---- from outside ------------------------------------------------------------
    // For a page or a program that shows the machine beside its screen. None of
    // these waits, and none can fail in a way that stops the app.

    /// Everything built in.
    #[allow(dead_code)]
    pub fn shelf(&self) -> Vec<programs::Item> { programs::shelf() }

    /// Run a built-in program at once, whatever is on the screen.
    #[allow(dead_code)]
    pub fn start(&mut self, id: &str) -> bool {
        let item = match programs::find(id) {
            Some(i) => Item::Builtin(i),
            None if id == programs::BASIC.id => Item::Prompt,
            None if id == programs::LEARN.id => Item::Learn,
            None => return false,
        };
        if self.mode == Mode::Importing {
            self.importer.disarm();
        }
        if self.mode == Mode::Running {
            self.stop_running();
        }
        (self.mode, self.overlay, self.games_open) = (Mode::Menu, Overlay::None, false);
        self.start_running(item);
        if item == Item::Learn {
            self.begin_lesson(0);
        }
        self.draw(true);
        self.mode == Mode::Running
    }

    /// The next sound, 8000 samples a second. False when there won't be any.
    #[allow(dead_code)]
    pub fn render(&mut self, out: &mut [i16]) -> bool { self.speaker.synth().render(out) }

    /// The last whole picture in the C64's sixteen colours, a byte a pixel, and
    /// its size: 336 by 224, or 384 by 272 once a program has opened the border.
    /// While a program flashes too fast it stays as it is, like the screen.
    #[allow(dead_code)]
    pub fn picture(&self, out: &mut Vec<u8>) -> (u16, u16) {
        out.clear();
        self.colours.set(true);
        let Some(m) = self.machine.as_ref().filter(|_| self.mode == Mode::Running) else { return (0, 0) };
        let (w, h) = if self.held && !self.before.0.is_empty() {
            out.extend_from_slice(&self.before.0);
            self.before.1
        } else {
            m.in_colour(out)
        };
        (w as u16, h as u16)
    }

    /// What is inside the machine now, as JSON.
    #[allow(dead_code)]
    pub fn peek(&self) -> String {
        match self.machine.as_ref().filter(|_| self.mode == Mode::Running) {
            Some(m) => {
                let mut r = inside::report(m, self.name(self.running).unwrap_or_default(), self.pace.held() || !matches!(self.overlay, Overlay::None | Overlay::Tune));
                // How far a long walk has come, and whether it is hurried.
                if let Item::Builtin(i) = self.running {
                    if let Some((at, _)) = BUILTINS[i].walk() {
                        r.pop();
                        r += &format!(",\"walk\":{},\"hurry\":{}}}", m.peek(at), self.pace.times != 0);
                    }
                }
                r
            }
            None => "{}".into(),
        }
    }

    /// "look" opens the insides, held, "draw" the drawing screen, and "tune" the notes of a tune. "pause", "go", "back" (a tenth of a second,
    /// or one step that was taken by hand), and while it is held "step" (an instruction) and "frame".
    #[allow(dead_code)]
    pub fn poke(&mut self, what: &str) -> bool {
        if self.mode != Mode::Running {
            return false;
        }
        let Some(m) = self.machine.as_mut() else { return false };
        match what {
            "pause" => {
                self.pace.hold();
                if self.look.is_some() {
                    self.draw_look(false);
                }
            }
            "look" => self.open_look(),
            "draw" => {
                self.go_on();
                self.open_easel();
            }
            "back" => {
                self.pace.hold();
                if let (Some(p), 0) = (&mut self.past, m.frames % past::EVERY) {
                    p.keep(m);
                }
                if !self.wind(-1) {
                    return false;
                }
                if self.look.is_some() {
                    self.draw_look(false);
                } else if self.overlay == Overlay::None && self.paint() {
                    self.screen.flush();
                }
            }
            "tune" => {
                if !self.has_tune() {
                    return false;
                }
                self.open_maker();
            }
            "go" if self.overlay == Overlay::Tune => self.pace.go(self.clock.elapsed_ms()),
            "go" => {
                self.pace.go(self.clock.elapsed_ms());
                self.go_on();
                self.draw(true);
            }
            "step" | "frame" => {
                self.pace.hold();
                if let Some(p) = &mut self.past {
                    p.keep(m);
                }
                if what == "step" { m.step() } else { m.run_frame(true); }
                if let Some(p) = &mut self.past {
                    p.keep(m);
                }
                Self::pass_on(m, &self.speaker);
                let now = self.clock.elapsed_ms();
                let calm = self.may_show(now);
                if self.look.is_some() {
                    self.draw_look(false);
                } else if self.overlay == Overlay::None && calm && self.paint() {
                    self.screen.flush();
                }
            }
            _ => return false,
        }
        self.hear();
        true
    }

    // ---- menu ------------------------------------------------------------------

    fn menu(&self) -> Vec<Item> {
        let mut v = Vec::new();
        if self.games_open {
            v.extend(GAMES.iter().map(|&i| Item::Builtin(i)));
            v.extend([Item::Credits, Item::Back]);
            return v;
        }
        v.extend(self.last.map(|_| Item::Continue));
        v.extend(MENU.iter().map(|&i| Item::Builtin(i)));
        let at = v.len() - MENU.len() + OWN_GAMES;
        v.splice(at..at, [Item::Games, Item::Learn, Item::Prompt]);
        v.extend((0..self.game_list.len()).map(Item::Imported));
        v.push(Item::Import);
        v
    }

    fn menu_len(&self) -> usize { self.menu().len() }

    fn item(&self, i: usize) -> Item { self.menu().get(i).copied().unwrap_or(Item::Import) }

    /// The name of a program, or None for lines that aren't one.
    fn name(&self, item: Item) -> Option<&str> {
        match item {
            Item::Builtin(i) => BUILTINS.get(i).map(|b| b.name),
            Item::Imported(i) => self.game_list.get(i).map(|s| s.as_str()),
            Item::Prompt => Some("BASIC"),
            Item::Learn => Some("Learn BASIC"),
            _ => None,
        }
    }

    fn menu_labels(&self) -> Vec<String> {
        self.menu()
            .into_iter()
            .map(|i| match i {
                Item::Import => "Import a program, disk or ROM".into(),
                Item::Games => "Games by others".into(),
                Item::Credits => "Who made these, and the licenses".into(),
                Item::Back => "Back to the programs".into(),
                Item::Continue => format!("Go on with {}", self.last.and_then(|l| self.name(l)).unwrap_or("the last one")),
                i => self.name(i).unwrap_or_default().to_string(),
            })
            .collect()
    }

    /// A few words on the selected line.
    fn menu_note(&self) -> String {
        match self.item(self.list.selected) {
            Item::Builtin(i) => match BUILTINS[i].by {
                Some(by) => format!("By {}. {}", by.author, BUILTINS[i].about),
                None => format!("{} {}.", BUILTINS[i].about, BUILTINS[i].keys),
            },
            Item::Games => {
                let names: Vec<&str> = GAMES.iter().map(|&i| BUILTINS[i].name).collect();
                format!("New games for the C64 that their makers give away: {}.", names.join(", "))
            }
            Item::Credits => "Six games, six makers. Thank you.".into(),
            Item::Back => String::new(),
            Item::Imported(i) if self.deleting == Some(i) => {
                format!("Press d again to delete {} and its saved games. Any other key keeps it.", self.game_list[i])
            }
            Item::Imported(_) => "You made this, or imported it. d deletes it.".into(),
            Item::Import => format!("Send a .prg, .t64 or .d64 file from a computer on the same network (port {}).", import::PORT),
            Item::Prompt if self.has_roms => "The C64 as it starts, with your BASIC and KERNAL.".into(),
            Item::Prompt => "Type a program and run it. This BASIC was written for this app, and there are six short programs on its disk.".into(),
            Item::Learn => "Never seen a C64? Start here. Thirty short programs, and each says what to change in it. The first takes a minute.".into(),
            Item::Continue => "From where it was when you left it.".into(),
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
        let m = Box::new(Machine::with_roms(&RomSet {
            basic: b.as_deref(),
            kernal: k.as_deref(),
            chargen: c.as_deref(),
        }));
        m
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

    // ---- what is stored ----------------------------------------------------------

    /// How a program is called in storage. The kind keeps an imported "Snake" apart.
    fn tag(&self, item: Item) -> String {
        match item {
            Item::Builtin(_) => format!("b.{}", self.name(item).unwrap_or_default()),
            Item::Imported(_) => format!("i.{}", self.name(item).unwrap_or_default()),
            Item::Learn => "l.".into(),
            _ => "p.".into(),
        }
    }

    fn item_of(&self, tag: &[u8]) -> Option<Item> {
        let name = tag.get(2..)?;
        match tag[0] {
            b'b' => BUILTINS.iter().position(|b| b.name.as_bytes() == name).map(Item::Builtin),
            b'i' => self.game_list.iter().position(|g| g.as_bytes() == name).map(Item::Imported),
            b'p' => Some(Item::Prompt),
            b'l' => Some(Item::Learn),
            _ => None,
        }
    }

    fn save_setup(&self) {
        vault::save(&self.kept(), &format!("_setup.{}", self.tag(self.running)), &self.setup.to_bytes());
    }

    fn save_look(&self) {
        let style = LOOKS.iter().position(|&s| s == self.style).unwrap_or(0);
        vault::save(&self.kept(), "_look", &[style as u8, self.tall as u8, self.loud as u8, self.below as u8, self.flashes as u8]);
    }

    /// Who made the running program, if it is a game by somebody else.
    fn by(&self) -> Option<&'static By> {
        if let Item::Builtin(i) = self.running { BUILTINS[i].by } else { None }
    }

    /// The greys that suit the running program.
    fn own_style(&self) -> Style { if let Item::Builtin(i) = self.running { BUILTINS[i].style() } else { Style::Lines } }

    fn style_now(&self) -> Style { self.style.unwrap_or(self.own_style()) }

    fn seconds(&self) -> u32 { self.played + self.machine.as_ref().map_or(0, |m| (m.frames / 50) as u32) }

    /// Keep the machine as it is: slot 0 to 3, or the one that goes on by itself.
    fn save_state(&mut self, slot: Option<usize>) -> bool {
        self.count_room();
        let seconds = self.seconds();
        let Some(m) = self.machine.as_mut() else { return false };
        let mut data = seconds.to_le_bytes().to_vec();
        data.extend(m.save_state());
        let tag = self.tag(self.running);
        let shelf = self.kept();
        match slot {
            Some(n) => {
                let done = vault::save(&shelf, &format!("_state{n}.{tag}"), &data);
                if done {
                    self.setup.slots[n] = seconds + 1;
                    self.save_setup();
                }
                done
            }
            None => vault::save(&shelf, "_auto", &data) && vault::save(&shelf, "_last", tag.as_bytes()),
        }
    }

    fn load_state(&mut self, slot: Option<usize>) -> Result<(), String> {
        let key = slot.map_or("_auto".to_string(), |n| format!("_state{n}.{}", self.tag(self.running)));
        let gone = || "The saved game couldn't be read.".to_string();
        let data = vault::load(&self.kept(), &key).ok_or_else(gone)?;
        let (seconds, state) = data.split_at_checked(4).ok_or_else(gone)?;
        let m = self.machine.as_mut().ok_or_else(gone)?;
        m.load_state(state)?;
        m.frames = 0;
        if let Some(p) = &mut self.past {
            p.clear();
        }
        self.played = u32::from_le_bytes([seconds[0], seconds[1], seconds[2], seconds[3]]);
        // The place may be from before the best score was reached.
        self.restore_best();
        Ok(())
    }

    /// Before leaving: so that it can go on later, even after the power goes.
    fn autosave(&mut self) {
        if self.mode != Mode::Running || self.ending().is_some() {
            return;
        }
        if self.save_state(None) {
            self.last = Some(self.running);
        } else {
            self.status = format!("Your place wasn't kept. {NO_ROOM}");
        }
    }

    fn best_key(b: &Builtin) -> String { format!("_best.{}", b.name) }

    /// The stored best score; the second place is for one that was interrupted.
    fn load_best(&self, b: &Builtin) -> Option<Vec<u8>> {
        let best = b.best?;
        let key = Self::best_key(b);
        let read = |k: &str| self.games.read_bytes(k).ok().flatten().filter(|v| best.valid(v));
        Some(read(&key).or_else(|| read(&format!("{key}~"))).unwrap_or(vec![0; best.len]))
    }

    /// Store a better score as soon as the program has written it.
    fn keep_best(&mut self) {
        let (Some(old), Some(m), Item::Builtin(i)) = (&self.best, self.machine.as_ref(), self.running) else { return };
        let Some(at) = BUILTINS[i].best else { return };
        if (0..at.len).all(|n| m.peek(at.at + n as u16) == old[n]) {
            return;
        }
        let now: Vec<u8> = (0..at.len).map(|n| m.peek(at.at + n as u16)).collect();
        if at.valid(&now) {
            let key = Self::best_key(&BUILTINS[i]);
            let (shelf, spare) = (self.kept(), format!("{key}~"));
            if shelf.write(&spare, &now) && shelf.write(&key, &now) {
                shelf.delete(&spare);
            }
            self.best = Some(now);
        }
    }

    /// Changes a program made to its disk are kept beside the image.
    fn keep_disk(&mut self) {
        let Some(d) = self.machine.as_mut().and_then(|m| m.disk.as_mut()) else { return };
        if d.take_dirty() {
            let changes = d.changes();
            if !vault::save(&self.kept(), &format!("_disk.{}", self.tag(self.running)), &changes) {
                self.status = format!("What was saved to the disk isn't kept. {NO_ROOM}");
            }
        }
    }

    // ---- starting ----------------------------------------------------------------

    fn fail(&mut self, heading: String, text: String) {
        self.notice = (heading, text);
        self.mode = Mode::Notice;
        self.overlay = Overlay::None;
        self.machine = None;
    }

    /// Enter on a menu line.
    fn start_running(&mut self, item: Item) {
        self.status.clear();
        let on = item == Item::Continue;
        let Some(item) = (if on { self.last } else { Some(item) }) else { return };
        self.machine = None;
        self.file = None;
        self.close_look();
        self.tip.clear();
        match &mut self.past {
            Some(p) => p.clear(),
            None if self.roomy => self.past = Past::new(),
            None => {}
        }
        self.running = item;
        self.tune_key = None;
        self.guide = None;
        self.warp = false;
        self.hurry = 0;
        self.played = 0;
        let name = self.name(item).unwrap_or_default().to_string();
        let own = if let Item::Builtin(i) = item { BUILTINS[i].feel } else { Feel::Hold };
        let stored = vault::load(&self.kept(), &format!("_setup.{}", self.tag(item)));
        self.setup = stored.and_then(|b| Setup::from_bytes(&b)).unwrap_or(Setup::new(own));
        let mut machine = self.new_machine(matches!(item, Item::Builtin(_) | Item::Learn));
        let data = match item {
            Item::Builtin(i) => BUILTINS[i].file().into_owned(),
            Item::Imported(_) => match self.games.read_bytes(&name) {
                Ok(Some(d)) => d,
                _ => {
                    self.fail(format!("Can't open {name}"), "It couldn't be read from storage. Import it again.".into());
                    return;
                }
            },
            _ => Vec::new(),
        };
        if let (Item::Builtin(i), true) = (item, self.roomy) {
            machine.disk = BUILTINS[i].disk(&data);
            if let (Some(d), Some(c)) = (&mut machine.disk, vault::load(&self.kept(), &format!("_disk.{}", self.tag(item)))) {
                d.apply(&c);
            }
        }
        if matches!(item, Item::Prompt | Item::Learn) && self.roomy {
            let mut d = if item == Item::Learn { lessons::disk() } else { samples::disk() };
            if let Some(c) = vault::load(&self.kept(), &format!("_disk.{}", self.tag(item))) {
                d.apply(&c);
            }
            machine.disk = Some(d);
        }
        let mut data = Some(data);
        if matches!(item, Item::Imported(_)) && data.as_ref().is_some_and(|d| file_kind(d) == FileKind::Disk) {
            if !self.roomy {
                self.fail(format!("Can't open {name}"), "There isn't enough memory for a disk image right now. Close other apps and try again.".into());
                return;
            }
            match Disk::open(data.take().unwrap_or_default()) {
                Ok(mut d) => {
                    if let Some(c) = vault::load(&self.kept(), &format!("_disk.{}", self.tag(item))) {
                        d.apply(&c);
                    }
                    machine.disk = Some(d);
                }
                Err(e) => {
                    self.fail(format!("Can't open {name}"), e.text());
                    return;
                }
            }
        }
        self.machine = Some(machine);
        if on {
            match self.load_state(None) {
                Ok(()) => {
                    if item == Item::Learn {
                        self.guide = self.machine.as_ref().and_then(|m| Guide::of(m));
                    }
                    self.begin();
                }
                Err(e) => self.fail(format!("Can't go on with {name}"), e),
            }
            return;
        }
        match data {
            _ if item == Item::Learn => {
                self.over = ListState::default();
                self.overlay = Overlay::Files;
            }
            None => self.open_files(),
            Some(d) => self.launch(&name, &d),
        }
        if matches!(item, Item::Builtin(i) if Some(i) == programs::find("tune")) {
            self.open_maker();
        }
    }

    /// The programs on the disk in the drive.
    fn files(&self) -> Vec<Entry> {
        let disk = self.machine.as_ref().and_then(|m| m.disk.as_ref());
        disk.map_or(Vec::new(), |d| d.entries().into_iter().filter(|e| e.is_program()).collect())
    }

    /// Pick from the disk, unless there is only one thing on it.
    fn open_files(&mut self) {
        let files = self.files();
        match files.as_slice() {
            [] if !self.has_roms => self.fail("Nothing to run".into(), DiskError::Empty.text()),
            [one] if self.mode == Mode::Menu && !self.has_roms => self.run_file(one.clone()),
            _ => {
                self.over = ListState::default();
                self.overlay = Overlay::Files;
            }
        }
    }

    fn run_file(&mut self, e: Entry) {
        let Some(d) = self.machine.as_ref().and_then(|m| m.disk.as_ref()) else { return };
        let read = d.read(&e);
        let name = e.label();
        self.file = Some(e);
        match read {
            Ok(data) => self.launch(&name, &data),
            Err(e) => self.fail(format!("Can't load {name}"), e.text()),
        }
    }

    /// Put a program to learn from into the machine, and show it.
    fn begin_lesson(&mut self, n: usize) {
        let (Some(mut g), Some(m)) = (Guide::new(n), self.machine.as_mut()) else { return };
        m.boot();
        m.frames = 0;
        self.played = 0;
        self.hurry = 0;
        self.tip.clear();
        g.begin(m);
        self.guide = Some(g);
        self.begin();
    }

    /// Start a program in the machine that is ready for it. No program: just boot.
    fn launch(&mut self, name: &str, data: &[u8]) {
        self.played = 0;
        let Some(machine) = self.machine.as_mut() else { return };
        if data.is_empty() {
            machine.boot();
            self.status = "Type a line and press Enter.".into();
        } else {
            match machine.launch_prg(data) {
                Ok(l) => {
                    self.status = match (&l.how, l.booted, machine.mode) {
                        (_, false, RomMode::Real) => "The READY prompt didn't appear. Started anyway.".into(),
                        (Start::Jump(a), _, _) => format!("Started at ${a:04X}."),
                        (Start::Run, _, _) => "Started with RUN.".into(),
                    };
                }
                Err(LaunchError::Prg(e)) => return self.fail(format!("Can't run {name}"), e.text()),
            }
        }
        machine.frames = 0;
        self.hurry = self.by().map_or(0, |b| b.unpacks);
        self.begin();
    }

    /// Give the machine its settings and let it run.
    fn begin(&mut self) {
        self.best = None;
        let mut port = None;
        if let Item::Builtin(i) = self.running {
            port = BUILTINS[i].port;
            self.best = self.load_best(&BUILTINS[i]);
        }
        let Some(m) = self.machine.as_mut() else { return };
        if let (Item::Builtin(i), Some(b)) = (self.running, &self.best) {
            let at = BUILTINS[i].best.map_or(0, |b| b.at as usize);
            m.bus.ram[at..at + b.len()].copy_from_slice(b);
        }
        self.stick = self.setup.stick.unwrap_or(Stick::of(port));
        m.bus.sid.log = Some(Vec::new());
        self.speaker.synth().begin(&m.bus.sid.regs);
        self.over_shown = false;
        self.pace.times = 0;
        self.mode = Mode::Running;
        self.apply();
        self.pace.go(self.clock.elapsed_ms());
        self.go_on();
        self.hear();
    }

    /// Settings that the machine has to know.
    fn apply(&mut self) {
        let style = self.style_now();
        let crisp = match self.running {
            Item::Builtin(i) => BUILTINS[i].by.is_none(),
            item => matches!(item, Item::Prompt | Item::Learn),
        };
        let dark = match self.running {
            Item::Builtin(i) => BUILTINS[i].dark(),
            _ => 0,
        };
        let fire = self.by().map_or(FIRE, |b| b.fire);
        let Some(m) = self.machine.as_mut() else { return };
        m.port = self.stick.port();
        m.joystick.feel = self.setup.feel;
        m.joystick.fire = fire;
        m.joystick.autofire = self.setup.autofire && m.port.is_some();
        m.bus.vic.set_style(style);
        m.bus.vic.set_crisp(crisp);
        m.bus.vic.set_dark(dark);
        if self.colours.get() {
            m.bus.vic.keep_colours();
        }
        m.bus.sid.watched = self.colours.get() || self.below || self.look.is_some();
    }

    /// The clock starts again from now. A machine that is held stays held.
    fn go_on(&mut self) {
        self.overlay = if self.mode == Mode::Running { Overlay::None } else { self.overlay };
        self.pace.rewind(self.clock.elapsed_ms());
    }

    fn delete(&mut self, i: usize) {
        if self.deleting != Some(i) {
            self.deleting = Some(i);
            return;
        }
        let name = self.game_list[i].clone();
        let tag = self.tag(Item::Imported(i));
        let done = self.games.delete(&name);
        if done.is_ok() {
            let shelf = self.kept();
            for k in ["_setup", "_disk"].into_iter().map(String::from).chain((0..SLOTS).flat_map(|n| [format!("_state{n}"), format!("_pic{n}")])) {
                vault::delete(&shelf, &format!("{k}.{tag}"));
            }
        }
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
            k if k.is_back() && self.games_open => self.open_games(false),
            k if k.is_back() => return Action::Leave,
            Key::Enter if item == Item::Games || item == Item::Back => self.open_games(item == Item::Games),
            Key::Enter if item == Item::Credits => {
                self.page = 0;
                self.mode = Mode::Credits;
            }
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

    /// Between the programs and the games by others.
    fn open_games(&mut self, open: bool) {
        self.status.clear();
        self.games_open = open;
        self.list = ListState::default();
        if !open {
            self.list.selected = self.menu().iter().position(|&i| i == Item::Games).unwrap_or(0);
            self.list.clamp(self.menu_len(), self.visible_rows);
        }
    }

    // ---- running ---------------------------------------------------------------

    fn stop_running(&mut self) {
        self.status.clear();
        self.keep_tune();
        self.maker = None;
        self.keep_disk();
        self.autosave();
        self.mode = Mode::Menu;
        self.overlay = Overlay::None;
        self.close_look();
        self.machine = None; // frees the ~100 KB of machine state, and the disk
        self.games_open = self.by().is_some();
        self.list.selected = self.menu().iter().position(|&i| i == self.running).unwrap_or(0);
        self.list.clamp(self.menu_len(), self.visible_rows);
    }

    /// Is somebody still on a long walk?
    fn walking(&self) -> bool {
        let Item::Builtin(i) = self.running else { return false };
        let Some((at, over)) = BUILTINS[i].walk() else { return false };
        self.machine.as_ref().is_some_and(|m| m.peek(at) < over)
    }

    fn key_running(&mut self, key: Key) {
        if matches!(key, Key::Char('f' | 'F')) && self.walking() {
            self.pace.times = if self.pace.times == 0 { HURRY } else { 0 };
            self.draw_stick();
            self.screen.flush();
            return;
        }
        let arrows = self.by().and_then(|b| b.arrows).unwrap_or(['\u{2191}', '\u{2193}', '\u{2190}', '\u{2192}']);
        let Some(m) = self.machine.as_mut() else { return };
        // Backspace is the C64's DEL key here, so only F4 leaves this screen.
        // A line is typed with Space and arrows, whatever the program before it read.
        let stick = self.stick != Stick::Keys && !m.at_editor();
        let arrow = |c: char, d: u8| if stick { Err(d) } else { Ok(c) };
        let what = match key {
            Key::F(4) if self.look.is_some() => {
                m.release_all();
                self.pace.hold();
                self.draw_look(true);
                return;
            }
            Key::F(4) => {
                m.release_all();
                self.over = ListState::default();
                self.overlay = Overlay::Pause;
                return;
            }
            Key::F(3) => {
                m.release_all();
                self.stick = self.stick.next();
                self.setup.stick = Some(self.stick);
                self.apply();
                self.save_setup();
                self.draw_stick();
                self.screen.flush();
                self.go_on();
                return;
            }
            Key::F(1) if m.command("LIST") => return,
            Key::F(2) if m.command("RUN") => return,
            Key::F(n) => {
                m.press_function(n * 2 - 1); // F1 is F1, F2 is F3
                return;
            }
            Key::Enter => Ok('\r'),
            Key::Backspace => Ok('\u{8}'),
            Key::Up => arrow(arrows[0], joy::UP),
            Key::Down => arrow(arrows[1], joy::DOWN),
            Key::Left => arrow(arrows[2], joy::LEFT),
            Key::Right => arrow(arrows[3], joy::RIGHT),
            Key::Char(' ') => arrow(' ', joy::FIRE),
            Key::Char(c) => Ok(c),
        };
        match what {
            Ok(c) => {
                m.press_char(c);
            }
            Err(d) => m.push_stick(d),
        }
    }

    /// Run as much C64 time as has passed, and show the last picture of it.
    pub fn on_frame(&mut self) {
        let from = self.clock.elapsed_ms();
        if self.overlay == Overlay::Rewind {
            self.roll_on(from);
            return;
        }
        let mut now = from;
        while self.wants_frames() {
            self.round(now);
            // If more is due already, go on at once: the pump would wait first.
            now = self.clock.elapsed_ms();
            if now - from >= MOST_WORK_MS / 2 || !self.pace.due(now, FRAME_US) {
                break;
            }
        }
    }

    fn round(&mut self, now: u64) {
        if self.pace.times != 0 && !self.walking() {
            self.pace.times = 0; // there: at its own speed again
            self.draw_stick();
        }
        self.pace.tick(now);
        self.show(now);
        if let (true, Some(m)) = (self.colours.get(), self.machine.as_mut()) {
            m.bus.vic.keep_colours();
            m.bus.sid.watched = true;
        }
        // Paint the next picture so that it is ready when it may be shown.
        let mut draw = !self.pending && now + self.painting >= self.shown + PICTURE_MS;
        let Some(m) = self.machine.as_mut() else { return };
        if self.hurry > 0 {
            self.pace.forgive();
            while self.hurry > 0 && self.clock.elapsed_ms() - now < MOST_WORK_MS {
                m.run_frame(false);
                Self::pass_on(m, &self.speaker);
                self.hurry -= 1;
            }
            self.hear();
            return;
        }
        if self.warp {
            self.pace.forgive();
            loop {
                let last = self.clock.elapsed_ms() - now >= MOST_WORK_MS / 2;
                m.run_frame(last);
                Self::pass_on(m, &self.speaker);
                if last {
                    break;
                }
            }
        } else {
            let frames = self.pace.frames(FRAME_US);
            if frames == 0 {
                return;
            }
            if let Some(l) = &self.look {
                // A page needs a new picture only when it is drawn itself.
                if l.page.is_sheet() {
                    draw = now >= self.looked + LOOK_MS;
                }
                m.trace(l.page == Page::Beam && draw);
            }
            // A walk in a hurry never catches up, and is still worth watching.
            let wait = if self.pace.times != 0 { HURRY_WAIT_MS } else { LONGEST_WAIT_MS };
            for i in 1..=frames {
                let late = self.clock.elapsed_ms() - now >= MOST_WORK_MS;
                // A picture that takes long to paint waits until the program has
                // caught up, but not for ever.
                draw &= !late || i == frames || now >= self.shown + wait;
                let draw = draw && (i == frames || late) && self.overlay != Overlay::Tune;
                let whole = match &mut self.past {
                    Some(p) => p.run_frame(m, draw),
                    None => m.run_frame(draw),
                };
                Self::pass_on(m, &self.speaker);
                if !whole {
                    self.hit = m.take_hit();
                    self.open_look();
                    return;
                }
                self.pace.done(FRAME_US);
                if late {
                    break;
                }
            }
        }
        if self.overlay == Overlay::Tune {
            if let (Some(k), Some(m)) = (&mut self.maker, &self.machine) {
                if k.look(m) && draw {
                    self.draw_maker(false);
                }
            }
            return;
        }
        // The first time a program is seen reading a joystick, be one.
        let guess = m.guessed_port();
        let keys = self.by().is_some_and(|b| b.arrows.is_some());
        let found = !keys && self.setup.stick.is_none() && self.stick == Stick::Keys && guess.is_some();
        self.keep_best();
        self.keep_disk();
        if self.look.is_some() {
            if draw || self.warp {
                self.look_on(now);
            }
            return;
        }
        if draw || self.warp {
            if found {
                self.stick = Stick::of(guess);
                self.apply();
                self.draw_stick();
            }
            let over = self.ending().is_some();
            if over && !self.over_shown {
                self.over_shown = true;
                self.draw_info(true);
            }
            let step = self.guide.as_mut().zip(self.machine.as_ref()).is_some_and(|(g, m)| g.look(m));
            let told = step || self.machine.as_ref().and_then(|m| m.trouble()) != self.told;
            if told && !over {
                self.draw_info(true);
            }
            if self.wide != self.is_wide() {
                self.draw_running(); // the program has opened the border
                return;
            }
            let start = self.clock.elapsed_ms();
            // A picture that would flash is left out.
            let calm = self.may_show(start);
            self.pending = calm && self.paint() || found || over || told;
            if now >= self.glanced + GLANCE_MS && !over {
                self.pending |= self.draw_glance();
                self.glanced = now;
            }
            let end = self.clock.elapsed_ms();
            self.painting = (end - start).min(PICTURE_MS);
            if !self.pending {
                self.shown = now; // nothing new: look again in a while
            }
            self.show(end);
        }
    }

    /// May the machine's picture be shown, or would that flash?
    fn may_show(&mut self, now: u64) -> bool {
        let Some(m) = &self.machine else { return false };
        // It looks at them even if it isn't asked, and so knows what was before.
        self.held = !self.calm.allow(m.shown(), now) && !self.flashes;
        if self.colours.get() && !self.held {
            self.before.0.clear();
            self.before.1 = m.in_colour(&mut self.before.0);
        }
        !self.held
    }

    /// Show what has been painted, if the last picture was long enough ago.
    fn show(&mut self, now: u64) {
        if self.pending && now >= self.shown + PICTURE_MS {
            self.screen.flush();
            self.shown = self.clock.elapsed_ms();
            self.pending = false;
        }
    }

    // ---- back in time ------------------------------------------------------------

    /// So many moments back or forth. False if there are none.
    fn wind(&mut self, moments: isize) -> bool {
        let (Some(p), Some(m)) = (&mut self.past, &mut self.machine) else { return false };
        if !p.wind(m, moments) {
            return false;
        }
        // The best score is never given back.
        self.restore_best();
        let Some(m) = &self.machine else { return false };
        self.speaker.synth().begin(&m.bus.sid.regs);
        self.told = m.trouble();
        true
    }

    fn restore_best(&mut self) {
        if let (Item::Builtin(i), Some(b), Some(m)) = (self.running, &self.best, &mut self.machine) {
            if let Some(best) = BUILTINS[i].best {
                m.bus.ram[best.at as usize..][..b.len()].copy_from_slice(b);
            }
        }
    }

    fn open_rewind(&mut self) {
        if let (Some(p), Some(m)) = (&mut self.past, &mut self.machine) {
            p.keep(m);
        }
        self.overlay = Overlay::Rewind;
        (self.roll_until, self.stale) = (0, false);
        self.roll(-1, ROLL_R_MS);
        self.draw_rewind(true);
    }

    /// Wind this way for a while.
    fn roll(&mut self, way: isize, ms: u64) {
        let now = self.clock.elapsed_ms();
        if self.roll_until == 0 || self.roll != way {
            self.rolled = now;
        }
        (self.roll, self.roll_until) = (way, now + ms);
    }

    /// While it winds, or the picture is late.
    fn roll_on(&mut self, now: u64) {
        if self.roll_until > 0 && self.roll != 0 {
            let n = (now.saturating_sub(self.rolled) / ROLL_EACH_MS).min(10);
            if n > 0 {
                self.rolled = now;
                let more = self.wind(self.roll * n as isize);
                self.stale |= more;
                if !more {
                    self.roll_until = 0;
                }
            }
        }
        if now >= self.roll_until {
            self.roll_until = 0;
        }
        if self.stale && now >= self.shown + PICTURE_MS {
            self.draw_rewind(false);
        }
    }

    fn key_rewind(&mut self, key: Key) {
        if let Key::Left | Key::Right = key {
            let way = if key == Key::Left { -1 } else { 1 };
            if self.roll_until > 0 && self.arrow == way {
                self.roll(way, ROLL_HELD_MS); // it is held
                return;
            }
            self.arrow = way;
            self.wind(way);
            self.roll(0, ROLL_HELD_MS);
            self.draw_rewind(false);
            return;
        }
        (self.arrow, self.roll_until) = (0, 0);
        match key {
            Key::Char('r') => self.roll(-1, ROLL_R_MS),
            Key::Up | Key::Down => {
                self.wind(if key == Key::Up { -5 } else { 5 } * past::SECOND);
                self.draw_rewind(false);
            }
            Key::Char('p' | 'i') => {
                self.overlay = Overlay::None;
                self.look.get_or_insert_with(Look::new);
                self.open_look();
            }
            Key::Enter | Key::Char(' ') => self.play_on(),
            k if k.is_back() => {
                self.wind(isize::MAX);
                self.play_on();
            }
            _ => {}
        }
    }

    fn play_on(&mut self) {
        self.stale = false;
        self.over_shown = false;
        self.close_look();
        self.pace.go(self.clock.elapsed_ms());
        self.go_on();
        self.draw_running();
    }

    fn draw_rewind(&mut self, full: bool) {
        if self.machine.is_none() {
            return;
        }
        let size = self.screen.size();
        let full = full || self.wide != self.is_wide();
        self.stale = !self.may_show(self.clock.elapsed_ms()) && !full;
        if full {
            self.wide = self.is_wide();
            self.on_screen = None;
            self.screen.clear();
            self.painter.wiped(true);
        }
        if !self.stale {
            self.paint();
        }
        let y = self.picture_height() + 8;
        let bold = self.screen.line_height(GlyphStyle::Bold);
        self.screen.fill(Point::new(0, y - 2), Point::new(size.x - 1, y + bold + 24), PixelColor::Light);
        let (text, here, all) = match &self.past {
            None => ("There isn't enough memory to go back".to_string(), 0, 0),
            Some(p) => {
                let (here, all) = p.times();
                let ago = all - here;
                let time = format!("{}.{} seconds ago", ago / 100, ago / 10 % 10);
                let text = match (ago, p.moments().0) {
                    (0, 0) => "Nothing to go back to yet".into(),
                    (0, _) => "Now".into(),
                    (_, 0) => format!("{time}, the oldest there is"),
                    (..10, _) => "A moment ago".into(),
                    _ => time,
                };
                (text, here, all)
            }
        };
        self.screen.text_in(Point::new(8, y), Point::new(size.x - 1, y + bold), GlyphStyle::Bold, &text);
        let (y, w) = (y + bold + 6, size.x - 16);
        self.screen.frame(Point::new(8, y), Point::new(7 + w, y + 12), 1);
        let at = 8 + if all == 0 { w - 8 } else { here as isize * (w - 8) / all as isize };
        self.screen.fill(Point::new(10, y + 5), Point::new(at + 2, y + 7), PixelColor::Dark);
        self.screen.fill(Point::new(at + 1, y - 2), Point::new(at + 6, y + 14), PixelColor::Dark);
        if full {
            let bottom = self.screen.footer("⏎ play from here · Backspace back to now");
            let text = "Hold ← and it runs backwards, hold → and it runs on. A tap goes a tenth of a second, ↑ and ↓ go five \
                        seconds. p looks inside at this moment.\n\nWhen you play on, what came after it is forgotten. The best \
                        score and what is on the disk stay as they are.";
            self.screen.para(y + 24, bottom, GlyphStyle::Small, text);
            self.flush_page();
        } else {
            self.screen.flush();
        }
        self.shown = self.clock.elapsed_ms();
    }

    // ---- drawing -------------------------------------------------------------------

    fn open_easel(&mut self) {
        let Some(m) = self.machine.as_mut() else { return };
        m.release_all();
        let ours = m.takes_drawings();
        let art = if ours { m.drawings() } else { m.sprites_now() };
        self.easel = Some(Box::new(Easel::new(art, m.rom_font(), !ours)));
        self.close_look();
        self.status.clear();
        self.overlay = Overlay::Draw;
        self.draw_easel(true);
    }

    fn key_easel(&mut self, key: Key) {
        let Some(press) = press(key) else { return };
        let Some(e) = &mut self.easel else { return };
        let example = key == Key::Char('x') && e.page == easel::Page::Sprites && !e.shapes_only;
        let page = (e.page, e.rows());
        if example || !e.press(press) {
            return self.close_easel(example);
        }
        let full = page != (e.page, e.rows());
        self.draw_easel(full);
    }

    /// Give the drawings to the program, and go on with it.
    fn close_easel(&mut self, example: bool) {
        let (Some(e), Some(m)) = (self.easel.take(), self.machine.as_mut()) else { return };
        if let Some(p) = self.past.as_mut().filter(|_| e.changed() || example) {
            p.keep(m); // Rewind undoes it
        }
        if e.shapes_only {
            let at = m.shapes();
            for i in e.changed_shapes() {
                if let Some(at) = at[i] {
                    m.put_shape(at, &e.art.sprites[i].bits);
                }
            }
        } else {
            let was = m.at_ready();
            let done = if e.changed() { m.put_drawings(&e.art) } else { Ok(()) };
            if done == Err(No::LineZero) || done == Err(No::Room) || example && (done.is_err() || !m.put_example(&e.art)) {
                // Nothing that was drawn gets lost: it stays open.
                self.status = match done {
                    Err(no) => no.text(),
                    _ if e.art.sprites.iter().all(|s| s.is_empty()) => "Draw a sprite first.",
                    _ => "You have a program already. The two POKE lines above are what it needs.",
                }
                .into();
                self.easel = Some(e);
                return self.draw_easel(true);
            }
            if example {
                m.command("RUN");
                self.tip = "The arrows move your sprite. ` stops the program, and LIST shows how it is done.".into();
            } else if e.changed() {
                self.tip = if was {
                    "Your drawings are in the program now: line 0 fetches them, and they lie from line 60000 on. RUN shows them.".into()
                } else {
                    "Your drawings are in the program, and it started again with them.".into()
                };
            }
        }
        self.pace.go(self.clock.elapsed_ms());
        self.go_on();
        self.draw_running();
    }

    fn draw_easel(&mut self, full: bool) {
        let Some(e) = &self.easel else { return };
        let mut sheet = Sheet::new();
        e.draw(&mut sheet);
        let (s, size, top) = (&self.screen, self.screen.size(), ROW + 6);
        if full {
            self.on_screen = None;
            s.clear();
            self.painter.wiped(true);
            let mut x = 6;
            for (page, name) in [(easel::Page::Sprites, "sprites"), (easel::Page::Letters, "letters"), (easel::Page::Screen, "screen")] {
                if !e.shapes_only || page == e.page {
                    s.text_in(Point::new(x + 4, 3), Point::new(x + 70, 3 + ROW), GlyphStyle::Small, name);
                    if page == e.page {
                        s.frame(Point::new(x, 2), Point::new(x + 52, 1 + ROW), 1);
                    }
                }
                x += 60;
            }
        }
        put(s, &mut self.painter, &sheet.bits, top, 1);
        let bold = s.line_height(GlyphStyle::Bold);
        let y = top + e.rows() as isize + 4;
        let line = |y, style, text: &str| {
            s.fill(Point::new(0, y), Point::new(size.x - 1, y + bold - 1), PixelColor::Light);
            s.text_in(Point::new(6, y), Point::new(size.x - 1, y + bold), style, text);
        };
        line(y, GlyphStyle::Bold, &e.title());
        // The words change with the sprite and its colours.
        let help = if self.status.is_empty() { e.help() } else { format!("{}\n\n{}", self.status, e.help()) };
        let bottom = size.y - s.line_height(GlyphStyle::Small) - 6;
        if full || self.under.first() != Some(&help) {
            s.fill(Point::new(0, y + bold + 2), Point::new(size.x - 1, bottom - 1), PixelColor::Light);
            s.para(y + bold + 4, bottom, GlyphStyle::Small, &help);
            self.under = vec![help];
        }
        self.status.clear();
        if full {
            s.footer(e.hint());
            self.flush_page();
        } else {
            self.screen.flush();
        }
    }

    // ---- tunes -----------------------------------------------------------------------

    /// Is it a program that the tune screen made, or can make another of?
    fn has_tune(&self) -> bool { self.machine.as_ref().is_some_and(|m| Tune::of(m).is_some()) }

    fn open_maker(&mut self) {
        let Some(m) = self.machine.as_mut() else { return };
        let Some(tune) = Tune::of(m) else { return };
        m.release_all();
        if let Some(p) = self.past.as_mut() {
            p.keep(m); // Rewind undoes all of it
        }
        self.maker = Some(Box::new(Maker::new(tune, m)));
        self.tune_key = if let Item::Imported(i) = self.running { self.game_list.get(i).cloned() } else { self.tune_key.take() };
        self.close_look();
        self.status.clear();
        self.overlay = Overlay::Tune;
        // It plays on, if it does.
        self.pace.go(self.clock.elapsed_ms());
        self.hear();
        self.draw_maker(true);
    }

    fn key_maker(&mut self, key: Key) {
        let (Some(p), Some(k), Some(m)) = (press(key), &mut self.maker, &mut self.machine) else { return };
        let page = k.page;
        let stays = k.press(p);
        if !stays {
            k.leave();
        }
        k.give(m);
        if !stays {
            return self.close_maker();
        }
        let full = page != k.page;
        self.draw_maker(full);
    }

    /// Save it as a program, if it is another one now, and go on.
    fn close_maker(&mut self) {
        self.keep_tune();
        self.maker = None;
        self.pace.go(self.clock.elapsed_ms());
        self.go_on();
        self.draw_running();
    }

    fn keep_tune(&mut self) {
        let Some(k) = self.maker.as_mut().filter(|k| k.changed()) else { return };
        let Some(player) = programs::find("tune").map(|i| BUILTINS[i].prg) else { return };
        let name = Some(k.tune.name()).filter(|n| !n.is_empty()).unwrap_or("TUNE".into());
        let old = self.tune_key.clone();
        // Another program of that name stays as it is.
        let free = |n: &String| old.as_ref() == Some(n) || !self.game_list.contains(n);
        let mut key = name.clone();
        for n in 2..99 {
            if free(&key) {
                break;
            }
            key = format!("{name} {n}");
        }
        let file = k.tune.program(player);
        self.count_room();
        let ok = room::fits(file.len(), self.left.get()) && Kept(&self.games, &self.left).write(&key, &file);
        if !ok {
            self.tip = format!("Your tune plays on, but it couldn't be saved. {NO_ROOM}");
            return;
        }
        if let Some(k) = &mut self.maker {
            k.saved();
        }
        if let Some(old) = old.filter(|o| *o != key) {
            // It has another name now.
            self.games.delete(&old).ok();
        }
        self.tip = format!("Saved: {key} is in the list of programs now, and plays by itself. F4, then t, changes it.");
        self.tune_key = Some(key.clone());
        // The list is in another order now.
        let ran = matches!(self.running, Item::Imported(_));
        self.reload();
        if let (true, Some(i)) = (ran, self.game_list.iter().position(|g| *g == key)) {
            self.running = Item::Imported(i);
        }
    }

    fn draw_maker(&mut self, full: bool) {
        let Some(k) = &self.maker else { return };
        let mut sheet = Sheet::new();
        k.draw(&mut sheet);
        let (s, size, top) = (&self.screen, self.screen.size(), ROW + 6);
        if full {
            self.on_screen = None;
            s.clear();
            self.painter.wiped(true);
            for (x, page, name) in [(6, maker::Page::Notes, "notes"), (66, maker::Page::Tune, "whole tune")] {
                s.text_in(Point::new(x + 4, 3), Point::new(x + 90, 3 + ROW), GlyphStyle::Small, name);
                if page == k.page {
                    s.frame(Point::new(x, 2), Point::new(x + if x == 6 { 46 } else { 76 }, 1 + ROW), 1);
                }
            }
        }
        put(s, &mut self.painter, &sheet.bits, top, 1);
        let bold = s.line_height(GlyphStyle::Bold);
        let y = top + k.rows() as isize + 4;
        let (title, help) = (k.title(), k.help());
        if full || self.under.first() != Some(&title) {
            s.fill(Point::new(0, y), Point::new(size.x - 1, y + bold - 1), PixelColor::Light);
            s.text_in(Point::new(6, y), Point::new(size.x - 1, y + bold), GlyphStyle::Bold, &title);
        }
        let bottom = size.y - s.line_height(GlyphStyle::Small) - 6;
        if full || self.under.get(1) != Some(&help) {
            s.fill(Point::new(0, y + bold + 2), Point::new(size.x - 1, bottom - 1), PixelColor::Light);
            s.para(y + bold + 4, bottom, GlyphStyle::Small, &help);
        }
        self.under = vec![title, help];
        if full {
            s.footer(k.hint());
            self.flush_page();
        } else {
            self.screen.flush();
        }
        self.shown = self.clock.elapsed_ms();
        self.pending = false;
    }

    // ---- saved moments -------------------------------------------------------------

    fn open_moments(&mut self, save: bool) {
        self.overlay = if save { Overlay::Save } else { Overlay::Load };
        self.dropping = None;
        self.status.clear();
        let tag = self.tag(self.running);
        self.small = (0..SLOTS)
            .map(|n| (self.setup.slots[n] > 0).then(|| self.kept().read(&format!("_pic{n}.{tag}"))).flatten().filter(|p| p.len() == past::SMALL))
            .collect();
        // To save, the first empty place; to load, the first that is used.
        let slots = &self.setup.slots;
        self.over = ListState { selected: slots.iter().position(|&s| (s == 0) == save).unwrap_or(0), top: 0 };
    }

    fn key_moments(&mut self, key: Key) {
        let at = self.over.selected;
        let sure = self.dropping.take();
        self.status.clear();
        match key {
            Key::Left | Key::Right | Key::Up | Key::Down => {
                let by = match key {
                    Key::Left => SLOTS - 1,
                    Key::Right => 1,
                    Key::Up => SLOTS - 3,
                    _ => 3,
                };
                self.over.selected = (at + by) % SLOTS;
            }
            Key::Char(c @ '1'..='9') => {
                self.over.selected = c as usize - '1' as usize;
                return self.pick_moment();
            }
            Key::Enter => return self.pick_moment(),
            Key::Char('d') if self.setup.slots[at] > 0 => {
                if sure == Some(at) {
                    let tag = self.tag(self.running);
                    vault::delete(&self.kept(), &format!("_state{at}.{tag}"));
                    self.kept().delete(&format!("_pic{at}.{tag}"));
                    self.setup.slots[at] = 0;
                    self.small[at] = None;
                    self.save_setup();
                    self.status = format!("Moment {} is deleted.", at + 1);
                } else {
                    self.dropping = Some(at);
                    self.status = "Press d again to delete it. Any other key keeps it.".into();
                }
            }
            Key::F(4) => {
                self.small.clear();
                self.pace.go(self.clock.elapsed_ms());
                self.go_on();
                self.draw_running();
                return;
            }
            k if k.is_back() => {
                self.small.clear();
                self.overlay = Overlay::Pause;
                self.over = ListState::default();
                self.draw_overlay();
                return;
            }
            _ => {}
        }
        self.draw_moments(false);
    }

    fn pick_moment(&mut self) {
        let i = self.over.selected;
        if self.overlay == Overlay::Save {
            let picture = self.machine.as_ref().map(|m| past::small(m.framebuffer())).unwrap_or_default();
            self.status = if self.save_state(Some(i)) {
                // Without its picture a moment is as good.
                self.kept().write(&format!("_pic{i}.{}", self.tag(self.running)), &picture);
                format!("Saved as moment {}.", i + 1)
            } else {
                format!("Not saved. What was there before is still there. {NO_ROOM}")
            };
            self.small.clear();
            self.overlay = Overlay::Pause;
            self.over = ListState::default();
            self.draw_overlay();
        } else if self.setup.slots[i] == 0 {
            self.status = "Nothing is saved there.".into();
            self.draw_moments(false);
        } else {
            match self.load_state(Some(i)) {
                Ok(()) => {
                    if let Some(m) = &self.machine {
                        self.speaker.synth().begin(&m.bus.sid.regs);
                    }
                    self.small.clear();
                    self.apply();
                    self.play_on();
                }
                Err(e) => {
                    self.status = e;
                    self.draw_moments(false);
                }
            }
        }
    }

    /// Nine places with their pictures.
    fn draw_moments(&mut self, full: bool) {
        let size = self.screen.size();
        let save = self.overlay == Overlay::Save;
        let mut top = 2 + self.screen.line_height(GlyphStyle::Bold) + 6;
        if full {
            self.on_screen = None;
            self.screen.clear();
            top = self.screen.header(if save { "Save this moment" } else { "Go to a moment" });
            self.screen.footer(if save { "arrows or 1 to 9 · ⏎ save · d delete · Backspace" } else { "arrows or 1 to 9 · ⏎ go · d delete · Backspace" });
            self.painter.wiped(true);
        }
        let mut sheet = Sheet::new();
        for n in 0..SLOTS {
            let (x, y) = (n % 3 * SMALL_W, n / 3 * CELL);
            match self.small.get(n) {
                Some(Some(p)) => {
                    for (r, row) in p.chunks(SMALL_W / 8).enumerate() {
                        sheet.bits[(y + r) * WIDTH / 8 + x / 8..][..row.len()].copy_from_slice(row);
                    }
                }
                _ => sheet.frame(x + 4, y + 4, SMALL_W - 8, SMALL_H - 8, true),
            }
            if n == self.over.selected {
                // Black, white, black: it shows on anything.
                for (d, dark) in [(0, true), (1, true), (2, false), (3, true)] {
                    sheet.frame(x + d, y + d, SMALL_W - 2 * d, SMALL_H - 2 * d, dark);
                }
            }
        }
        put(&self.screen, &mut self.painter, &sheet.bits, top, 1);
        let lh = self.screen.line_height(GlyphStyle::Small);
        for (n, &s) in self.setup.slots.iter().enumerate() {
            let (x, y) = ((n % 3 * SMALL_W) as isize, top + (n / 3 * CELL + SMALL_H) as isize + 1);
            let text = match s {
                0 => format!("{} empty", n + 1),
                s if s <= 60 => format!("{} at {} s", n + 1, s - 1),
                s => format!("{} at {} min", n + 1, (s - 1) / 60),
            };
            self.screen.fill(Point::new(x, y), Point::new(x + SMALL_W as isize - 1, y + 14), PixelColor::Light);
            self.screen.text_in(Point::new(x + 4, y), Point::new(x + SMALL_W as isize - 1, y + 15), GlyphStyle::Small, &text);
        }
        let y = top + 3 * CELL as isize + 6;
        self.screen.fill(Point::new(0, y), Point::new(size.x - 1, y + 5 * lh), PixelColor::Light);
        let text = match (self.status.as_str(), self.setup.slots[self.over.selected]) {
            ("", 0) if !save => "Nothing is saved there yet.",
            ("", 0) => "An empty place.",
            ("", _) if save => "Saving here replaces what is there.",
            ("", _) => "It goes on from there. What you play now is lost, unless you save it first.",
            (s, _) => s,
        };
        self.screen.para(y, y + 5 * lh, GlyphStyle::Small, text);
        if full { self.flush_page() } else { self.screen.flush() }
    }

    // ---- looking inside ----------------------------------------------------------

    /// Stop the program and show what is inside. If it is stopped inside already,
    /// this only draws it again.
    fn open_look(&mut self) {
        let Some(m) = self.machine.as_mut() else { return };
        m.release_all();
        m.bus.sid.watched = true;
        m.trace(true);
        if self.hit.is_none() && self.look.is_none() {
            // One picture more, looked at closely.
            m.run_frame(true);
            Self::pass_on(m, &self.speaker);
            self.hit = m.take_hit();
        }
        self.pace.hold();
        self.warp = false;
        let look = self.look.get_or_insert_with(Look::new);
        look.ran();
        if self.hit.is_some() && look.page == Page::Stops {
            look.turn(Page::Code);
        }
        self.sheet.get_or_insert_with(Sheet::new);
        self.hear();
        self.draw_look(true);
    }

    /// Nobody looks any more. What it stops at stays.
    fn close_look(&mut self) {
        (self.look, self.sheet, self.hit) = (None, None, None);
        self.speaker.synth().mute = 0;
        if let Some(m) = &mut self.machine {
            m.trace(false);
        }
    }

    fn key_look(&mut self, key: Key) {
        let (Some(m), Some(look)) = (self.machine.as_mut(), self.look.as_mut()) else { return };
        let page = look.page;
        let mut full = false;
        match key {
            Key::Char(c @ '1'..='7') => {
                look.turn(Page::ALL[c as usize - '1' as usize]);
                full = true;
            }
            Key::Char('i') => {
                look.turn(page.next());
                full = true;
            }
            Key::Up => look.go(m, 0, -1),
            Key::Down => look.go(m, 0, 1),
            Key::Left | Key::Right if page == Page::Code => {
                look.ran();
                self.hit = None;
                self.wind(if key == Key::Left { -1 } else { 1 });
            }
            Key::Left => look.go(m, -1, 0),
            Key::Right => look.go(m, 1, 0),
            Key::Char('r') => {
                self.open_rewind();
                return;
            }
            Key::Enter | Key::Char('n') => {
                self.hit = None;
                look.ran();
                if let Some(p) = &mut self.past {
                    p.keep(m);
                }
                match key {
                    Key::Enter if page == Page::Basic => {
                        m.next_basic_line(100);
                    }
                    Key::Enter => m.step(),
                    _ => {
                        m.run_frame(true);
                    }
                }
                self.hit = m.take_hit();
                Self::pass_on(m, &self.speaker);
                if let Some(p) = &mut self.past {
                    p.keep(m);
                }
                self.keep_best();
                self.keep_disk();
            }
            Key::Char(' ' | 'p') => {
                self.hit = None;
                m.trace(false);
                self.pace.go(self.clock.elapsed_ms());
                self.hear();
            }
            Key::Char(c @ ('b' | 't')) => {
                let what = if c == 'b' { look.what(m) } else { look.other() };
                if let Some(what) = what {
                    let mut stops = m.stops().to_vec();
                    match stops.iter().position(|&s| s == what) {
                        Some(i) => {
                            stops.remove(i);
                        }
                        None if stops.len() < STOPS => stops.push(what),
                        None => {}
                    }
                    m.stop_at(&stops);
                }
            }
            Key::Char('d') if page == Page::Stops => {
                let mut stops = m.stops().to_vec();
                if look.stop < stops.len() {
                    stops.remove(look.stop);
                }
                look.stop = look.stop.min(stops.len().saturating_sub(1));
                m.stop_at(&stops);
            }
            Key::Char('x') if page == Page::Sound => self.speaker.synth().mute ^= 1 << look.voice(),
            Key::Char('s') if page == Page::Memory => {
                let at = m.bus.vic.bank | (m.bus.vic.registers[0x18] as usize & 0xF0) << 6;
                look.go_to(at as u16);
            }
            Key::Char('c') if page == Page::Memory => look.go_to(m.cpu.pc),
            k if k.is_back() => {
                self.close_look();
                self.pace.go(self.clock.elapsed_ms());
                self.draw_running();
                return;
            }
            _ => return,
        }
        self.draw_look(full);
    }

    /// A page while the program runs.
    fn look_on(&mut self, now: u64) {
        let start = self.clock.elapsed_ms();
        if self.look.as_ref().is_some_and(|l| l.page.is_sheet()) {
            self.draw_look(false);
        } else {
            if self.wide != self.is_wide() {
                self.draw_look(true);
                return;
            }
            let calm = self.may_show(start);
            self.pending = calm && self.paint();
            if now >= self.looked + LOOK_MS {
                self.pending |= self.draw_words();
                self.looked = now;
            }
            self.painting = (self.clock.elapsed_ms() - start).min(PICTURE_MS);
            if !self.pending {
                self.shown = now;
            }
            self.show(self.clock.elapsed_ms());
        }
    }

    /// Where the names of the pages are, under the picture or the sheet.
    fn tabs_top(&self) -> isize {
        if self.look.as_ref().is_some_and(|l| l.page.is_sheet()) { ROWS as isize + 3 } else { self.picture_height() + 3 }
    }

    /// The page that is open. `full` paints all of it, else what is different.
    fn draw_look(&mut self, full: bool) {
        self.wide = self.is_wide();
        let (Some(m), Some(look), Some(sheet)) = (&self.machine, &mut self.look, &mut self.sheet) else { return };
        if look.page.is_sheet() {
            look.draw(m, self.pace.held(), sheet);
        }
        let page = look.page as usize;
        if full {
            self.screen.clear();
            self.painter.wiped(true);
            self.under.clear();
            let y = self.tabs_top();
            for (i, p) in Page::ALL.iter().enumerate() {
                let (x, next) = (TABS[i], TABS[i + 1]);
                self.screen.text_in(Point::new(x + 3, y), Point::new(next - 1, y + ROW), GlyphStyle::Small, &format!("{} {}", i + 1, p.name()));
                if i == page {
                    self.screen.frame(Point::new(x, y - 1), Point::new(next - 2, y + ROW - 1), 1);
                }
            }
        }
        self.paint();
        self.draw_words();
        self.looked = self.clock.elapsed_ms();
        if full {
            self.flush_page();
        } else {
            self.screen.flush();
        }
        self.shown = self.clock.elapsed_ms();
        self.pending = false;
    }

    /// The words under the page: what is new of them. Each begins with a letter
    /// that says how it is written: * bold, = all letters as wide, > marked.
    fn words(&self) -> Vec<String> {
        let (Some(m), Some(look)) = (&self.machine, &self.look) else { return Vec::new() };
        let held = self.pace.held();
        let set = |w| m.stops().contains(&w);
        let mut v = Vec::new();
        match look.page {
            Page::Code => {
                let title = match self.hit {
                    Some(h) if held => h.text(),
                    _ if held => "Stopped. The marked instruction is next.".into(),
                    _ => "It runs. F4 stops it again.".into(),
                };
                v.push(format!("*{title}"));
                let c = &m.cpu;
                let flags: String = "NV-BDIZC".chars().enumerate().map(|(i, f)| if c.p & 0x80 >> i != 0 { f } else { '.' }).collect();
                v.push(format!("=PC {:04X}  A {:02X}  X {:02X}  Y {:02X}  SP {:02X}", c.pc, c.a, c.x, c.y, c.sp));
                let line = c.clock.max(0) / c64_core::vic::LINE_CYCLES % c64_core::vic::LINES;
                v.push(format!("={flags}  line {line}, cycle {}", c.clock.max(0) % c64_core::vic::LINE_CYCLES));
                let mark = look.code.unwrap_or(c.pc);
                let mut at = if held { mark } else { c.pc };
                for i in 0..if self.wide { 4 } else { 7 } {
                    let (text, len) = inside::instruction(at, |a| m.peek(a));
                    let text = if text == "JAM" && m.is_stand_in(at) { m.stand_in(at).to_string() } else { text };
                    let stop = if set(c64_core::watch::What::At(at)) { '*' } else { ' ' };
                    let next = if at == c.pc { "  next" } else { "" };
                    v.push(format!("{}{stop}{at:04X}  {text}{next}", if i == 0 && held { '>' } else { '=' }));
                    at = at.wrapping_add(len);
                }
            }
            Page::Stops => {
                v.push(if m.stops().is_empty() { "*It stops at nothing yet".into() } else { "*It stops when".into() });
                v.extend(m.stops().iter().enumerate().map(|(i, s)| format!("{}{}", if i == look.stop { '>' } else { ' ' }, s.text())));
                if m.stops().is_empty() {
                    v.push(" On any page, b stops at what is marked: an instruction,".into());
                    v.push(" a line of the picture, a byte, a sprite, a voice, a BASIC line.".into());
                } else {
                    v.push(" While it looks out for these, the program may run slower.".into());
                }
            }
            page => {
                let mute = self.speaker.synth().mute;
                let mut words = look.words(m, mute).into_iter();
                v.extend(words.next().map(|t| format!("*{t}")));
                if let Some(h) = self.hit.filter(|_| held) {
                    v.push(format!("*{}", h.text()));
                }
                let mono = |t: &String| page == Page::Memory && t.len() > 27 && t.as_bytes()[4] == b' ';
                v.extend(words.map(|t| format!("{}{t}", if mono(&t) { '=' } else { ' ' })));
                if held {
                    for (key, what) in [("b", look.what(m)), ("t", look.other())] {
                        if let Some(w) = what {
                            v.push(if set(w) { format!(" It stops when {}. {key}: no more", w.text()) } else { format!(" {key} stops when {}", w.text()) });
                        }
                    }
                }
            }
        }
        v.truncate(10);
        let hint = match look.page {
            _ if !held => "F4 stops it · the keys are the program's",
            Page::Code => "⏎ step, ← undo · n picture · space go · b stop · r rewind",
            Page::Basic => "⏎ next line · space go · ↑↓ mark · b stop · i page",
            Page::Memory => "arrows · s screen · c code · ⏎ step · n picture · space go",
            Page::Stops => "↑↓ mark · d take away · space go · Backspace leave",
            _ => "arrows mark · ⏎ step · n picture · space go · i page",
        };
        v.resize(10, String::new());
        v.push(format!(" {hint}"));
        v
    }

    fn draw_words(&mut self) -> bool {
        let new = self.words();
        let mut old = core::mem::replace(&mut self.under, new);
        // Lines of another kind are of another height, and move all below them.
        let kind = |t: &String| t.bytes().next().map(|c| if c == b'>' { b'=' } else { c });
        if old.len() == self.under.len() && !old.iter().map(kind).eq(self.under.iter().map(kind)) {
            old = vec!["?".into(); old.len()];
        }
        let (s, w) = (&self.screen, self.screen.size().x);
        let mut y = self.tabs_top() + ROW + 3;
        let foot = s.size().y - s.line_height(GlyphStyle::Small) - 4;
        let mut any = false;
        for (i, t) in self.under.iter().enumerate() {
            let last = i + 1 == self.under.len();
            let style = match t.as_bytes().first() {
                Some(b'*') => GlyphStyle::Bold,
                Some(b'=' | b'>') if !last && self.look.as_ref().is_some_and(|l| l.page != Page::Stops) => GlyphStyle::Monospace,
                _ => GlyphStyle::Small,
            };
            let high = if last { s.line_height(GlyphStyle::Small) } else { s.line_height(style).max(ROW - 2) };
            if last {
                y = foot;
            } else if y + high > foot {
                continue;
            }
            if old.get(i) != Some(t) {
                any = true;
                s.fill(Point::new(0, y), Point::new(w - 1, y + high - 1), PixelColor::Light);
                if last && old.is_empty() {
                    s.line(Point::new(0, y - 2), Point::new(w - 1, y - 2));
                }
                if let Some(text) = t.get(1..).filter(|t| !t.is_empty()) {
                    s.text_in(Point::new(6, y), Point::new(w - 1, y + high), style, text);
                }
                if t.starts_with('>') {
                    s.frame(Point::new(1, y), Point::new(w - 2, y + high - 1), 1);
                }
            }
            y += high;
        }
        any
    }

    // ---- pause menu ------------------------------------------------------------

    fn pause_items(&self) -> Vec<Pause> {
        let mut v = vec![Pause::Resume, Pause::Rewind, Pause::Inside, Pause::Draw, Pause::Save, Pause::Load, Pause::Arrows];
        if self.has_tune() {
            v.insert(1, Pause::Tune);
        }
        if self.stick != Stick::Keys {
            v.extend([Pause::Feel, Pause::Autofire]);
        }
        v.push(Pause::Key);
        if self.machine.as_ref().is_some_and(|m| m.disk.is_some()) && self.by().is_none() {
            v.push(Pause::Files);
        }
        v.extend([Pause::Sound, Pause::Warp, Pause::Picture, Pause::Size, Pause::Below, Pause::Flashes, Pause::Reset, Pause::Restart, Pause::Leave]);
        v
    }

    fn overlay_labels(&self) -> Vec<String> {
        let on = |b| if b { "on" } else { "off" };
        match self.overlay {
            Overlay::Pause => self
                .pause_items()
                .into_iter()
                .map(|p| match p {
                    Pause::Resume => "Go on".into(),
                    Pause::Rewind => "Rewind (r)".into(),
                    Pause::Inside => "Look inside (i)".into(),
                    Pause::Draw => "Draw (d)".into(),
                    Pause::Tune => "Change the tune (t)".into(),
                    Pause::Save => "Save this moment (s)".into(),
                    Pause::Load => "Go to a saved moment (l)".into(),
                    Pause::Arrows => format!("Arrows: {}", self.stick.name()),
                    Pause::Feel => format!("Stick feel: {}", self.setup.feel.name()),
                    Pause::Autofire => format!("Autofire: {}", on(self.setup.autofire)),
                    Pause::Key => "Press another C64 key".into(),
                    Pause::Files if self.running == Item::Learn => "Next program (n)".into(),
                    Pause::Files => "Programs on this disk".into(),
                    Pause::Warp => format!("As fast as it can: {}", on(self.warp)),
                    Pause::Below => format!("Voices and sprites: {}", if self.below { "shown" } else { "hidden" }),
                    Pause::Sound => format!("Sound: {}", self.loud.name()),
                    Pause::Picture => format!("Grays: {}", self.style_now().name()),
                    Pause::Size => format!("Picture: {}", if self.tall { "twice as tall" } else { "true shape" }),
                    Pause::Flashes => format!("Flashing: {}", if self.flashes { "shown as it is" } else { "dampened" }),
                    Pause::Reset => "Reset, memory stays".into(),
                    Pause::Restart => "Start again from the beginning".into(),
                    Pause::Leave => "Back to the programs".into(),
                })
                .collect(),
            Overlay::Save | Overlay::Load | Overlay::Rewind | Overlay::Draw | Overlay::Tune => Vec::new(),
            Overlay::Keys => (1..=8)
                .map(|n| format!("F{n}"))
                .chain(EXTRA_KEYS.iter().map(|k| k.0.to_string()))
                .chain(["RESTORE".into(), "RUN/STOP and RESTORE".into()])
                .collect(),
            Overlay::Files if self.running == Item::Learn => {
                lessons::all().iter().enumerate().map(|(i, l)| format!("{}. {}", i + 1, sentence(l.title))).collect()
            }
            Overlay::Files => {
                let mut v: Vec<String> = self
                    .files()
                    .iter()
                    .map(|e| format!(
                        "{}  ({} block{})",
                        if e.name.is_empty() { "no name".into() } else { e.label() },
                        e.blocks,
                        if e.blocks == 1 { "" } else { "s" }
                    ))
                    .collect();
                v.push("BASIC with the disk in the drive".into());
                v
            }
            Overlay::None => Vec::new(),
        }
    }

    /// A few words on the selected line of the pause menu.
    fn overlay_note(&self) -> String {
        match self.overlay {
            Overlay::Pause => match self.pause_items().get(self.over.selected) {
                Some(Pause::Arrows) => "What the arrows are, with Space as fire. F3 changes it while playing.".into(),
                Some(Pause::Feel) => match self.setup.feel {
                    Feel::Hold => "The stick stays pushed while you hold a key. A tap lasts half a second.",
                    Feel::Tap => "Each press is a short push. For small, exact steps.",
                    Feel::Stay => "The stick stays pushed until you press another way, or the same way again.",
                }
                .into(),
                Some(Pause::Picture) => match self.style_now() {
                    Style::Lines => "Grays are lines. Quick, and good for most games.",
                    Style::Solid => "No grays. The quickest, with the clearest shapes.",
                    Style::Dots => "Grays are dots. The finest picture, but slow when much of it moves.",
                }
                .into(),
                Some(Pause::Rewind) => "Go back in time, up to a minute, and play on from there.".into(),
                Some(Pause::Inside) => "Stop the program and see what the chips do, line by line and byte by byte. It can run on while you look.".into(),
                Some(Pause::Draw) if self.machine.as_ref().is_some_and(|m| m.takes_drawings()) => {
                    "Sprites, letters and a screen of your own. They go into your BASIC program as lines, and are saved with it.".into()
                }
                Some(Pause::Draw) => "The program's own sprites. Change one, and it goes on with yours.".into(),
                Some(Pause::Tune) => "Its notes, sounds and parts. You hear what you change.".into(),
                Some(Pause::Below) => "The three voices and the eight sprites, live, where there is room for them.".into(),
                Some(Pause::Flashes) if self.flashes => {
                    "Now a program may flash as fast as it likes. Fast flashing can set off seizures in some people. The same row in the pause menu dampens it again.".into()
                }
                Some(Pause::Flashes) => "If more than a quarter of the picture swings between light and dark more than three times a second, a calm picture stays instead.".into(),
                Some(Pause::Sound) => "The voices of the C64's sound chip. It never gets louder than this app allows.".into(),
                Some(Pause::Warp) => "For waiting out a slow part.".into(),
                Some(Pause::Files) if self.running == Item::Learn => "All thirty, with the next one picked. What you changed is gone then, unless you SAVE it first.".into(),
                Some(Pause::Files) => "Load another part, or turn to another program.".into(),
                Some(Pause::Reset) => "The C64's reset, with the program still in memory.".into(),
                _ => self.status.clone(),
            },
            Overlay::Files if self.running == Item::Learn => {
                lessons::all().get(self.over.selected).map_or(String::new(), |l| l.about.into())
            }
            Overlay::Keys => "It is pressed once, and the program goes on.".into(),
            _ => self.status.clone(),
        }
    }

    fn close_overlay(&mut self) {
        match (self.overlay, self.mode) {
            (Overlay::Files, Mode::Menu) => {
                self.machine = None;
                self.overlay = Overlay::None;
            }
            (Overlay::Pause, _) => self.go_on(),
            _ => {
                self.overlay = Overlay::Pause;
                self.over = ListState::default();
            }
        }
    }

    fn key_overlay(&mut self, key: Key) {
        let n = self.overlay_labels().len();
        match key {
            Key::Up | Key::Down => self.over.step(if key == Key::Up { -1 } else { 1 }, n, self.visible_rows),
            Key::Char('t') if self.overlay == Overlay::Pause && self.has_tune() => self.pause_pick(Pause::Tune),
            Key::Char('n') if self.overlay == Overlay::Pause && self.running == Item::Learn => self.pause_pick(Pause::Files),
            Key::Char(c @ ('i' | 'r' | 's' | 'l' | 'd')) if self.overlay == Overlay::Pause => {
                self.pause_pick(match c {
                    'i' => Pause::Inside,
                    'r' => Pause::Rewind,
                    'd' => Pause::Draw,
                    's' => Pause::Save,
                    _ => Pause::Load,
                })
            }
            Key::F(4) if self.mode == Mode::Running => self.go_on(),
            k if k.is_back() => self.close_overlay(),
            // Left and right change a setting as Enter does.
            Key::Enter | Key::Left | Key::Right if self.over.selected < n => {
                let i = self.over.selected;
                self.status.clear();
                match self.overlay {
                    Overlay::Pause => {
                        if let Some(&p) = self.pause_items().get(i) {
                            let setting = matches!(
                                p,
                                Pause::Arrows | Pause::Feel | Pause::Autofire | Pause::Sound | Pause::Warp | Pause::Picture | Pause::Size | Pause::Below | Pause::Flashes
                            );
                            if key == Key::Enter || setting {
                                self.pause_pick(p);
                            }
                        }
                    }
                    _ if key != Key::Enter => {}
                    Overlay::Keys => self.press_extra(i),
                    Overlay::Files if self.running == Item::Learn => self.begin_lesson(i),
                    Overlay::Files => {
                        let files = self.files();
                        match files.get(i) {
                            Some(e) => self.run_file(e.clone()),
                            None => self.launch("BASIC", &[]),
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn press_extra(&mut self, i: usize) {
        let Some(m) = self.machine.as_mut() else { return };
        let keys = 8 + EXTRA_KEYS.len();
        match i {
            0..=7 => {
                if let Some(s) = function_key(i as u8 + 1) {
                    m.press(s);
                }
            }
            i if i < keys => m.press(EXTRA_KEYS[i - 8].1),
            i if i == keys => m.press_restore(),
            _ => m.press_stop_restore(),
        }
        self.go_on();
    }

    fn pause_pick(&mut self, p: Pause) {
        let mut open = |o| {
            self.overlay = o;
            self.over = ListState::default();
        };
        match p {
            Pause::Resume => {
                self.pace.go(self.clock.elapsed_ms());
                self.go_on();
            }
            Pause::Inside => {
                self.go_on();
                self.open_look();
            }
            Pause::Rewind => {
                self.open_rewind();
                return;
            }
            Pause::Draw => {
                self.open_easel();
                return;
            }
            Pause::Tune => {
                self.open_maker();
                return;
            }
            Pause::Save | Pause::Load => self.open_moments(p == Pause::Save),
            Pause::Key => open(Overlay::Keys),
            Pause::Files => {
                open(Overlay::Files);
                if let Some(g) = &self.guide {
                    // The next one.
                    for _ in 0..(g.number + 1) % 30 {
                        self.over.step(1, 30, self.visible_rows);
                    }
                }
            }
            Pause::Arrows => {
                self.stick = self.stick.next();
                self.setup.stick = Some(self.stick);
                self.save_setup();
            }
            Pause::Feel => {
                self.setup.feel = self.setup.feel.next();
                self.save_setup();
            }
            Pause::Autofire => {
                self.setup.autofire = !self.setup.autofire;
                self.save_setup();
            }
            Pause::Warp => self.warp = !self.warp,
            Pause::Sound => {
                self.loud = self.loud.next();
                self.save_look();
            }
            Pause::Below => {
                self.below = !self.below;
                self.save_look();
                self.apply();
            }
            Pause::Flashes => {
                self.flashes = !self.flashes;
                self.save_look();
            }
            Pause::Picture => {
                let next = self.style_now().next();
                self.style = (next != self.own_style()).then_some(next);
                self.save_look();
            }
            Pause::Size => {
                self.tall = !self.tall;
                self.save_look();
            }
            Pause::Reset => {
                if let Some(m) = self.machine.as_mut() {
                    m.reset();
                }
                self.over_shown = false;
                self.go_on();
            }
            Pause::Restart => match (self.running, self.file.take()) {
                // The disk stays in the drive.
                (Item::Imported(_) | Item::Prompt, Some(e)) => self.run_file(e),
                (Item::Learn, _) => {
                    let n = self.guide.as_ref().map_or(0, |g| g.number);
                    self.begin_lesson(n);
                }
                (item, _) => {
                    self.keep_disk();
                    self.start_running(item);
                }
            },
            Pause::Leave => self.stop_running(),
        }
        self.apply();
    }

    // ---- import ----------------------------------------------------------------

    pub fn on_import_done(&mut self) {
        let Some(result) = self.importer.take_result() else { return };
        if self.mode != Mode::Importing {
            return; // user cancelled; discard
        }
        self.mode = Mode::Menu;
        self.games_open = false;
        let done = match result {
            Err(e) => Err(e),
            Ok(Import::Game { name, file }) => self.store_import(false, &name, &file),
            Ok(Import::Rom { kind, data }) => self.store_import(true, kind.key(), &data),
        };
        if let Err(e) = done {
            self.fail("Nothing was imported".into(), e);
        }
    }

    /// Store what arrived: all of it or nothing.
    fn store_import(&mut self, rom: bool, name: &str, data: &[u8]) -> Result<(), String> {
        self.count_room();
        if !room::fits(data.len(), self.left.get()) {
            return Err(room::full(name, data.len(), self.left.get()));
        }
        self.screen.clear();
        let top = self.screen.header("Import");
        let text = format!("{name} is here. Storing it…");
        self.screen.para(top + 8, self.screen.size().y, GlyphStyle::Regular, &text);
        self.screen.flush();
        let store = if rom { &self.roms } else { &self.games };
        // A note of what is being written, for `clear_half_import`.
        let mut note = vec![rom as u8];
        note.extend_from_slice(name.as_bytes());
        let ok = self.kept().write(HALF, &note) && Kept(store, &self.left).write(name, data);
        self.kept().delete(HALF);
        self.count_room();
        if !ok {
            return Err(format!("{name} couldn't be stored. Storage may be full: delete a program first."));
        }
        self.reload();
        if rom {
            self.status = format!("Stored {name}. {}", self.rom_summary());
        } else if let Some(i) = self.game_list.iter().position(|g| g == name) {
            // Another disk of the same name: old changes don't belong to it.
            vault::delete(&self.kept(), &format!("_disk.{}", self.tag(Item::Imported(i))));
            self.list.selected = self.menu().iter().position(|&m| m == Item::Imported(i)).unwrap_or(0);
            self.list.clamp(self.menu_len(), self.visible_rows);
            self.status = format!("Imported {name}, {} bytes. ⏎ runs it.", data.len());
        }
        Ok(())
    }

    /// An import that the power went out on is deleted.
    fn clear_half_import(&self) {
        let Some(note) = self.kept().read(HALF) else { return };
        if let Some((rom, name)) = note.split_first() {
            let store = if *rom != 0 { &self.roms } else { &self.games };
            if let Ok(name) = std::str::from_utf8(name) {
                store.delete(name).ok();
            }
        }
        self.kept().delete(HALF);
    }

    // ---- input -----------------------------------------------------------------

    pub fn on_key(&mut self, key: Key) -> Action {
        let action = self.key(key);
        self.hear();
        action
    }

    fn key(&mut self, key: Key) -> Action {
        match self.mode {
            _ if self.overlay == Overlay::Rewind => self.key_rewind(key),
            _ if self.overlay == Overlay::Draw => self.key_easel(key),
            _ if self.overlay == Overlay::Tune => self.key_maker(key),
            _ if matches!(self.overlay, Overlay::Save | Overlay::Load) => self.key_moments(key),
            _ if self.overlay != Overlay::None => {
                self.key_overlay(key);
                self.draw_after_key();
            }
            Mode::Menu => {
                let action = self.key_menu(key);
                self.draw_after_key();
                return action;
            }
            Mode::Running if self.look.is_some() && self.pace.held() => self.key_look(key),
            Mode::Running => {
                self.key_running(key);
                if self.overlay != Overlay::None {
                    self.draw_after_key();
                }
            }
            Mode::Notice => {
                if key.is_back() || key == Key::Enter {
                    self.mode = Mode::Menu;
                }
            }
            Mode::Credits => match key {
                Key::Down | Key::Right | Key::Enter if self.page + 1 < CREDITS => self.page += 1,
                Key::Up | Key::Left => self.page = self.page.saturating_sub(1),
                Key::Down | Key::Right => {}
                _ => self.mode = Mode::Menu,
            },
            Mode::Importing => {
                if key.is_back() {
                    self.importer.disarm();
                    self.mode = Mode::Menu;
                }
            }
        }
        Action::Stay
    }

    /// What `draw(false)`, which follows every key, leaves alone.
    fn draw_after_key(&mut self) {
        if self.overlay != Overlay::None {
            self.draw_overlay();
        } else if self.mode == Mode::Running {
            self.draw(true);
        }
    }

    // ---- drawing ---------------------------------------------------------------

    /// `full` repaints everything. Otherwise a running program is left to
    /// `on_frame`, and lists draw themselves when a key changes them.
    pub fn draw(&mut self, full: bool) {
        if !self.foreground {
            return;
        }
        if full || self.overlay == Overlay::None && self.mode != Mode::Menu {
            self.on_screen = None;
        }
        match (self.overlay, self.mode) {
            (Overlay::None, Mode::Menu) => self.draw_menu(),
            (Overlay::None, Mode::Importing) => self.draw_importing(),
            (Overlay::None, Mode::Notice) => self.draw_notice(),
            (Overlay::None, Mode::Credits) => self.draw_credits(),
            (Overlay::None, Mode::Running) if full => self.draw_running(),
            (Overlay::None, Mode::Running) => {}
            _ if full => self.draw_overlay(),
            _ => {}
        }
    }

    /// Show a page that then stays. The graphics server drops a redraw that
    /// comes too soon after another, and the status bar's may have come while the
    /// page was half drawn: so ask again when that time is over.
    fn flush_page(&self) {
        self.screen.flush();
        self.clock.sleep_ms(PICTURE_MS as usize).ok();
        self.screen.flush();
    }

    fn draw_list(&mut self, title: &str, hint: &str, labels: Vec<String>, list: ListState, note: String) {
        let new = Shown { title: title.into(), labels, list, note, status: self.status.clone() };
        let bottom = self.screen.size().y - self.screen.line_height(GlyphStyle::Small) - 6;
        let lh = self.screen.line_height(GlyphStyle::Small);
        let notes = bottom - 6 * lh;
        let top = 2 + self.screen.line_height(GlyphStyle::Bold) + 6;
        let row = self.screen.line_height(GlyphStyle::Regular) + 4;
        let old = self.on_screen.take().filter(|o| {
            o.title == new.title && o.labels.len() == new.labels.len() && o.list.top == list.top
        });
        if let Some(old) = &old {
            // The same list: only the rows that look different.
            for i in list.top..(list.top + self.visible_rows).min(new.labels.len()) {
                let (was, is) = (old.list.selected == i, list.selected == i);
                if was == is && old.labels[i] == new.labels[i] {
                    continue;
                }
                let y = top + (i - list.top) as isize * row;
                let one = ListState { selected: if is { 0 } else { 1 }, top: 0 };
                self.screen.list(y, y + row, &new.labels[i..i + 1], &one);
            }
        } else {
            self.screen.clear();
            self.screen.header(title);
            self.screen.footer(hint);
            self.visible_rows = self.screen.list(top, notes - 4, &new.labels, &list);
            self.screen.line(Point::new(0, notes), Point::new(self.screen.size().x - 1, notes));
        }
        if old.as_ref().is_none_or(|o| o.note != new.note || o.status != new.status) {
            if old.is_some() {
                self.screen.fill(Point::new(0, notes + 2), Point::new(self.screen.size().x - 1, bottom), PixelColor::Light);
            }
            let status = !new.status.is_empty() && new.note != new.status;
            self.screen.para(notes + 6, bottom - if status { 2 * lh } else { 0 }, GlyphStyle::Small, &new.note);
            if status {
                self.screen.para(bottom - 2 * lh, bottom, GlyphStyle::Small, &new.status);
            }
        }
        self.flush_page();
        self.on_screen = Some(new);
    }

    fn draw_menu(&mut self) {
        let (labels, note) = (self.menu_labels(), self.menu_note());
        let (title, hint) = if self.games_open {
            ("Games by others", "↑↓ pick · ⏎ run · Backspace back")
        } else {
            ("Commodore 64", "↑↓ pick · ⏎ run · Backspace leaves")
        };
        self.draw_list(title, hint, labels, self.list, note);
    }

    fn draw_overlay(&mut self) {
        match self.overlay {
            Overlay::Rewind => return self.draw_rewind(true),
            Overlay::Draw => return self.draw_easel(true),
            Overlay::Tune => return self.draw_maker(true),
            Overlay::Save | Overlay::Load => return self.draw_moments(true),
            _ => {}
        }
        let name = self.name(self.running).unwrap_or("Commodore 64").to_string();
        let (title, hint) = match self.overlay {
            Overlay::Keys => ("Press a C64 key".to_string(), "⏎ press · Backspace back"),
            Overlay::Files if self.running == Item::Learn => (name, "↑↓ pick · ⏎ open · Backspace back"),
            Overlay::Files => (name, "⏎ load and run · Backspace back"),
            _ => (name, "⏎ pick · F4 goes on"),
        };
        let (labels, note) = (self.overlay_labels(), self.overlay_note());
        self.draw_list(&title, hint, labels, self.over, note);
    }

    fn draw_notice(&mut self) {
        self.screen.clear();
        let top = self.screen.header(&self.notice.0);
        let bottom = self.screen.footer("⏎ back to the menu");
        self.screen.para(top + 8, bottom, GlyphStyle::Regular, &self.notice.1);
        self.flush_page();
    }

    fn draw_credits(&mut self) {
        self.screen.clear();
        let top = self.screen.header("Games by others");
        let hint = if self.page + 1 < CREDITS { "↓ license · Backspace back" } else { "↑ makers · Backspace back" };
        let bottom = self.screen.footer(hint);
        let games = || GAMES.iter().filter_map(|&i| Some((BUILTINS[i].name, BUILTINS[i].by?)));
        let mut y = top + 2;
        if self.page == 0 {
            for (name, by) in games() {
                y += self.screen.text(y, GlyphStyle::Regular, &format!("{name}, by {}", by.author));
                y += self.screen.text(y, GlyphStyle::Small, by.web);
                y += self.screen.text(y, GlyphStyle::Small, by.licence.name()) + 6;
            }
            let more = "Unchanged, as their makers released them. T-Rex 64's graphics are by Zuza, Ola and Maciej \
                        Malecki, its music player by Lasse Oorni. They aren't Commodore's or this app's makers' work.";
            self.screen.para(y, bottom, GlyphStyle::Small, more);
        } else {
            let mut text = String::from("MIT license\n");
            for (name, by) in games().filter(|(_, by)| by.licence == Licence::Mit) {
                text += &format!("{name}: {}\n", by.copyright);
            }
            text += "\n";
            text += MIT;
            self.screen.para(y, bottom, GlyphStyle::Small, &text);
        }
        self.flush_page();
    }

    /// Why nothing more will happen, if the program has stopped.
    fn ending(&self) -> Option<String> {
        let m = self.machine.as_ref()?;
        let done = m.finished() && !matches!(self.running, Item::Prompt | Item::Learn);
        m.halt_reason().or_else(|| done.then(|| "The program has finished.".into()))
    }

    /// Is the picture twice as tall? Not beside a listing.
    fn stretched(&self) -> bool { self.tall && self.look.is_none() && self.overlay != Overlay::Rewind }

    /// There is no room for more lines when they are twice as tall.
    fn is_wide(&self) -> bool { !self.stretched() && self.machine.as_ref().is_some_and(|m| m.wide()) }

    /// Height of the C64's picture on the screen.
    fn picture_height(&self) -> isize {
        match (self.stretched(), self.is_wide()) {
            (true, _) => 2 * HEIGHT as isize,
            (_, true) => WHOLE as isize,
            _ => HEIGHT as isize,
        }
    }

    /// Where the line about the arrows is.
    fn stick_line(&self) -> (isize, isize) {
        let lh = self.screen.line_height(GlyphStyle::Small);
        let bottom = self.screen.size().y - lh - 6;
        (bottom - lh, bottom)
    }

    fn draw_stick(&self) {
        let (top, bottom) = self.stick_line();
        let text = match self.stick {
            _ if self.walking() => if self.pace.times == 0 { "f walks faster" } else { "f walks at a C64's own speed" }.to_string(),
            // Its keys are already the right ones.
            Stick::Keys if self.by().is_some() => String::new(),
            Stick::Keys => "F3 makes the arrows a joystick".to_string(),
            s => format!("Arrows: {}. Space fires. F3 changes", s.name()),
        };
        self.screen.fill(Point::new(0, top), Point::new(self.screen.size().x - 1, bottom - 1), PixelColor::Light);
        self.screen.para(top, bottom, GlyphStyle::Small, &text);
    }

    /// Name, what it is and the keys, in the space under the C64's screen.
    fn draw_info(&mut self, clear: bool) {
        self.glance = None;
        let mut y = self.picture_height();
        let size = self.screen.size();
        if clear {
            self.screen.fill(Point::new(0, y), Point::new(size.x - 1, size.y - 1), PixelColor::Light);
        }
        let mut title = self.name(self.running).unwrap_or_default().to_string();
        if let Some(g) = &self.guide {
            title = format!("{}. {}", g.number + 1, sentence(g.lesson.title));
        }
        let (about, keys) = match self.running {
            Item::Builtin(i) => (BUILTINS[i].about, BUILTINS[i].keys),
            Item::Imported(_) if self.has_tune() => (self.status.as_str(), "A tune that plays by itself. F4, then t, opens its notes."),
            Item::Imported(_) => (self.status.as_str(), "F1 and F2 are the C64's F1 and F3. The menu has the other keys, saving, and settings."),
            _ if self.has_roms => (
                "Type a line and press Enter. For a start: 10 PRINT \"HELLO \"; then 20 GOTO 10 and RUN.",
                "` is RUN/STOP, Backspace is DEL. F1 and F2 are the C64's F1 and F3; the menu has the other keys.",
            ),
            Item::Learn => ("This is one of the thirty programs, and you changed it. Go on as you like.", "F1 lists, F2 runs, ` stops. F4, then n, has the next program."),
            _ => (
                "Try 10 PRINT \"HELLO \"; then 20 GOTO 10 and RUN. Six programs are on the disk: LOAD \"$\",8 and LIST show their names.",
                "F1 lists, F2 runs, ` stops. Arrows go to any line: change it there and press Enter.",
            ),
        };
        // If BASIC stopped at something, what it means goes first.
        let step = self.guide.as_ref().map(|g| g.text());
        let (about, keys) = match &step {
            Some(s) => (s.as_str(), "F1 lists, F2 runs, ` stops. F4, then n, has the next program."),
            None => (about, keys),
        };
        // That it was stopped is no news to somebody who has been told to stop it.
        let stopped = step.is_some() && self.machine.as_ref().is_some_and(|m| matches!(m.trouble(), Some((Trouble::Stopped, _))));
        let advice = if stopped { None } else { self.machine.as_ref().and_then(|m| m.advice()) };
        self.told = self.machine.as_ref().and_then(|m| m.trouble());
        let about = advice.as_deref().unwrap_or(if self.tip.is_empty() { about } else { &self.tip });
        self.screen.footer(if self.warp { "F4 menu · as fast as it can" } else { "F4 menu" });
        self.draw_stick();
        let over = self.ending();
        let text = over.as_deref().unwrap_or(about);
        let bottom = self.stick_line().0;
        if self.tall {
            // Only the footer and the line about the arrows fit, unless it is over.
            if over.is_some() {
                self.screen.para(y, bottom + bottom - y, GlyphStyle::Small, text);
            }
            return;
        }
        y += 6;
        y += self.screen.text(y, GlyphStyle::Bold, &title) + 4;
        let lh = self.screen.line_height(GlyphStyle::Small);
        y = self.screen.para(y, y + 5 * lh, GlyphStyle::Small, text) + 6;
        y = self.screen.para(y, bottom, GlyphStyle::Small, keys);
        // The chips go below, if there is room.
        let top = self.glance_top();
        if self.below && over.is_none() && y <= top {
            self.screen.line(Point::new(6, top), Point::new(size.x - 7, top));
            for v in 0..3 {
                let y = top + 8 + v * ROW;
                self.screen.text_in(Point::new(6, y), Point::new(20, y + ROW), GlyphStyle::Small, &(v + 1).to_string());
                self.screen.frame(Point::new(20, y + 1), Point::new(23 + BAR, y + 10), 1);
            }
            let y = top + 10 + 3 * ROW;
            self.screen.text_in(Point::new(6, y), Point::new(60, y + ROW), GlyphStyle::Small, "Sprites");
            for n in 0..8 {
                self.screen.frame(Point::new(64 + n * 20, y), Point::new(76 + n * 20, y + 12), 1);
            }
            self.glance = Some(Glance::default());
            self.draw_glance();
        }
    }

    fn glance_top(&self) -> isize { self.stick_line().0 - 4 * ROW - 18 }

    /// Bring the voices and sprites under the picture up to date, painting only
    /// what changed. False if nothing did.
    fn draw_glance(&mut self) -> bool {
        let (Some(m), Some(old)) = (&self.machine, &self.glance) else { return false };
        let new = Glance::of(m);
        if new == *old {
            return false;
        }
        let (s, top) = (&self.screen, self.glance_top());
        let across = |level: u8| level as isize * BAR / 255;
        for (v, (new, old)) in new.voices.iter().zip(&old.voices).enumerate() {
            let y = top + 8 + v as isize * ROW;
            let (a, b) = (across(old.0), across(new.0));
            if a != b {
                let colour = if b > a { PixelColor::Dark } else { PixelColor::Light };
                s.fill(Point::new(22 + a.min(b), y + 3), Point::new(21 + a.max(b), y + 8), colour);
            }
            if new.1 != old.1 {
                s.fill(Point::new(30 + BAR, y - 2), Point::new(s.size().x - 1, y + ROW - 3), PixelColor::Light);
                s.text_in(Point::new(30 + BAR, y - 2), Point::new(s.size().x - 1, y + ROW - 2), GlyphStyle::Small, &new.1);
            }
        }
        let y = top + 10 + 3 * ROW;
        for n in (0..8).filter(|n| (new.sprites ^ old.sprites) >> n & 1 != 0) {
            let colour = if new.sprites >> n & 1 != 0 { PixelColor::Dark } else { PixelColor::Light };
            s.fill(Point::new(66 + n * 20, y + 2), Point::new(74 + n * 20, y + 10), colour);
        }
        self.glance = Some(new);
        true
    }

    fn draw_importing(&mut self) {
        let Some((code, wrong)) = self.importer.waiting() else { return };
        self.screen.clear();
        let top = self.screen.header("Import");
        let bottom = self.screen.footer("Backspace: cancel and stop listening");
        let (s, port) = (&self.screen, import::PORT);
        let y = s.para(top, bottom, GlyphStyle::Small, "One-time code:");
        let y = s.para(y, bottom, GlyphStyle::ExtraLarge, &code);
        let y = s.para(y, bottom, GlyphStyle::Small, "On a computer on the same network:");
        let command = format!("(echo {code}; echo game.prg; cat game.prg) | nc ADDRESS {port}");
        let y = s.para(y, bottom, GlyphStyle::Monospace, &command);
        let y = s.para(
            y,
            bottom,
            GlyphStyle::Small,
            &format!(
                "ADDRESS is this Precursor's: open the shell and type wlan status. The second echo is the name \
                 it gets here.\n\nPrograms: .prg and .p00. Disks: .d64. Tape archives: .t64. You pick from their \
                 programs here.\n\nROMs: use the name rom:basic, rom:kernal or rom:chargen (exactly 8192, 8192 and \
                 4096 bytes).\n\nWaits up to {} minutes. Not encrypted: the code and the file cross the network in \
                 plain text.",
                TIMEOUT_SECS / 60
            ),
        );
        if wrong > 0 {
            let left = MAX_ATTEMPTS.saturating_sub(wrong);
            let tries = if left == 1 { "try" } else { "tries" };
            let text = format!("A wrong code came. Nothing was stored. {left} {tries} left.");
            s.para(y + 6, bottom, GlyphStyle::Regular, &text);
        }
        self.flush_page();
    }

    /// Everything around the running program, and its picture.
    fn draw_running(&mut self) {
        if self.look.is_some() {
            self.draw_look(true);
            self.go_on();
            return;
        }
        let Some(m) = self.machine.as_ref() else { return };
        let (size, height) = (self.screen.size(), self.picture_height());
        let wide = self.is_wide();
        let fb = if wide { m.whole() } else { m.framebuffer() };
        // Start from the colour that most of the picture has.
        let light = fb.iter().map(|b| b.count_ones() as usize).sum::<usize>() > fb.len() * 4;
        let colour = if light { PixelColor::Light } else { PixelColor::Dark };
        self.screen.fill(Point::new(0, 0), Point::new(size.x - 1, height - 1), colour);
        self.painter.wiped(light);
        self.wide = wide;
        self.paint();
        self.over_shown = self.ending().is_some();
        self.draw_info(true);
        self.flush_page();
        self.go_on();
        self.shown = self.pace.then();
        self.pending = false;
    }

    /// Bring the picture on the screen up to date. False if it was.
    fn paint(&mut self) -> bool {
        let Some(m) = self.machine.as_ref() else { return false };
        let zoom = if self.stretched() { 2 } else { 1 };
        let sheet = self.sheet.as_ref().filter(|_| self.overlay == Overlay::None && self.look.as_ref().is_some_and(|l| l.page.is_sheet()));
        let bits = match sheet {
            Some(s) => &s.bits,
            None if self.wide => m.whole(),
            None => m.framebuffer(),
        };
        put(&self.screen, &mut self.painter, bits, 0, zoom)
    }
}

/// Capitals as a sentence has them. BASIC keeps its own.
fn sentence(title: &str) -> String {
    title.chars().enumerate().map(|(i, c)| if i == 0 { c } else { c.to_ascii_lowercase() }).collect()
}

/// A key, as the drawing and the tune screen want it.
fn press(key: Key) -> Option<Press> {
    Some(match key {
        Key::Up => Press::Up,
        Key::Down => Press::Down,
        Key::Left => Press::Left,
        Key::Right => Press::Right,
        Key::Enter => Press::Enter,
        Key::F(n) => Press::F(n),
        k if k.is_back() => Press::Back,
        Key::Char(c) => Press::Char(c),
        _ => return None,
    })
}

/// Paint what is different from what is on the screen, `top` below its upper end.
fn put(screen: &Screen, painter: &mut Painter, bits: &[u8], top: isize, zoom: isize) -> bool {
    let strokes = painter.paint(bits);
    if strokes.is_empty() {
        return false;
    }
    let left = (screen.size().x - WIDTH as isize) / 2;
    for (rects, light) in [(strokes.under, strokes.under_light), (strokes.over, !strokes.under_light)] {
        let points = rects.iter().map(|r| {
            (
                Point::new(left + r.x0 as isize, top + r.y0 as isize * zoom),
                Point::new(left + r.x1 as isize - 1, top + r.y1 as isize * zoom - 1),
            )
        });
        if !rects.is_empty() {
            screen.fill_rects(points, if light { PixelColor::Light } else { PixelColor::Dark });
        }
    }
    true
}
