//! Everything in one file, and back again, here or on another computer.
use crate::explorer::{self, work::copy_icon};
use crate::jobs::{Link, Msg};
use smooth_core::backup::{self, Backup, Extra, Moves};
use smooth_core::config::Config;
use smooth_core::folders::{name, Kept};
use smooth_core::i18n::tr;
use smooth_core::store::{self, OwnEvent, Todo};
use smooth_platform::util::{data_dir, thread};
use smooth_platform::{apps, folder, util};
use std::path::{Path, PathBuf};

/// What the bar itself keeps in memory.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mine {
    pub cfg: Config,
    pub todos: Vec<Todo>,
    pub own: Vec<OwnEvent>,
}
#[derive(Debug)]
pub enum Event {
    Saved(String),
    /// What was in the file, and what of the bar is not on this computer.
    Read(Box<Mine>, usize),
    Failed(&'static str),
}

/// How everything was before the last time a file was read.
pub fn undo_path() -> PathBuf {
    data_dir().join("before-import.smooth")
}

/// The folders that can be elsewhere on another computer.
fn places() -> Vec<(String, String)> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let mut v = vec![("smooth".to_string(), data_dir().to_string_lossy().into_owned())];
    for (what, k) in [("profile", "USERPROFILE"), ("onedrive", "OneDrive"), ("programs", "ProgramFiles"), ("programs-32", "ProgramFiles(x86)")] {
        v.extend(var(k).map(|p| (what.to_string(), p)));
    }
    v.extend(folder::usual_named().into_iter().map(|(k, p)| (k.to_string(), p)));
    let info = ["LOCALAPPDATA", "APPDATA"].into_iter().filter_map(|k| store::read(&Path::new(&var(k)?).join(r"Dropbox\info.json"))).next();
    v.extend(info.iter().flat_map(|t| backup::dropbox(t)));
    v
}
fn gather(m: &Mine) -> Backup {
    let explorer = explorer::kept();
    let files = backup::needed(&m.cfg, &explorer).into_iter().filter_map(|path| {
        let mut x = Extra { path, ..Default::default() };
        if !x.shortcut() && !x.picture() || std::fs::metadata(&x.path).ok()?.len() > backup::BIGGEST {
            return None;
        }
        x.data = backup::to_base64(&std::fs::read(&x.path).ok()?);
        x.target = if x.shortcut() { apps::link_target(&x.path).unwrap_or_default() } else { String::new() };
        Some(x)
    });
    Backup {
        smooth: env!("CARGO_PKG_VERSION").into(),
        made: smooth_core::date::stamp(util::local_now()),
        computer: std::env::var("COMPUTERNAME").unwrap_or_default(),
        places: places(),
        config: m.cfg.to_text().unwrap_or_default(),
        files: files.collect(),
        explorer,
        todos: m.todos.clone(),
        events: m.own.clone(),
    }
}
fn write(m: &Mine, to: &Path) -> std::io::Result<()> {
    store::save(to, &gather(m))
}

/// Ask where, and put everything there.
pub fn export(link: &Link, m: Mine) {
    let link = link.clone();
    thread("export", move || {
        let day = smooth_core::date::stamp(util::local_now());
        let day = day.split(' ').next().unwrap_or_default();
        let Some(to) = crate::pick::save_as(&format!("Smooth {day}"), backup::EXT) else { return };
        link.send(Msg::Backup(match write(&m, Path::new(&to)) {
            Ok(()) => Event::Saved(to),
            Err(_) => Event::Failed(tr("The file could not be written")),
        }));
    });
}
/// Ask which file, and take over what is in it.
pub fn import(link: &Link, m: Mine) {
    let link = link.clone();
    thread("import", move || {
        if let Some(from) = crate::pick::backup() {
            link.send(Msg::Backup(take(&m, Path::new(&from), true)));
        }
    });
}
/// Back to how it was before.
pub fn undo(link: &Link, m: Mine) {
    let link = link.clone();
    thread("undo import", move || {
        let e = take(&m, &undo_path(), false);
        if matches!(e, Event::Read(..)) {
            let _ = std::fs::remove_file(undo_path());
        }
        link.send(Msg::Backup(e));
    });
}

