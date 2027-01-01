//! Everything the interface can show, and everything it can ask for.
use smooth_compose::Bitmap;
use smooth_core::agents::{Agent, Phase};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, AppsOn, Config, Island};
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Town, Weather};
use smooth_core::folders;
use smooth_core::groups::{self, Group};
use smooth_core::i18n::tr;
use smooth_core::ics::Event;
use smooth_core::release::{Release, Version};
use smooth_core::remind::Told;
use smooth_core::stash::{Sort, Stash};
use smooth_core::store::{OwnEvent, ScreenTime, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::Plan;
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// The island at the top of the screen.
    Top(Face),
    Island(Island),
    Home,
    Start,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The quick note.
    Note,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Update,
    Switcher,
    Quick(Quick),
    Widget(Island),
    Weather,
    /// The windows of one app.
    Windows(String),
    /// The apps that share a button.
    Group(u32),
    /// What was chosen of a pinned folder, by its pin.
    Links(String),
    /// Choosing it.
    Choose(String),
    /// A name of one's own for something on the bar.
    Rename(String),
    /// A window, taken from its app by the pointer.
    Carried(isize),
    Menu(Menu),
    Tip(String),
    Settings(Page),
    Welcome(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Tray,
    Wifi,
    Bluetooth,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    App(String),
    Group(u32),
    /// One of the things chosen of a folder: the pin and the path.
    Link(String, String),
    StartApp(String),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    Bar,
    Power,
    Stash(u64),
    /// A program that may have nothing but its icon in the notification area.
    Tray(Option<u32>, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Look,
    Bar,
    Home,
    Desk,
    Search,
    Alerts,
    Shots,
    Keys,
    Ai,
    Feeds,
    Privacy,
    About,
}
impl Page {
    pub const ALL: [Page; 13] = [Page::General, Page::Look, Page::Bar, Page::Home, Page::Desk, Page::Search, Page::Alerts, Page::Shots, Page::Keys, Page::Ai, Page::Feeds, Page::Privacy, Page::About];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    Notes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    /// The name for a workspace.
    Space,
    /// The quick note.
    Note,
    Todo,
    Agenda,
    Timer,
    WifiPassword,
    Town,
    Github,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    Font,
    /// The typeface of the clock on the desktop.
    DeskFont,
    /// What the names of screenshots begin with.
    Shots,
    Filter,
    /// The search in what was copied.
    Clips,
    /// The name of a group on the bar.
    Group(u32),
    /// The name of something else there: of `renaming`.
    Rename,
    /// The greeting, one of `Hello::words`.
    Hello(u8),
    /// What is looked for in the settings.
    Find,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    Seek,
    Tint,
    IconSize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    Open(What),
    Toggle(What),
    Close,
    App(String),
    Windows(String),
    /// A tab of a browser: its window, its place and its name.
    WebTab(isize, usize, String),
    Launch(String),
    Admin(String),
    NewWindow(String),
    Pin(String),
    Unpin(String),
    StartPin(String, bool),
    Uninstall(String),
    HideApp(String),
    /// Put the first into one group with the second.
    Join(String, String),
    RenameGroup(u32),
    /// Take a button to one of the two islands that have them.
    MoveTo(String, Island),
    /// Give files an island of their own, or not.
    FilesApart(bool),
    /// Have a path in the panel of a pinned folder, or not.
    Link(String, String),
    /// Have the Recycle Bin on the bar, or not.
    Bin(bool),
    EmptyBin,
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    EndProcess(u32),
    Window(isize),
    CloseWindow(isize),
    Media(os::media::Cmd),
    /// One more line on the quick note.
    NoteAdd(String),
    OpenSpace(u32),
    /// Keep the windows as they are, under the name of this one.
    KeepSpace(String),
    DropSpace(u32),
    /// Everything about the song on the island at the top, or only the usual.
    TopMore,
    Timer(i64),
    Focus,
    TimerPause,
    TimerStop,
    Tab(Tab),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    /// The next priority.
    TodoLevel(usize),
    TodoDelete(usize),
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    /// No more about the event with this start and title, or not for so many minutes.
    Hush(i64, String, Option<i64>),
    NotesClear,
    CopyCode,
    Day(Date),
    Month,
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    Result(usize),
    Session(Session),
    Wifi(bool),
    Bluetooth(bool),
    Connect(String, bool),
    Disconnect,
    Output(String),
    Mixer,
    Mute,
    MuteApp(String, bool),
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    Wallpaper(String),
    ScreenDay(i64),
    Url(String),
    Reveal(String),
    Copy(String),
    Town(Town),
    Set(Change),
    Autostart(bool),
    ClaudeSetup,
    ClaudeTell(bool),
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    ColorPicker,
    /// Take a screenshot: of a part, or of everything.
    Capture(bool),
    /// The island at the top: open it, open a file of its tray, take that off, or all of them.
    TopOpen,
    TopFile(String),
    TopRemove(String),
    TopEmpty,
    /// Open what was downloaded, or show it where it is if that would start something.
    Fetched(String),
    /// Copy the words in a picture.
    ReadText(String),
    /// Choose where they go, or back to the desktop.
    ShotFolder,
    /// Everything into a file, out of one, and back to how it was before that.
    Export,
    Import,
    UndoImport,
    Quit,
    RestartExplorer,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// Something in the calendar of a day.
pub struct Entry {
    pub start: i64,
    pub end: i64,
    pub title: String,
    pub place: String,
    pub link: String,
    /// The index of an event made here.
    pub own: Option<usize>,
}

/// Something the pill says for a few seconds.
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    pub until: Instant,
    /// Where a click leads.
    pub to: To,
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// A thread of T3 Code.
    Thread(String),
    /// An event that is about to start: where to join it, its start and title.
    Event(String, i64, String),
    Update,
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// A file that was downloaded.
#[derive(Clone, Debug, PartialEq)]
pub struct Fetched {
    pub path: String,
    pub bytes: u64,
    /// Until when the bar tells of it.
    pub until: Option<Instant>,
}
/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
}

/// What the island at the top shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// Files are being dragged there.
    Drop,
    Note,
    /// Everything it has.
    Full,
    Song,
}
#[derive(Default)]
pub struct Top {
    pub note: Option<Toast>,
    /// Until when the song is told of.
    pub song: Option<Instant>,
    /// The pointer has called it, on this screen, and it stays at least until then.
    pub called: bool,
    pub monitor: isize,
    pub hold: Option<Instant>,
    pub dropping: bool,
    /// The tray: where the files are. They are not copied.
    pub files: Vec<String>,
}
impl Top {
    const MOST: usize = 60;
    /// What is dragged out of it, among the numbers of the clipboard.
    pub const ALL: u64 = u64::MAX;
    pub fn take(i: usize) -> u64 {
        Self::ALL - 1 - i as u64
    }
    pub fn taken(&self, id: u64) -> Option<Vec<String>> {
        match Self::ALL - id {
            0 => Some(self.files.clone()),
            n if n <= Self::MOST as u64 => self.files.get(n as usize - 1).map(|f| vec![f.clone()]),
            _ => None,
        }
    }
    /// The newest first, each only once.
    pub fn add(&mut self, files: Vec<String>) {
        self.files.retain(|f| !files.contains(f));
        self.files.splice(0..0, files);
        self.files.truncate(Self::MOST);
    }
}

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    Toast,
    Shot,
    Code,
    Timer,
    Media,
    Next(usize),
    Idle,
}

