//! The window without a window: a real folder, clicks and keys.
use super::model::*;
use super::work::Msg;
use smooth_core::color::{rgb, Palette};
use smooth_core::config::Config;
use smooth_core::folders::{join, Kept, Picks};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

struct Bench {
    m: Model,
    rx: Receiver<Msg>,
    dir: String,
}
impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
impl Bench {
    fn new(name: &str) -> Bench {
        let dir = std::env::temp_dir().join(format!("smooth-win-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("a").join("deep")).unwrap();
        std::fs::create_dir_all(dir.join("b")).unwrap();
        for f in ["one.txt", "two.txt", "a/deep/one more.txt"] {
            std::fs::write(dir.join(f), f).unwrap();
        }
        let (tx, rx) = channel();
        let sh = std::rc::Rc::new(smooth_compose::Gfx::fonts().unwrap());
        let mut m = Model::new(Palette::new(true, rgb(0x7fd6a6), 0.8), true, Config::default(), Kept::default(), sh, Arc::new(move |x| drop(tx.send(x))), false);
        let dir = dir.to_string_lossy().trim_end_matches('\\').to_string();
        m.add_tab(&dir);
        let mut b = Bench { m, rx, dir };
        b.wait(|m| !m.list(&m.t().place().at).is_empty());
        b
    }
    /// Hear what the threads say until it is as wanted.
    fn wait(&mut self, ok: impl Fn(&Model) -> bool) {
        for _ in 0..200 {
            self.m.settle();
            if ok(&self.m) {
                return;
            }
            if let Ok(x) = self.rx.recv_timeout(Duration::from_millis(50)) {
                self.m.hear(x);
            }
        }
        panic!("it never came");
    }
    fn names(&self) -> Vec<String> {
        self.m.list(&self.m.t().place().at).iter().map(|e| e.name.clone()).collect()
    }
    fn key(&mut self, k: VIRTUAL_KEY) {
        self.m.key(k.0);
        self.m.settle();
    }
}

#[test]
fn walking_through_folders() {
    let mut b = Bench::new("walk");
    assert_eq!(b.names(), ["a", "b", "one.txt", "two.txt"]);
    b.key(VK_DOWN);
    // What is chosen opens a column of its own.
    assert_eq!(b.m.columns().last(), Some(&join(&b.dir, "a")));
    let a = join(&b.dir, "a");
    b.wait(|m| !m.list(&a).is_empty());
    b.key(VK_RIGHT);
    assert_eq!((b.m.t().place().at.clone(), b.m.t().place().picks.single()), (a.clone(), Some("deep")));
    b.key(VK_LEFT);
    assert_eq!((b.m.t().place().at.clone(), b.m.t().place().picks.single()), (b.dir.clone(), Some("a")));
    b.key(VK_BROWSER_BACK);
    assert_eq!(b.m.t().place().at, a, "back to where one was");
    b.key(VK_BROWSER_BACK);
    b.key(VK_BROWSER_FORWARD);
    assert_eq!(b.m.t().place().at, a);
}

/// Desktop at the side is where it begins, not the drive it is on.
#[test]
fn it_begins_where_one_came_in() {
    let mut b = Bench::new("top");
    let a = join(&b.dir, "a");
    b.m.usual = vec![b.dir.clone()];
    b.m.settle();
    assert_eq!(b.m.columns(), [b.dir.clone()]);
    b.m.pick_for_test("a");
    b.wait(|m| !m.list(&a).is_empty());
    assert_eq!(b.m.columns(), [b.dir.clone(), a.clone()]);
    // Into another of the places: the way there stays.
    b.m.usual.push(a.clone());
    b.key(VK_RIGHT);
    assert_eq!(b.m.columns()[..2], [b.dir.clone(), a.clone()]);
    // Above it, only as far as one goes.
    b.m.go(&b.dir);
    b.key(VK_BACK);
    let up = std::path::Path::new(&b.dir).parent().unwrap().to_string_lossy().into_owned();
    b.wait(|m| !m.list(&up).is_empty());
    assert_eq!(b.m.columns(), [up, b.dir.clone()]);
}

#[test]
fn letters_find_names_and_the_search_goes_down() {
    let mut b = Bench::new("find");
    b.m.char('t');
    assert_eq!(b.m.t().place().picks.single(), Some("two.txt"));
    b.m.field = Some((Field::Seek, Default::default()));
    b.m.insert("one");
    assert_eq!(b.names(), ["one.txt"], "what is here comes at once");
    b.wait(|m| m.t().seek.as_ref().is_some_and(|s| s.done));
    assert_eq!(b.names(), ["one.txt", r"a\deep\one more.txt"]);
    b.key(VK_RETURN);
    b.key(VK_DOWN);
    assert_eq!(b.m.chosen(), [join(&b.dir, r"a\deep\one more.txt")], "it can be worked with where it is");
    b.key(VK_ESCAPE);
    assert_eq!(b.names().len(), 4);
}

#[test]
fn two_folders_and_where_things_go() {
    let mut b = Bench::new("two");
    b.m.usual = vec![join(&b.dir, "b")];
    b.m.pick_for_test("two.txt");
    b.key(VK_F2);
    let Some((Field::Rename(n), t)) = &b.m.field else { panic!() };
    assert_eq!((n.as_str(), t.selected().as_str()), ("two.txt", "two"), "the ending is not chosen");
    b.key(VK_ESCAPE);
    assert!(b.m.field.is_none());
    b.m.mode_for_test(Mode::Two);
    b.m.settle();
    assert_eq!(b.m.t().places[1].at, join(&b.dir, "b"));
    b.key(VK_TAB);
    assert_eq!(b.m.t().side, 1);
    // Into itself, and to where it is already.
    let (a, dir) = (join(&b.dir, "a"), b.dir.clone());
    b.m.send(vec![a.clone()], &join(&a, "deep"), false);
    assert!(b.m.busy.is_none() && b.m.note.as_ref().is_some_and(|n| n.bad));
    b.m.send(vec![a], &dir, false);
    assert!(b.m.busy.is_none());
}

/// Windows tells a new window that it is in front before there is anything to show.
#[test]
fn nothing_to_show_yet() {
    let sh = std::rc::Rc::new(smooth_compose::Gfx::fonts().unwrap());
    let mut m = Model::new(Palette::new(true, rgb(0x7fd6a6), 0.8), true, Config::default(), Kept::default(), sh, Arc::new(|_| {}), false);
    m.refresh();
    m.move_to(Some((5.0, 5.0)));
    m.wheel(1.0, 5.0, 5.0);
    m.settle();
    m.hear(Msg::Lost("x".into()));
    m.hear(Msg::Found("x".into(), vec![], true));
    m.hear(Msg::Read("x".into(), Ok(vec![])));
    assert!(m.keep().tabs.is_empty() && m.target(5.0, 5.0).is_none());
    m.hear(Msg::Tab(std::env::temp_dir().to_string_lossy().into_owned(), None));
    m.settle();
    assert_eq!(m.tabs.len(), 1);
}

#[test]
fn what_is_kept() {
    let mut b = Bench::new("kept");
    b.m.usual = vec![r"C:\one".into()];
    b.m.favourite(r"C:\two");
    assert_eq!(b.m.favourites(), [r"C:\one", r"C:\two"], "the usual ones stay");
    b.m.favourite(r"c:\ONE");
    assert_eq!(b.m.favourites(), [r"C:\two"]);
    b.m.colour(r"C:\Two", Some(3));
    // The picture of a folder goes along when it is moved, and a copy of the file is what is used.
    let png = join(&b.dir, "EV.PNG");
    std::fs::write(&png, b"picture").unwrap();
    let copy = super::work::copy_icon(&std::path::Path::new(&b.dir).join("kept"), &png, &std::fs::read(&png).unwrap()).unwrap();
    std::fs::remove_file(&png).unwrap();
    assert!(copy.ends_with(".png") && std::fs::read(&copy).unwrap() == b"picture");
    b.m.hear(Msg::Icon(r"C:\Dropbox\1_EV".into(), copy.clone()));
    assert_eq!(b.m.chosen_icon(r"c:\dropbox\1_ev"), Some(&copy));
    b.m.cfg.bar.icons.insert(r"C:\Dropbox\2_GF".into(), "gf.ico".into());
    assert_eq!(b.m.chosen_icon(r"C:\dropbox\2_gf").map(String::as_str), Some("gf.ico"), "as on the bar");
    b.m.set_icon(r"C:\Dropbox\1_EV", None);
    assert_eq!(b.m.chosen_icon(r"C:\Dropbox\1_EV"), None);
    b.m.add_tab(&b.dir.to_uppercase());
    assert_eq!(b.m.tabs.len(), 1, "the same folder is not opened twice");
    let k = b.m.keep();
    assert_eq!((k.tabs, k.colours.get(r"c:\two")), (vec![b.dir.clone()], Some(&3)));
}

#[test]
fn the_column_for_a_file_can_be_made_wider() {
    let mut b = Bench::new("edge");
    let right = 1000.0;
    b.m.preview.set(300.0);
    b.m.spots = vec![super::model::Spot { r: smooth_core::rect(right - 300.0 - 5.0, 0.0, 10.0, 500.0), hit: super::model::Hit::Edge }];
    b.m.press(700.0, 50.0, false);
    b.m.move_to(Some((600.0, 90.0)));
    assert_eq!(b.m.kept.preview, 400.0);
    b.m.release(600.0, 90.0);
    b.m.move_to(Some((500.0, 90.0)));
    assert_eq!(b.m.keep().preview, 400.0, "nobody holds it any more");
    b.m.press(700.0, 50.0, true);
    assert_eq!(b.m.kept.preview, 0.0);
}

/// On Windows itself this goes through its own copying, with everything it asks and offers.
#[test]
fn work_and_undo() {
    let mut b = Bench::new("work");
    let to = join(&b.dir, "b");
    b.m.send(vec![join(&b.dir, "one.txt")], &to, false);
    b.wait(|m| m.busy.is_none());
    if b.m.note.as_ref().is_some_and(|n| n.bad) {
        // The simulator this is also tried on has no such thing.
        assert!(std::env::var_os("WINEPREFIX").is_some(), "{}", b.m.note.as_ref().unwrap().text);
        return;
    }
    assert!(std::path::Path::new(&join(&to, "one.txt")).exists() && !std::path::Path::new(&join(&b.dir, "one.txt")).exists());
    b.m.put_back();
    b.wait(|m| m.busy.is_none());
    assert!(std::path::Path::new(&join(&b.dir, "one.txt")).exists());
    b.m.new_folder();
    b.wait(|m| m.busy.is_none() && matches!(m.field, Some((Field::Rename(_), _))));
    b.m.insert("Nova");
    b.key(VK_RETURN);
    b.wait(|m| m.busy.is_none() && m.t().place().picks.single() == Some("Nova"));
    assert_eq!(b.m.t().place().picks, Picks::many(["Nova".to_string()]));
}

/// Every way of looking, light and dark. `SMOOTH_DRAW=folder` keeps the pictures.
#[test]
fn it_can_be_drawn() {
    let Ok(studio) = smooth_compose::Studio::new() else { return };
    let to = std::env::var("SMOOTH_DRAW").ok();
    for (name, dark) in [("", true), ("two", true), ("grid", true), ("rename", true), ("", false)] {
        let pal = Palette::new(dark, rgb(0x7fd6a6), 0.9);
        let (w, h) = (1320, 780);
        let px = studio.offscreen(w, h, 1.0, |p| super::demo(p, name, pal)).unwrap();
        assert!(px.as_chunks::<4>().0.iter().any(|c| c != &px[..4]), "{name}");
        if let Some(d) = &to {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            smooth_platform::image::save_png(&std::path::Path::new(d).join(format!("files-{name}-{dark}.png")), &smooth_platform::image::Pixels { w, h, bgra: px }).unwrap();
        }
    }
}
