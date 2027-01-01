//! Workspaces: which windows belong together, what is open in them and where they stand.
use crate::{rect, Rect};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Window {
    /// The app, as the bar knows it.
    pub app: String,
    pub title: String,
    /// The file, folder or address that is open in it. Empty if nobody could say.
    pub open: String,
    /// The name of its screen, and its place there: shares of the room that is left for windows.
    pub screen: String,
    pub at: [f32; 4],
    pub maximised: bool,
    pub minimised: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Space {
    pub id: u32,
    pub name: String,
    pub windows: Vec<Window>,
}

/// Where a window is in a room, whatever the size of the room.
pub fn share(r: Rect, room: Rect) -> [f32; 4] {
    let (w, h) = (room.w.max(1.0), room.h.max(1.0));
    [(r.x - room.x) / w, (r.y - room.y) / h, r.w / w, r.h / h]
}
/// And back, in a room that may be another one: never larger than it, and never outside.
pub fn place(at: [f32; 4], room: Rect) -> Rect {
    let (w, h) = ((at[2] * room.w).clamp(120.0_f32.min(room.w), room.w), (at[3] * room.h).clamp(80.0_f32.min(room.h), room.h));
    let x = (room.x + at[0] * room.w).clamp(room.x, room.right() - w);
    let y = (room.y + at[1] * room.h).clamp(room.y, room.bottom() - h);
    rect(x.round(), y.round(), w.round(), h.round())
}

/// A window that is there now.
#[derive(Clone, Debug, PartialEq)]
pub struct There {
    pub window: isize,
    pub app: String,
    pub title: String,
}
fn last(path: &str) -> &str {
    path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(path)
}
fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |n| n.0)
}
pub fn is_address(open: &str) -> bool {
    open.starts_with("http://") || open.starts_with("https://")
}
/// How well one that is there fits what is wanted; `None`: not at all.
fn fit(w: &Window, t: &There) -> Option<u8> {
    let (want, have) = (w.title.to_lowercase(), t.title.to_lowercase());
    // The folder window of Windows and ours can stand in for each other.
    let folder = !w.open.is_empty() && !is_address(&w.open) && have == last(&w.open).to_lowercase();
    if t.app != w.app {
        return folder.then_some(2);
    }
    if !want.is_empty() && want == have {
        return Some(4);
    }
    if w.open.is_empty() {
        return Some(1);
    }
    let name = last(&w.open).to_lowercase();
    (!is_address(&w.open) && (have.contains(&name) || stem(&name).chars().count() > 3 && have.contains(stem(&name)))).then_some(3)
}
/// Which window of those that are there is meant by each that is wanted. Each is used once, the best fit first.
pub fn assign(wanted: &[Window], there: &[There]) -> Vec<Option<isize>> {
    let mut all: Vec<(u8, usize, usize)> = vec![];
    for (i, w) in wanted.iter().enumerate() {
        all.extend(there.iter().enumerate().filter_map(|(k, t)| Some((fit(w, t)?, i, k))));
    }
    all.sort_by_key(|(score, i, k)| (std::cmp::Reverse(*score), *i, *k));
    let (mut out, mut used) = (vec![None; wanted.len()], vec![]);
    for (_, i, k) in all {
        if out[i].is_none() && !used.contains(&k) {
            out[i] = Some(there[k].window);
            used.push(k);
        }
    }
    out
}

/// The file a title is about, among those that were used last: name and path. Programs write the name in front of their own.
pub fn file_of(title: &str, recent: &[(String, String)]) -> Option<String> {
    let t = title.to_lowercase();
    let whole = recent.iter().find(|(n, _)| n.contains('.') && t.contains(&n.to_lowercase()));
    let short = || {
        let head = t.split(" - ").next().unwrap_or(&t).trim_start_matches('*').trim().to_string();
        recent.iter().find(|(n, _)| stem(n).chars().count() > 3 && stem(n).to_lowercase() == head)
    };
    whole.or_else(short).map(|r| r.1.clone())
}
/// What stands in the address field of a browser, as an address that can be opened. Something being typed is none.
pub fn address(field: &str) -> Option<String> {
    let s = field.trim();
    if s.is_empty() || s.contains(char::is_whitespace) {
        return None;
    }
    if is_address(s) {
        return Some(s.into());
    }
    let host = s.split(['/', '?', '#']).next()?.split(':').next()?;
    let (_, end) = host.rsplit_once('.')?;
    (!s.contains("://") && end.len() > 1 && end.chars().all(char::is_alphanumeric) && !host.starts_with('.')).then(|| format!("https://{s}"))
}

