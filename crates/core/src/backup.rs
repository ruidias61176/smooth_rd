//! Everything the user has set up, in one file that another computer can read. There the same folders may be elsewhere, so
//! what the file says about places is translated.
use crate::config::Config;
use crate::folders::{name, split, Kept};
use crate::store::{OwnEvent, Todo};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const EXT: &str = "smooth";
/// Pictures and shortcuts are small. Whatever is not would only make the file big.
pub const BIGGEST: u64 = 8 << 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Backup {
    /// The version that wrote it. Also how such a file is recognised.
    pub smooth: String,
    pub made: String,
    pub computer: String,
    /// What a folder is, and where it was: `dropbox`, `D:\Dropbox`.
    pub places: Vec<(String, String)>,
    /// As in `config.toml`.
    pub config: String,
    pub explorer: Kept,
    pub todos: Vec<Todo>,
    pub events: Vec<OwnEvent>,
    pub files: Vec<Extra>,
}
/// A picture or a shortcut the settings speak of.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Extra {
    pub path: String,
    /// Where a shortcut leads.
    pub target: String,
    pub data: String,
}
impl Extra {
    pub fn shortcut(&self) -> bool {
        is_shortcut(&self.path)
    }
    /// Nothing but these is ever written: the file may come from anybody.
    pub fn picture(&self) -> bool {
        [".png", ".ico", ".jpg", ".jpeg", ".webp", ".bmp"].contains(&split(name(&self.path)).1.to_lowercase().as_str())
    }
}
pub fn is_shortcut(path: &str) -> bool {
    [".lnk", ".url"].contains(&split(name(path)).1.to_lowercase().as_str())
}

impl Backup {
    pub fn parse(text: &str) -> Option<Backup> {
        let b: Backup = serde_json::from_str(text).ok()?;
        (!b.smooth.is_empty() && b.config.parse::<toml::Table>().is_ok()).then_some(b)
    }
    /// The settings and what the file window keeps, with every place as it is here.
    pub fn settle(&self, moves: &Moves) -> (Config, Kept) {
        let cfg = self.config.parse::<toml::Table>().map(|t| moves.toml(toml::Value::Table(t)));
        let cfg = cfg.ok().and_then(|v| toml::to_string(&v).ok()).map_or_else(Config::default, |t| Config::parse(&t));
        let k = serde_json::to_value(&self.explorer).ok().and_then(|v| serde_json::from_value(moves.json(v)).ok());
        let mut k: Kept = k.unwrap_or_default();
        k.colours = k.colours.into_iter().map(|(p, c)| (p.to_lowercase(), c)).collect();
        k.icons = k.icons.into_iter().map(|(p, i)| (p.to_lowercase(), i)).collect();
        // Those belong to the other screen and to what was being done there.
        (k.place, k.full, k.tab) = (None, false, 0);
        k.tabs.clear();
        (cfg, k)
    }
}
/// The files the settings speak of: the pictures chosen by hand, and the shortcuts on the bar.
pub fn needed(cfg: &Config, kept: &Kept) -> BTreeSet<String> {
    let b = &cfg.bar;
    let buttons = b.pins.iter().flatten().chain(&b.files).chain(b.start_pins.iter().flatten()).chain(b.links.values().flatten()).chain(b.groups.iter().flat_map(|g| &g.apps));
    let shortcuts = buttons.filter(|p| p.contains(":\\") && is_shortcut(p));
    b.icons.values().chain(kept.icons.values()).chain(shortcuts).cloned().collect()
}

