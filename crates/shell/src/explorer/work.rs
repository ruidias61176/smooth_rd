//! What takes time, each on a thread of its own, and how it reports back.
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::{Config, Lang, Theme};
use smooth_core::folders::{self as f, Done, Entry};
use smooth_core::i18n::{tr, Tongue};
use smooth_platform::fileops::{self, Op};
use smooth_platform::folder::{self, Drive, Peek};
use smooth_platform::image::Pixels;
use smooth_platform::util::{data_dir, system_look, thread};
use smooth_platform::{apps, util, wallpaper, Post};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};

/// One of the files on the bar.
pub struct Pin {
    pub name: String,
    pub path: String,
    pub folder: bool,
    /// Where its picture on the bar comes from, if it is not that of the file.
    pub icon: Option<String>,
}

pub enum Msg {
    Read(String, Result<Vec<Entry>, String>),
    Changed(String),
    Sides {
        drives: Vec<Drive>,
        usual: Vec<String>,
        bar: Vec<Pin>,
        names: HashMap<String, String>,
    },
    /// More of what was looked for, and whether that was all.
    Found(String, Vec<Entry>, bool),
    Part(u64, f32),
    Done(u64, Op, Result<Option<Done>, String>),
    Peek(String, Peek),
    /// What Windows knows about it.
    Facts(String, Vec<(String, String)>),
    Pic(String, Option<Pixels>),
    /// A picture was chosen for this folder.
    Icon(String, String),
    /// It could not be read this time; what was there before stays.
    NoPic(String),
    Go(String),
    /// A folder in a tab of its own, and what to choose there.
    Tab(String, Option<String>),
    Lost(String),
    Look(Box<Palette>, bool, Box<Config>),
}

/// The window, for questions Windows asks.
pub static OWNER: AtomicIsize = AtomicIsize::new(0);

pub fn read(post: Post<Msg>, dir: String, hidden: bool) {
    thread("read", move || {
        let r = folder::read(&dir, hidden).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => tr("This folder is not there any more").to_string(),
            std::io::ErrorKind::PermissionDenied => tr("Windows does not let you see this folder").into(),
            _ => e.to_string(),
        });
        post(Msg::Read(dir, r));
    });
}
/// Below a folder, level by level, so that what is near comes first.
pub fn seek(post: Post<Msg>, dir: String, query: String, hidden: bool, stop: Arc<AtomicBool>) {
    const MOST: usize = 500;
    thread("seek", move || {
        // More letters may follow.
        std::thread::sleep(Duration::from_millis(180));
        let (mut left, mut found, mut told, mut new) = (VecDeque::from([String::new()]), 0, Instant::now(), vec![]);
        while let Some(rel) = left.pop_front() {
            if stop.load(Relaxed) {
                return;
            }
            let at = if rel.is_empty() { dir.clone() } else { f::join(&dir, &rel) };
            let mut v = folder::read(&at, hidden).unwrap_or_default();
            f::sort(&mut v, f::By::Name, false);
            for e in v {
                let path = if rel.is_empty() { e.name.clone() } else { f::join(&rel, &e.name) };
                // A folder that is only a sign to another place could lead in a circle.
                if e.folder && !e.away && !std::fs::symlink_metadata(f::join(&dir, &path)).is_ok_and(|m| m.is_symlink()) {
                    left.push_back(path.clone());
                }
                if found < MOST && f::matches(&e.name, &query) {
                    found += 1;
                    new.push(Entry { name: path, ..e });
                }
            }
            if found >= MOST {
                break;
            }
            if !new.is_empty() && told.elapsed() > Duration::from_millis(250) {
                told = Instant::now();
                post(Msg::Found(query.clone(), std::mem::take(&mut new), false));
            }
        }
        post(Msg::Found(query, new, true));
    });
}

/// Drives, the usual folders, and what is on the bar.
pub fn sides(post: Post<Msg>) {
    thread("sides", move || {
        let cfg = Config::load(&data_dir().join("config.toml"));
        let usual = folder::usual();
        let mut bar = vec![];
        for id in &cfg.bar.files {
            let link = id.to_lowercase().ends_with(".lnk");
            let path = if link { apps::link_target(id).unwrap_or_default() } else { id.clone() };
            if path.contains(":\\") && Path::new(&path).exists() {
                bar.push(Pin {
                    name: cfg.bar.names.get(id).cloned().unwrap_or_else(|| util::file_stem(if link { id } else { &path })),
                    folder: Path::new(&path).is_dir(),
                    icon: cfg.bar.icons.get(id).cloned().or_else(|| link.then(|| id.clone())),
                    path,
                });
            }
        }
        let names = usual.iter().filter_map(|p| Some((p.to_lowercase(), folder::shown_name(p)?))).collect();
        // Shown without the drives first, should one of them take its time.
        post(Msg::Sides { drives: folder::drives(), usual, bar, names });
    });
}

pub fn perform(post: Post<Msg>, op: Op, stop: Arc<AtomicBool>, turn: u64) {
    let run = move || unsafe {
        let ole = OleInitialize(None);
        let told = std::sync::Mutex::new(-1.0f32);
        let (tell, to) = (post.clone(), turn);
        let progress: Post<f32> = Arc::new(move |x| {
            if let Ok(mut t) = told.lock() {
                if (x - *t).abs() >= 0.01 {
                    *t = x;
                    tell(Msg::Part(to, x));
                }
            }
        });
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fileops::perform(&op, OWNER.load(Relaxed), progress, stop)));
        let r = match r {
            Ok(r) => r.map_err(|e| e.message().trim().to_string()),
            Err(_) => Err(tr("That did not work").to_string()),
        };
        post(Msg::Done(turn, op, r));
        if ole.is_ok() {
            OleUninitialize();
        }
    };
    let _ = std::thread::Builder::new().name("work".into()).spawn(run);
}

