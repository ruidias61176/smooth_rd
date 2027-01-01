//! The island at the top of the screen: what is playing, what just came in, and files put down there for a while.
use super::bar::music_color;
use super::home::media;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::{Align, Shared};
use smooth_core::i18n::{decimal, plural, tr};
use smooth_core::{rect, Rect};

const PAD: f32 = 12.0;
const W: f32 = 404.0;
const PLAYER: f32 = 116.0;
/// A file in the tray, and how many there are in a row and shown at all.
const TILE: (f32, f32) = (76.0, 92.0);
const ROW: usize = 5;
const MOST: usize = 10;
const HEAD: f32 = 32.0;
/// The row of batteries.
const POWER: f32 = 40.0;
/// The note, as far as it fits on a line.
const PAPER: f32 = 38.0;
/// A line about the song, and the buttons below.
const FACT: f32 = 23.0;
const KEYS: f32 = 42.0;
/// The words of the song: the line that is sung, with the ones around it.
const WORDS: f32 = 84.0;

fn rows(n: usize) -> f32 {
    n.min(MOST).div_ceil(ROW) as f32
}
/// What is known of the song besides its name.
pub fn facts(st: &State) -> Vec<(&'static str, String)> {
    let Some(t) = &st.track else { return vec![] };
    let a = &t.about;
    let some = |n: u32| (n > 0).then_some(n);
    let join = |v: Vec<String>, by: &str| v.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(by);
    let number = match (some(a.number), some(a.count)) {
        (Some(n), Some(all)) if all >= n => tr("{} of {}").replacen("{}", &n.to_string(), 1).replacen("{}", &all.to_string(), 1),
        (Some(n), _) => n.to_string(),
        _ => String::new(),
    };
    let name = smooth_core::folders::name(&a.file);
    let kind = name.rsplit_once('.').map(|x| x.1).filter(|e| (2..=4).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric()));
    let rate = some(a.rate).map(|r| decimal(if r % 1000 == 0 { format!("{} kHz", r / 1000) } else { format!("{:.1} kHz", r as f32 / 1000.0) }));
    let channels = match a.channels {
        0 => String::new(),
        1 => tr("Mono").into(),
        2 => tr("Stereo").into(),
        n => tr("{} channels").replace("{}", &n.to_string()),
    };
    let sound = vec![kind.map(str::to_uppercase).unwrap_or_default(), some(a.bitrate).map(|b| format!("{b} kbps")).unwrap_or_default(), rate.unwrap_or_default(), channels];
    let size = if a.bytes > 0 { bytes(a.bytes) } else { String::new() };
    let all = vec![
        (tr("Album"), join(vec![a.album.clone(), year(&a.year).to_string()], " · ")),
        (tr("Song number"), number),
        (tr("Genre"), a.genre.clone()),
        (tr("Sound"), join(sound, " · ")),
        (tr("File"), join(vec![name.to_string(), size], " · ")),
        (tr("Player"), st.app_name(&t.app)),
    ];
    all.into_iter().filter(|f| !f.1.trim().is_empty()).collect()
}
/// The year of a date, however it is written.
fn year(date: &str) -> &str {
    date.split(|c: char| !c.is_ascii_digit()).find(|p| p.len() == 4).unwrap_or(date)
}
/// What brings the player to the front. One that has hidden itself at the side of the screen or next to the clock has no
/// window in the list; it is called as if it was started again then.
fn to_player(st: &State) -> Option<Act> {
    let app = &st.track.as_ref()?.app;
    let own = |id: &String| id.eq_ignore_ascii_case(app) || st.app(id).is_some_and(|a| a.target.eq_ignore_ascii_case(app));
    st.wins.iter().find(|w| st.owner.get(&w.hwnd).is_some_and(own)).map(|w| Act::Window(w.hwnd)).or_else(|| {
        let known = st.apps.iter().find(|a| own(&a.id)).map(|a| a.id.clone());
        known.or_else(|| app.contains(":\\").then(|| app.clone())).map(Act::Launch)
    })
}
fn has_file(st: &State) -> bool {
    st.track.as_ref().is_some_and(|t| t.about.file.contains(":\\") || t.about.file.starts_with(r"\\"))
}
fn more_height(st: &State) -> f32 {
    let keys = if has_file(st) || to_player(st).is_some() { KEYS } else { 0.0 };
    10.0 + facts(st).len() as f32 * FACT + keys
}
fn more(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    a.cut_top(8.0);
    let a = a.inset(6.0, 0.0);
    let mut y = a.y;
    for (name, value) in facts(st) {
        let r = rect(a.x, y, a.w, FACT);
        ui.text(name, rect(r.x, r.y, 84.0, r.h), 12.0, 400, c.dim);
        ui.text(&value, rect(r.x + 90.0, r.y, r.w - 90.0, r.h), 12.5, 500, c.text);
        y += FACT;
    }
    let mut keys = rect(a.x, y + 8.0, a.w, 30.0);
    let mut key = |label: &str, act: Act| {
        let w = ui.p.measure(label, 12.5, 600) + 28.0;
        ui.button(keys.cut_left(w), None, label, Kind::Normal, act);
        keys.cut_left(8.0);
    };
    if let Some(act) = to_player(st) {
        key(tr("Open the player"), act);
    }
    if has_file(st) {
        key(tr("Show in folder"), Act::Reveal(st.track.as_ref().unwrap().about.file.clone()));
    }
}
/// The line that is being sung, or nothing while nobody sings.
fn sung(st: &State) -> Option<&str> {
    let (l, at) = st.words()?;
    l.get(at?).map(|l| l.text.as_str()).filter(|t| !t.is_empty())
}
fn words(ui: &mut Ui, a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some((l, at)) = st.words() else { return };
    let now = at.map_or(-1, |i| i as isize);
    for (i, by) in [-1isize, 0, 1].into_iter().enumerate() {
        let Some(line) = usize::try_from(now + by).ok().and_then(|i| l.get(i)) else { continue };
        let text = if line.text.is_empty() { "♪" } else { &line.text };
        let r = rect(a.x + 8.0, a.y + 10.0 + i as f32 * 23.0, a.w - 16.0, 23.0);
        if by == 0 {
            ui.center(text, r, 14.5, 600, c.text);
        } else {
            ui.center(text, r, 12.5, 400, c.faint);
        }
    }
}
fn note_body(t: &Toast) -> String {
    let b = t.note.body.replace('\n', " · ");
    if b.is_empty() {
        t.note.app.clone()
    } else {
        b
    }
}

