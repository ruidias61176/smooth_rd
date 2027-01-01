//! Work done away from the interface: files, network, pictures. Each job sends its result back.
use smooth_core::agents::Agent;
use smooth_core::color::Color;
use smooth_core::config::Format;
use smooth_core::date::{self, Date};
use smooth_core::feeds::{self, Town, Weather};
use smooth_core::i18n::tr;
use smooth_core::ics::{self, Event};
use smooth_core::lyrics::{self, Song};
use smooth_core::removal::Remove;
use smooth_core::stash::{is_shot, Picture, StashKind};
use smooth_core::usage::{self, Plan};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use smooth_platform::util::{data_dir, hwnd, thread, to_local};
use smooth_platform::Post;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Everything that arrives from other threads.
pub enum Msg {
    /// The recordings of a song with its words, by what was asked for. `None`: nobody answered.
    Songs(String, Option<Vec<Song>>),
    /// The numbers of apps from the Store.
    Numbers(os::badges::Numbers),
    /// The windows for a workspace of this name.
    Space(String, Vec<smooth_core::spaces::Window>),
    /// The desktop has another picture.
    Scenery(()),
    Key(os::keys::Key),
    Track(Option<os::media::Track>),
    Players(Vec<os::media::Player>),
    Levels([f32; os::audio::BANDS]),
    Sound(os::audio::Sound),
    Net(os::net::Net),
    Screens(Vec<os::power::Screen>),
    InUse(os::privacy::InUse),
    Notes(os::notify::Event),
    Tray(os::tray::Event),
    Windows(os::wins::Change),
    Stats(os::stats::Stats, Option<Vec<os::stats::Process>>),
    Copied(Copied),
    /// A screenshot was saved, or what went wrong.
    Shot(Result<Saved, String>),
    ShotFolder(String),
    Backup(crate::backup::Event),
    Download(os::downloads::Event),
    /// The words in a picture, or what went wrong.
    Words(Result<String, String>),
    /// An app that did not take the files dropped on it.
    NotOpened(String),
    Captured(os::capture::Event),
    /// The pointer moves with something dragged out of the stash.
    Dragged,
    /// It has been let go; `true` when somebody took it.
    Taken(bool),
    Icon(String, Option<Pixels>),
    /// The id and the name of an app that is gone, or what went wrong.
    Uninstalled(String, String, Result<(), String>),
    Apps(Vec<os::apps::App>),
    /// Installed apps changed on this computer.
    AppsChanged,
    /// What is pinned to the Windows taskbar.
    Pins(Vec<smooth_core::tasks::Shortcut>),
    Name(String, String),
    /// The tabs of a window of a browser.
    Tabs(isize, Vec<smooth_core::tabs::Tab>),
    Recent(Vec<(String, String)>),
    Files(String, Vec<os::files::Hit>),
    Weather(Option<Weather>),
    Towns(Vec<Town>),
    Events(Vec<Event>, HashMap<String, Health>),
    Github(Vec<(Date, u8, u32)>),
    Limits(Vec<Plan>, Found),
    Release(crate::update::Answer),
    /// How much of the new version is here, 0–1.
    Fetched(f32),
    /// It is in place, or what went wrong.
    Updated(Result<(), String>),
    /// The threads of T3 Code, if they could be read.
    Agents(Option<Vec<Agent>>),
    /// A small picture of the desktop, its colour, and blurred ones for glass, by screen.
    Wallpaper(Pixels, Option<Color>, Vec<(isize, Pixels)>),
    /// A pinned file that is not there any more.
    Gone(String),
    /// Whether the Recycle Bin has anything in it.
    Bin(bool),
    Failed(String),
    /// Which pinned files are not there, and shortcuts that have a copy now: before and after.
    Checked(Vec<String>, Vec<(String, String)>),
    /// Which of them are folders.
    Folders(Vec<String>),
    /// What is in a pinned folder.
    Inside(String, Result<Vec<(String, bool)>, String>),
    Wallpapers(Vec<String>),
    ChosenIcon(String, String),
    /// Colour under the pointer while picking; `true` when it was clicked.
    Picked(Option<(Color, i32, i32, bool)>),
}

