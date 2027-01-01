//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// How Alt+Tab shows the windows: side by side, as a stack in space, or as a row turned to the sides.
    SwitchStyle { Grid, Flip, Cover }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Lang { Auto, En, Pl, Pt });
choice!(Size { Normal, Small, Large, Larger });
choice!(
    /// What kind of file a screenshot becomes.
    Format { Png, Jpg }
);
choice!(
    /// The order of things to do. Those that are done come last in any case.
    TodoBy { Priority, Day, Added }
);
choice!(
    /// To which side the clock on the desktop is written.
    Align { Right, Center, Left }
);
choice!(
    /// Behind the clock on the desktop: nothing, a shade that everything can be read on, or glass.
    Ground { Clear, Shade, Card }
);
choice!(
    /// The picture on the Start button. `Own` is among `icons`.
    StartIcon { Spiral, Squares, Dots, Own }
);
choice!(Ink { White, Accent, Black });
choice!(DeskSize { Medium, Small, Large, Huge });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
    /// Files and folders, apart from the apps.
    Files,
    /// What a browser is getting. Only there while there is something to tell.
    Downloads,
    /// Workspaces.
    Spaces,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Tray,
        Island::Files,
        Island::Downloads,
        Island::Spaces,
    ];
    /// The two that hold buttons which can be moved about.
    pub fn holds_buttons(self) -> bool {
        matches!(self, Island::Apps | Island::Files)
    }
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub shots: Shots,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    pub files: Files,
    pub desk: Desk,
    pub top: TopCfg,
    pub switcher: Switcher,
    pub spaces: Spaces,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spaces {
    /// The other windows make room when a workspace is opened.
    pub alone: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Switcher {
    pub style: SwitchStyle,
    /// The windows of the row are reflected in the floor.
    pub reflections: bool,
}
impl Default for Switcher {
    fn default() -> Self {
        Self { style: SwitchStyle::Grid, reflections: true }
    }
}

/// The island at the top of the screen. Only while the bar is at the bottom.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TopCfg {
    pub on: bool,
    /// What is playing: told of there instead of in the pill.
    pub music: bool,
    /// As long as it plays, not only when a song begins.
    pub stay: bool,
    pub notes: bool,
    /// Files can be put down there.
    pub files: bool,
    /// Everything that is known of the song.
    pub more: bool,
    /// Those of Bluetooth devices.
    pub batteries: bool,
    /// The quick note, when there is something on it.
    pub note: bool,
    /// The words of the song. Its title and artist go to lrclib.net for that.
    pub lyrics: bool,
}
impl Default for TopCfg {
    fn default() -> Self {
        Self { on: true, music: true, stay: false, notes: true, files: true, more: false, batteries: true, note: true, lyrics: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: Lang,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
    pub hello: Hello,
}

/// What the pill says when it has nothing else to say.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hello {
    /// Another one in the morning, afternoon, evening and at night; otherwise always the same.
    pub by_hour: bool,
    /// Followed by the name.
    pub name: bool,
    /// Those four and the one for the whole day. Empty: the usual words.
    pub words: [String; 5],
}
impl Default for Hello {
    fn default() -> Self {
        Self { by_hour: true, name: true, words: Default::default() }
    }
}
impl Hello {
    pub const LONGEST: usize = 40;
    /// Which of `words` counts at this hour.
    pub fn at(&self, hour: i64) -> usize {
        match hour {
            _ if !self.by_hour => 4,
            5..=11 => 0,
            12..=17 => 1,
            18..=22 => 2,
            _ => 3,
        }
    }
    /// `usual`: what it says without words of one's own.
    pub fn say(&self, hour: i64, usual: &str, name: &str) -> String {
        let own = self.words[self.at(hour)].trim();
        let text = if own.is_empty() { usual } else { own };
        if !self.name || name.is_empty() {
            return text.into();
        }
        // `Olá! Rui`, but `Olá, Rui`.
        let gap = if text.ends_with(|c: char| c.is_alphanumeric()) { ", " } else { " " };
        format!("{text}{gap}{name}")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub order: Vec<Island>,
    /// These are one with the island before them.
    pub joined: Vec<Island>,
    /// All of them become one when there is no room for every island.
    pub join_tight: bool,
    /// The island for downloads was put on the bar once. Whoever takes it off does not get it again.
    pub downloads_came: bool,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    pub middle_click_closes: bool,
    /// The batteries of Bluetooth devices beside the clock, not only when they run low.
    pub batteries: bool,
    /// What programs want to say on their icons: numbers, and how far they are.
    pub badges: bool,
    /// The open apps within groups have a place of their own at the end of the island.
    pub inside: bool,
    /// How many windows an app has, on its icon.
    pub counts: bool,
    /// What the browsers have open, below their windows.
    pub tabs: bool,
    /// A ring around a browser says how far it is with a download.
    pub download_ring: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
    /// Apps that share a button.
    pub groups: Vec<crate::groups::Group>,
    /// The pins that belong on the island of files, when there is one.
    pub files: Vec<String>,
    /// Folders among the pins that show only some of what is in them: the pin, and the paths its panel has.
    pub links: BTreeMap<String, Vec<String>>,
    pub start: StartIcon,
    /// What the user calls things on the bar, by id or path.
    pub names: BTreeMap<String, String>,
}

impl Bar {
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            if !self.order.contains(&Island::Tray) {
                let at = self.order.iter().position(|i| *i == Island::Status).unwrap_or(0);
                self.order.insert(at, Island::Tray);
            }
        }
    }
}

