//! What the file window decides without asking Windows: paths, order, what is chosen, colours, dates.
use crate::date::{clock, minutes, Date};
use crate::i18n::{month, tongue, tr, Tongue};
use crate::search::fold;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// What the file window is to the bar and to Windows.
pub const APP_ID: &str = "Smooth.Files";
/// The Recycle Bin on the bar, and what its picture goes by while something is in it.
pub const BIN_ID: &str = "Smooth.Bin";
pub const BIN_FULL: &str = "Smooth.Bin:full";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    pub size: u64,
    /// Seconds of UTC.
    pub changed: i64,
    pub hidden: bool,
    /// Only a mark of it is on this disk; reading it would fetch it from the network.
    pub away: bool,
    /// Marked the way Windows marks folders that may have a picture of their own.
    pub marked: bool,
}

// Paths.

/// `C:/a/` → `C:\a`; the root of a drive keeps its `\`.
pub fn tidy(path: &str) -> String {
    let p = path.trim().trim_matches('"').replace('/', "\\");
    let mut p = p.trim_end_matches('\\').to_string();
    if p.len() == 2 && p.ends_with(':') {
        p.push('\\');
    }
    p
}
pub fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('\\') {
        format!("{dir}{name}")
    } else {
        format!("{dir}\\{name}")
    }
}
/// How long the part is that has nothing above it: `C:\` or `\\server\share`.
fn root(path: &str) -> usize {
    match path.strip_prefix("\\\\") {
        Some(rest) => {
            let server = rest.find('\\').map_or(rest.len(), |i| i + 1);
            2 + rest[server..].find('\\').map_or(rest.len(), |i| server + i)
        }
        None => path.find('\\').map_or(path.len(), |i| i + 1),
    }
}
pub fn parent(path: &str) -> Option<&str> {
    let r = root(path);
    let at = path.rfind('\\')?;
    (path.len() > r).then(|| &path[..at.max(r)])
}
/// The last part; of a root, the root itself.
pub fn name(path: &str) -> &str {
    if path.len() <= root(path) {
        path.trim_end_matches('\\')
    } else {
        &path[path.rfind('\\').map_or(0, |i| i + 1)..]
    }
}
/// The path itself last, before it what it is in.
pub fn chain(path: &str) -> Vec<String> {
    let mut v = vec![path.to_string()];
    while let Some(p) = parent(v.last().unwrap()) {
        v.push(p.to_string());
    }
    v.reverse();
    v
}
/// The same, but beginning at `top` if the path is in it.
pub fn chain_from(top: &str, path: &str) -> Vec<String> {
    let mut v = chain(path);
    if !top.is_empty() && within(path, top) {
        v.retain(|p| within(p, top));
    }
    v
}
pub fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}
/// Whether `path` is `dir` or somewhere in it.
pub fn within(path: &str, dir: &str) -> bool {
    let (p, d) = (path.to_lowercase(), dir.trim_end_matches('\\').to_lowercase());
    p.trim_end_matches('\\') == d || p.strip_prefix(&d).is_some_and(|r| r.starts_with('\\'))
}
/// Without a choice, Windows moves on the same drive and copies to another one.
pub fn same_drive(a: &str, b: &str) -> bool {
    same(&a[..root(a)], &b[..root(b)])
}
/// Name and extension with its dot. A name that begins with a dot has none.
pub fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}
/// What Windows would refuse as a name.
pub fn valid(name: &str) -> bool {
    let base = split(name).0.to_uppercase();
    let device =
        ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) || base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && base.ends_with(|c: char| c.is_ascii_digit() && c != '0');
    !name.trim().is_empty() && !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) && !name.chars().any(char::is_control) && !name.ends_with(['.', ' ']) && !device
}

// Order.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum By {
    #[default]
    Name,
    Size,
    Changed,
}

