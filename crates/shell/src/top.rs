//! When the island at the top of the screen comes down, and what happens with it. It stays out of sight until there is
//! something to tell, or until the pointer rests in the middle of the upper edge.
//!
//! To notice that, a line of one pixel listens there. It is gone with the first movement of the pointer on it, before
//! anything could be clicked, and is back once the pointer has left, so that the tabs of a browser below it stay usable up
//! to the edge. That way of doing it is from the "Motion Island" of "Windows All-in-One Utility" by rafatahmed210907
//! (GPL-3.0), which is based on Smooth.
use crate::app::{App, Tick};
use crate::overlay::Slot;
use crate::state::*;
use crate::views::topic;
use smooth_core::store;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_LBUTTON;

/// How wide the line is, in units of the interface.
pub const LINE: f32 = 300.0;
/// How long a new song is told of.
const SONG: Duration = Duration::from_secs(5);
/// It stays this long after the pointer has left, and after something was put down.
const LINGER: Duration = Duration::from_millis(450);
const LOOK: Duration = Duration::from_millis(2500);

fn path() -> std::path::PathBuf {
    smooth_platform::util::data_dir().join("tray.json")
}

/// What the pointer does up there.
#[derive(Default)]
pub struct Edge {
    /// It rests on the line of this screen. The flag says that a button was used meanwhile, so it is there for something else.
    near: Option<(isize, bool)>,
    /// Something is being dragged over the island.
    over: bool,
}

impl App {
    pub fn load_tray(&mut self) {
        self.st.high.files = store::load(&path());
    }
    fn save_tray(&self) {
        let _ = store::save(&path(), &self.st.high.files);
    }
    /// What to show, and on which screen.
    pub fn top_now(&self) -> Option<(Face, isize)> {
        let (f, m) = self.st.top_face()?;
        (!self.game && !self.covered.contains(&m)).then_some((f, m))
    }
    /// Another song, or the same one again after a break.
    pub fn top_heard(&mut self, was: Option<(String, bool)>) {
        let now = self.st.track.as_ref().map(|t| (format!("{}\n{}", t.title, t.artist), t.playing));
        let Some((name, true)) = &now else { return };
        if !self.st.top_has(|t| t.music) || was.is_some_and(|w| w.0 == *name && w.1) || name.trim().is_empty() {
            return;
        }
        self.st.high.song = Some(Instant::now() + SONG);
        self.dirty |= topic::TOP;
    }

    /// Is this point of the desktop in the middle of the upper edge of a screen?
    fn on_line(&self, (x, y): (i32, i32)) -> Option<usize> {
        self.screens.iter().position(|s| (s.m.y..=s.m.y + 1).contains(&y) && (x - s.m.x - s.m.w / 2).abs() as f32 <= LINE / 2.0 * s.scale)
    }
    /// The pointer moved on one of our windows: on the line? Then nobody else needs to know.
    pub fn top_touched(&mut self, n: usize, at: (i32, i32)) -> bool {
        if !self.screens[n].listens() || self.on_line(at) != Some(n) || self.run.hands_off {
            return false;
        }
        smooth_platform::util::pressed(VK_LBUTTON);
        self.edge.near = Some((self.screens[n].m.id, false));
        self.screens[n].listen(&self.st, false);
        self.after(Tick::Top, 180);
        true
    }
    /// Is it still wanted?
    pub fn top_look(&mut self) {
        let (now, at) = (Instant::now(), self.pointer());
        if let Some((m, used)) = self.edge.near {
            let there = self.on_line(at).is_some_and(|n| self.screens[n].m.id == m);
            let used = used || smooth_platform::util::pressed(VK_LBUTTON);
            self.edge.near = there.then_some((m, used));
            if there && !used && !self.covered.contains(&m) && !self.st.high.called && self.st.top_has_something() {
                (self.st.high.called, self.st.high.monitor, self.st.high.hold) = (true, m, Some(now + LINGER));
                self.dirty |= topic::TOP;
            }
            if !there {
                for s in &mut self.screens {
                    s.listen(&self.st, true);
                }
            }
        }
        let face = self.top_now();
        let on = face.is_some_and(|(_, m)| {
            self.screens.iter().find(|s| s.m.id == m).is_some_and(|s| {
                let (x, y) = s.point(at.0 - s.m.x, at.1 - s.m.y);
                matches!(s.hit(&self.st, x, y), Some((Slot::Top, _)))
            })
        });
        let busy = !matches!(self.grab, crate::input::Grab::None);
        match face {
            Some((Face::Song, m)) if on => {
                (self.st.high.called, self.st.high.monitor, self.st.high.hold) = (true, m, Some(now + LINGER));
                self.dirty |= topic::TOP;
            }
            Some((Face::Note, _)) if on => {
                // Whoever is reading it has the time.
                if let Some(n) = &mut self.st.high.note {
                    n.until = n.until.max(now + Duration::from_millis(1500));
                }
            }
            _ => {}
        }
        if self.st.high.called {
            if on || busy || self.edge.near.is_some() {
                self.st.high.hold = self.st.high.hold.max(Some(now + LINGER));
            } else if self.st.high.hold.is_none_or(|h| h <= now) {
                self.st.high.called = false;
                self.dirty |= topic::TOP;
            }
        }
        if self.edge.near.is_some() || self.st.high.called || on {
            self.after(Tick::Top, 150);
        }
    }
    pub fn top_open(&mut self, monitor: isize) {
        (self.st.high.called, self.st.high.monitor, self.st.high.hold) = (true, monitor, Some(Instant::now() + LOOK));
        self.dirty |= topic::TOP;
        self.after(Tick::Top, 150);
        if self.st.cfg.top.batteries {
            let _ = self.to.net.send(smooth_platform::net::Cmd::Glance);
        }
    }

    /// Something is dragged at this point of screen `n`, or no longer over it. Says whether it is for the tray.
    pub fn top_dragged(&mut self, n: usize, at: Option<(i32, i32)>) -> bool {
        let over = self.st.top_has(|t| t.files)
            && !self.covered.contains(&self.screens[n].m.id)
            && at.is_some_and(|(x, y)| {
                let s = &self.screens[n];
                let (ux, uy) = s.point(x, y);
                self.on_line((s.m.x + x, s.m.y + y)) == Some(n) || matches!(s.hit(&self.st, ux, uy), Some((Slot::Top, _)))
            });
        self.edge.over = over;
        if over {
            self.cancel(Tick::TopDrop);
            if !std::mem::replace(&mut self.st.high.dropping, true) {
                self.st.high.monitor = self.screens[n].m.id;
                self.dirty |= topic::TOP;
            }
        } else if self.st.high.dropping {
            // On its way from the line to the island it can be over neither for a moment.
            self.after(Tick::TopDrop, 350);
        }
        over
    }
    pub fn top_drop_ends(&mut self) {
        (self.st.high.dropping, self.edge.over) = (false, false);
        self.dirty |= topic::TOP;
    }
    /// It was let go of. Returns what is not for the tray.
    pub fn top_dropped(&mut self, files: Vec<String>) -> Option<Vec<String>> {
        let over = std::mem::take(&mut self.edge.over);
        if !over {
            return Some(files);
        }
        self.cancel(Tick::TopDrop);
        self.top_drop_ends();
        if files.is_empty() {
            return Some(files);
        }
        self.st.high.add(files);
        self.save_tray();
        self.top_open(self.st.high.monitor);
        None
    }
    pub fn top_remove(&mut self, gone: &[String]) {
        self.st.high.files.retain(|f| !gone.contains(f));
        self.save_tray();
        self.dirty |= topic::TOP;
    }
}