pub fn size(st: &State, sh: &Shared, f: Face) -> (f32, f32) {
    let wide = |s: &str, size, weight| sh.measure(s, size, weight, None).0;
    match f {
        Face::Song => {
            // With words it stays as wide as the longest line may be, or it would move all the time.
            let w = if st.words().is_some() { 250.0 } else { st.track.as_ref().map_or(0.0, |t| wide(&t.title, 13.0, 600).max(wide(&t.artist, 11.5, 400))) };
            (8.0 + 30.0 + 10.0 + w.clamp(90.0, 250.0).ceil() + 2.0 + 14.0 + 26.0 + 16.0, 46.0)
        }
        Face::Note => {
            let w = st.high.note.as_ref().map_or(0.0, |t| wide(&t.note.title, 13.5, 600).max(wide(&note_body(t), 12.5, 400)));
            (16.0 + 34.0 + 12.0 + w.clamp(170.0, 360.0).ceil() + 2.0 + 8.0 + 28.0 + 12.0, 60.0)
        }
        Face::Drop => (320.0, 104.0),
        Face::Full => {
            let (song, files) = (st.top_song(), st.top_files());
            let tray = if files { HEAD + rows(st.high.files.len()) * TILE.1 } else { 0.0 };
            let about = if song && st.cfg.top.more { more_height(st) } else { 0.0 };
            let power = if st.top_batteries() { POWER + if song || files { 8.0 } else { 0.0 } } else { 0.0 };
            let paper = if st.top_note() { PAPER + if song || files || power > 0.0 { 8.0 } else { 0.0 } } else { 0.0 };
            let about = about + if song && st.words().is_some() { WORDS } else { 0.0 };
            (W, paper + power + about + PAD * 2.0 + if song { PLAYER } else { 0.0 } + if song && files { 8.0 } else { 0.0 } + tray)
        }
    }
}

