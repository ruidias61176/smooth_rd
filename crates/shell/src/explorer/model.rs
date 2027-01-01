//! What the file window shows and what comes of clicks and keys. It draws nothing and waits for nothing: slow things go to
//! threads, and whatever opens a loop of its own (menus, dragging) is left in `after` for the window.
use super::work::{self, Msg, Pin};
use smooth_compose::painter::Shared;
use smooth_compose::Bitmap;
use smooth_core::color::Palette;
use smooth_core::config::Config;
use smooth_core::edit::{Move, TextBox};
use smooth_core::folders::{self as f, Done, Entry, Kept, Picks, Step};
use smooth_core::i18n::{plural, tr};
use smooth_core::Rect;
use smooth_platform::fileops::Op;
use smooth_platform::folder::{Drive, Peek, Watch};
use smooth_platform::Post;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Columns,
    /// Two folders side by side, for moving things about.
    Two,
    Grid,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub at: String,
    /// Where the columns and the path begin: the folder one came in by.
    pub top: String,
    pub picks: Picks,
    pub back: Vec<String>,
    pub forward: Vec<String>,
}
impl Place {
    pub fn new(at: &str) -> Self {
        Self { at: at.into(), ..Default::default() }
    }
    fn go(&mut self, to: &str) {
        if !f::same(&self.at, to) {
            self.back.push(std::mem::replace(&mut self.at, to.into()));
            self.forward.clear();
        }
        self.picks = Picks::default();
    }
}

/// A search below a folder. What is found goes by its path from there.
pub struct Seek {
    pub query: String,
    pub found: Vec<Entry>,
    pub done: bool,
    stop: Arc<AtomicBool>,
}
impl Drop for Seek {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

pub struct Tab {
    pub places: [Place; 2],
    pub side: usize,
    pub mode: Mode,
    pub seek: Option<Seek>,
}
impl Tab {
    fn new(at: &str) -> Self {
        Self { places: [Place::new(at), Place::default()], side: 0, mode: Mode::Columns, seek: None }
    }
    pub fn place(&self) -> &Place {
        &self.places[self.side]
    }
    fn place_mut(&mut self) -> &mut Place {
        &mut self.places[self.side]
    }
}

pub enum Look {
    Reading,
    Ready,
    Failed(String),
}
pub struct Listing {
    pub all: Vec<Entry>,
    pub look: Look,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    Seek,
    Path,
    /// The name it has now, in the folder in front.
    Rename(String),
}

pub struct Busy {
    pub what: String,
    pub part: f32,
    pub stop: Arc<AtomicBool>,
}

/// What can be pointed at.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    /// Moves the window.
    Caption,
    Minimise,
    Maximise,
    Close,
    Tab(usize),
    CloseTab(usize),
    NewTab,
    Back,
    Forward,
    Up,
    Crumb(usize, String),
    /// The empty part of the path: type one.
    PathBar,
    Mode(Mode),
    Seek,
    EndSeek,
    Side(String, bool),
    /// Which list, the folder it shows, the name.
    Row(usize, String, String),
    Space(usize, String),
    Sort(f::By),
    Open,
    Pin,
    Properties,
    /// The edge of the column that shows a file.
    Edge,
    Stop,
    Undo,
    /// The name being changed.
    Name,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub r: Rect,
    pub hit: Hit,
}

/// What the window does once nothing is in the middle of anything.
#[derive(Clone, Debug, PartialEq)]
pub enum After {
    Close,
    Minimise,
    Zoom,
    MenuFiles(Vec<String>),
    MenuSpace(String),
    MenuSide(String),
    Drag(Vec<String>),
    /// The second one: cut.
    Copy(Vec<String>, bool),
    /// Into this folder.
    Paste(String),
    CopyText(String),
    PasteText,
    Properties(Vec<String>),
    /// To the island of files on the bar.
    Pin(Vec<String>),
}

pub struct Press {
    pub hit: Hit,
    pub at: (f32, f32),
    /// Choose only this one when the button is let go: it was one of several.
    alone: bool,
}

/// Something to say at the bottom.
pub struct Note {
    pub text: String,
    pub bad: bool,
    pub until: Instant,
}

pub struct Model {
    pub pal: Palette,
    pub h24: bool,
    pub cfg: Config,
    pub kept: Kept,
    pub tabs: Vec<Tab>,
    pub tab: usize,
    /// By path in small letters.
    pub dirs: HashMap<String, Listing>,
    pub drives: Vec<Drive>,
    pub usual: Vec<String>,
    /// The files on the bar.
    pub on_bar: Vec<Pin>,
    /// Folders Windows calls something else than they are called.
    pub names: HashMap<String, String>,
    pub field: Option<(Field, TextBox)>,
    pub hover: Option<Hit>,
    pub press: Option<Press>,
    pub spots: Vec<Spot>,
    /// How wide the column for a file is now.
    pub preview: std::cell::Cell<f32>,
    pub mouse: Option<(f32, f32)>,
    /// Where dragged things would go.
    pub drop: Option<String>,
    pub busy: Option<Busy>,
    pub undo: Vec<Done>,
    pub note: Option<Note>,
    pub cut: HashSet<String>,
    pub peek: Option<(String, Option<Seen>)>,
    pub facts: (String, Vec<(String, String)>),
    pub pics: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<Vec<String>>,
    pub scroll: RefCell<HashMap<String, f32>>,
    /// Bring the chosen row into view with the next picture.
    pub follow: Cell<bool>,
    /// How many are side by side in the grid.
    pub across: Cell<usize>,
    pub after: Vec<After>,
    pub dirty: bool,
    pub active: bool,
    pub full: bool,
    typed: (String, Option<Instant>),
    /// Choose these when the folder has been read; the second one: change its name at once.
    choose: Option<(String, Vec<String>, bool)>,
    /// The next menu line for a new folder is waiting for it.
    fresh: bool,
    turn: u64,
    watch: Option<(Vec<String>, Option<Watch>)>,
    pub sh: Rc<Shared>,
    pub post: Post<Msg>,
    peeker: Option<std::sync::mpsc::Sender<(String, Entry)>>,
}