fn take(now: &Mine, from: &Path, keep: bool) -> Event {
    let Some(b) = std::fs::read_to_string(from).ok().and_then(|t| Backup::parse(&t)) else { return Event::Failed(tr("This is not a backup of Smooth")) };
    // An open window would write over what comes in when it closes.
    if !explorer::leave() {
        return Event::Failed(tr("The file window is still busy"));
    }
    if keep && write(now, &undo_path()).is_err() {
        return Event::Failed(tr("The file could not be written"));
    }
    let (cfg, kept) = settle(&b, &places(), &data_dir());
    if explorer::put(&kept).is_err() {
        return Event::Failed(tr("The file could not be written"));
    }
    let missing = cfg.bar.pins.iter().flatten().filter(|p| p.contains(":\\") && !Path::new(p).exists()).count();
    Event::Read(Box::new(Mine { cfg, todos: b.todos, own: b.events }), missing)
}
/// Write the pictures and shortcuts that are missing here, and say everything in the places of this computer.
fn settle(b: &Backup, here: &[(String, String)], data: &Path) -> (Config, Kept) {
    let base = Moves::new(&b.places, here);
    let mut moves = base.clone();
    for x in &b.files {
        let at = base.path(&x.path);
        if Path::new(&at).exists() {
            continue;
        }
        let Some(bytes) = backup::from_base64(&x.data) else { continue };
        let new = if x.shortcut() {
            let new = crate::shortcuts::put(data, &x.path, &bytes);
            let to = base.path(&x.target);
            if let Some(n) = new.as_ref().filter(|_| to != x.target && Path::new(&to).exists()) {
                let _ = apps::retarget(Path::new(n), &|p| base.path(p));
            }
            new
        } else if x.picture() {
            copy_icon(&data.join("folder-icons"), name(&x.path), &bytes)
        } else {
            None
        };
        if let Some(n) = new {
            moves.add(&x.path, &n);
        }
    }
    b.settle(&moves)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn from_one_computer_to_another() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let base = std::env::temp_dir().join(format!("smooth-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let s = |p: PathBuf| p.to_string_lossy().into_owned();
        let (old, new) = (base.join("old"), base.join("new"));
        std::fs::create_dir_all(old.join("box").join("One")).unwrap();
        std::fs::create_dir_all(new.join("Dropbox").join("One")).unwrap();
        std::fs::create_dir_all(new.join("data")).unwrap();
        // A shortcut to a folder that is elsewhere on the other computer.
        let link = s(old.join("one.lnk"));
        apps::write_link(Path::new(&link), &s(old.join("box").join("One")), "", "").unwrap();
        let x = |path: String, target: String, data: &[u8]| Extra { path, target, data: backup::to_base64(data) };
        let mut cfg = Config::default();
        let pin = r"Q:\kept\one.lnk";
        cfg.bar.pins = Some(vec![pin.into()]);
        cfg.bar.icons.insert(pin.into(), r"Q:\pics\a.ico".into());
        let b = Backup {
            smooth: "0.6.3".into(),
            places: vec![("dropbox-personal".into(), s(old.join("box")))],
            config: cfg.to_text().unwrap(),
            files: vec![
                x(pin.into(), s(old.join("box").join("One")), &std::fs::read(&link).unwrap()),
                x(r"Q:\pics\a.ico".into(), String::new(), b"icon"),
                x(r"Q:\..\bad.exe".into(), String::new(), b"MZ"),
            ],
            ..Default::default()
        };
        let (c, _) = settle(&b, &[("dropbox-personal".into(), s(new.join("Dropbox")))], &new.join("data"));
        let id = c.bar.pins.unwrap().remove(0);
        assert!(id.ends_with(r"\one.lnk") && Path::new(&id).starts_with(new.join("data")), "{id}");
        let seen = std::cell::RefCell::new(vec![]);
        let look = |p: &str| {
            seen.borrow_mut().push(p.to_lowercase());
            p.to_string()
        };
        apps::retarget(Path::new(&id), &look).unwrap();
        assert_eq!(seen.borrow()[0], s(new.join("Dropbox").join("One")).to_lowercase());
        let icon = &c.bar.icons[&id];
        assert_eq!(std::fs::read(icon).unwrap(), b"icon");
        assert!(!new.join("bad.exe").exists() && !base.join("bad.exe").exists());
        let _ = std::fs::remove_dir_all(&base);
    }
    #[test]
    fn out_and_in_again_changes_nothing() {
        let base = std::env::temp_dir().join(format!("smooth-again-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let icon = base.join("a.png");
        std::fs::write(&icon, b"picture").unwrap();
        let mut cfg = Config::default();
        cfg.general.name = "Rui".into();
        cfg.bar.icons.insert("start".into(), icon.to_string_lossy().into_owned());
        cfg.repair();
        let to = base.join("all.smooth");
        write(&Mine { cfg: cfg.clone(), ..Default::default() }, &to).unwrap();
        let b = Backup::parse(&std::fs::read_to_string(&to).unwrap()).unwrap();
        assert_eq!((b.files.len(), b.places.iter().any(|p| p.0 == "profile")), (1, true));
        assert_eq!(settle(&b, &places(), &base).0, cfg);
        // Without the picture, the one from the file is used.
        std::fs::remove_file(&icon).unwrap();
        let c = settle(&b, &places(), &base).0;
        assert_eq!(std::fs::read(&c.bar.icons["start"]).unwrap(), b"picture");
        let _ = std::fs::remove_dir_all(&base);
    }
    #[test]
    fn only_a_backup_is_taken() {
        let f = std::env::temp_dir().join(format!("smooth-no-backup-{}.smooth", std::process::id()));
        std::fs::write(&f, "{}").unwrap();
        assert!(matches!(take(&Mine::default(), &f, true), Event::Failed(_)));
        let _ = std::fs::remove_file(&f);
    }
}