/// A way back to the interface's thread, which it wakes up.
#[derive(Clone)]
pub struct Link {
    tx: Sender<Msg>,
    host: isize,
    woken: Arc<AtomicBool>,
}
impl Link {
    pub fn new(host: isize) -> (Link, Receiver<Msg>) {
        let (tx, rx) = channel();
        (Link { tx, host, woken: Default::default() }, rx)
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        // One wake-up is enough for any number of messages.
        if !self.woken.swap(true, SeqCst) {
            unsafe {
                let _ = PostMessageW(Some(hwnd(self.host)), crate::win::WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
    /// Call before reading the messages.
    pub fn awake(&self) {
        self.woken.store(false, SeqCst);
    }
    pub fn post<T: 'static>(&self, wrap: fn(T) -> Msg) -> Post<T> {
        let me = Mutex::new(self.clone());
        Arc::new(move |v| me.lock().unwrap().send(wrap(v)))
    }
}

/// Loads pictures. Windows takes some 35 ms for one icon of a store app, hence several threads.
pub struct Loader(Sender<String>);
impl Loader {
    pub fn new(link: &Link) -> Loader {
        let (tx, rx) = channel::<String>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..4 {
            let (rx, link) = (rx.clone(), link.clone());
            thread("pictures", move || loop {
                let Ok(key) = rx.lock().unwrap().recv() else { return };
                let p = crate::icons::load(&key);
                link.send(Msg::Icon(key, p));
            });
        }
        Loader(tx)
    }
    pub fn load(&self, key: String) {
        let _ = self.0.send(key);
    }
}

pub struct Copied {
    pub kind: StashKind,
    pub picture: Option<Picture>,
    /// A small version of a screenshot, to show at once.
    pub small: Option<Pixels>,
}

/// Reads what was copied, when told that something was. Programs may take their time to hand it over,
/// and a big picture takes a while to save.
pub fn clips(link: &Link) -> Sender<()> {
    let (tx, rx) = channel::<()>();
    let link = link.clone();
    thread("clipboard", move || {
        let mut sequence = 0;
        while rx.recv().is_ok() {
            // Of several in a row only the last is still there.
            while rx.try_recv().is_ok() {}
            // What we copied ourselves is already where it belongs.
            if os::clipboard::owner() == link.host {
                continue;
            }
            // Asked first: the program may be gone once its picture has been read.
            let from = os::clipboard::owner_program().unwrap_or_default();
            let plain = |kind| Some(Copied { kind, picture: None, small: None });
            let c = os::clipboard::read_changed(0, &mut sequence).and_then(|c| match c {
                os::clipboard::Clip::Text(t) => plain(StashKind::Text(t)),
                os::clipboard::Clip::Files(f) => plain(StashKind::Files(f)),
                os::clipboard::Clip::Image(p) => keep_picture(&p, None, &from),
                os::clipboard::Clip::Png(b) => keep_picture(&os::image::decode(&b, 0).ok()?, Some(&b), &from),
            });
            if let Some(c) = c {
                link.send(Msg::Copied(c));
            }
        }
    });
    tx
}
/// A screenshot that is on the disk and on the clipboard.
pub struct Saved {
    pub path: String,
    pub picture: Picture,
    pub small: Pixels,
}
/// Read the words in a picture.
pub fn words(link: &Link, path: String) {
    let link = link.clone();
    thread("words", move || {
        let r = if os::ocr::ready() { os::ocr::read(&path).map_err(|e| e.message()) } else { Err(tr("Windows has no language for it. Add one under Language in its settings").into()) };
        link.send(Msg::Words(r.map(|l| l.join("\r\n").trim().to_string())));
    });
}
/// Save a screenshot under the next free number and copy it.
pub fn save_shot(link: &Link, cfg: &smooth_core::config::Shots, p: Pixels) {
    let (link, cfg) = (link.clone(), cfg.clone());
    thread("save", move || {
        // One after the other, or two would get the same number.
        static TURN: Mutex<()> = Mutex::new(());
        let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let desktop = os::apps::desktop();
        let own = Some(PathBuf::from(&cfg.folder)).filter(|f| !f.as_os_str().is_empty());
        // Rather in the wrong place than lost.
        let mut wrong = String::new();
        let path = own.iter().chain(&desktop).find_map(|dir| write_shot(dir, &cfg, &p).inspect_err(|e| wrong = e.clone()).ok());
        drop(turn);
        let Some(path) = path else { return link.send(Msg::Shot(Err(wrong))) };
        // Said to come from us, so that the list does not take a copy of its own.
        let clip = std::fs::read(&path).ok().filter(|_| cfg.format == Format::Png).map_or_else(|| os::clipboard::Clip::Image(p.clone()), os::clipboard::Clip::Png);
        os::clipboard::write(link.host, &clip);
        let k = (BIG as f32 / p.w.max(p.h) as f32).min(1.0);
        link.send(Msg::Shot(Ok(Saved {
            picture: Picture { w: p.w, h: p.h, bytes: path.metadata().map_or(0, |m| m.len()), shot: true },
            small: p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32),
            path: path.to_string_lossy().into_owned(),
        })));
    });
}
fn write_shot(dir: &std::path::Path, cfg: &smooth_core::config::Shots, p: &Pixels) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let names: Vec<String> = std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    let name = smooth_core::shots::next_name(&cfg.prefix, names.iter().map(String::as_str));
    let path = dir.join(format!("{name}.{}", if cfg.format == Format::Png { "png" } else { "jpg" }));
    // The name is free, but whoever else saves there may be as fast as we are.
    std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| e.to_string())?;
    let save = if cfg.format == Format::Png { os::image::save_png } else { os::image::save_jpg };
    save(&path, p).map_err(|e| {
        let _ = std::fs::remove_file(&path);
        e.message()
    })?;
    Ok(path)
}
/// Let the user choose where screenshots go.
pub fn choose_folder(link: &Link) {
    let link = link.clone();
    thread("folder", move || {
        if let Some(p) = crate::pick::folder() {
            link.send(Msg::ShotFolder(p));
        }
    });
}