/// From places on the other computer to those on this one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moves(Vec<(String, String)>);
impl Moves {
    pub fn new(there: &[(String, String)], here: &[(String, String)]) -> Moves {
        let mut m = Moves::default();
        for (what, from) in there {
            if let Some((_, to)) = here.iter().find(|h| h.0 == *what) {
                m.add(from, to);
            }
        }
        m
    }
    pub fn add(&mut self, from: &str, to: &str) {
        let trim = |s: &str| s.trim_end_matches('\\').to_string();
        let (from, to) = (trim(from), trim(to));
        // A whole drive or nothing at all would take everything along.
        if from.len() > 3 && !to.is_empty() {
            self.0.push((from, to));
            // The closest one counts: the desktop before the folder of the user.
            self.0.sort_by_key(|m| std::cmp::Reverse(m.0.chars().count()));
        }
    }
    pub fn path(&self, p: &str) -> String {
        self.0.iter().find_map(|(from, to)| Some(format!("{to}{}", inside(p, from)?))).unwrap_or_else(|| p.into())
    }
    fn toml(&self, v: toml::Value) -> toml::Value {
        use toml::Value::*;
        match v {
            String(s) => String(self.path(&s)),
            Array(a) => Array(a.into_iter().map(|v| self.toml(v)).collect()),
            Table(t) => Table(t.into_iter().map(|(k, v)| (self.path(&k), self.toml(v))).collect()),
            v => v,
        }
    }
    fn json(&self, v: serde_json::Value) -> serde_json::Value {
        use serde_json::Value::*;
        match v {
            String(s) => String(self.path(&s)),
            Array(a) => Array(a.into_iter().map(|v| self.json(v)).collect()),
            Object(t) => Object(t.into_iter().map(|(k, v)| (self.path(&k), self.json(v))).collect()),
            v => v,
        }
    }
}
/// What is left of a path below a folder, with its backslash; nothing for the folder itself. `None` if it is elsewhere.
fn inside<'a>(p: &'a str, dir: &str) -> Option<&'a str> {
    let mut rest = p.chars();
    for d in dir.chars() {
        if !rest.next()?.to_lowercase().eq(d.to_lowercase()) {
            return None;
        }
    }
    let rest = rest.as_str();
    (rest.is_empty() || rest.starts_with('\\')).then_some(rest)
}
/// Where Dropbox keeps its folders, from its own `info.json`.
pub fn dropbox(info: &str) -> Vec<(String, String)> {
    let v: serde_json::Value = serde_json::from_str(info).unwrap_or_default();
    v.as_object().into_iter().flatten().filter_map(|(k, v)| Some((format!("dropbox-{k}"), v["path"].as_str()?.to_string()))).collect()
}

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub fn to_base64(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { DIGITS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    s
}
pub fn from_base64(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut n, mut bits) = (Vec::with_capacity(s.len() / 4 * 3), 0u32, 0);
    for c in s.trim_end_matches('=').bytes() {
        n = n << 6 | DIGITS.iter().position(|d| *d == c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
            n &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn places(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }
    fn moves() -> Moves {
        let there = places(&[("profile", r"C:\Users\Rui"), ("desktop", r"C:\Users\Rui\Desktop"), ("dropbox-personal", r"D:\Dropbox"), ("onedrive", r"C:\Users\Rui\OneDrive")]);
        Moves::new(&there, &places(&[("profile", r"C:\Users\ruidi"), ("desktop", r"C:\Users\ruidi\OneDrive\Ambiente de Trabalho"), ("dropbox-personal", r"C:\Users\ruidi\Dropbox")]))
    }
    #[test]
    fn folders_are_elsewhere_on_another_computer() {
        let m = moves();
        assert_eq!(m.path(r"D:\Dropbox\1_EV"), r"C:\Users\ruidi\Dropbox\1_EV");
        assert_eq!(m.path(r"d:\dropbox"), r"C:\Users\ruidi\Dropbox");
        assert_eq!(m.path(r"C:\Users\Rui\Desktop\a.lnk"), r"C:\Users\ruidi\OneDrive\Ambiente de Trabalho\a.lnk");
        assert_eq!(m.path(r"C:\Users\Rui\Pictures"), r"C:\Users\ruidi\Pictures");
        for same in [r"D:\Dropbox2\a", r"E:\MAME", "Chrome", "Boa tarde", r"C:\Users\Ruim", "", "Ação"] {
            assert_eq!(m.path(same), same);
        }
        let mut whole = Moves::default();
        whole.add(r"D:\", r"C:\");
        whole.add("", r"C:\x");
        assert_eq!(whole, Moves::default());
    }
    #[test]
    fn everything_arrives_where_it_belongs() {
        let mut c = Config::default();
        c.general.name = "Rui".into();
        c.bar.files = vec![r"D:\Dropbox".into(), r"E:\MAME".into()];
        c.bar.pins = Some(vec![r"D:\Dropbox".into(), r"E:\MAME".into(), r"C:\Users\Rui\AppData\Local\Smooth\kept-shortcuts\1\a.lnk".into()]);
        c.bar.links.insert(r"D:\Dropbox".into(), vec![r"D:\Dropbox\1_EV".into()]);
        c.bar.icons.insert(r"D:\Dropbox".into(), r"D:\pics\box.ico".into());
        c.bar.names.insert(r"D:\Dropbox".into(), "Caixa".into());
        let mut k = Kept { tabs: vec![r"D:\Dropbox".into()], place: Some([1, 2, 3, 4]), favourites: Some(vec![r"D:\Dropbox\1_EV".into()]), ..Default::default() };
        k.icons.insert(r"d:\dropbox\1_ev".into(), r"C:\Users\Rui\AppData\Local\Smooth\folder-icons\ab.ico".into());
        k.colours.insert(r"d:\dropbox\apps".into(), 2);
        assert_eq!(needed(&c, &k).len(), 3, "two pictures and a shortcut");
        let b = Backup { smooth: "0.6.3".into(), config: toml::to_string_pretty(&c).unwrap(), explorer: k, ..Default::default() };
        let b = Backup::parse(&serde_json::to_string(&b).unwrap()).unwrap();
        let mut m = moves();
        m.add(r"D:\pics\box.ico", r"C:\Users\ruidi\AppData\Local\Smooth\folder-icons\cd.ico");
        let (c, k) = b.settle(&m);
        assert_eq!((c.general.name.as_str(), &c.bar.files[..]), ("Rui", &[r"C:\Users\ruidi\Dropbox".to_string(), r"E:\MAME".into()][..]));
        let own = r"C:\Users\ruidi\Dropbox";
        assert_eq!(c.bar.links[own], [r"C:\Users\ruidi\Dropbox\1_EV"]);
        assert_eq!((c.bar.icons[own].as_str(), c.bar.names[own].as_str()), (r"C:\Users\ruidi\AppData\Local\Smooth\folder-icons\cd.ico", "Caixa"));
        assert_eq!(k.icons[r"c:\users\ruidi\dropbox\1_ev"], r"C:\Users\ruidi\AppData\Local\Smooth\folder-icons\ab.ico");
        assert_eq!(k.colours[r"c:\users\ruidi\dropbox\apps"], 2);
        assert_eq!((k.favourites.unwrap(), k.place, k.tabs.len()), (vec![r"C:\Users\ruidi\Dropbox\1_EV".to_string()], None, 0));
    }
    #[test]
    fn other_files_are_no_backup() {
        for t in ["", "{}", "[1]", r#"{"smooth": "0.6.3", "config": "= ="}"#, r#"{"config": ""}"#] {
            assert_eq!(Backup::parse(t), None, "{t}");
        }
        let e = |p: &str| Extra { path: p.into(), ..Default::default() };
        assert!(e(r"C:\a.LNK").shortcut() && e(r"C:\a.Ico").picture());
        assert!(!e(r"C:\a.exe").picture() && !e(r"C:\a.exe").shortcut() && !e(r"C:\png").picture());
    }
    #[test]
    fn bytes_survive() {
        for n in 0..70u8 {
            let b: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37) ^ 0xa5).collect();
            assert_eq!(from_base64(&to_base64(&b)), Some(b));
        }
        assert_eq!((to_base64(b"Smooth!"), from_base64("a b")), ("U21vb3RoIQ==".into(), None));
    }
    #[test]
    fn dropbox_says_where_it_is() {
        let v = dropbox(r#"{"personal": {"path": "D:\\Dropbox", "host": 1}, "business": {"host": 2}}"#);
        assert_eq!(v, places(&[("dropbox-personal", r"D:\Dropbox")]));
        assert!(dropbox("x").is_empty());
    }
}