/// What can be drawn of a file.
pub enum Seen {
    Picture(Rc<Bitmap>),
    Text(Vec<String>),
    Icon(Rc<Bitmap>),
    Nothing,
}

const NOTE: Duration = Duration::from_secs(8);

fn small(p: &str) -> String {
    p.to_lowercase()
}
fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

impl Model {
    pub fn new(pal: Palette, h24: bool, cfg: Config, kept: Kept, sh: Rc<Shared>, post: Post<Msg>, live: bool) -> Self {
        Self {
            pal,
            h24,
            cfg,
            kept,
            tabs: vec![],
            tab: 0,
            dirs: HashMap::new(),
            drives: vec![],
            usual: vec![],
            on_bar: vec![],
            names: HashMap::new(),
            field: None,
            hover: None,
            press: None,
            spots: vec![],
            preview: std::cell::Cell::new(0.0),
            mouse: None,
            drop: None,
            busy: None,
            undo: vec![],
            note: None,
            cut: HashSet::new(),
            peek: None,
            facts: Default::default(),
            pics: Default::default(),
            wanted: Default::default(),
            scroll: Default::default(),
            follow: Cell::new(false),
            across: Cell::new(1),
            after: vec![],
            dirty: true,
            active: true,
            full: false,
            typed: (String::new(), None),
            choose: None,
            fresh: false,
            turn: 0,
            watch: None,
            sh,
            peeker: live.then(|| work::peeker(post.clone())),
            post,
        }
    }

    // Reading the state.