/// The longer side of a picture that is looked at closely.
pub const BIG: u32 = 720;
/// Save a picture that was copied. It gets a name that says something wherever it is dragged to, in a
/// folder of its own.
fn keep_picture(p: &Pixels, png: Option<&[u8]>, from: &str) -> Option<Copied> {
    let shot = is_shot(from, os::keys::since_snip());
    let dir = data_dir().join("stash");
    // The same picture gets the same name, so copying it twice keeps it once.
    let sum = p.bgra.as_chunks::<8>().0.iter().fold(p.w as u64 * 31 + p.h as u64, |h, c| (h.rotate_left(5) ^ u64::from_le_bytes(*c)).wrapping_mul(0x517c_c1b7_2722_0a95));
    let own = dir.join(format!("{sum:016x}"));
    // Versions before 0.4 had no folders.
    let old = own.with_extension("png");
    let there = || std::fs::read_dir(&own).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "png"));
    let path = match Some(old).filter(|o| o.exists()).or_else(there) {
        Some(p) => p,
        None => {
            std::fs::create_dir_all(&own).ok()?;
            let what = if shot { tr("Screenshot") } else { tr("Picture") };
            let path = own.join(format!("{what} {}.png", date::stamp(os::util::local_now())));
            match png {
                Some(b) => smooth_core::store::write_atomic(&path, b).ok()?,
                None => os::image::save_png(&path, p).ok()?,
            }
            path
        }
    };
    let k = (BIG as f32 / p.w.max(p.h) as f32).min(1.0);
    Some(Copied {
        picture: Some(Picture { w: p.w, h: p.h, bytes: path.metadata().map_or(0, |m| m.len()), shot }),
        small: shot.then(|| p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32)),
        kind: StashKind::Image(path.to_string_lossy().into_owned()),
    })
}

/// Measures the computer when asked: `Some(true)` also lists what takes the most memory, `Some(false)` processor.
pub fn stats(link: &Link) -> Sender<Option<bool>> {
    let (tx, rx) = channel::<Option<bool>>();
    let link = link.clone();
    thread("stats", move || {
        let mut s = os::stats::Sampler::default();
        while let Ok(mut top) = rx.recv() {
            while let Ok(t) = rx.try_recv() {
                top = t;
            }
            let now = s.sample();
            link.send(Msg::Stats(now, top.map(|m| s.top(6, m))));
        }
    });
    tx
}