pub struct State {
    pub cfg: Config,
    pub look: os::util::SystemLook,
    pub pal: Palette,
    /// The colours of the bar, which has only the wallpaper behind it.
    pub bar: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    pub names: HashMap<String, String>,
    /// Pinned files that are not where they were.
    pub gone: std::collections::HashSet<String>,
    pub active: isize,
    pub attention: HashSet<isize>,
    pub tasks: Vec<Task>,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<smooth_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    pub players: Vec<os::media::Player>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub mixer: bool,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    pub toast: Option<Toast>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub volume_until: Option<Instant>,
    pub tray: Vec<os::tray::Icon>,

    pub weather: Option<Weather>,
    pub towns: Vec<Town>,
    pub events: Vec<Event>,
    /// What came of asking for each calendar, by address.
    pub calendars: HashMap<String, crate::jobs::Health>,
    pub own: Vec<OwnEvent>,
    /// Those of the pins, and of what was chosen in them, that are folders.
    pub folders: HashSet<String>,
    /// What is in the folder one is choosing from: its pin and, once it was read, the paths.
    pub inside: Option<(String, Vec<(String, bool)>)>,
    pub renaming: Option<String>,
    /// The order in an open group while one of it is being dragged.
    pub sorting: Option<Vec<String>>,
    /// Something is in the Recycle Bin.
    pub bin: bool,
    pub todos: Vec<Todo>,
    /// There is something to go back to after reading a backup.
    pub undo_import: bool,
    pub high: Top,
    /// What browsers are getting, and what has come lately, the newest first.
    pub downloads: Vec<os::downloads::Download>,
    pub fetched: Vec<Fetched>,
    /// The browsers that have just got all of a file, and until when that is shown.
    pub arrived: Vec<(&'static str, Instant)>,
    pub stash: Stash,
    pub screen: ScreenTime,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    /// Another program has the keys for screenshots.
    pub shot_keys_taken: bool,
    /// The button on the bar that what is being dragged would join.
    pub joining: Option<String>,
    /// The events the user was reminded of.
    pub told: Told,
    /// The pill draws attention to an event until the pointer has been there.
    pub calling: bool,
    /// The island that would take what is being dragged over it.
    pub pinning: Option<Island>,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    pub recent: Vec<(String, String)>,
    pub timer: Option<Timer>,

    // The interface itself.
    pub tab: Tab,
    pub day: Date,
    pub month: bool,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    /// Which way the last step in the switcher went.
    pub heading: isize,
    pub screen_day: i64,
    pub wifi_ask: Option<String>,
    pub switch: Vec<isize>,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    /// What programs put on their taskbar buttons, by window, and what Windows keeps for apps, by their id.
    pub badges: HashMap<isize, Rc<Bitmap>>,
    pub progress: HashMap<isize, os::tray::Progress>,
    pub numbers: os::badges::Numbers,
    /// The tabs of browsers, by window, when they were last looked at.
    pub tabs: HashMap<isize, Vec<smooth_core::tabs::Tab>>,
    /// The words of what is playing; empty when nobody knows them.
    pub lyrics: Option<std::sync::Arc<[smooth_core::lyrics::Line]>>,
    pub spaces: Vec<smooth_core::spaces::Space>,
    /// The workspace that goes with one more click.
    pub space_sure: Option<u32>,
    pub claude_ready: bool,
    /// It says when it is done or needs somebody.
    pub claude_tells: bool,
    pub autostart: bool,
}

impl State {
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = smooth_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
            bar: Palette::new(true, accent, cfg.look.tint),
            cfg,
            look,
            accent,
            now,
            user: String::new(),
            apps: vec![],
            wins: vec![],
            owner: Default::default(),
            names: Default::default(),
            gone: Default::default(),
            active: 0,
            attention: Default::default(),
            agents: None,
            tasks: vec![],
            order: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            players: vec![],
            cover: None,
            levels: Default::default(),
            sound: Default::default(),
            mixer: false,
            net: Default::default(),
            battery: None,
            screens: vec![],
            mode: None,
            plans: vec![],
            in_use: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            traffic: Default::default(),
            top: vec![],
            notes: vec![],
            notes_denied: false,
            toast: None,
            code: None,
            shot: None,
            volume_until: None,
            tray: vec![],
            weather: None,
            towns: vec![],
            events: vec![],
            calendars: HashMap::new(),
            own: vec![],
            folders: HashSet::new(),
            inside: None,
            renaming: None,
            sorting: None,
            bin: false,
            todos: vec![],
            stash: Default::default(),
            screen: Default::default(),
            accounts: vec![],
            found: Default::default(),
            shot_keys_taken: false,
            undo_import: false,
            high: Top::default(),
            downloads: vec![],
            fetched: vec![],
            arrived: vec![],
            joining: None,
            told: Told::default(),
            calling: false,
            pinning: None,
            github: vec![],
            update: Update::default(),
            wallpaper: None,
            wallpapers: vec![],
            recent: vec![],
            timer: None,
            tab: Tab::Stash,
            day: Date::of(now),
            month: false,
            drafts: Default::default(),
            field: None,
            results: vec![],
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            heading: 1,
            screen_day: 0,
            wifi_ask: None,
            switch: vec![],
            monitor: 0,
            main: 0,
            badges: Default::default(),
            progress: Default::default(),
            numbers: Default::default(),
            tabs: HashMap::new(),
            lyrics: None,
            spaces: vec![],
            space_sure: None,
            claude_ready: false,
            claude_tells: false,
            autostart: false,
        }
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use smooth_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        smooth_core::date::clock(minutes, self.h24())
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).clone()
    }
    /// What the user calls it, or what it is called.
    pub fn app_name(&self, id: &str) -> String {
        self.cfg.bar.names.get(id).cloned().unwrap_or_else(|| self.given_name(id))
    }
    /// As it is shown in an open group or folder.
    pub fn arranged(&self, list: &[String]) -> Vec<String> {
        match &self.sorting {
            Some(s) if s.len() == list.len() && list.iter().all(|x| s.contains(x)) => s.clone(),
            _ => list.to_vec(),
        }
    }
    pub fn given_name(&self, id: &str) -> String {
        match id {
            folders::APP_ID => return tr("Smooth Explorer").into(),
            folders::BIN_ID => return tr("Recycle Bin").into(),
            _ => {}
        }
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    /// What an app wears on its icon: the picture of its first window that has one, or else its number.
    pub fn badge(&self, t: &Task) -> Option<crate::ui::Badge> {
        use crate::ui::Badge;
        if !self.cfg.bar.badges {
            return None;
        }
        let number = |id: &str| self.numbers.get(&id.to_lowercase()).cloned();
        let of_window = || self.wins.iter().filter(|w| t.windows.contains(&w.hwnd)).find_map(|w| number(&w.aumid));
        let picture = t.windows.iter().find_map(|w| self.badges.get(w)).cloned();
        picture.map(Badge::Picture).or_else(|| number(&t.id).or_else(of_window).map(Badge::Number))
    }
    /// How far an app is with something; of several windows the one that will take longest.
    pub fn progress(&self, t: &Task) -> Option<os::tray::Progress> {
        t.windows.iter().filter_map(|w| self.progress.get(w)).filter(|_| self.cfg.bar.badges).min_by_key(|p| p.percent).copied()
    }
    /// The connected devices that say how full their battery is.
    pub fn batteries(&self) -> impl Iterator<Item = (&os::net::Bluetooth, u8)> {
        self.net.devices.iter().filter(|d| d.connected).filter_map(|d| Some((d, d.battery?)))
    }
    /// What was chosen of a folder.
    pub fn links(&self, pin: &str) -> &[String] {
        self.cfg.bar.links.get(pin).map_or(&[], |v| v)
    }
    pub fn link_name(&self, path: &str) -> String {
        if let Some(n) = self.cfg.bar.names.get(path) {
            return n.clone();
        }
        if self.folders.contains(path) {
            folders::name(path).to_string()
        } else {
            os::util::file_stem(path)
        }
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Whether the bar of a screen leaves out what is on the others.
    fn own_only(&self, monitor: isize) -> bool {
        let b = &self.cfg.bar;
        b.all_screens && (b.apps_on == AppsOn::Own || b.apps_on == AppsOn::MainAndOwn && monitor != self.main)
    }
    pub fn group(&self, id: u32) -> Option<&Group> {
        self.cfg.bar.groups.iter().find(|g| g.id == id)
    }
    /// Which browser a button is, and whether it has a window.
    fn browser(&self, id: &str) -> Option<(&'static str, bool)> {
        use smooth_core::downloads::browser;
        let t = self.tasks.iter().find(|t| t.id == id);
        let open = t.is_some_and(|t| !t.windows.is_empty());
        Some((
            browser(id)
                .or_else(|| if id.contains('!') || id.contains("crx") { None } else { self.wins.iter().find(|w| t.is_some_and(|t| t.windows.contains(&w.hwnd))).and_then(|w| browser(&w.exe)) })?,
            open,
        ))
    }
    /// How far a button of the bar, or something in its group, is with what it downloads: `Some(None)` if nobody knows.
    pub fn loading(&self, key: &str) -> Option<Option<f32>> {
        if !self.cfg.bar.download_ring || self.downloads.is_empty() && self.arrived.is_empty() {
            return None;
        }
        let all: Vec<_> = smooth_core::groups::members(&self.cfg.bar.groups, key).iter().filter_map(|id| self.browser(id)).collect();
        // Until it is known which one it is, any that is open may be.
        let ours = |from: &str| all.iter().any(|b| b.0 == from || from.is_empty() && b.1);
        let going = self.downloads.iter().filter(|d| ours(d.from)).map(|d| (d.done, d.total));
        smooth_core::downloads::together(going).or_else(|| self.arrived.iter().any(|a| ours(a.0)).then_some(Some(1.0)))
    }
    /// What to call a button that takes in what is dropped on it: a group, a folder with chosen links or the Recycle Bin.
    pub fn target_name(&self, key: &str) -> Option<String> {
        if let Some(g) = smooth_core::groups::find(&self.cfg.bar.groups, key) {
            return Some(self.group_name(g));
        }
        let takes = key == smooth_core::folders::BIN_ID || !self.links(key).is_empty();
        takes.then(|| self.app_name(key))
    }
    /// Its name, or those of its apps.
    pub fn group_name(&self, g: &Group) -> String {
        if g.name.is_empty() {
            g.apps.iter().map(|a| self.app_name(a)).collect::<Vec<_>>().join(", ")
        } else {
            g.name.clone()
        }
    }
    /// Whether files have an island of their own.
    pub fn files_apart(&self) -> bool {
        self.cfg.bar.order.contains(&Island::Files)
    }
    /// The buttons of one of the two islands that have them, on one screen.
    pub fn buttons_on(&self, i: Island, monitor: isize) -> Vec<Task> {
        let apart = self.files_apart();
        let file = |t: &Task| apart && groups::is_file(&self.cfg.bar.groups, &self.cfg.bar.files, &t.id);
        self.all_on(monitor).into_iter().filter(|t| file(t) == (i == Island::Files)).collect()
    }
    /// The open apps that are behind the buttons of groups, in the order of these.
    pub fn inside(&self, monitor: isize) -> Vec<Task> {
        if !self.cfg.bar.inside {
            return vec![];
        }
        let own = self.own_only(monitor);
        let here = |h: &isize| !own || monitor == self.main || self.wins.iter().any(|w| w.hwnd == *h && w.monitor == monitor);
        let mut out = vec![];
        for g in self.buttons_on(Island::Apps, monitor).iter().filter_map(|t| groups::find(&self.cfg.bar.groups, &t.id)) {
            out.extend(g.apps.iter().filter_map(|a| self.tasks.iter().find(|t| t.id == *a && t.windows.iter().any(here))).cloned());
        }
        out
    }
    /// How many windows an app has, when one cannot know from its icon.
    pub fn count(&self, id: &str, monitor: isize) -> Option<crate::ui::Badge> {
        let n = self.windows_on(id, monitor).len();
        (self.cfg.bar.counts && n > 1).then_some(crate::ui::Badge::Windows(n))
    }
    /// The tabs of a window of a browser, as far as it tells of them.
    pub fn tabs(&self, h: isize) -> &[smooth_core::tabs::Tab] {
        self.tabs.get(&h).filter(|_| self.cfg.bar.tabs).map_or(&[], |t| t)
    }
    /// The app buttons of one screen.
    pub fn tasks_on(&self, monitor: isize) -> Vec<Task> {
        self.buttons_on(Island::Apps, monitor)
    }
    fn all_on(&self, monitor: isize) -> Vec<Task> {
        if !self.own_only(monitor) {
            return groups::fold(&self.tasks, &self.cfg.bar.groups);
        }
        let own = smooth_core::tasks::only(&self.tasks, monitor == self.main, |h| self.wins.iter().any(|w| w.hwnd == h && w.monitor == monitor));
        groups::fold(&own, &self.cfg.bar.groups)
    }
    /// The windows an app button of that screen stands for, front to back. If they are all elsewhere, those.
    pub fn windows_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let all: Vec<_> = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id)).collect();
        let own: Vec<_> = all.iter().copied().filter(|w| w.monitor == monitor).collect();
        if own.is_empty() || !self.own_only(monitor) {
            all
        } else {
            own
        }
    }
    /// Whether the island at the top is there for this.
    pub fn top_has(&self, what: impl Fn(&smooth_core::config::TopCfg) -> bool) -> bool {
        self.cfg.top.on && self.cfg.bar.edge == smooth_core::config::Edge::Bottom && what(&self.cfg.top)
    }
    pub fn top_song(&self) -> bool {
        self.top_has(|t| t.music) && self.track.is_some()
    }
    pub fn top_files(&self) -> bool {
        self.top_has(|t| t.files) && !self.high.files.is_empty()
    }
    /// The words of the song, when they are wanted and known, and the line that is being sung.
    pub fn words(&self) -> Option<(&[smooth_core::lyrics::Line], Option<usize>)> {
        let l = self.lyrics.as_deref().filter(|l| !l.is_empty() && self.cfg.top.lyrics)?;
        Some((l, smooth_core::lyrics::line_at(l, self.track.as_ref()?.now())))
    }
    pub fn top_note(&self) -> bool {
        self.top_has(|t| t.note) && !self.draft(Field::Note).trim().is_empty()
    }
    pub fn top_batteries(&self) -> bool {
        self.top_has(|t| t.batteries) && self.batteries().next().is_some()
    }
    pub fn top_has_something(&self) -> bool {
        self.top_song() || self.top_files() || self.top_batteries() || self.top_note()
    }
    /// What it shows, the first that applies, and on which screen.
    pub fn top_face(&self) -> Option<(Face, isize)> {
        let (t, now) = (&self.high, Instant::now());
        if !self.top_has(|_| true) {
            None
        } else if t.dropping {
            Some((Face::Drop, t.monitor))
        } else if t.note.as_ref().is_some_and(|n| n.until > now) {
            Some((Face::Note, self.main))
        } else if t.called && self.top_has_something() {
            Some((Face::Full, t.monitor))
        } else if self.top_song() && self.track.as_ref().is_some_and(|t| t.playing) && (self.cfg.top.stay || t.song.is_some_and(|s| s > now)) {
            Some((Face::Song, self.main))
        } else {
            None
        }
    }
    pub fn pill(&self) -> Pill {
        // It would be there twice.
        let music = !self.top_has(|t| t.music);
        let now = Instant::now();
        let toast = self.toast.as_ref().map(|t| t.until).filter(|t| *t > now);
        let shot = self.shot.map(|s| s.until).filter(|t| *t > now);
        if self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if shot.is_some() && shot > toast {
            // Of these two whichever came last.
            Pill::Shot
        } else if toast.is_some() {
            Pill::Toast
        } else if self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else if self.timer.is_some() {
            Pill::Timer
        } else if let Some(i) = self.next_event().filter(|i| self.events[*i].start <= self.now + 120 && !self.events[*i].link.is_empty()) {
            // Whoever is about to join something needs the button more than the music.
            Pill::Next(i)
        } else if music && self.track.as_ref().is_some_and(|t| t.playing) {
            Pill::Media
        } else if let Some(i) = self.next_event() {
            Pill::Next(i)
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else if music && self.track.is_some() {
            Pill::Media
        } else {
            Pill::Idle
        }
    }
    /// Whether the pill says that an event is about to start.
    pub fn reminds(&self) -> bool {
        self.pill() == Pill::Toast && self.toast.as_ref().is_some_and(|t| matches!(t.to, To::Event(..)))
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() && self.cfg.alerts.agents == Agents::All {
            all().filter(|a| a.phase == Phase::Working).collect()
        } else {
            waiting
        }
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        t.windows.iter().any(|w| self.attention.contains(w)) || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.id) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// An event starting within the hour.
    fn next_event(&self) -> Option<usize> {
        self.events.iter().position(|e| !e.all_day && e.start >= self.now - 300 && e.start <= self.now + 3600 && !self.told.is_hushed(self.now, e.start, &e.title))
    }
    /// Events of one day, own ones included, in order.
    pub fn agenda(&self, day: Date) -> Vec<Entry> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| Entry { start: if e.all_day { a } else { e.start }, end: if e.all_day { b } else { e.end }, title: e.title.clone(), place: e.place.clone(), link: e.link.clone(), own: None })
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| Entry {
            start: e.start,
            end: e.start,
            title: e.title.clone(),
            place: String::new(),
            link: String::new(),
            own: Some(i),
        }));
        v.sort_by(|a, b| (a.start, &a.title).cmp(&(b.start, &b.title)));
        v
    }
    pub fn unread(&self) -> usize {
        self.notes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_second_screen_shows_what_is_on_it() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, tongue: Default::default(), accent: None });
        st.main = 1;
        for (hwnd, id, monitor) in [(10, "a", 1), (11, "a", 2), (12, "b", 1)] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize], pinned| Task { id: id.into(), windows: windows.to_vec(), pinned };
        st.tasks = vec![task("pin", &[], true), task("a", &[10, 11], false), task("b", &[12], false)];
        let shown = |st: &State, m| st.tasks_on(m).iter().map(|t| format!("{}{}", t.id, t.windows.len())).collect::<Vec<_>>().join(" ");
        let windows = |st: &State, id, m| st.windows_on(id, m).iter().map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "pin0 a2 b1".into()));
        st.cfg.bar.apps_on = AppsOn::MainAndOwn;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "a1".into()));
        assert_eq!((windows(&st, "a", 1), windows(&st, "a", 2)), (vec![10, 11], vec![11]));
        assert_eq!(windows(&st, "b", 2), [12], "better the one elsewhere than a second one");
        st.cfg.bar.apps_on = AppsOn::Own;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a1 b1".into(), "a1".into()));
        // With a single bar nothing may go missing.
        st.cfg.bar.all_screens = false;
        assert_eq!(shown(&st, 1), "pin0 a2 b1");
    }
    #[test]
    fn what_is_open_within_groups() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, tongue: Default::default(), accent: None });
        st.main = 1;
        for (hwnd, id) in [(10, "fox"), (11, "fox"), (12, "alone"), (13, "mail")] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor: 1 });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize]| Task { id: id.into(), windows: windows.to_vec(), pinned: true };
        st.tasks = vec![task("edge", &[]), task("fox", &[10, 11]), task("alone", &[12]), task("mail", &[13])];
        assert!(st.inside(1).is_empty(), "no groups");
        st.cfg.bar.groups = vec![Group { id: 1, name: "Web".into(), apps: vec!["edge".into(), "fox".into()] }, Group { id: 2, name: String::new(), apps: vec!["mail".into()] }];
        assert_eq!(st.inside(1).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["fox", "mail"]);
        assert!(matches!(st.count("fox", 1), Some(crate::ui::Badge::Windows(2))) && st.count("mail", 1).is_none());
        st.cfg.bar.inside = false;
        assert!(st.inside(1).is_empty());
    }
    #[test]
    fn a_ring_around_the_browser_or_its_group() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, tongue: Default::default(), accent: None });
        let task = |id: &str, w: isize| smooth_core::tasks::Task { id: id.into(), windows: vec![w], pinned: true };
        st.tasks = vec![task("MSEdge", 1), task("Chrome", 2), task("Word", 3)];
        let g = Group { id: 3, name: String::new(), apps: vec!["Chrome".into(), "Word".into()] };
        let key = g.key();
        st.cfg.bar.groups = vec![g];
        let d = |from, done| os::downloads::Download { from, done, total: Some(100), ..Default::default() };
        st.downloads = vec![d("Chrome", 50)];
        assert_eq!((st.loading(&key), st.loading("Chrome"), st.loading("MSEdge"), st.loading("Word")), (Some(Some(0.5)), Some(Some(0.5)), None, None));
        st.downloads = vec![d("", 50)];
        assert_eq!((st.loading(&key), st.loading("MSEdge"), st.loading("Word")), (Some(Some(0.5)), Some(Some(0.5)), None), "nobody knows yet whose it is");
        st.downloads.clear();
        st.arrived = vec![("Edge", Instant::now())];
        assert_eq!((st.loading(&key), st.loading("MSEdge")), (None, Some(Some(1.0))));
        st.cfg.bar.download_ring = false;
        assert_eq!(st.loading("MSEdge"), None);
    }
    #[test]
    fn the_island_at_the_top_tells_one_thing_at_a_time() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, tongue: Default::default(), accent: None });
        let face = |st: &State| st.top_face().map(|f| f.0);
        let later = Instant::now() + std::time::Duration::from_secs(60);
        assert_eq!(face(&st), None);
        st.high.called = true;
        assert_eq!(face(&st), None, "nothing to show");
        st.high.add(vec!["a".into(), "b".into()]);
        st.high.add(vec!["c".into(), "a".into()]);
        assert_eq!((face(&st), st.high.files.join("")), (Some(Face::Full), "cab".into()));
        assert_eq!((st.high.taken(Top::ALL).map(|f| f.len()), st.high.taken(Top::take(1)), st.high.taken(Top::take(3)), st.high.taken(7)), (Some(3), Some(vec!["a".into()]), None, None));
        let note = os::notify::Note { id: 1, app: "App".into(), aumid: String::new(), title: "T".into(), body: String::new(), at: 0, face: None, link: None };
        st.high.note = Some(Toast { note, until: later, to: To::Sender });
        assert_eq!(face(&st), Some(Face::Note));
        st.high.dropping = true;
        assert_eq!(face(&st), Some(Face::Drop));
        st.cfg.bar.edge = smooth_core::config::Edge::Top;
        assert_eq!(face(&st), None, "the bar is there");
    }
    #[test]
    fn what_takes_things_in_has_a_name() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, tongue: Default::default(), accent: None });
        let g = Group { id: 3, name: "Office".into(), apps: vec!["a".into(), "b".into()] };
        let key = g.key();
        st.cfg.bar.groups = vec![g];
        st.cfg.bar.links.insert("C:\\Work".into(), vec!["C:\\Work\\One".into()]);
        assert_eq!(st.target_name(&key).as_deref(), Some("Office"));
        assert_eq!(st.target_name("C:\\Work").as_deref(), Some("Work"));
        assert_eq!(st.target_name("a"), None);
        st.cfg.bar.groups[0].name.clear();
        assert_eq!(st.target_name(&key).as_deref(), Some("a, b"));
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, tongue: Default::default(), accent: None });
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), link: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].start, v[0].end), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
}
