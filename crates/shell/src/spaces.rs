//! Workspaces: remember the windows that belong together, and bring them back to their places.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use smooth_core::i18n::{plural, tr};
use smooth_core::spaces::{assign, is_address, keep, There, Window};
use smooth_core::store;
use smooth_platform::{arrange, util, wins};
use std::time::{Duration, Instant};

/// Programs take their time to start.
const PATIENCE: Duration = Duration::from_secs(40);

/// One that is being brought back.
pub struct Coming {
    wanted: Vec<Window>,
    /// The window for each, once it is there.
    found: Vec<Option<isize>>,
    /// What was open already, and is not what is being waited for.
    before: Vec<isize>,
    until: Instant,
}

fn path() -> std::path::PathBuf {
    util::data_dir().join("spaces.json")
}

impl App {
    pub fn load_spaces(&mut self) {
        self.st.spaces = store::load(&path());
    }
    fn save_spaces(&mut self) {
        if store::save(&path(), &self.st.spaces).is_err() {
            self.say(tr("That did not work"), &path().display().to_string());
        }
        self.dirty |= topic::VIEW;
    }
    fn here_now(&self) -> Vec<There> {
        let app = |h: isize| self.st.owner.get(&h).cloned().unwrap_or_default();
        self.st.wins.iter().map(|w| There { window: w.hwnd, app: app(w.hwnd), title: w.title.clone() }).collect()
    }

    /// Keep all windows as they are under this name. What is open in them is found out beside the bar.
    pub fn keep_space(&mut self, name: String) {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        self.windows();
        let list: Vec<_> = self
            .st
            .wins
            .iter()
            .filter(|w| !self.st.cfg.bar.hidden_apps.contains(self.st.owner.get(&w.hwnd).unwrap_or(&w.exe)))
            .map(|w| (w.hwnd, self.st.owner.get(&w.hwnd).cloned().unwrap_or_default(), w.exe.clone()))
            .collect();
        if list.is_empty() {
            return self.say(tr("No windows"), "");
        }
        let link = self.link.clone();
        util::thread("workspace", move || link.send(Msg::Space(name, arrange::look(&list))));
    }
    pub fn space_kept(&mut self, name: String, windows: Vec<Window>) {
        let n = windows.len() as u64;
        keep(&mut self.st.spaces, &name, windows);
        self.save_spaces();
        self.say(&tr("Workspace “{}” kept").replace("{}", &name), &plural(n, "window", "windows", ["okno", "okna", "okien"]));
    }
    /// The first click asks, the second one does it.
    pub fn drop_space(&mut self, id: u32) {
        if self.st.space_sure.replace(id) != Some(id) {
            self.dirty |= topic::VIEW;
            return;
        }
        self.st.space_sure = None;
        self.st.spaces.retain(|s| s.id != id);
        self.save_spaces();
    }

    pub fn open_space(&mut self, id: u32) {
        let Some(s) = self.st.spaces.iter().find(|s| s.id == id).cloned() else { return };
        self.close(false);
        self.windows();
        let there = self.here_now();
        let found = assign(&s.windows, &there);
        if self.st.cfg.spaces.alone {
            for t in there.iter().filter(|t| !found.contains(&Some(t.window))) {
                wins::minimize(t.window);
            }
        }
        for (w, _) in s.windows.iter().zip(&found).filter(|x| x.1.is_none()) {
            self.start_window(w);
        }
        // Those at the back first, so that the order stays.
        let before = there.iter().map(|t| t.window).collect();
        let there: Vec<_> = s.windows.iter().cloned().zip(found.clone()).filter_map(|(w, h)| Some((h?, w))).collect();
        util::thread("arrange", move || {
            for (h, w) in there.iter().rev() {
                arrange::put(*h, w);
                if !w.minimised {
                    wins::activate(*h);
                }
            }
        });
        self.coming = Some(Coming { wanted: s.windows, found, before, until: Instant::now() + PATIENCE });
        self.after(Tick::Arrange, 500);
    }
    fn start_window(&mut self, w: &Window) {
        let exe = self.st.app(&w.app).map(|a| a.target.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| w.app.clone());
        if is_address(&w.open) {
            let url = w.open.clone();
            util::thread("browse", move || {
                arrange::browse(&exe, &url);
            });
        } else if !w.open.is_empty() && std::path::Path::new(&w.open).exists() {
            self.act(Act::Launch(w.open.clone()), self.keyboard());
        } else if !w.app.is_empty() {
            self.act(Act::NewWindow(w.app.clone()), self.keyboard());
        }
    }
    /// New windows go to their places as they come. Some programs then put them somewhere else once more, so it is said twice.
    pub fn arrange(&mut self) {
        let Some(mut c) = self.coming.take() else { return };
        self.windows();
        let used: Vec<isize> = c.found.iter().flatten().copied().collect();
        let there: Vec<There> = self.here_now().into_iter().filter(|t| !used.contains(&t.window) && !c.before.contains(&t.window)).collect();
        let open: Vec<usize> = (0..c.wanted.len()).filter(|i| c.found[*i].is_none()).collect();
        let wanted: Vec<Window> = open.iter().map(|i| c.wanted[*i].clone()).collect();
        // The title of a page comes late, and may be another one today: its app is enough for a window that is new.
        let late = c.until.saturating_duration_since(Instant::now()) < PATIENCE - Duration::from_secs(5);
        let loose: Vec<Window> = wanted.iter().map(|w| if late { Window { open: String::new(), ..w.clone() } } else { w.clone() }).collect();
        for (i, h) in open.iter().zip(assign(&loose, &there)) {
            let Some(h) = h else { continue };
            c.found[*i] = Some(h);
            let w = c.wanted[*i].clone();
            util::thread("arrange", move || {
                for wait in [150, 1200] {
                    std::thread::sleep(Duration::from_millis(wait));
                    arrange::put(h, &w);
                }
            });
        }
        if c.found.contains(&None) && Instant::now() < c.until {
            self.coming = Some(c);
            self.after(Tick::Arrange, 500);
        }
    }
}