static APPS: AtomicU64 = AtomicU64::new(0);
pub fn apps(link: &Link) {
    let link = link.clone();
    let turn = APPS.fetch_add(1, SeqCst) + 1;
    thread("apps", move || {
        // Quick to read, so the bar does not wait for the list of apps to have its pins.
        link.send(Msg::Pins(os::apps::taskbar_pins()));
        let mut v = os::apps::installed();
        for g in os::apps::steam() {
            // Steam puts shortcuts of its own into the Start menu.
            if !v.iter().any(|a| a.name == g.name) {
                v.push(g);
            }
        }
        v.push(os::apps::App { id: smooth_core::folders::APP_ID.into(), name: tr("Smooth Explorer").into(), ..Default::default() });
        v.sort_by_key(|a| a.name.chars().flat_map(|c| smooth_core::search::fold(c).to_lowercase()).collect::<String>());
        // A newer scan has started in the meantime.
        if APPS.load(SeqCst) == turn {
            link.send(Msg::Apps(v));
        }
    });
}
/// Is anything in the Recycle Bin? Nothing says when that changes, but looking costs next to nothing.
pub fn bin(link: &Link) {
    let link = link.clone();
    thread("bin", move || {
        let (mut was, mut n) = (None, 0u8);
        loop {
            let now = os::folder::bin_mark();
            // Now and then in any case: disks come and go.
            n = (n + 1) % 20;
            if was != Some(now) || n == 0 {
                was = Some(now);
                link.send(Msg::Bin(os::folder::bin_full()));
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
}
/// Files let go over it.
pub fn throw_away(link: &Link, files: Vec<String>) {
    let link = link.clone();
    let run = move || {
        let ole = unsafe { windows::Win32::System::Ole::OleInitialize(None) };
        let r = os::fileops::perform(&os::fileops::Op::Bin(files), 0, Arc::new(|_| {}), Default::default());
        link.send(match r {
            Ok(_) => Msg::Bin(os::folder::bin_full()),
            Err(e) => Msg::Failed(e.message().trim().to_string()),
        });
        if ole.is_ok() {
            unsafe { windows::Win32::System::Ole::OleUninitialize() };
        }
    };
    let _ = std::thread::Builder::new().name("throw".into()).spawn(run);
}
/// Remove an app, and tell when it is gone. An uninstaller asks questions and starts others to do the
/// work, so what counts is the list of Windows. After ten minutes nobody waits any more.
pub fn uninstall(link: &Link, a: os::apps::App) {
    let link = link.clone();
    thread("uninstall", move || {
        let there = || match &a.remove {
            Remove::Entry(e) => os::apps::listed(e),
            Remove::Steam(_) => os::apps::steam().iter().any(|g| g.id == a.id),
            _ => false,
        };
        let done = match os::apps::uninstall(&a.remove) {
            Ok(false) => return,
            Ok(true) => {
                let mut turns = 0;
                while there() {
                    turns += 1;
                    if turns > 300 {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
                Ok(())
            }
            Err(e) => Err(e),
        };
        link.send(Msg::Uninstalled(a.id, a.name, done));
    });
}
pub fn describe(link: &Link, exe: String) {
    let link = link.clone();
    thread("name", move || {
        let name = os::wins::describe(&exe);
        link.send(Msg::Name(exe, name));
    });
}
/// See whether pinned files are still there, and keep copies of shortcuts. A drive may be slow to answer.
/// The folder behind a pin, which may be a shortcut to it.
pub fn behind(pin: &str) -> String {
    if pin.to_lowercase().ends_with(".lnk") {
        os::apps::link_target(pin).unwrap_or_default()
    } else {
        pin.to_string()
    }
}
pub fn inside(link: &Link, pin: String) {
    let link = link.clone();
    thread("inside", move || {
        let dir = behind(&pin);
        let r = os::folder::read(&dir, false).map_err(|e| e.to_string()).map(|mut v| {
            smooth_core::folders::sort(&mut v, Default::default(), false);
            v.into_iter().map(|e| (smooth_core::folders::join(&dir, &e.name), e.folder)).collect()
        });
        link.send(Msg::Inside(pin, r));
    });
}
pub fn check_pins(link: &Link, pins: Vec<String>) {
    let link = link.clone();
    thread("pins", move || {
        let gone = pins.iter().filter(|p| os::apps::lost(p)).cloned().collect();
        link.send(Msg::Folders(pins.iter().filter(|p| std::path::Path::new(&behind(p)).is_dir()).cloned().collect()));
        let kept = pins.into_iter().filter_map(|p| crate::shortcuts::keep(&p).map(|k| (p, k))).collect();
        link.send(Msg::Checked(gone, kept));
    });
}
/// Look at the tabs of these windows. A browser that does not answer holds up nobody but itself.
pub fn tabs(link: &Link, windows: Vec<isize>) {
    static ASKED: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(vec![]);
    for h in windows {
        {
            let mut asked = ASKED.lock().unwrap();
            if asked.contains(&h) {
                continue;
            }
            asked.push(h);
        }
        let link = link.clone();
        thread("tabs", move || {
            let v = os::tabs::read(h);
            ASKED.lock().unwrap().retain(|a| *a != h);
            link.send(Msg::Tabs(h, v));
        });
    }
}
pub fn recent(link: &Link) {
    let link = link.clone();
    thread("recent", move || link.send(Msg::Recent(os::apps::recent(6))));
}
pub fn wallpapers(link: &Link) {
    let link = link.clone();
    thread("wallpapers", move || link.send(Msg::Wallpapers(os::wallpaper::choices(60))));
}

static QUERY: AtomicU64 = AtomicU64::new(0);
pub fn files(link: &Link, query: String) {
    let link = link.clone();
    let turn = QUERY.fetch_add(1, SeqCst) + 1;
    thread("files", move || {
        const MAX: usize = 8;
        // Something else may be typed in the meantime.
        let current = || QUERY.load(SeqCst) == turn;
        let mut hits = os::files::search(&query, MAX).unwrap_or_default();
        if current() {
            link.send(Msg::Files(query.clone(), hits.clone()));
        }
        if hits.len() < MAX && current() {
            let more = os::files::elsewhere(&query, MAX - hits.len());
            if !more.is_empty() && current() {
                hits.extend(more);
                link.send(Msg::Files(query, hits));
            }
        }
    });
}

pub fn weather(link: &Link, t: &Town) {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7",
        t.lat, t.lon
    );
    let link = link.clone();
    thread("weather", move || link.send(Msg::Weather(os::web::get(&url).ok().and_then(|j| feeds::weather(&j)))));
}
/// The words of a song: from a file beside it, or else from lrclib.net.
pub fn songs(link: &Link, key: String, url: Option<String>, file: String, duration: f64) {
    let link = link.clone();
    thread("lyrics", move || {
        let own = Some(file).filter(|f| f.contains(":\\")).and_then(|f| smooth_core::store::read_plain(&std::path::Path::new(&f).with_extension("lrc")));
        let lines = own.map(|t| lyrics::parse(&t)).filter(|l| l.len() > 1);
        let found = match (lines, url) {
            (Some(l), _) => Some(vec![Song { duration, lines: l.into() }]),
            (None, None) => Some(vec![]),
            (None, Some(url)) => match os::web::get(&url) {
                Ok(j) => Some(lyrics::songs(&j)),
                Err(e) if os::web::missing(&e) => Some(vec![]),
                Err(_) => None,
            },
        };
        link.send(Msg::Songs(key, found))
    });
}
pub fn towns(link: &Link, name: &str) {
    let lang = format!("{:?}", smooth_core::i18n::tongue()).to_lowercase();
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=6&language={lang}&name={}", smooth_core::search::encode(name));
    let link = link.clone();
    thread("towns", move || link.send(Msg::Towns(os::web::get(&url).map(|j| feeds::towns(&j)).unwrap_or_default())));
}
/// What came of asking for a calendar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Health {
    Fine,
    /// The address leads to a page for people.
    Page,
    Refused,
    /// No connection, or no answer.
    Silent,
}
/// Calendars from last year to next year; a calendar that cannot be fetched keeps its last copy.
pub fn calendars(link: &Link, urls: Vec<String>) {
    let link = link.clone();
    thread("calendars", move || {
        let mut health = HashMap::new();
        let today = Date::of(os::util::local_now());
        let dir = data_dir().join("calendars");
        let _ = std::fs::create_dir_all(&dir);
        let mut all = vec![];
        for u in &urls {
            let copy = dir.join(format!("{:016x}.ics", hash(u)));
            let got = os::web::get(u);
            let state = match &got {
                Ok(t) if t.contains("BEGIN:VCALENDAR") => Health::Fine,
                Ok(_) => Health::Page,
                Err(e) if os::web::refused(e) => Health::Refused,
                Err(_) => Health::Silent,
            };
            health.insert(u.clone(), state);
            let text = match got {
                Ok(t) if state == Health::Fine => {
                    let _ = smooth_core::store::write_atomic(&copy, t.as_bytes());
                    t
                }
                _ => std::fs::read_to_string(&copy).unwrap_or_default(),
            };
            all.extend(ics::events(&text, u, today.add(-60), today.add(370), &to_local));
        }
        all.sort_by_key(|e| e.start);
        link.send(Msg::Events(all, health));
    });
}
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}
pub fn github(link: &Link, user: &str) {
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return;
    }
    let url = format!("https://github.com/users/{user}/contributions");
    let link = link.clone();
    thread("github", move || {
        if let Ok(t) = os::web::get(&url) {
            link.send(Msg::Github(feeds::contributions(&t)));
        }
    });
}

/// Where the status line command leaves what Claude Code told it.
pub fn claude_file() -> PathBuf {
    data_dir().join("claude.json")
}
fn age(p: &std::path::Path) -> Option<i64> {
    Some(p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}
/// What the search for limits came upon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// Accounts T3 Code knows; `None` when it is not on this PC.
    pub t3: Option<usize>,
    /// Accounts in each source of one's own.
    pub own: Vec<usize>,
}

/// Where T3 Code keeps the state of its providers, one file for each.
fn t3_files() -> Option<Vec<PathBuf>> {
    let dir = std::fs::read_dir(os::agents::root()?.join("caches")).ok()?;
    let mut v: Vec<_> = dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    v.sort();
    Some(v)
}
pub fn agents(link: &Link) {
    let link = link.clone();
    thread("agents", move || {
        let rows = os::agents::root().and_then(|r| os::agents::read(&r));
        link.send(Msg::Agents(rows.map(|r| smooth_core::agents::agents(&r))));
    });
}
/// Reads the limits the tools left on this computer, and whatever else the settings name.
pub fn limits(link: &Link, cfg: &smooth_core::config::Ai) {
    let (link, cfg) = (link.clone(), cfg.clone());
    thread("limits", move || {
        let f = claude_file();
        let mut all: Vec<Plan> = std::fs::read_to_string(&f).ok().and_then(|t| usage::claude(&t, age(&f)?)).into_iter().collect();
        if cfg.codex {
            all.extend(codex());
        }
        let files = t3_files();
        let mut t3: Vec<Plan> = files.iter().flatten().filter_map(|f| usage::t3(&std::fs::read_to_string(f).ok()?)).collect();
        // It reads all accounts together, so one that stayed behind was removed there.
        let newest = t3.iter().map(|p| p.seen).max().unwrap_or(0);
        t3.retain(|p| p.seen > newest - 86400);
        let mut found = Found { t3: files.map(|_| t3.len()), own: vec![] };
        if cfg.t3 {
            all.extend(t3);
        }
        for s in &cfg.sources {
            let own = match s.starts_with("https://") {
                true => usage::own(&fetched(s), s, os::util::now()),
                false => std::fs::read_to_string(s).map(|t| usage::own(&t, s, age(s.as_ref()).unwrap_or(0))).unwrap_or_default(),
            };
            found.own.push(own.len());
            all.extend(own);
        }
        all = usage::merge(all);
        // Claude and Codex first, accounts of one service together.
        let maker: Vec<String> = all.iter().map(|p| p.maker.clone()).collect();
        all.sort_by_key(|p| match p.id.as_str() {
            "claude" => 0,
            "codex" => 1,
            _ => 2 + maker.iter().position(|m| *m == p.maker).unwrap_or(0),
        });
        link.send(Msg::Limits(all, found));
    });
}
/// A page, asked for at most every five minutes.
fn fetched(url: &str) -> String {
    static KEPT: Mutex<Vec<(String, Instant, String)>> = Mutex::new(vec![]);
    let mut kept = KEPT.lock().unwrap();
    if let Some(k) = kept.iter().find(|k| k.0 == url && k.1.elapsed().as_secs() < 290) {
        return k.2.clone();
    }
    let text = os::web::get(url).unwrap_or_default();
    kept.retain(|k| k.0 != url);
    kept.push((url.into(), Instant::now(), text.clone()));
    text
}
fn codex() -> Option<Plan> {
    use std::io::{Read, Seek, SeekFrom};
    let root = PathBuf::from(std::env::var_os("USERPROFILE")?).join(r".codex\sessions");
    // Year, month, day: the newest folders are the last ones by name.
    let newest = |p: &PathBuf| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v.reverse();
        v
    };
    let days = newest(&root).into_iter().take(2).flat_map(|y| newest(&y).into_iter().take(2)).flat_map(|m| newest(&m).into_iter().take(4));
    let mut files: Vec<_> = days.take(6).flat_map(|d| newest(&d)).filter_map(|f| Some((age(&f)?, f))).collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.iter().take(5).find_map(|(at, f)| {
        // The limits are repeated all the time, so the end of the file is enough.
        let mut f = std::fs::File::open(f).ok()?;
        let len = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(512 << 10))).ok()?;
        let mut b = vec![];
        f.read_to_end(&mut b).ok()?;
        usage::codex(&String::from_utf8_lossy(&b), *at)
    })
}