/// Shows what is in the file that was chosen last; whatever was passed on the way is skipped.
pub fn peeker(post: Post<Msg>) -> Sender<(String, Entry)> {
    let (tx, rx) = channel::<(String, Entry)>();
    let one = move || {
        while let Ok(mut x) = rx.recv() {
            std::thread::sleep(Duration::from_millis(60));
            while let Ok(y) = rx.try_recv() {
                x = y;
            }
            let (p, e) = x;
            let k = folder::peek(&p, &e, 900);
            let key = format!("{p}|{}", e.changed);
            post(Msg::Peek(key.clone(), k));
            post(Msg::Facts(key, folder::facts(&p, &e)));
        }
    };
    let _ = std::thread::Builder::new().name("peek".into()).spawn(move || unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        one();
    });
    tx
}
/// Small pictures for lists, by key: `icon:`, `pic:` and, for folders with a picture of their own, `own:` with a path. `bar:`
/// is what a pin on the bar shows.
pub fn pictures(post: Post<Msg>) -> Sender<String> {
    let (tx, rx) = channel::<String>();
    thread("pictures", move || {
        while let Ok(k) = rx.recv() {
            let p = match k.split_once(':') {
                Some(("pic", p)) => folder::one(p).and_then(|e| match folder::peek(p, &e, 320) {
                    Peek::Picture(p) => Some(p),
                    _ => None,
                }),
                Some(("own", p)) => match folder::own_icon(p, 128) {
                    Ok(p) => p,
                    Err(_) => {
                        post(Msg::NoPic(k));
                        continue;
                    }
                },
                Some(("bar", p)) => folder::pin_icon(p, 128),
                Some((_, p)) => apps::icon(p, 48),
                None => None,
            };
            post(Msg::Pic(k, p));
        }
    });
    tx
}

/// Let the user choose a picture for a folder. A copy is kept, so that the original can go wherever it likes.
pub fn choose_icon(post: Post<Msg>, path: String) {
    thread("icon", move || {
        if let Some(file) = crate::pick::file() {
            post(Msg::Icon(path, std::fs::read(&file).ok().and_then(|b| copy_icon(&data_dir().join("folder-icons"), &file, &b)).unwrap_or(file)));
        }
    });
}
/// Called by what is in it: another picture under the same name is another file.
pub fn copy_icon(dir: &Path, file: &str, b: &[u8]) -> Option<String> {
    let sum = b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3));
    std::fs::create_dir_all(dir).ok()?;
    let to = dir.join(format!("{sum:016x}{}", f::split(f::name(file)).1.to_lowercase()));
    std::fs::write(&to, b).ok()?;
    Some(to.to_string_lossy().into_owned())
}

pub fn open(post: Post<Msg>, path: String) {
    thread("open", move || {
        if path.to_lowercase().ends_with(".lnk") {
            if let Some(t) = apps::link_target(&path).filter(|t| Path::new(t).is_dir()) {
                return post(Msg::Go(t));
            }
        }
        if !util::open(&path) && !Path::new(&path).exists() {
            post(Msg::Lost(path));
        }
    });
}
/// Something typed as a path, or handed over by another program.
pub fn look_at(post: Post<Msg>, path: String, tab: bool) {
    thread("look", move || match std::fs::metadata(&path) {
        Ok(m) if m.is_dir() => post(if tab { Msg::Tab(path, None) } else { Msg::Go(path) }),
        Ok(_) => {
            let (dir, name) = (f::parent(&path).unwrap_or_default().to_string(), f::name(&path).to_string());
            post(Msg::Tab(dir, Some(name)))
        }
        Err(_) => post(Msg::Lost(path)),
    });
}

/// The same colours as the bar has.
pub fn colours(cfg: &Config, wall: Option<Color>) -> (Palette, bool) {
    let sys = system_look();
    smooth_core::i18n::set(match cfg.general.language {
        Lang::Auto => sys.tongue,
        Lang::En => Tongue::En,
        Lang::Pl => Tongue::Pl,
        Lang::Pt => Tongue::Pt,
    });
    let dark = match cfg.look.theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::Auto => sys.dark,
    };
    let own = match cfg.look.accent.as_str() {
        "windows" => sys.accent.map(|c| smooth_core::color::readable(rgb(c))),
        c => Color::parse(c),
    };
    let accent = own.or(wall).unwrap_or(rgb(0x7aa2f7));
    let h24 = match cfg.general.clock {
        smooth_core::config::Clock::Auto => sys.h24,
        smooth_core::config::Clock::H24 => true,
        smooth_core::config::Clock::H12 => false,
    };
    // There is far more to read here than on the bar, so the glass is never as clear.
    (Palette::new(dark, accent, cfg.look.tint.max(0.84)), h24)
}
pub fn look(post: Post<Msg>, at: (i32, i32)) {
    thread("colours", move || {
        let cfg = Config::load(&data_dir().join("config.toml"));
        let small = wallpaper::pixels(&wallpaper::current(at.0, at.1), 320, 180);
        let (p, h24) = colours(&cfg, smooth_core::color::accent(&small.rgba()));
        post(Msg::Look(Box::new(p), h24, Box::new(cfg)));
    });
}
/// Which of these were not asked for yet.
pub fn unasked(have: &HashSet<String>, want: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    want.into_iter().filter(|k| !have.contains(k) && seen.insert(k.clone())).collect()
}