impl Bar {
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
    pub todo_by: TodoBy,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    /// Before something in the calendar starts.
    pub events: bool,
    /// Batteries that run low, and headphones that come and go.
    pub devices: bool,
    pub muted: Vec<String>,
}

/// Screenshots Smooth takes itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shots {
    /// Print Screen for everything, Ctrl+4 for a part.
    pub on: bool,
    /// Where they are saved; empty for the desktop.
    pub folder: String,
    /// What their names begin with. A number follows.
    pub prefix: String,
    pub format: Format,
    /// With the mouse pointer.
    pub pointer: bool,
    pub magnify: bool,
    /// A tool to make parts unreadable.
    pub hide: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

/// The clock, the next events and what is to do, on the desktop behind all windows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Desk {
    pub on: bool,
    /// The name of the screen it is on; empty or unknown for the main one.
    pub screen: String,
    /// Where it is between the edges of the screen, 0–1.
    pub x: f32,
    pub y: f32,
    pub size: DeskSize,
    pub align: Align,
    pub ground: Ground,
    pub ink: Ink,
    /// Of the clock and the date; empty for the one of everything else.
    pub font: String,
    pub clock: bool,
    pub date: bool,
    pub year: bool,
    /// Only once a town is chosen.
    pub weather: bool,
    pub agenda: bool,
    pub todo: bool,
    pub note: bool,
}
impl Default for Desk {
    fn default() -> Self {
        Self {
            on: false,
            screen: String::new(),
            x: 0.97,
            y: 0.06,
            size: DeskSize::Medium,
            align: Align::Right,
            ground: Ground::Clear,
            ink: Ink::White,
            font: String::new(),
            clock: true,
            date: true,
            year: true,
            weather: true,
            agenda: true,
            todo: true,
            note: true,
        }
    }
}
impl DeskSize {
    pub fn factor(self) -> f32 {
        match self {
            DeskSize::Small => 0.75,
            DeskSize::Medium => 1.0,
            DeskSize::Large => 1.35,
            DeskSize::Huge => 1.8,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Files {
    /// Folders open in the file window of Smooth.
    pub own: bool,
    /// It was put on the bar once. Whoever takes it away wants it so.
    pub offered: bool,
}
impl Default for Files {
    fn default() -> Self {
        Self { own: true, offered: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Lang::Auto,
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
            hello: Hello::default(),
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            order: vec![Disk, Memory, Cpu, Status, Pill, Apps, Ai],
            joined: vec![],
            join_tight: true,
            batteries: false,
            badges: true,
            inside: true,
            counts: true,
            tabs: true,
            downloads_came: false,
            all_screens: true,
            apps_on: AppsOn::Everywhere,
            floating_panels: false,
            hide: Hide::Never,
            reserve_space: true,
            icon_size: 26.0,
            magnify: true,
            middle_click_closes: false,
            download_ring: true,
            labels: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            tray_pins: vec![],
            groups: vec![],
            files: vec![],
            links: BTreeMap::new(),
            start: StartIcon::Spiral,
            names: BTreeMap::new(),
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25, todo_by: TodoBy::Priority }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, devices: true, events: true, muted: vec![] }
    }
}
impl Default for Shots {
    fn default() -> Self {
        Self { on: true, folder: String::new(), prefix: "PS.".into(), format: Format::Png, pointer: true, magnify: true, hide: false }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            top: section(&t, "top"),
            shots: section(&t, "shots"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
            files: section(&t, "files"),
            desk: section(&t, "desk"),
            switcher: section(&t, "switcher"),
            spaces: section(&t, "spaces"),
        };
        c.repair();
        c
    }
    /// A pin goes by another name from now on.
    pub fn rename_pin(&mut self, old: &str, new: &str) {
        let b = &mut self.bar;
        let lists = [&mut b.files, &mut b.hidden_apps].into_iter().chain(b.pins.as_mut()).chain(b.start_pins.as_mut()).chain(b.groups.iter_mut().map(|g| &mut g.apps));
        for id in lists.flatten().filter(|id| *id == old) {
            *id = new.into();
        }
        if let Some(l) = b.links.remove(old) {
            b.links.insert(new.into(), l);
        }
        if let Some(name) = b.names.remove(old) {
            b.names.insert(new.into(), name);
        }
        if let Some(icon) = b.icons.remove(old) {
            b.icons.insert(new.into(), icon);
        }
    }
    pub fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| seen.insert(*i));
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        if !std::mem::replace(&mut self.bar.downloads_came, true) && !self.bar.order.contains(&Island::Downloads) {
            let at = self.bar.order.iter().rposition(|i| i.holds_buttons()).map_or(self.bar.order.len(), |i| i + 1);
            self.bar.order.insert(at, Island::Downloads);
        }
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        crate::groups::repair(&mut self.bar.groups, self.bar.pins.as_deref());
        let (pins, mut once) = (self.bar.pins.as_deref().unwrap_or_default(), std::collections::HashSet::new());
        self.bar.files.retain(|f| pins.contains(f) && once.insert(f.clone()));
        for w in &mut self.general.hello.words {
            *w = w.trim().chars().take(Hello::LONGEST).collect();
        }
        self.bar.names.retain(|_, n| !n.trim().is_empty());
        self.bar.links.retain(|k, v| {
            let mut once = std::collections::HashSet::new();
            v.retain(|p| once.insert(p.to_lowercase()));
            !v.is_empty() && pins.contains(k)
        });
        self.shots.prefix = crate::shots::clean_prefix(&self.shots.prefix);
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        for v in [&mut self.desk.x, &mut self.desk.y] {
            *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 };
        }
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::parse("") };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::store::write_atomic(path, self.to_text()?.as_bytes())
    }
    pub fn to_text(&self) -> std::io::Result<String> {
        toml::to_string_pretty(self).map_err(std::io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn downloads_come_once() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\", \"files\", \"cpu\"]");
        assert_eq!(c.bar.order[3..], [Island::Files, Island::Downloads, Island::Cpu]);
        c.bar.order.retain(|i| *i != Island::Downloads);
        let c = Config::parse(&c.to_text().unwrap());
        assert!(!c.bar.order.contains(&Island::Downloads));
    }
    #[test]
    fn a_renamed_pin_stays_where_it_was() {
        let mut c = Config::default();
        let v = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        (c.bar.pins, c.bar.files) = (Some(v("a b c")), v("b c"));
        c.bar.groups = vec![crate::groups::Group { id: 1, name: "x".into(), apps: v("b c") }];
        c.bar.icons.insert("b".into(), "i.png".into());
        c.rename_pin("b", "z");
        c.repair();
        assert_eq!((c.bar.pins.unwrap(), c.bar.files, c.bar.groups[0].apps.clone()), (v("a z c"), v("z c"), v("z c")));
        assert_eq!(c.bar.icons.get("z").map(String::as_str), Some("i.png"));
    }
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn a_greeting_of_ones_own() {
        let mut h = Hello::default();
        assert_eq!((h.say(9, "Bom dia", "Rui"), h.say(9, "Bom dia", "")), ("Bom dia, Rui".into(), "Bom dia".into()));
        assert_eq!([4, 5, 11, 12, 17, 18, 22, 23].map(|x| h.at(x)), [3, 0, 0, 1, 1, 2, 2, 3]);
        h.words[0] = "Bora!".into();
        assert_eq!((h.say(9, "Bom dia", "Rui"), h.say(15, "Boa tarde", "Rui")), ("Bora! Rui".into(), "Boa tarde, Rui".into()));
        (h.by_hour, h.name, h.words[4]) = (false, false, "Sempre em frente".into());
        assert_eq!((h.say(9, "Bom dia", "Rui"), h.say(3, "Boa noite", "Rui")), ("Sempre em frente".into(), "Sempre em frente".into()));
        let mut c = Config::default();
        h.words[1] = "a".repeat(90);
        c.general.hello = h;
        let c = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert_eq!((c.general.hello.words[1].len(), c.general.hello.words[4].as_str(), c.general.hello.name), (40, "Sempre em frente", false));
    }
    #[test]
    fn a_folder_shows_only_what_was_chosen() {
        let mut c = Config::default();
        c.bar.pins = Some(vec!["box".into(), "x".into()]);
        let v = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        c.bar.links = [("box".to_string(), v(&[r"D:\1_EV", r"d:\1_ev", r"D:\2_GF"])), ("x".into(), vec![]), ("gone".into(), v(&["a"]))].into();
        let c = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert_eq!(c.bar.links, [("box".to_string(), v(&[r"D:\1_EV", r"D:\2_GF"]))].into(), "each once, and nothing without a pin");
        let mut c = c;
        c.bar.names = [("box".to_string(), "Work".to_string()), ("y".into(), " ".into())].into();
        c.rename_pin("box", "kept");
        c.repair();
        assert_eq!(c.bar.links["kept"].len(), 2);
        assert_eq!(c.bar.names, [("kept".to_string(), "Work".to_string())].into());
    }
    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert_eq!((c.shots.prefix.as_str(), c.shots.folder.as_str(), c.shots.hide), ("PS.", "", false));
        c.shots.folder = "D:\\Capturas".into();
        assert!(!Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        c.repair();
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
}