/// `screens`: the ones that need a blurred picture, as id, x, y, width, height.
pub fn wallpaper(link: &Link, main: (i32, i32), screens: Vec<(isize, i32, i32, i32, i32)>) {
    let link = link.clone();
    thread("wallpaper", move || {
        let small = os::wallpaper::pixels(&os::wallpaper::current(main.0, main.1), 320, 180);
        let accent = smooth_core::color::accent(&small.rgba());
        let blurred = screens
            .into_iter()
            .map(|(id, x, y, w, h)| {
                let mut p = os::wallpaper::pixels(&os::wallpaper::current(x + w / 2, y + h / 2), (w / 8).max(1) as u32, (h / 8).max(1) as u32);
                p.blur(9);
                (id, p)
            })
            .collect();
        link.send(Msg::Wallpaper(small, accent, blurred));
    });
}

/// Let the user choose a picture for an app.
pub fn choose_icon(link: &Link, id: String) {
    let link = link.clone();
    thread("icon", move || {
        if let Some(p) = crate::pick::file() {
            link.send(Msg::ChosenIcon(id, p));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::config::Shots;
    #[test]
    fn screenshots_never_replace_a_file() {
        thread_with_com(|| {
            let dir = std::env::temp_dir().join(format!("smooth-shots-{}", std::process::id()));
            let p = Pixels { w: 2, h: 2, bgra: [10, 20, 30, 255].repeat(4) };
            let png = Shots::default();
            let jpg = Shots { format: Format::Jpg, ..Shots::default() };
            let name = |c: &Shots| write_shot(&dir, c, &p).unwrap().file_name().unwrap().to_string_lossy().into_owned();
            assert_eq!([name(&png), name(&png), name(&jpg), name(&png)], ["PS.1.png", "PS.2.png", "PS.3.jpg", "PS.4.png"]);
            let back = os::image::load(&dir.join("PS.2.png").to_string_lossy(), 0).unwrap();
            assert!(back == p);
            assert!(dir.join("PS.3.jpg").metadata().unwrap().len() > 100);
            assert!(write_shot(&dir.join("PS.1.png"), &png, &p).is_err(), "a file is no folder");
            std::fs::remove_dir_all(dir).unwrap();
        });
    }
    /// Pictures are written by COM objects.
    fn thread_with_com(f: impl FnOnce() + Send + 'static) {
        let (tx, rx) = channel();
        thread("test", move || {
            f();
            tx.send(()).unwrap();
        });
        rx.recv().expect("it failed");
    }
}