/// `Folha 2` before `Folha 10`, and accents and capitals where people expect them.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (x, y): (Vec<char>, Vec<char>) = (a.chars().map(fold).collect(), b.chars().map(fold).collect());
    let (mut i, mut j) = (0, 0);
    while i < x.len() && j < y.len() {
        if x[i].is_ascii_digit() && y[j].is_ascii_digit() {
            let run = |v: &[char], from: usize| from + v[from..].iter().take_while(|c| c.is_ascii_digit()).count();
            let (ei, ej) = (run(&x, i), run(&y, j));
            let zeros = |v: &[char], from: usize, to: usize| from + v[from..to].iter().take_while(|c| **c == '0').count();
            let (si, sj) = (zeros(&x, i, ei), zeros(&y, j, ej));
            let o = (ei - si).cmp(&(ej - sj)).then_with(|| x[si..ei].cmp(&y[sj..ej]));
            if o != Ordering::Equal {
                return o;
            }
            (i, j) = (ei, ej);
        } else {
            if x[i] != y[j] {
                return x[i].cmp(&y[j]);
            }
            (i, j) = (i + 1, j + 1);
        }
    }
    (x.len() - i).cmp(&(y.len() - j)).then_with(|| a.cmp(b))
}
/// Folders come first whatever the order.
pub fn sort(v: &mut [Entry], by: By, down: bool) {
    v.sort_by(|a, b| {
        let o = match by {
            By::Name => natural(&a.name, &b.name),
            By::Size => a.size.cmp(&b.size),
            By::Changed => a.changed.cmp(&b.changed),
        };
        let o = if down { o.reverse() } else { o };
        b.folder.cmp(&a.folder).then(o).then_with(|| natural(&a.name, &b.name))
    });
}
/// Whether every word is somewhere in the name.
pub fn matches(name: &str, query: &str) -> bool {
    let small = |s: &str| s.chars().map(fold).collect::<String>();
    let n = small(name);
    query.split_whitespace().all(|w| n.contains(&small(w)))
}

// What is chosen.

/// Where a list goes from here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    By(isize),
    First,
    Last,
}

/// By name, so that it survives another order and a new look at the folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picks {
    names: BTreeSet<String>,
    /// Where a range begins, and where the keyboard is.
    anchor: Option<String>,
    pub at: Option<String>,
}
impl Picks {
    pub fn one(name: &str) -> Self {
        Self { names: [name.to_string()].into(), anchor: Some(name.into()), at: Some(name.into()) }
    }
    pub fn many(names: impl IntoIterator<Item = String>) -> Self {
        let names: BTreeSet<String> = names.into_iter().collect();
        let first = names.first().cloned();
        Self { anchor: first.clone(), at: first, names }
    }
    pub fn has(&self, name: &str) -> bool {
        self.names.contains(name)
    }
    pub fn len(&self) -> usize {
        self.names.len()
    }
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = &String> {
        self.names.iter()
    }
    pub fn single(&self) -> Option<&str> {
        (self.names.len() == 1).then(|| self.names.first().unwrap().as_str())
    }
    pub fn toggle(&mut self, name: &str) {
        if !self.names.remove(name) {
            self.names.insert(name.into());
        }
        (self.anchor, self.at) = (Some(name.into()), Some(name.into()));
    }
    /// From where the range began to here.
    pub fn stretch(&mut self, list: &[Entry], to: &str) {
        let find = |n: &str| list.iter().position(|e| e.name == n);
        let Some(b) = find(to) else { return };
        let a = self.anchor.as_deref().and_then(find).unwrap_or(b);
        self.names = list[a.min(b)..=a.max(b)].iter().map(|e| e.name.clone()).collect();
        self.anchor = Some(list[a].name.clone());
        self.at = Some(to.into());
    }
    pub fn step(&mut self, list: &[Entry], s: Step, range: bool) {
        if list.is_empty() {
            return;
        }
        let last = list.len() as isize - 1;
        let now = self.at.as_deref().and_then(|n| list.iter().position(|e| e.name == n)).map(|i| i as isize);
        let to = match (s, now) {
            (Step::First, _) => 0,
            (Step::Last, _) => last,
            (Step::By(n), Some(i)) => (i + n).clamp(0, last),
            (Step::By(n), None) => {
                if n < 0 {
                    last
                } else {
                    0
                }
            }
        };
        let name = list[to as usize].name.clone();
        if range {
            self.stretch(list, &name);
        } else {
            *self = Self::one(&name);
        }
    }
    /// Forget what is not there any more.
    pub fn keep(&mut self, list: &[Entry]) {
        let there: BTreeSet<&str> = list.iter().map(|e| e.name.as_str()).collect();
        self.names.retain(|n| there.contains(n.as_str()));
        for x in [&mut self.anchor, &mut self.at] {
            if x.as_deref().is_some_and(|n| !there.contains(n)) {
                *x = None;
            }
        }
    }
}