    pub fn t(&self) -> &Tab {
        &self.tabs[self.tab]
    }
    fn t_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.tab]
    }
    pub fn favourites(&self) -> &[String] {
        self.kept.favourites.as_deref().unwrap_or(&self.usual)
    }
    pub fn listing(&self, dir: &str) -> Option<&Listing> {
        self.dirs.get(&small(dir))
    }
    pub fn seeking(&self, dir: &str) -> Option<&Seek> {
        let t = self.t();
        t.seek.as_ref().filter(|_| f::same(&t.place().at, dir))
    }
    /// What is in the list of this folder, as it is shown.
    pub fn list(&self, dir: &str) -> &[Entry] {
        match self.seeking(dir) {
            Some(s) => &s.found,
            None => self.listing(dir).map_or(&[], |l| &l.all),
        }
    }
    pub fn entry(&self, dir: &str, name: &str) -> Option<&Entry> {
        self.list(dir).iter().find(|e| e.name == name)
    }
    /// The one thing that is chosen, if it is one.
    pub fn single(&self) -> Option<(&Entry, String)> {
        let p = self.t().place();
        let e = self.entry(&p.at, p.picks.single()?)?;
        Some((e, f::join(&p.at, &e.name)))
    }
    pub fn chosen(&self) -> Vec<String> {
        let p = self.t().place();
        p.picks.iter().map(|n| f::join(&p.at, n)).collect()
    }
    /// The folders of the columns, from the drive to what is open in the last one.
    pub fn columns(&self) -> Vec<String> {
        let t = self.t();
        let mut v = f::chain_from(&self.top(t.place()), &t.place().at);
        if t.seek.is_none() {
            if let Some((_, p)) = self.single().filter(|s| s.0.folder) {
                v.push(p);
            }
        }
        v
    }
    pub fn top(&self, p: &Place) -> String {
        if !p.top.is_empty() && f::within(&p.at, &p.top) {
            p.top.clone()
        } else {
            self.home_place(&p.at)
        }
    }
    /// The nearest of the places at the side that this folder is in, or its drive.
    fn home_place(&self, at: &str) -> String {
        let bar = self.on_bar.iter().filter(|b| b.folder).map(|b| &b.path);
        let near = self.favourites().iter().chain(&self.usual).chain(bar).filter(|p| f::within(at, p)).max_by_key(|p| p.len());
        near.cloned().unwrap_or_else(|| f::chain(at).swap_remove(0))
    }
    /// Go there and begin there.
    fn enter(&mut self, path: &str) {
        self.go(path);
        let p = self.t_mut().place_mut();
        p.top = p.at.clone();
    }
    pub fn shown_name(&self, path: &str) -> String {
        self.names.get(&small(path)).cloned().unwrap_or_else(|| f::name(path).to_string())
    }
    fn visible(&self) -> Vec<String> {
        let Some(t) = self.tabs.get(self.tab) else { return vec![] };
        match t.mode {
            Mode::Columns => self.columns(),
            Mode::Two => t.places.iter().map(|p| p.at.clone()).collect(),
            Mode::Grid => vec![t.place().at.clone()],
        }
    }

    // Changing it.

    pub fn say(&mut self, text: &str, bad: bool) {
        self.note = Some(Note { text: text.into(), bad, until: Instant::now() + NOTE });
        self.dirty = true;
    }
    pub fn go(&mut self, to: &str) {
        let to = f::tidy(to);
        if to.is_empty() {
            return;
        }
        self.end_seek();
        self.field = None;
        self.t_mut().place_mut().go(&to);
        self.dirty = true;
    }
    pub fn add_tab(&mut self, at: &str) {
        let at = f::tidy(at);
        if let Some(i) = self.tabs.iter().position(|t| f::same(&t.place().at, &at)) {
            self.turn_to(i);
        } else {
            self.tabs.push(Tab::new(&at));
            self.turn_to(self.tabs.len() - 1);
        }
    }
    pub fn turn_to(&mut self, i: usize) {
        self.field = None;
        self.tab = i.min(self.tabs.len().saturating_sub(1));
        self.follow.set(true);
        self.dirty = true;
    }
    fn close_tab(&mut self, i: usize) {
        if self.tabs.len() == 1 {
            return self.after.push(After::Close);
        }
        self.tabs.remove(i);
        let at = if self.tab > i { self.tab - 1 } else { self.tab };
        self.turn_to(at);
    }
    fn history(&mut self, back: bool) {
        self.end_seek();
        let p = self.t_mut().place_mut();
        let from = if back { &mut p.back } else { &mut p.forward };
        let Some(to) = from.pop() else { return };
        let was = std::mem::replace(&mut p.at, to);
        // Coming out of a folder, it is what one was at.
        p.picks = if f::parent(&was).is_some_and(|x| f::same(x, &p.at)) { Picks::one(f::name(&was)) } else { Picks::default() };
        if back { &mut p.forward } else { &mut p.back }.push(was);
        self.follow.set(true);
        self.dirty = true;
    }
    fn up(&mut self) {
        let at = self.t().place().at.clone();
        if let Some(dir) = f::parent(&at).map(str::to_string) {
            let inside = f::within(&dir, &self.top(self.t().place()));
            self.go(&dir);
            if !inside {
                self.t_mut().place_mut().top = dir;
            }
            self.t_mut().place_mut().picks = Picks::one(f::name(&at));
            self.follow.set(true);
        }
    }
    fn mode(&mut self, m: Mode) {
        self.end_seek();
        let open = self.columns().pop().filter(|_| m == Mode::Two);
        let next = self.favourites().iter().find(|x| !f::same(x, &self.tabs[self.tab].place().at)).cloned();
        let t = self.t_mut();
        if t.mode == m {
            return;
        }
        if m == Mode::Two && t.places[1].at.is_empty() {
            // The folder that is open goes to the right when it is another one, so that the two of them are there at once.
            t.places[1] = Place::new(&open.filter(|o| !f::same(o, &t.places[0].at)).or(next).unwrap_or_else(|| t.places[0].at.clone()));
        }
        if t.mode == Mode::Two && t.side == 1 {
            // Whatever one was working in stays in front.
            t.places.swap(0, 1);
        }
        (t.mode, t.side) = (m, 0);
        self.follow.set(true);
        self.dirty = true;
    }
    fn end_seek(&mut self) {
        if self.t_mut().seek.take().is_some() {
            self.t_mut().place_mut().picks = Picks::default();
            self.dirty = true;
        }
        if matches!(self.field, Some((Field::Seek, _))) {
            self.field = None;
        }
    }
    fn seek(&mut self, q: String) {
        if q.trim().is_empty() {
            self.t_mut().seek = None;
            return;
        }
        if self.t().seek.as_ref().is_some_and(|s| s.query == q) {
            return;
        }
        let at = self.t().place().at.clone();
        // Those in the folder itself are there at once.
        let found: Vec<Entry> = self.listing(&at).map_or(vec![], |l| l.all.iter().filter(|e| f::matches(&e.name, &q)).cloned().collect());
        let stop = Arc::new(AtomicBool::new(false));
        work::seek(self.post.clone(), at, q.clone(), self.kept.hidden, stop.clone());
        let t = self.t_mut();
        t.place_mut().picks = Picks::default();
        t.seek = Some(Seek { query: q, found, done: false, stop });
    }
    fn pick_soon(&mut self, dir: String, names: Vec<String>, rename: bool) {
        self.choose = Some((dir.clone(), names, rename));
        self.chosen_now(&dir);
        self.reread(&dir);
    }
    fn chosen_now(&mut self, dir: &str) {
        let Some((d, names, rename)) = self.choose.clone().filter(|c| f::same(&c.0, dir)) else { return };
        let there: Vec<String> = self.listing(&d).map_or(vec![], |l| l.all.iter().filter(|e| names.iter().any(|n| f::same(n, &e.name))).map(|e| e.name.clone()).collect());
        if there.is_empty() {
            return;
        }
        self.choose = None;
        if f::same(&self.t().place().at, &d) && self.t().seek.is_none() {
            let first = there[0].clone();
            self.t_mut().place_mut().picks = Picks::many(there);
            self.follow.set(true);
            if rename {
                self.rename(&first);
            }
        }
    }
    pub fn rename(&mut self, name: &str) {
        let folder = self.entry(&self.t().place().at, name).is_some_and(|e| e.folder);
        let shown = f::name(name).to_string();
        let mut t = TextBox::new(&shown);
        t.select_all();
        if !folder {
            // The ending says what it is, and seldom changes.
            t.anchor = 0;
            t.caret = f::split(&shown).0.chars().count();
        }
        self.field = Some((Field::Rename(name.into()), t));
        self.follow.set(true);
        self.dirty = true;
    }
    fn commit(&mut self) {
        let Some((field, t)) = self.field.take() else { return };
        self.dirty = true;
        match field {
            Field::Seek => {
                // The keyboard goes to what was found.
                let at = self.t().place().at.clone();
                let list = self.list(&at).to_vec();
                self.t_mut().place_mut().picks.step(&list, Step::First, false);
            }
            Field::Path => {
                let p = f::tidy(&t.text);
                let full = if p.contains(':') || p.starts_with("\\\\") { p } else { f::join(&self.t().place().at, &p) };
                work::look_at(self.post.clone(), full, false);
            }
            Field::Rename(old) => {
                let new = t.text.trim().trim_end_matches('.').to_string();
                if new == f::name(&old) || new.is_empty() {
                    return;
                }
                if !f::valid(&new) {
                    return self.say(&format!("{} \\ / : * ? \" < > |", tr("A name cannot have any of these:")), true);
                }
                let path = f::join(&self.t().place().at, &old);
                self.start(Op::Rename(path, new), String::new());
            }
        }
    }
    /// Read a folder again if it is one of those on hand.
    pub fn reread(&mut self, dir: &str) {
        if self.dirs.contains_key(&small(dir)) {
            work::read(self.post.clone(), dir.into(), self.kept.hidden);
        }
    }
    pub fn refresh(&mut self) {
        for d in self.visible() {
            self.reread(&d);
        }
        work::sides(self.post.clone());
    }

    // Work on files.

    pub fn start(&mut self, op: Op, what: String) {
        if self.busy.is_some() {
            return self.say(tr("Something else is still being done"), true);
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.busy = Some(Busy { what, part: 0.0, stop: stop.clone() });
        self.note = None;
        self.turn += 1;
        work::perform(self.post.clone(), op, stop, self.turn);
        self.dirty = true;
    }
    pub fn send(&mut self, files: Vec<String>, to: &str, copy: bool) {
        let inside = |p: &String| f::within(to, p);
        if files.iter().any(inside) {
            return self.say(tr("A folder cannot go into itself"), true);
        }
        let files: Vec<String> = files.into_iter().filter(|p| copy || !f::parent(p).is_some_and(|d| f::same(d, to))).collect();
        if files.is_empty() {
            return;
        }
        let n = files_word(files.len());
        let what = if copy { tr("Copying {} to") } else { tr("Moving {} to") }.replace("{}", &n) + " " + &self.shown_name(to);
        self.start(if copy { Op::Copy(files, to.into()) } else { Op::Move(files, to.into()) }, what);
    }
    fn delete(&mut self, for_good: bool) {
        let v = self.chosen();
        if v.is_empty() {
            return;
        }
        self.start(if for_good { Op::Erase(v) } else { Op::Bin(v) }, tr("Deleting").into());
    }
    pub fn new_folder(&mut self) {
        self.end_seek();
        let at = self.t().place().at.clone();
        self.fresh = true;
        self.start(Op::NewFolder(at, tr("New folder").into()), String::new());
    }
    pub fn put_back(&mut self) {
        if self.busy.is_some() {
            return;
        }
        match self.undo.pop() {
            Some(d) => self.start(Op::Undo(d), tr("Putting back").into()),
            None => self.say(tr("There is nothing to undo"), false),
        }
    }
    fn finished(&mut self, op: Op, r: Result<Option<Done>, String>) {
        self.busy = None;
        self.dirty = true;
        let fresh = std::mem::take(&mut self.fresh);
        let dirs: Vec<String> = match &op {
            Op::Copy(v, to) | Op::Move(v, to) => v.iter().filter_map(|p| f::parent(p)).map(str::to_string).chain([to.clone()]).collect(),
            Op::Bin(v) | Op::Erase(v) => v.iter().filter_map(|p| f::parent(p)).map(str::to_string).collect(),
            Op::Rename(p, _) => f::parent(p).map(str::to_string).into_iter().collect(),
            Op::NewFolder(d, _) => vec![d.clone()],
            Op::Undo(d) => {
                let of = |v: &[String]| v.iter().filter_map(|p| f::parent(p)).map(str::to_string).collect::<Vec<_>>();
                match d {
                    Done::Made(v) => of(v),
                    Done::Moved(v) => v.iter().flat_map(|(a, b)| of(&[a.clone(), b.clone()])).collect(),
                    Done::Binned(v) => v.iter().flat_map(|(a, _)| of(std::slice::from_ref(a))).collect(),
                }
            }
        };
        let mut seen = HashSet::new();
        for d in dirs.iter().filter(|d| seen.insert(small(d))) {
            self.reread(d);
        }
        if let Some(s) = self.t().seek.as_ref().map(|s| s.query.clone()) {
            // What was found may have gone or be called something else.
            self.t_mut().seek = None;
            self.seek(s);
        }
        let done = match r {
            Err(e) => return self.say(&e, true),
            Ok(None) => return,
            Ok(Some(d)) => d,
        };
        let names = |v: Vec<String>| v.iter().map(|p| f::name(p).to_string()).collect::<Vec<_>>();
        let text = match (&op, &done) {
            (Op::NewFolder(d, _), Done::Made(v)) => {
                self.pick_soon(d.clone(), names(v.clone()), fresh);
                String::new()
            }
            (Op::Rename(..), Done::Moved(v)) => {
                // The folder as it was asked for; Windows may write it another way.
                if let Some(d) = dirs.first().cloned() {
                    self.follow_moved(v);
                    self.pick_soon(d, names(v.iter().map(|p| p.1.clone()).collect()), false);
                }
                tr("Renamed").into()
            }
            (Op::Copy(_, to), Done::Made(v)) => {
                self.pick_soon(to.clone(), names(v.clone()), false);
                format!("{}: {}", tr("Copied"), files_word(v.len()))
            }
            (_, Done::Moved(v)) => {
                self.follow_moved(v);
                if let Op::Move(_, to) = &op {
                    self.pick_soon(to.clone(), names(v.iter().map(|p| p.1.clone()).collect()), false);
                }
                format!("{}: {}", tr("Moved"), files_word(v.len()))
            }
            (_, Done::Binned(v)) => format!("{}: {}", tr("In the Recycle Bin"), files_word(v.len())),
            _ => String::new(),
        };
        self.undo.push(done);
        if self.undo.len() > 50 {
            self.undo.remove(0);
        }
        if !text.is_empty() {
            self.say(&text, false);
        }
    }
    /// Favourites and colours go with a folder that was moved or got another name.
    fn follow_moved(&mut self, v: &[(String, String)]) {
        for (from, to) in v {
            let new = |p: &str| f::within(p, from).then(|| format!("{to}{}", &p[from.len().min(p.len())..]));
            for x in self.kept.favourites.iter_mut().flatten() {
                if let Some(n) = new(x) {
                    *x = n;
                }
            }
            let old = std::mem::take(&mut self.kept.colours);
            self.kept.colours = old.into_iter().map(|(k, c)| (new(&k).map_or(k, |n| small(&n)), c)).collect();
            let old = std::mem::take(&mut self.kept.icons);
            self.kept.icons = old.into_iter().map(|(k, i)| (new(&k).map_or(k, |n| small(&n)), i)).collect();
        }
    }

    // What happened.

    pub fn hear(&mut self, m: Msg) {
        self.dirty = true;
        match m {
            Msg::Read(dir, r) => {
                let Some(l) = self.dirs.get_mut(&small(&dir)) else { return };
                match r {
                    Ok(mut v) => {
                        f::sort(&mut v, self.kept.by, self.kept.down);
                        *l = Listing { all: v, look: Look::Ready };
                    }
                    Err(e) => *l = Listing { all: vec![], look: Look::Failed(e) },
                }
                let all = &l.all;
                for (i, t) in self.tabs.iter_mut().enumerate() {
                    if i == self.tab && t.seek.is_some() {
                        continue;
                    }
                    t.places.iter_mut().filter(|p| f::same(&p.at, &dir)).for_each(|p| p.picks.keep(all));
                }
                if let Some((Field::Rename(n), _)) = &self.field {
                    if f::same(&self.t().place().at, &dir) && self.entry(&dir, n).is_none() {
                        self.field = None;
                    }
                }
                self.chosen_now(&dir);
            }
            Msg::Changed(dir) => self.reread(&dir),
            Msg::Sides { drives, usual, bar, names } => {
                self.drives = drives;
                self.usual = usual;
                self.on_bar = bar;
                self.names = names;
                if self.tabs.is_empty() {
                    let first = self.usual.first().cloned().unwrap_or_else(|| r"C:\".into());
                    self.add_tab(&first);
                }
            }
            Msg::Found(q, v, done) => {
                if let Some(s) = self.tabs.get_mut(self.tab).and_then(|t| t.seek.as_mut()).filter(|s| s.query == q) {
                    let have: HashSet<&str> = s.found.iter().map(|e| e.name.as_str()).collect();
                    let new: Vec<Entry> = v.into_iter().filter(|e| !have.contains(e.name.as_str())).collect();
                    s.found.extend(new);
                    s.done = done;
                }
            }
            Msg::Part(turn, x) => {
                if let Some(b) = self.busy.as_mut().filter(|_| turn == self.turn) {
                    b.part = x;
                }
            }
            Msg::Done(turn, op, r) => {
                if turn == self.turn {
                    self.finished(op, r);
                }
            }
            Msg::Peek(p, k) => {
                if let Some(x) = self.peek.as_mut().filter(|x| x.0 == p) {
                    let b = |p: smooth_platform::image::Pixels| Bitmap::new(p.w, p.h, p.bgra);
                    x.1 = Some(match k {
                        Peek::Picture(p) => Seen::Picture(b(p)),
                        Peek::Icon(p) => Seen::Icon(b(p)),
                        Peek::Text(t) => Seen::Text(t),
                        Peek::Nothing => Seen::Nothing,
                    });
                }
            }
            Msg::Facts(p, f) => self.facts = (p, f),
            Msg::Pic(k, p) => {
                self.pics.borrow_mut().insert(k, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
            }
            Msg::Icon(p, file) => self.set_icon(&p, Some(file)),
            Msg::NoPic(k) => drop(self.pics.borrow_mut().entry(k).or_insert(None)),
            Msg::Go(p) => self.go(&p),
            Msg::Tab(dir, name) => {
                let n = self.tabs.len();
                self.add_tab(&dir);
                if self.tabs.len() > n {
                    let p = self.t_mut().place_mut();
                    p.top = p.at.clone();
                }
                if let Some(n) = name {
                    self.pick_soon(dir, vec![n], false);
                }
            }
            Msg::Lost(p) => self.say(&format!("{}: {p}", tr("There is nothing at")), true),
            Msg::Look(pal, h24, cfg) => {
                self.kept.accent = pal.accent.hex();
                (self.pal, self.h24, self.cfg) = (*pal, h24, *cfg);
            }
        }
    }
    /// After every event: read what has come into view, let go of the rest.
    pub fn settle(&mut self) {
        if self.tabs.is_empty() {
            return;
        }
        // Kept from here on, so that walking into another of the places at the side does not move the beginning.
        if !self.usual.is_empty() {
            for i in 0..2 {
                let p = &self.t().places[i];
                if !p.at.is_empty() {
                    let top = self.top(p);
                    self.t_mut().places[i].top = top;
                }
            }
        }
        let show = self.visible();
        for d in &show {
            if !d.is_empty() && !self.dirs.contains_key(&small(d)) {
                self.dirs.insert(small(d), Listing { all: vec![], look: Look::Reading });
                work::read(self.post.clone(), d.clone(), self.kept.hidden);
            }
        }
        let mut keep: HashSet<String> = show.iter().map(|d| small(d)).collect();
        keep.extend(self.tabs.iter().flat_map(|t| t.places.iter().map(|p| small(&p.at))));
        self.dirs.retain(|k, _| keep.contains(k));
        if self.peeker.is_some() && self.watch.as_ref().is_none_or(|w| w.0 != show) {
            let post = self.post.clone();
            let w = smooth_platform::folder::watch(&show, Arc::new(move |d| post(Msg::Changed(d))));
            self.watch = Some((show, w));
        }
        let want = self.single().map(|(e, p)| (p, e.clone()));
        let key = |p: &str, e: &Entry| format!("{p}|{}", e.changed);
        let now = want.as_ref().map(|(p, e)| key(p, e));
        if now != self.peek.as_ref().map(|p| p.0.clone()) {
            self.peek = now.map(|k| (k, None));
            if let (Some((p, e)), Some(tx)) = (want, &self.peeker) {
                let _ = tx.send((p, e));
            }
        }
        if self.note.as_ref().is_some_and(|n| n.until <= Instant::now()) {
            self.note = None;
            self.dirty = true;
        }
    }

    // The mouse.

    pub fn hit(&self, x: f32, y: f32) -> Option<&Hit> {
        self.spots.iter().rev().find(|s| s.r.contains(x, y)).map(|s| &s.hit)
    }
    pub fn move_to(&mut self, at: Option<(f32, f32)>) {
        self.mouse = at;
        let now = at.and_then(|(x, y)| self.hit(x, y)).cloned();
        if now != self.hover {
            self.hover = now;
            self.dirty = true;
        }
        let Some((x, y)) = at else { return };
        let Some(p) = &self.press else { return };
        if p.hit == Hit::Edge {
            if let Some(s) = self.spots.iter().find(|s| s.hit == Hit::Edge) {
                self.kept.preview = (s.r.cx() + self.preview.get() - x).max(1.0);
            }
            self.dirty = true;
            return;
        }
        if (x - p.at.0).abs().max((y - p.at.1).abs()) < 6.0 {
            return;
        }
        match &p.hit {
            Hit::Row(_, dir, name) if self.field.is_none() => {
                let (dir, name) = (dir.clone(), name.clone());
                self.press = None;
                let files = if f::same(&dir, &self.t().place().at) && self.t().place().picks.has(&name) { self.chosen() } else { vec![f::join(&dir, &name)] };
                self.after.push(After::Drag(files));
            }
            Hit::Side(path, _) => {
                let v = vec![path.clone()];
                self.press = None;
                self.after.push(After::Drag(v));
            }
            _ => {}
        }
        if let Some((_, _)) = self.press.as_ref().filter(|p| matches!(p.hit, Hit::Seek | Hit::PathBar | Hit::Name)).map(|p| p.at) {
            self.caret_to(x, true);
        }
    }
    /// The text of the field begins at this point.
    fn caret_to(&mut self, x: f32, select: bool) {
        let spot = self.spots.iter().rev().find(|s| match self.field {
            Some((Field::Seek, _)) => s.hit == Hit::Seek,
            Some((Field::Path, _)) => s.hit == Hit::PathBar,
            Some((Field::Rename(_), _)) => s.hit == Hit::Name,
            None => false,
        });
        let Some(left) = spot.map(|s| s.r.x + super::view::inset(&s.hit)) else { return };
        let sh = self.sh.clone();
        if let Some((_, t)) = &mut self.field {
            t.place(sh.char_at(&t.text, super::view::TEXT, 400, x - left), select);
            self.dirty = true;
        }
    }
    /// A pick in a list makes its folder the one in front.
    fn front(&mut self, list: usize, dir: &str) {
        let t = self.t_mut();
        if t.mode == Mode::Two {
            t.side = list.min(1);
        } else if !f::same(&t.place().at, dir) {
            t.place_mut().go(dir);
        }
    }
    pub fn press(&mut self, x: f32, y: f32, double: bool) {
        self.dirty = true;
        let Some(hit) = self.hit(x, y).cloned() else { return };
        // A click anywhere else keeps the new name, as in Explorer.
        let stays = matches!((&self.field, &hit), (Some((Field::Seek, _)), Hit::Seek) | (Some((Field::Path, _)), Hit::PathBar) | (Some((Field::Rename(_), _)), Hit::Name));
        if self.field.is_some() && !stays {
            match self.field {
                Some((Field::Rename(_), _)) => self.commit(),
                _ => self.field = None,
            }
        }
        let mut alone = false;
        match &hit {
            Hit::Row(list, dir, name) => {
                let (list, dir, name) = (*list, dir.clone(), name.clone());
                if double {
                    self.front(list, &dir);
                    self.t_mut().place_mut().picks = Picks::one(&name);
                    return self.open_chosen();
                }
                self.front(list, &dir);
                let all = self.list(&dir).to_vec();
                let p = &mut self.t_mut().place_mut().picks;
                if held(VK_SHIFT) {
                    p.stretch(&all, &name);
                } else if held(VK_CONTROL) {
                    p.toggle(&name);
                } else if !p.has(&name) {
                    *p = Picks::one(&name);
                } else {
                    alone = true;
                }
            }
            Hit::Space(list, dir) => {
                let (list, dir) = (*list, dir.clone());
                self.front(list, &dir);
                self.t_mut().place_mut().picks = Picks::default();
            }
            Hit::Seek if !stays => {
                let q = self.t().seek.as_ref().map_or("", |s| &s.query).to_string();
                self.field = Some((Field::Seek, TextBox::new(&q)));
            }
            Hit::PathBar if !stays => self.type_path(),
            Hit::Seek | Hit::PathBar | Hit::Name => {
                if double {
                    if let Some((_, t)) = &mut self.field {
                        t.select_all();
                    }
                } else {
                    self.caret_to(x, false);
                }
            }
            Hit::Tab(i) => self.turn_to(*i),
            // Back to how it was.
            Hit::Edge if double => self.kept.preview = 0.0,
            _ => {}
        }
        self.press = Some(Press { hit, at: (x, y), alone });
    }
    fn type_path(&mut self) {
        let mut t = TextBox::new(&self.t().place().at);
        t.select_all();
        self.field = Some((Field::Path, t));
        self.dirty = true;
    }
    pub fn release(&mut self, x: f32, y: f32) {
        self.dirty = true;
        let Some(p) = self.press.take() else { return };
        if self.hit(x, y) != Some(&p.hit) {
            return;
        }
        match p.hit {
            Hit::Row(_, _, name) if p.alone => self.t_mut().place_mut().picks = Picks::one(&name),
            Hit::Minimise => self.after.push(After::Minimise),
            Hit::Maximise => self.after.push(After::Zoom),
            Hit::Close => self.after.push(After::Close),
            Hit::CloseTab(i) => self.close_tab(i),
            Hit::NewTab => self.new_tab(),
            Hit::Back => self.history(true),
            Hit::Forward => self.history(false),
            Hit::Up => self.up(),
            Hit::Crumb(side, path) => {
                if self.t().mode == Mode::Two {
                    self.t_mut().side = side.min(1);
                }
                self.go(&path);
            }
            Hit::Mode(m) => self.mode(m),
            Hit::EndSeek => self.end_seek(),
            Hit::Side(path, folder) => {
                if folder {
                    self.enter(&path);
                } else {
                    work::open(self.post.clone(), path);
                }
            }
            Hit::Sort(by) => self.sort(by),
            Hit::Open => self.open_chosen(),
            Hit::Pin => {
                let v = self.chosen();
                self.after.push(After::Pin(v));
            }
            Hit::Properties => {
                let v = self.chosen();
                self.after.push(After::Properties(v));
            }
            Hit::Stop => {
                if let Some(b) = &self.busy {
                    b.stop.store(true, Relaxed);
                }
            }
            Hit::Undo => self.put_back(),
            _ => {}
        }
    }
    fn new_tab(&mut self) {
        let at = self.favourites().first().cloned().unwrap_or_else(|| self.t().place().at.clone());
        self.tabs.push(Tab::new(&at));
        self.turn_to(self.tabs.len() - 1);
    }
    pub fn middle(&mut self, x: f32, y: f32) {
        match self.hit(x, y).cloned() {
            Some(Hit::Tab(i) | Hit::CloseTab(i)) => self.close_tab(i),
            Some(Hit::Side(p, true)) => self.add_tab(&p),
            Some(Hit::Row(_, dir, name)) if self.entry(&dir, &name).is_some_and(|e| e.folder) => self.add_tab(&f::join(&dir, &name)),
            _ => {}
        }
    }
    pub fn right(&mut self, x: f32, y: f32) {
        self.dirty = true;
        if matches!(self.field, Some((Field::Rename(_), _))) {
            self.commit();
        }
        match self.hit(x, y).cloned() {
            Some(Hit::Row(list, dir, name)) => {
                self.front(list, &dir);
                let p = &mut self.t_mut().place_mut().picks;
                if !p.has(&name) {
                    *p = Picks::one(&name);
                }
                let v = self.chosen();
                self.after.push(After::MenuFiles(v));
            }
            Some(Hit::Space(list, dir)) => {
                self.front(list, &dir);
                self.t_mut().place_mut().picks = Picks::default();
                self.after.push(After::MenuSpace(dir));
            }
            Some(Hit::Side(p, true)) => self.after.push(After::MenuSide(p)),
            _ => {}
        }
    }
    /// Turned up is positive.
    pub fn wheel(&mut self, by: f32, x: f32, y: f32) {
        if let Some(Hit::Row(list, dir, _) | Hit::Space(list, dir)) = self.hit(x, y) {
            let k = scroll_key(*list, dir);
            // Too far is put right when it is drawn.
            *self.scroll.borrow_mut().entry(k).or_insert(0.0) -= by * 96.0;
            self.dirty = true;
        }
    }
    pub fn sort(&mut self, by: f::By) {
        // The newest and the largest are what one looks for.
        (self.kept.by, self.kept.down) = if self.kept.by == by { (by, !self.kept.down) } else { (by, by != f::By::Name) };
        for l in self.dirs.values_mut() {
            f::sort(&mut l.all, self.kept.by, self.kept.down);
        }
        self.dirty = true;
    }
    pub fn hide(&mut self) {
        self.kept.hidden ^= true;
        self.refresh();
    }
    pub fn open_chosen(&mut self) {
        if let Some((e, p)) = self.single().map(|(e, p)| (e.clone(), p)) {
            if e.folder {
                self.go(&p);
                self.follow.set(true);
            } else {
                work::open(self.post.clone(), p);
            }
            return;
        }
        for p in self.chosen().into_iter().take(15) {
            work::open(self.post.clone(), p);
        }
    }
    pub fn favourite(&mut self, path: &str) {
        let mut v = self.favourites().to_vec();
        match v.iter().position(|x| f::same(x, path)) {
            Some(i) => drop(v.remove(i)),
            None => v.push(path.into()),
        }
        self.kept.favourites = Some(v);
        work::sides(self.post.clone());
        self.dirty = true;
    }
    pub fn is_favourite(&self, path: &str) -> bool {
        self.favourites().iter().any(|x| f::same(x, path))
    }
    /// The picture chosen here for this folder, or for the bar.
    pub fn chosen_icon(&self, path: &str) -> Option<&String> {
        self.kept.icons.get(&small(path)).or_else(|| self.cfg.bar.icons.iter().find(|(k, _)| f::same(k, path)).map(|(_, i)| i))
    }
    pub fn set_icon(&mut self, path: &str, file: Option<String>) {
        match file {
            Some(i) => drop(self.kept.icons.insert(small(path), i)),
            None => drop(self.kept.icons.remove(&small(path))),
        }
        self.dirty = true;
    }
    pub fn colour(&mut self, path: &str, c: Option<usize>) {
        match c {
            Some(c) => drop(self.kept.colours.insert(small(path), c)),
            None => drop(self.kept.colours.remove(&small(path))),
        }
        self.dirty = true;
    }

    // Dragging over the window.

    /// The folder something would go to if it were let go here.
    pub fn target(&self, x: f32, y: f32) -> Option<String> {
        match self.hit(x, y)? {
            Hit::Row(_, dir, name) => Some(match self.entry(dir, name) {
                Some(e) if e.folder => f::join(dir, name),
                _ => self.home_of(dir, name),
            }),
            Hit::Space(_, dir) | Hit::Crumb(_, dir) => Some(dir.clone()),
            Hit::Side(p, true) => Some(p.clone()),
            Hit::Tab(i) => Some(self.tabs.get(*i)?.place().at.clone()),
            _ => None,
        }
    }
    /// What was found further down is in a folder of its own.
    fn home_of(&self, dir: &str, name: &str) -> String {
        f::parent(&f::join(dir, name)).unwrap_or(dir).to_string()
    }

    // The keyboard.

    pub fn key(&mut self, k: u16) {
        self.dirty = true;
        let (ctrl, shift, alt) = (held(VK_CONTROL), held(VK_SHIFT), held(VK_MENU));
        let k = VIRTUAL_KEY(k);
        if self.field.is_some() && self.field_key(k, ctrl, shift) {
            return;
        }
        let at = self.t().place().at.clone();
        let mode = self.t().mode;
        let list = || self.list(&at).to_vec();
        let step = |m: &mut Self, all: Vec<Entry>, s: Step| {
            m.t_mut().place_mut().picks.step(&all, s, shift);
            m.follow.set(true);
        };
        let across = self.across.get().max(1) as isize;
        let (row, one) = if mode == Mode::Grid && self.t().seek.is_none() { (across, true) } else { (1, false) };
        match k {
            VK_LEFT if alt => self.history(true),
            VK_RIGHT if alt => self.history(false),
            VK_UP if alt => self.up(),
            VK_RETURN if alt => {
                let v = self.chosen();
                self.after.push(After::Properties(if v.is_empty() { vec![at] } else { v }));
            }
            VK_BROWSER_BACK => self.history(true),
            VK_BROWSER_FORWARD => self.history(false),
            VK_BACK => self.up(),
            VK_UP => {
                let l = list();
                step(self, l, Step::By(-row));
            }
            VK_DOWN => {
                let l = list();
                step(self, l, Step::By(row));
            }
            VK_LEFT if one => {
                let l = list();
                step(self, l, Step::By(-1));
            }
            VK_RIGHT if one => {
                let l = list();
                step(self, l, Step::By(1));
            }
            VK_LEFT if mode == Mode::Columns && self.t().seek.is_none() => self.up(),
            VK_RIGHT if mode == Mode::Columns => {
                if let Some(p) = self.single().filter(|s| s.0.folder).map(|s| s.1) {
                    self.go(&p);
                    let l = self.list(&p).to_vec();
                    step(self, l, Step::First);
                }
            }
            VK_PRIOR => {
                let l = list();
                step(self, l, Step::By(-12 * row));
            }
            VK_NEXT => {
                let l = list();
                step(self, l, Step::By(12 * row));
            }
            VK_HOME => {
                let l = list();
                step(self, l, Step::First);
            }
            VK_END => {
                let l = list();
                step(self, l, Step::Last);
            }
            VK_RETURN => self.open_chosen(),
            VK_ESCAPE => {
                if self.t().seek.is_some() {
                    self.end_seek();
                } else {
                    self.t_mut().place_mut().picks = Picks::default();
                    self.cut.clear();
                }
            }
            VK_TAB if ctrl => {
                let n = self.tabs.len();
                self.turn_to((self.tab + if shift { n - 1 } else { 1 }) % n);
            }
            VK_TAB | VK_F6 if mode == Mode::Two => {
                self.end_seek();
                self.t_mut().side ^= 1;
            }
            VK_F2 => {
                if let Some(n) = self.t().place().picks.single().map(str::to_string) {
                    self.rename(&n);
                }
            }
            VK_F4 => self.type_path(),
            VK_F5 => self.refresh(),
            VK_DELETE => self.delete(shift),
            VK_A if ctrl => {
                let l = list();
                self.t_mut().place_mut().picks = Picks::many(l.into_iter().map(|e| e.name));
            }
            VK_C | VK_X if ctrl => {
                let v = self.chosen();
                if !v.is_empty() {
                    self.after.push(After::Copy(v, k == VK_X));
                }
            }
            VK_V if ctrl => self.after.push(After::Paste(at)),
            VK_Z if ctrl => self.put_back(),
            VK_N if ctrl && shift => self.new_folder(),
            VK_T if ctrl => self.new_tab(),
            VK_W if ctrl => self.close_tab(self.tab),
            VK_L | VK_D if ctrl => self.type_path(),
            VK_F | VK_E if ctrl => self.field = Some((Field::Seek, TextBox::new(self.t().seek.as_ref().map_or("", |s| &s.query)))),
            VK_H if ctrl => self.hide(),
            VK_1 if ctrl => self.mode(Mode::Columns),
            VK_2 if ctrl => self.mode(Mode::Two),
            VK_3 if ctrl => self.mode(Mode::Grid),
            _ => {}
        }
    }
    /// Whether the field took it.
    fn field_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let Some((field, t)) = &mut self.field else { return false };
        let word = |a, b| if ctrl { b } else { a };
        match k {
            VK_ESCAPE => {
                if *field == Field::Seek {
                    self.end_seek();
                }
                self.field = None;
            }
            VK_RETURN => self.commit(),
            VK_DOWN | VK_TAB if *field == Field::Seek => self.commit(),
            VK_LEFT => t.go(word(Move::Left, Move::WordLeft), shift),
            VK_RIGHT => t.go(word(Move::Right, Move::WordRight), shift),
            VK_HOME => t.go(Move::Start, shift),
            VK_END => t.go(Move::End, shift),
            VK_BACK => {
                t.delete(word(Move::Left, Move::WordLeft));
                self.typed_in();
            }
            VK_DELETE => {
                t.delete(word(Move::Right, Move::WordRight));
                self.typed_in();
            }
            VK_A if ctrl => t.select_all(),
            VK_C | VK_X if ctrl => {
                let s = t.selected();
                if !s.is_empty() {
                    if k == VK_X {
                        t.delete(Move::Left);
                    }
                    self.after.push(After::CopyText(s));
                    self.typed_in();
                }
            }
            VK_V if ctrl => self.after.push(After::PasteText),
            // Letters come as characters.
            _ => return !ctrl && !matches!(k, VK_F4 | VK_F5),
        }
        true
    }
    fn typed_in(&mut self) {
        self.dirty = true;
        if let Some((Field::Seek, t)) = &self.field {
            let q = t.text.clone();
            self.seek(q);
        }
    }
    pub fn insert(&mut self, s: &str) {
        if let Some((_, t)) = &mut self.field {
            t.insert(s);
            self.typed_in();
        }
    }
    pub fn char(&mut self, c: char) {
        if c.is_control() || held(VK_CONTROL) && !held(VK_MENU) {
            return;
        }
        if self.field.is_some() {
            return self.insert(&c.to_string());
        }
        // Letters typed quickly find a name that begins with them.
        let now = Instant::now();
        if self.typed.1.is_none_or(|t| now - t > Duration::from_millis(900)) {
            self.typed.0.clear();
        }
        self.typed.1 = Some(now);
        self.typed.0.push(c);
        let fold = |s: &str| s.chars().map(smooth_core::search::fold).collect::<String>();
        let (want, at) = (fold(&self.typed.0), self.t().place().at.clone());
        if let Some(n) = self.list(&at).iter().find(|e| fold(f::name(&e.name)).starts_with(&want)).map(|e| e.name.clone()) {
            self.t_mut().place_mut().picks = Picks::one(&n);
            self.follow.set(true);
            self.dirty = true;
        }
    }
    #[cfg(test)]
    pub fn pick_for_test(&mut self, name: &str) {
        self.t_mut().place_mut().picks = Picks::one(name);
    }
    #[cfg(test)]
    pub fn mode_for_test(&mut self, m: Mode) {
        self.mode(m);
    }
    /// What is remembered until the next time.
    pub fn keep(&mut self) -> Kept {
        self.kept.tabs = self.tabs.iter().map(|t| t.place().at.clone()).collect();
        self.kept.tab = self.tab;
        self.kept.clone()
    }
}

/// Small letters: the same folder comes from different places.
pub fn own_key(path: &str) -> String {
    format!("own:{}", small(path))
}
pub fn scroll_key(list: usize, dir: &str) -> String {
    format!("{list}|{}", small(dir))
}
pub fn files_word(n: usize) -> String {
    plural(n as u64, "item", "items", ["element", "elementy", "elementów"])
}