/// Under a name that is there already, the old one is replaced. Returns which it is.
pub fn keep(all: &mut Vec<Space>, name: &str, windows: Vec<Window>) -> u32 {
    if let Some(s) = all.iter_mut().find(|s| s.name.to_lowercase() == name.to_lowercase()) {
        s.windows = windows;
        return s.id;
    }
    let id = all.iter().map(|s| s.id).max().unwrap_or(0) + 1;
    all.push(Space { id, name: name.into(), windows });
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    fn win(app: &str, title: &str, open: &str) -> Window {
        Window { app: app.into(), title: title.into(), open: open.into(), ..Default::default() }
    }
    fn there(list: &[(isize, &str, &str)]) -> Vec<There> {
        list.iter().map(|(h, a, t)| There { window: *h, app: a.to_string(), title: t.to_string() }).collect()
    }
    #[test]
    fn places_survive_another_screen() {
        let (big, small) = (rect(0.0, 0.0, 2560.0, 1400.0), rect(2560.0, 40.0, 1366.0, 700.0));
        let r = rect(1280.0, 0.0, 1280.0, 1400.0);
        assert_eq!(place(share(r, big), big), r);
        assert_eq!(place(share(r, big), small), rect(3243.0, 40.0, 683.0, 700.0));
        for at in [[-3.0, 5.0, 4.0, 0.0], [0.9, 0.9, 0.5, 0.5]] {
            let p = place(at, small);
            assert!(p.x >= small.x && p.right() <= small.right() + 1.0 && p.y >= small.y && p.bottom() <= small.bottom() + 1.0, "{p:?}");
        }
    }
    #[test]
    fn each_finds_its_window() {
        let want = [win("Excel", "a.xlsx - Excel", r"C:\x\a.xlsx"), win("Excel", "b.xlsx - Excel", r"C:\x\b.xlsx"), win("AIMP", "AIMP", ""), win("Chrome", "Moodle – Chrome", "https://m.pt/")];
        let now = there(&[(1, "Excel", "b.xlsx - Excel"), (2, "AIMP", "Song"), (3, "Chrome", "Mail – Chrome"), (4, "Excel", "a  -  Repaired - Excel")]);
        assert_eq!(assign(&want, &now), [None, Some(1), Some(2), None], "another page or file is not the one that is wanted");
        // Folders open in either program.
        assert_eq!(assign(&[win("Explorer", "old", r"C:\Work\Op 1849")], &there(&[(9, "Smooth.Files", "Op 1849")])), [Some(9)]);
        // Two of the same app take two windows.
        assert_eq!(assign(&[win("N", "x", ""), win("N", "y", "")], &there(&[(1, "N", "y"), (2, "N", "z")])), [Some(2), Some(1)]);
    }
    #[test]
    fn files_from_titles() {
        let r: Vec<(String, String)> = [("Lista de Tarefas.xlsx", r"D:\Lista de Tarefas.xlsx"), ("plano.docx", r"D:\plano.docx"), ("a.txt", r"D:\a.txt")].map(|(a, b)| (a.into(), b.into())).into();
        for (t, want) in [("Lista de Tarefas.xlsx - Excel", Some(0)), ("Plano - Word", Some(1)), ("*plano.docx - Word", Some(1)), ("Um plano qualquer - Word", None), ("a - Notepad", None)] {
            assert_eq!(file_of(t, &r), want.map(|i: usize| r[i].1.clone()), "{t}");
        }
    }
    #[test]
    fn addresses() {
        assert_eq!(address("moodle.ev.pt/course/view.php?id=3").as_deref(), Some("https://moodle.ev.pt/course/view.php?id=3"));
        assert_eq!(address("https://x.pt").as_deref(), Some("https://x.pt"));
        assert_eq!(address("x.pt:8080/a").as_deref(), Some("https://x.pt:8080/a"));
        for no in ["", "como fazer pão", "chrome://settings", "localhost", "pão", "a."] {
            assert_eq!(address(no), None, "{no}");
        }
    }
    #[test]
    fn the_same_name_replaces() {
        let mut all = vec![];
        assert_eq!((keep(&mut all, "Formação", vec![]), keep(&mut all, "Casa", vec![])), (1, 2));
        assert_eq!(keep(&mut all, "formação", vec![win("a", "", "")]), 1);
        assert_eq!((all.len(), all[0].windows.len(), all[0].name.as_str()), (2, 1, "Formação"));
    }
}