// Looks.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Sheet,
    Document,
    Slides,
    Pdf,
    Picture,
    Sound,
    Film,
    Archive,
    Code,
    Text,
    /// Has a picture of its own: programs and shortcuts.
    Program,
    Other,
}
pub fn kind(name: &str) -> Kind {
    match split(name).1.trim_start_matches('.').to_lowercase().as_str() {
        "xlsx" | "xls" | "xlsm" | "xlsb" | "xltx" | "ods" | "csv" | "tsv" => Kind::Sheet,
        "docx" | "doc" | "docm" | "dotx" | "odt" | "rtf" => Kind::Document,
        "pptx" | "ppt" | "ppsx" | "pptm" | "potx" | "odp" => Kind::Slides,
        "pdf" => Kind::Pdf,
        "png" | "jpg" | "jpeg" | "jfif" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "heic" | "avif" | "svg" | "psd" | "ai" => Kind::Picture,
        "mp3" | "wav" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wma" => Kind::Sound,
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "m4v" => Kind::Film,
        "zip" | "7z" | "rar" | "gz" | "tar" | "xz" | "iso" | "cab" => Kind::Archive,
        "rs" | "js" | "ts" | "tsx" | "jsx" | "py" | "php" | "html" | "htm" | "css" | "scss" | "json" | "xml" | "toml" | "yml" | "yaml" | "sql" | "c" | "h" | "cpp" | "cs" | "java" | "go" | "sh"
        | "ps1" | "bat" | "cmd" | "svelte" | "vue" => Kind::Code,
        "txt" | "md" | "log" | "ini" | "cfg" | "conf" | "srt" | "ics" => Kind::Text,
        "exe" | "lnk" | "url" | "msi" | "ico" | "appref-ms" => Kind::Program,
        _ => Kind::Other,
    }
}
impl Kind {
    /// `0xrrggbb`
    pub fn colour(self) -> u32 {
        match self {
            Kind::Sheet => 0x3fae74,
            Kind::Document => 0x4f8fe8,
            Kind::Slides => 0xe08a3c,
            Kind::Pdf => 0xe0605a,
            Kind::Picture => 0xa585ee,
            Kind::Sound => 0xe06fa8,
            Kind::Film => 0xc76be0,
            Kind::Archive => 0xd9b44a,
            Kind::Code => 0x4cc3c9,
            Kind::Text | Kind::Program | Kind::Other => 0x9aa9a2,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Kind::Sheet => tr("Spreadsheet"),
            Kind::Document => tr("Text document"),
            Kind::Slides => tr("Presentation"),
            Kind::Pdf => tr("PDF document"),
            Kind::Picture => tr("Picture"),
            Kind::Sound => tr("Sound"),
            Kind::Film => tr("Video"),
            Kind::Archive => tr("Compressed file"),
            Kind::Code => tr("Code"),
            Kind::Text => tr("Plain text"),
            Kind::Program => tr("Program or shortcut"),
            Kind::Other => tr("File"),
        }
    }
    /// Whether its first lines say something.
    pub fn readable(self) -> bool {
        matches!(self, Kind::Code | Kind::Text)
    }
}