pub fn draw(ui: &mut Ui, f: Face) {
    let (st, c) = (ui.st, ui.c);
    let a = ui.p.area();
    match f {
        Face::Song => {
            let Some(t) = &st.track else { return };
            ui.spot(a, &format!("{} – {}", t.title, t.artist), a.h / 2.0, Act::TopOpen);
            let pic = rect(8.0, 8.0, 30.0, 30.0);
            match &st.cover {
                Some(k) => ui.p.image(&k.1, pic, 9.0, 1.0),
                None => ui.picture(&IconRef::App(t.app.clone()), pic),
            }
            let r = rect(48.0, 0.0, a.w - 48.0 - 56.0, a.h);
            let second = sung(st).unwrap_or(&t.artist);
            if second.is_empty() {
                ui.text(&t.title, r, 13.0, 600, c.text);
            } else {
                ui.text(&t.title, rect(r.x, 6.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(second, rect(r.x, 23.0, r.w, 16.0), 11.5, 400, if sung(st).is_some() { c.accent } else { c.dim });
            }
            ui.out.wave = Some((rect(a.w - 42.0, 13.0, 26.0, 20.0), music_color(st)));
        }
        Face::Note => {
            let Some(t) = &st.high.note else { return };
            let n = &t.note;
            ui.spot(a, &format!("{}: {}. {}", n.app, n.title, n.body), 24.0, Act::NoteOpen(n.id));
            ui.sender(n, rect(16.0, 13.0, 34.0, 34.0));
            let r = rect(62.0, 0.0, a.w - 62.0 - 48.0, a.h);
            ui.text(if n.title.is_empty() { &n.app } else { &n.title }, rect(r.x, 11.0, r.w, 20.0), 13.5, 600, c.text);
            ui.text(&note_body(t), rect(r.x, 31.0, r.w, 18.0), 12.5, 400, c.dim);
            ui.icon_button(rect(a.w - 40.0, 16.0, 28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
        }
        Face::Drop => {
            let r = a.inset(10.0, 10.0);
            ui.p.fill(r, 18.0, c.accent.alpha(0.14));
            ui.p.stroke(r, 18.0, 1.5, c.accent.alpha(0.7));
            ui.p.icon(g::DOWNLOAD, rect(r.x, r.y + 16.0, r.w, 24.0), 20.0, c.accent);
            ui.center(tr("Drop here to keep for later"), rect(r.x, r.y + 48.0, r.w, 20.0), 13.0, 600, c.text);
        }
        Face::Full => {
            let mut a = a.inset(PAD, PAD);
            if st.top_song() {
                media(ui, a.cut_top(PLAYER), Some(st.cfg.top.more));
                if st.words().is_some() {
                    words(ui, a.cut_top(WORDS));
                }
                if st.cfg.top.more {
                    more(ui, a.cut_top(more_height(st)));
                }
                a.cut_top(8.0);
            }
            if st.top_note() {
                let r = a.cut_top(PAPER);
                a.cut_top(8.0);
                ui.card(r);
                ui.spot(r, tr("Note"), 14.0, Act::Open(What::Note));
                let mut q = r.inset(12.0, 0.0);
                ui.p.icon(g::EDIT, q.cut_left(18.0), 14.0, c.accent);
                q.cut_left(8.0);
                let line = st.draft(Field::Note).lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
                ui.text(line, q, 13.0, 500, c.text);
            }
            if st.top_batteries() {
                batteries(ui, a.cut_top(POWER));
                a.cut_top(8.0);
            }
            if st.top_files() {
                tray(ui, a);
            }
        }
    }
}

fn batteries(ui: &mut Ui, a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let all: Vec<_> = st.batteries().take(3).collect();
    let w = a.w / all.len().max(1) as f32;
    for (i, (d, b)) in all.into_iter().enumerate() {
        let r = rect(a.x + i as f32 * w, a.y, w, a.h).inset(3.0, 1.0);
        ui.spot(r, &format!("{} {b}%{}", d.name, if d.charging == Some(true) { format!(", {}", tr("Charging")) } else { String::new() }), 12.0, Act::Open(What::Quick(Quick::Bluetooth))).tip =
            Some(if d.charging == Some(true) { format!("{} · {}", d.name, tr("Charging")) } else { d.name.clone() });
        ui.battery(Some(b), &format!("{:?}", d.kind).to_lowercase(), d.charging == Some(true), rect(r.x + 5.0, r.cy() - 14.0, 28.0, 28.0));
        let t = rect(r.x + 41.0, r.y, r.w - 45.0, r.h);
        ui.text(&format!("{b}%"), rect(t.x, t.y + 2.0, t.w, 18.0), 13.0, 600, if b <= 20 { charge_color(&c, b) } else { c.text });
        ui.text(&d.name, rect(t.x, t.y + 19.0, t.w, 15.0), 11.0, 400, c.dim);
    }
}

fn tray(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let all = &st.high.files;
    let mut head = a.cut_top(HEAD);
    ui.icon_button(head.cut_right(28.0).center(26.0, 26.0), g::CLOSE, tr("Empty the tray"), Act::TopEmpty).tip = Some(tr("Empty the tray").into());
    if all.len() > 1 {
        // The whole lot in one go.
        let label = tr("Drag all");
        let w = ui.p.measure(label, 12.0, 600) + 24.0;
        let r = head.cut_right(w + 6.0);
        ui.button(rect(r.x, r.y + 3.0, w, 24.0), None, label, Kind::Normal, Act::None).take = Some(Top::ALL);
    }
    head.cut_left(4.0);
    ui.text(&plural(all.len() as u64, "file", "files", ["plik", "pliki", "plików"]), head, 12.5, 600, c.dim);
    for (i, f) in all.iter().enumerate().take(MOST) {
        let r = rect(a.x + (i % ROW) as f32 * TILE.0, a.y + (i / ROW) as f32 * TILE.1, TILE.0, TILE.1);
        let name = smooth_core::folders::name(f);
        if i + 1 == MOST && all.len() > MOST {
            ui.center(&format!("+{}", all.len() - MOST + 1), r, 15.0, 600, c.dim);
            return;
        }
        let s = ui.spot(r.inset(2.0, 2.0), name, 14.0, Act::TopFile(f.clone()));
        s.take = Some(Top::take(i));
        s.tip = Some(name.into());
        ui.picture(&IconRef::File(f.clone()), rect(r.cx() - 18.0, r.y + 9.0, 36.0, 36.0));
        let (one, two) = smooth_core::folders::two_lines(name, |t| ui.p.measure(t, 11.0, 400) <= r.w - 6.0);
        for (i, t) in [one, two].iter().enumerate() {
            ui.p.text(t, rect(r.x, r.y + 50.0 + i as f32 * 15.0, r.w, 16.0), Ui::style(11.0, 400, c.text, Align::Center));
        }
        ui.icon_small(rect(r.right() - 20.0, r.y + 4.0, 16.0, 16.0), g::CLOSE, tr("Take off the tray"), Act::TopRemove(f.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_year() {
        for (date, y) in [("2007/01/01", "2007"), ("01-02-2007", "2007"), ("2017", "2017"), ("", ""), ("spring", "spring")] {
            assert_eq!(year(date), y);
        }
    }
    #[test]
    fn the_player_can_always_be_called() {
        let mut st = crate::render::demo(true, None, None);
        let exe = r"C:\Program Files\AIMP\AIMP.exe";
        st.track.as_mut().unwrap().app = exe.into();
        assert!(matches!(to_player(&st), Some(Act::Launch(p)) if p == exe), "hidden, so without a window");
        let h = st.wins[0].hwnd;
        st.owner.insert(h, exe.to_lowercase());
        assert!(matches!(to_player(&st), Some(Act::Window(w)) if w == h));
        st.track.as_mut().unwrap().app = "SomethingOnly.ASessionKnows".into();
        assert!(to_player(&st).is_none());
    }
}