/// The colours folders can have.
pub const COLOURS: [(u32, &str); 8] =
    [(0xe3a33c, "Amber"), (0x4fa3e8, "Blue"), (0x59c98f, "Green"), (0xa585ee, "Violet"), (0xe0605a, "Red"), (0xe06fa8, "Pink"), (0x4cc3c9, "Turquoise"), (0x9aa9a2, "Grey")];

/// The colour somebody gave to this folder or to one it is in; otherwise amber, as folders are.
pub fn folder_colour(given: &BTreeMap<String, usize>, path: &str) -> u32 {
    let mut p = Some(path);
    while let Some(x) = p {
        if let Some(c) = given.get(&x.to_lowercase()).and_then(|i| COLOURS.get(*i)) {
            return c.0;
        }
        p = parent(x);
    }
    COLOURS[0].0
}

/// Short enough for a narrow column. Both in local time.
pub fn when(changed: i64, now: i64, h24: bool) -> String {
    let (d, today) = (Date::of(changed), Date::of(now));
    match today.days() - d.days() {
        0 => clock(minutes(changed), h24),
        1 => tr("yesterday").to_string(),
        _ => {
            let m = month(d.m);
            let mut short: String = m.chars().take(3).collect();
            if tongue() != Tongue::En {
                short = short.to_lowercase();
            }
            let dot = if tongue() == Tongue::Pt && m.chars().count() > 3 { "." } else { "" };
            let year = if d.y == today.y { String::new() } else { format!(" {}", d.y) };
            match tongue() {
                Tongue::En => format!("{short} {}{year}", d.d),
                _ => format!("{} {short}{dot}{year}", d.d),
            }
        }
    }
}

/// What the window keeps between two times it is open.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// `None` until the first change: then the usual folders are used.
    pub favourites: Option<Vec<String>>,
    /// By path in small letters: a place in [`COLOURS`].
    pub colours: BTreeMap<String, usize>,
    /// By path in small letters: the picture of a folder. What Windows keeps in the folder itself, other programs write over.
    pub icons: BTreeMap<String, String>,
    pub hidden: bool,
    pub by: By,
    pub down: bool,
    /// The folders of the tabs, and which of them was in front.
    pub tabs: Vec<String>,
    pub tab: usize,
    /// The colour of last time, until the wallpaper has been looked at.
    pub accent: String,
    /// Left, top, width and height in pixels, and whether it filled the screen.
    pub place: Option<[i32; 4]>,
    pub full: bool,
    /// How wide the column is that shows a file; 0 until somebody has moved its edge.
    pub preview: f32,
}

/// The width of that column where there is room for `all`. The lists keep enough to be read.
pub fn preview_width(wanted: f32, all: f32) -> f32 {
    let w = if wanted.is_finite() && wanted > 0.0 { wanted } else { 300.0 };
    w.clamp(240.0, (all - 360.0).clamp(240.0, 720.0))
}
/// A name on two lines: what fits on the first, by preference up to a gap, and of the rest the beginning and the ending.
pub fn two_lines(name: &str, fits: impl Fn(&str) -> bool) -> (String, String) {
    if fits(name) {
        return (name.into(), String::new());
    }
    let c: Vec<char> = name.chars().collect();
    let text = |v: &[char]| v.iter().collect::<String>();
    let n = (1..c.len()).rev().find(|n| fits(&text(&c[..*n]))).unwrap_or(1);
    let gap = (n / 2..n).rev().find(|i| matches!(c[*i], ' ' | '_' | '-' | '.')).map_or(n, |i| i + 1);
    let rest = &c[gap..];
    if fits(&text(rest)) {
        return (text(&c[..gap]).trim_end().into(), text(rest));
    }
    let tail = &rest[rest.len().saturating_sub(7)..];
    let short = (0..rest.len() - tail.len()).rev().map(|h| format!("{}…{}", text(&rest[..h]), text(tail))).find(|s| fits(s));
    (text(&c[..gap]).trim_end().into(), short.unwrap_or_else(|| format!("…{}", text(tail))))
}

/// Something that was done, and can be put back.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    /// From, to. Also a new name.
    Moved(Vec<(String, String)>),
    /// What was made.
    Made(Vec<String>),
    /// Where it was, and where the Recycle Bin keeps it.
    Binned(Vec<(String, String)>),
}
/// The other half of a pair in the Recycle Bin: `$Rxyz.txt` is the file, `$Ixyz.txt` says where it was.
pub fn bin_note(kept: &str) -> Option<String> {
    let dir = parent(kept)?;
    let rest = name(kept).strip_prefix("$R")?;
    kept.to_lowercase().contains(r"\$recycle.bin\").then(|| join(dir, &format!("$I{rest}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(s: &str) -> Vec<Entry> {
        s.split(' ').map(|n| Entry { name: n.trim_end_matches('/').into(), folder: n.ends_with('/'), ..Default::default() }).collect()
    }
    fn names(v: &[Entry]) -> String {
        v.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join(" ")
    }
    #[test]
    fn long_names_on_two_lines() {
        let two = |n: &str| two_lines(n, |t| t.chars().count() <= 12);
        assert_eq!(two("org.xlsx"), ("org.xlsx".into(), String::new()));
        assert_eq!(two("Lista de Tarefas.xlsx"), ("Lista de".into(), "Tarefas.xlsx".into()));
        assert_eq!(two("Cronograma_Lisboa_2030_final.xlsx"), ("Cronograma_".into(), "Lisb…al.xlsx".into()));
        assert_eq!(two("abcdefghijklmnop"), ("abcdefghijkl".into(), "mnop".into()));
    }
    #[test]
    fn the_column_for_a_file_leaves_room_for_the_lists() {
        assert_eq!(
            [(0.0, 1200.0), (500.0, 1200.0), (5000.0, 1200.0), (500.0, 620.0), (10.0, 1200.0), (f32::NAN, 1200.0)].map(|(w, a)| preview_width(w, a)),
            [300.0, 500.0, 720.0, 260.0, 240.0, 300.0]
        );
    }
    #[test]
    fn paths() {
        assert_eq!((tidy("C:/a/b/"), tidy("c:"), tidy(r#""D:\x y\""#), tidy(r"C:\")), (r"C:\a\b".into(), r"c:\".into(), r"D:\x y".into(), r"C:\".into()));
        assert_eq!((parent(r"C:\a\b"), parent(r"C:\a"), parent(r"C:\")), (Some(r"C:\a"), Some(r"C:\"), None));
        assert_eq!((parent(r"\\s\p\a"), parent(r"\\s\p"), parent(r"\\s")), (Some(r"\\s\p"), None, None));
        assert_eq!((name(r"C:\a\b"), name(r"C:\"), name(r"\\s\p")), ("b", "C:", r"\\s\p"));
        assert_eq!(chain(r"C:\a\b"), [r"C:\", r"C:\a", r"C:\a\b"]);
        assert_eq!(chain_from(r"c:\A", r"C:\a\b"), [r"C:\a", r"C:\a\b"]);
        assert_eq!((chain_from(r"C:\x", r"C:\a"), chain_from("", r"C:\a")), (chain(r"C:\a"), chain(r"C:\a")));
        assert_eq!((join(r"C:\", "a"), join(r"C:\a", "b")), (r"C:\a".into(), r"C:\a\b".into()));
        assert!(within(r"C:\A\b", r"c:\a") && within(r"C:\a", r"C:\a") && !within(r"C:\ab", r"C:\a") && within(r"C:\a", r"C:\"));
        assert!(same_drive(r"C:\a", r"c:\b\c") && !same_drive(r"C:\a", r"D:\a") && !same_drive(r"\\s\p\a", r"\\s\q\a"));
    }
    #[test]
    fn names_windows_takes() {
        for n in ["a.txt", ".gitignore", "Relatório (2).docx", "COM10", "console"] {
            assert!(valid(n), "{n}");
        }
        for n in ["", "  ", "a/b", "a:b", "a?", "x.", "x ", "con", "NUL.txt", "lpt1"] {
            assert!(!valid(n), "{n}");
        }
        assert_eq!((split("a.tar.gz"), split(".x"), split("b")), (("a.tar", ".gz"), (".x", ""), ("b", "")));
    }
    #[test]
    fn order_people_expect() {
        let mut v = list("b10 Árvore b2 zz/ B1 aa/ b02");
        sort(&mut v, By::Name, false);
        assert_eq!(names(&v), "aa zz Árvore B1 b02 b2 b10");
        sort(&mut v, By::Name, true);
        assert_eq!(names(&v), "zz aa b10 b2 b02 B1 Árvore", "folders stay on top");
        v[2].size = 5;
        sort(&mut v, By::Size, true);
        assert_eq!(v[2].name, "b10");
        assert!(matches("Relatório Final.docx", "final relat") && !matches("Final.docx", "relat"));
    }
    #[test]
    fn choosing() {
        let l = list("a b c d e");
        let got = |p: &Picks| p.iter().cloned().collect::<Vec<_>>().join("");
        let mut p = Picks::one("b");
        p.stretch(&l, "d");
        assert_eq!(got(&p), "bcd");
        p.stretch(&l, "a");
        assert_eq!(got(&p), "ab", "the range turns around where it began");
        p.toggle("e");
        p.toggle("a");
        assert_eq!((got(&p), p.single()), ("be".into(), None));
        p.step(&l, Step::By(1), false);
        assert_eq!(p.single(), Some("b"), "from where the last click was");
        p.step(&l, Step::By(9), true);
        assert_eq!(got(&p), "bcde");
        p.keep(&list("a c"));
        assert_eq!((got(&p), p.at.clone()), ("c".into(), None));
        let mut p = Picks::default();
        p.step(&l, Step::By(-1), false);
        assert_eq!(p.single(), Some("e"));
        p.step(&[], Step::First, false);
        assert_eq!(p.single(), Some("e"));
    }
    #[test]
    fn colours_reach_down() {
        let given = BTreeMap::from([(r"c:\work\gf".to_string(), 2), (r"c:\work".to_string(), 1)]);
        let c = |p: &str| folder_colour(&given, p);
        assert_eq!((c(r"C:\Work\GF\x"), c(r"C:\Work\EV"), c(r"C:\Other")), (COLOURS[2].0, COLOURS[1].0, COLOURS[0].0));
    }
    #[test]
    fn dates() {
        let now = Date::new(2026, 12, 29).at(10 * 60);
        assert_eq!(when(Date::new(2026, 12, 29).at(9 * 60 + 12), now, true), "9:12");
        assert_eq!(when(Date::new(2026, 12, 28).at(1), now, true), "yesterday");
        assert_eq!((when(Date::new(2026, 12, 3).at(1), now, true), when(Date::new(2024, 5, 3).at(1), now, true)), ("Dec 3".into(), "May 3 2024".into()));
    }
    #[test]
    fn the_bin() {
        assert_eq!(bin_note(r"C:\$Recycle.Bin\S-1\$RAB12.txt").as_deref(), Some(r"C:\$Recycle.Bin\S-1\$IAB12.txt"));
        assert_eq!(bin_note(r"C:\a\$Rx.txt"), None, "only in the bin");
        assert_eq!(bin_note(r"C:\$Recycle.Bin\S-1\x.txt"), None);
    }
    #[test]
    fn everything_has_a_name() {
        for n in ["a.xlsx", "a.docx", "a.pptx", "a.pdf", "a.png", "a.mp3", "a.mp4", "a.zip", "a.rs", "a.txt", "a.exe", "a"] {
            assert!(!kind(n).label().is_empty());
        }
        assert_eq!((kind("X.PDF"), kind("Cargo.toml"), kind("noext")), (Kind::Pdf, Kind::Code, Kind::Other));
    }
}
