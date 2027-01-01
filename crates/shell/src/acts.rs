//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::{grows_from, panel_owner, Slot};
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use smooth_core::config::Island;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::stash::StashKind;
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::{quickadd, Rect};
use smooth_platform::{apps, audio, clipboard, media, net, notify, power, taskbar, tray, util, wallpaper, wins};
use std::time::{Duration, Instant};

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

impl App {
    pub fn act(&mut self, a: Act, at: At) {
        // A menu is gone once something was chosen from it.
        if at.slot == Slot::Menu {
            self.close_menu();
        }
        match a {
            Act::None | Act::Slide(_) => {}
            Act::Open(What::Menu(m)) => {
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if matches!(at.slot, Slot::Bar(i) if self.panel().is_some_and(|p| grows_from(&self.st, p) != Some(i))) {
                    self.close(false);
                }
                self.open_menu(What::Menu(m), at.monitor, at.x, at.y)
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::Open(w) => {
                let from = matches!(w, What::Windows(_) | What::Group(_) | What::Links(_)).then_some(at.from);
                // Its button is what it belongs to, wherever the menu was.
                let from = match &w {
                    What::Choose(p) => self.button_place(at.monitor, p).or(from),
                    // In a group it is the group that has a button.
                    What::Rename(id) => {
                        let group = smooth_core::groups::find(&self.st.cfg.bar.groups, id).map(|g| g.key());
                        self.button_place(at.monitor, group.as_ref().unwrap_or(id)).or(from)
                    }
                    _ => from,
                };
                let naming = matches!(w, What::Rename(_));
                self.open(w, Some(at.monitor), from);
                if naming {
                    self.set_field(Some(Field::Rename));
                }
            }
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    let from =
                        (self.st.cfg.bar.floating_panels && panel_owner(&w).is_some() || matches!(w, What::Widget(Island::Apps | Island::Files) | What::Group(_) | What::Links(_))).then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close => self.close(true),

            Act::App(id) if !self.st.links(&id).is_empty() => self.act(Act::Toggle(What::Links(id)), at),
            Act::App(id) => self.app(&id, at),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.open_app(id),
            Act::Admin(id) => self.launch(id, true),
            Act::NewWindow(id) => self.launch(id, false),
            Act::Pin(id) => {
                let mut v = self.st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let mut v = self.st.pins().to_vec();
                v.retain(|p| *p != id);
                if !self.st.cfg.bar.start_pins.as_ref().is_some_and(|s| s.contains(&id)) {
                    crate::shortcuts::forget(&id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::StartPin(id, on) => {
                let mut v = crate::views::start::pinned(&self.st);
                v.retain(|p| *p != id);
                if on {
                    v.push(id);
                }
                self.set(|c| c.bar.start_pins = Some(v));
            }
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => self.set(|c| c.bar.hidden_apps.push(id)),
            Act::Join(a, b) => self.join(&a, &b),
            Act::MoveTo(key, i) => self.move_to(&key, i),
            Act::FilesApart(on) => self.files_apart(on),
            Act::RenameGroup(id) => {
                let from = self.button_place(at.monitor, &format!("group:{id}")).unwrap_or(at.from);
                self.open(What::Group(id), Some(at.monitor), Some(from));
                self.set_field(Some(Field::Group(id)));
            }
            Act::Link(pin, path) => {
                let same = |p: &String| smooth_core::folders::same(p, &path);
                self.set(|c| {
                    let v = c.bar.links.entry(pin).or_default();
                    match v.iter().position(same) {
                        Some(i) => drop(v.remove(i)),
                        None => v.push(path.clone()),
                    }
                });
            }
            Act::Bin(on) => {
                use smooth_core::folders::BIN_ID;
                let (mut pins, mut files) = (self.st.pins().to_vec(), self.st.cfg.bar.files.clone());
                pins.retain(|p| p != BIN_ID);
                files.retain(|p| p != BIN_ID);
                if on {
                    pins.push(BIN_ID.into());
                    files.push(BIN_ID.into());
                }
                self.set(|c| (c.bar.pins, c.bar.files) = (Some(pins), files));
            }
            Act::EmptyBin => {
                self.close(false);
                let link = self.link.clone();
                util::thread("empty", move || {
                    smooth_platform::folder::empty_bin();
                    link.send(jobs::Msg::Bin(smooth_platform::folder::bin_full()));
                });
            }
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id) => {
                for h in self.windows_of(&id, at.monitor) {
                    wins::close(h);
                }
            }
            Act::EndTask(id) => {
                let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.pid).collect();
                pids.sort_unstable();
                pids.dedup();
                let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
                }
            }
            Act::EndProcess(pid) => {
                if !wins::end_task(pid) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::WebTab(h, n, name) => {
                self.close(false);
                wins::activate(h);
                smooth_platform::util::thread("tab", move || {
                    smooth_platform::tabs::choose(h, n, &name);
                });
            }
            Act::Window(h) => {
                self.close(false);
                wins::activate(h);
            }
            Act::CloseWindow(h) => {
                wins::close(h);
                self.after(Tick::Windows, 200);
            }

            Act::Media(c) => {
                if c == media::Cmd::Toggle {
                    // Do not wait for the player to answer.
                    if let Some(t) = &mut self.st.track {
                        (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                        self.dirty |= topic::MEDIA;
                    }
                }
                let _ = self.to.media.send(c);
            }
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = Instant::now() + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }

            Act::Tab(t) => {
                self.set_field(None);
                self.st.tab = t;
                self.dirty |= topic::VIEW;
            }
            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(id);
                self.forget_pictures(gone);
            }
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
            }
            Act::TodoDone(i) => self.check_off(i),
            Act::TodoLevel(i) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.level = (t.level + 1) % 4;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                if let Some(link) = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::NoteOpen(id) => {
                let note = self.st.notes.iter().find(|n| n.id == id).or_else(|| [&self.st.toast, &self.st.high.note].into_iter().flatten().map(|t| &t.note).find(|n| n.id == id)).cloned();
                self.dismiss(id);
                match note {
                    Some(notify::Note { link: Some(l), .. }) if l.starts_with(crate::app::OWN) => self.own_link(&l[crate::app::OWN.len()..]),
                    Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
                    Some(n) if !n.aumid.is_empty() && !n.aumid.starts_with(crate::app::OWN) => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::Hush(start, title, minutes) => self.hush(start, &title, minutes),
            Act::NotesClear => {
                let _ = self.to.notes.send(notify::Cmd::Clear);
                self.st.notes.clear();
                (self.st.toast, self.st.high.note) = (None, None);
                self.dirty |= topic::NOTES;
            }
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::Day(d) => {
                self.st.day = d;
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => {
                if i < self.st.own.len() {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    self.act(h.act, at);
                }
            }

            Act::Session(s) => {
                self.close(false);
                self.save();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(),
                    Session::ShutDown => util::session::shut_down(),
                }
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                self.dirty |= topic::NET;
            }
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
            }
            Act::Connect(ssid, ask) => {
                if ask {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.wifi_ask = None;
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::Mixer => {
                self.st.mixer ^= true;
                let _ = self.to.audio.send(audio::Cmd::Watch(self.st.mixer));
                self.dirty |= topic::SOUND;
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.dirty |= topic::SOUND;
            }
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Mode(m) => {
                power::set_mode(m);
                self.st.mode = power::mode();
                self.dirty |= topic::POWER;
            }
            Act::Plan(id) => {
                power::set_plan(id);
                self.st.plans = power::plans();
                self.st.mode = power::mode();
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::set(&p);
            }),
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::Url(u) => {
                self.expect();
                self.close(false);
                // Whoever has gone there need not be told any more.
                let now = self.st.now;
                let there: Vec<_> = self.st.events.iter().filter(|e| e.link == u && !e.all_day && (now - 3600..=now + 900).contains(&e.start)).map(|e| (e.start, e.title.clone())).collect();
                for (start, title) in there {
                    self.hush(start, &title, None);
                }
                let shot = u.starts_with("ms-screenclip:");
                let own = self.st.cfg.files.own;
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    if !places(&u, own) {
                        util::open(&u);
                    }
                });
            }
            Act::Capture(part) => {
                self.expect();
                self.close(false);
                smooth_platform::capture::take(part);
            }
            Act::Export => crate::backup::export(&self.link, self.mine()),
            Act::Import => crate::backup::import(&self.link, self.mine()),
            Act::UndoImport => crate::backup::undo(&self.link, self.mine()),
            Act::TopOpen => self.top_open(at.monitor),
            Act::OpenSpace(id) => self.open_space(id),
            Act::KeepSpace(name) => self.keep_space(name),
            Act::DropSpace(id) => self.drop_space(id),
            Act::NoteAdd(line) => {
                let all = smooth_core::note::add(self.st.draft(Field::Note), &line);
                self.st.drafts.entry(Field::Note).or_default().set(&all);
                self.close(true);
                self.edited(Field::Note);
                self.say(tr("Written on the note"), &line);
            }
            Act::TopMore => {
                self.set(|c| c.top.more ^= true);
                self.top_open(at.monitor);
            }
            Act::TopFile(p) => self.act(Act::Url(p), at),
            Act::TopRemove(p) => self.top_remove(&[p]),
            Act::TopEmpty => {
                let all = self.st.high.files.clone();
                self.top_remove(&all);
            }
            Act::Fetched(p) => {
                self.st.fetched.iter_mut().filter(|f| f.path == p).for_each(|f| f.until = None);
                self.dirty |= topic::DOWNLOADS;
                let show = smooth_core::downloads::starts_something(&p);
                self.act(if show { Act::Reveal(p) } else { Act::Url(p) }, at);
            }
            Act::ReadText(p) => jobs::words(&self.link, p),
            Act::ShotFolder => {
                if self.st.cfg.shots.folder.is_empty() {
                    jobs::choose_folder(&self.link);
                } else {
                    self.set(|c| c.shots.folder.clear());
                }
            }
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                let own = self.st.cfg.files.own;
                util::thread("open", move || {
                    if !own || !crate::explorer::open(Some(&p)) {
                        util::reveal(&p)
                    }
                });
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Set(f) => self.set(|c| f(c)),
            Act::Autostart(on) => {
                if let Err(e) = crate::install::set_autostart(on) {
                    self.say(tr("That did not work"), &e.message());
                }
                self.st.autostart = crate::install::autostart();
                self.dirty |= topic::VIEW;
            }
            Act::ClaudeSetup => {
                match crate::install::claude_setup() {
                    Ok(()) => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
                    Err(e) => self.say(tr("That did not work"), &e),
                }
                self.st.claude_ready = crate::install::claude_ready();
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::ClaudeTell(on) => {
                if let Err(e) = crate::install::claude_tell(on) {
                    self.say(tr("That did not work"), &e);
                }
                self.st.claude_tells = crate::install::claude_tells();
                self.dirty |= topic::VIEW;
            }
            Act::LookForUpdate => self.look_for_update(),
            Act::Update => {
                if let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) {
                    self.st.update.stage = Stage::Fetching(0.0);
                    self.dirty |= topic::UPDATE;
                    crate::update::fetch(&self.link, r, self.run.trial);
                }
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => self.quit(),
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run("explorer.exe", "", false);
                }
            }),
        }
    }

    fn windows_of(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()
    }
    /// A click on an app: start it, bring it forward or put it away. Of several windows the user chooses.
    fn app(&mut self, id: &str, at: At) {
        if self.windows_of(id, at.monitor).len() < 2 {
            return self.next_window(id, at.monitor);
        }
        let what = What::Windows(id.into());
        if self.is_open(&what, at.monitor) && !self.soft {
            return self.close(true);
        }
        // From the panel of its group, it stays where that was.
        let group = smooth_core::groups::button_of(&self.st.cfg.bar.groups, id);
        let from = if matches!(at.slot, Slot::Bar(_)) { at.from } else { self.button_place(at.monitor, &group).unwrap_or(at.from) };
        self.open(what, Some(at.monitor), Some(from));
    }
    /// The same without a pointer: each time the next of its windows.
    pub fn next_window(&mut self, id: &str, monitor: isize) {
        let w = self.windows_of(id, monitor);
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| self.st.wins.iter().any(|x| x.hwnd == w[i] && x.minimized));
        let Some(first) = w.first().copied() else {
            return self.open_app(id.to_string());
        };
        match front.filter(|_| !away) {
            Some(i) if w.len() == 1 => {
                self.close(false);
                self.poke(id, Poke::Dip);
                wins::minimize(w[i]);
            }
            Some(_) => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                // The one at the very back comes next, so clicking again goes through all of them.
                wins::activate(*w.last().unwrap());
            }
            None => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                wins::activate(first);
            }
        }
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    fn show(&mut self, id: &str) {
        // On whatever screen it is.
        let all: Vec<isize> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect();
        let Some(w) = smooth_core::tasks::to_show(&all, self.st.active) else {
            return self.open_app(id.to_string());
        };
        self.close(false);
        self.poke(id, Poke::Hop(STEP));
        wins::activate(w);
    }
    /// Start it, unless it already runs without a window and only has an icon in the notification area. Some programs
    /// would start a second time then, so that icon is asked for the window first.
    fn open_app(&mut self, id: String) {
        let path = self.st.app(&id).map(|a| a.target.clone()).filter(|t| !t.is_empty());
        let path = path.or_else(|| self.st.shortcuts.iter().find(|s| s.id == id).map(|s| s.program.clone()).filter(|p| !p.is_empty())).unwrap_or_else(|| id.clone());
        if self.open_windows(&id) > 0 || self.tray_of(&path).is_none() {
            return self.launch(id, false);
        }
        self.expect();
        self.close(false);
        self.poke(&id, Poke::Hop(STEP));
        self.raising = Some((id, path, 0));
        self.raise_more();
    }
    fn tray_of(&self, path: &str) -> Option<tray::Icon> {
        self.st.tray.iter().find(|t| t.available() && t.path.eq_ignore_ascii_case(path)).cloned()
    }
    /// One click, then a second one for those that want two, then a new start after all.
    pub fn raise_more(&mut self) {
        let Some((id, path, tried)) = self.raising.take() else { return };
        // It may also have answered with something small that is not in the list of windows.
        let there = || util::process_path(wins::pid(util::hwnd(wins::foreground()))).is_some_and(|p| p.eq_ignore_ascii_case(&path));
        if tried > 0 && (self.open_windows(&id) > 0 || there()) {
            return;
        }
        let click = match tried {
            0 => tray::Click::Left,
            1 => tray::Click::Double,
            _ => return self.launch(id, false),
        };
        let Some(icon) = self.tray_of(&path) else { return self.launch(id, false) };
        let (x, y) = util::cursor();
        tray::click(&icon, click, x, y);
        self.raising = Some((id, path, tried + 1));
        self.later(Tick::Raise, if tried == 0 { 350 } else { 1500 });
    }
    fn launch(&mut self, id: String, admin: bool) {
        self.expect();
        self.close(false);
        self.starts(&id);
        let link = self.link.clone();
        let own = self.st.cfg.files.own;
        util::thread("launch", move || {
            if places(&id, own) {
                return;
            }
            // Files get moved and renamed, and nothing else would say why nothing happens.
            if !apps::launch(&id, admin) && id.contains(":\\") && !std::path::Path::new(&id).exists() {
                link.send(jobs::Msg::Gone(id));
            }
        });
    }
    fn hush(&mut self, start: i64, title: &str, minutes: Option<i64>) {
        self.st.told.hush(util::local_now(), start, title, minutes);
        if self.st.toast.as_ref().is_some_and(|t| matches!(&t.to, To::Event(_, s, n) if *s == start && n == title)) {
            self.st.toast = None;
        }
        self.st.calling = false;
        self.dirty |= topic::NOTES | topic::PILL | topic::AGENDA;
    }
    /// One button for both of them from now on.
    pub fn join(&mut self, from: &str, to: &str) {
        use smooth_core::groups;
        let mut all = self.st.cfg.bar.groups.clone();
        let mut order = self.st.order.clone();
        // It goes to where the other one is.
        groups::shift(&mut order, &all, from, to);
        groups::join(&mut all, from, to);
        groups::gather(&mut order, &all);
        // Whoever is in a group stays there when it is closed.
        let pins: Vec<String> = order.iter().filter(|o| self.st.pins().contains(o) || all.iter().any(|g| g.apps.contains(o))).cloned().collect();
        self.st.order = order;
        // And to the island the other one is on.
        let (old, mut files) = (&self.st.cfg.bar, self.st.cfg.bar.files.clone());
        let new = groups::members(&old.groups, from);
        let file = groups::is_file(&old.groups, &files, to);
        files.retain(|f| !new.contains(f));
        if file {
            files.extend(new);
        }
        self.set(|c| (c.bar.pins, c.bar.groups, c.bar.files) = (Some(pins), all, files));
    }
    /// Take a button to the island of files or to the apps.
    pub fn move_to(&mut self, key: &str, i: Island) {
        let moved = smooth_core::groups::members(&self.st.cfg.bar.groups, key);
        let mut pins = self.st.pins().to_vec();
        if i == Island::Files {
            // Only what is pinned has a place there.
            pins.extend(moved.iter().filter(|m| !self.st.pins().contains(m)).cloned());
        }
        self.set(|c| {
            c.bar.pins = Some(pins);
            c.bar.files.retain(|f| !moved.contains(f));
            if i == Island::Files {
                c.bar.files.extend(moved);
            }
        });
    }
    /// Is this pin a file or a folder, or a shortcut to one?
    /// Whether files dropped on this button are for it to open.
    pub fn opens_files(&self, id: &str) -> bool {
        let bar = &self.st.cfg.bar;
        smooth_core::tasks::takes_files(id) && !bar.files.iter().any(|f| f == id) && smooth_core::groups::find(&bar.groups, id).is_none() && !Self::leads_to_file(id)
    }
    /// Open files with an app of the bar.
    pub fn open_files(&mut self, id: String, files: Vec<String>) {
        self.expect();
        self.close(false);
        self.starts(&id);
        // For an app Windows has no entry for: the program its windows belong to.
        let exe = self.st.tasks.iter().find(|t| t.id == id).and_then(|t| self.st.wins.iter().find(|w| t.windows.contains(&w.hwnd))).map(|w| w.exe.clone()).unwrap_or_default();
        let (link, name) = (self.link.clone(), self.st.app_name(&id));
        util::thread("open", move || {
            if !apps::open_files(&id, &exe, &files) {
                link.send(jobs::Msg::NotOpened(name));
            }
        });
    }
    fn leads_to_file(id: &str) -> bool {
        use smooth_core::tasks::{document, program};
        document(id) || id == smooth_core::folders::BIN_ID || id.contains(":\\") && id.to_lowercase().ends_with(".lnk") && apps::link_target(id).is_some_and(|t| !program(&t))
    }
    fn files_apart(&mut self, on: bool) {
        let mut files = self.st.cfg.bar.files.clone();
        if on && files.is_empty() {
            files = self.st.pins().iter().filter(|p| Self::leads_to_file(p)).cloned().collect();
        }
        let pins = self.st.pins().to_vec();
        self.set(|c| {
            c.bar.order.retain(|i| *i != Island::Files);
            if on {
                let at = c.bar.order.iter().position(|i| *i == Island::Apps).map_or(c.bar.order.len(), |i| i + 1);
                c.bar.order.insert(at, Island::Files);
                (c.bar.pins, c.bar.files) = (Some(pins), files);
            }
        });
    }
    fn mine(&self) -> crate::backup::Mine {
        crate::backup::Mine { cfg: self.st.cfg.clone(), todos: self.st.todos.clone(), own: self.st.own.clone() }
    }
    /// The words of a picture, for pasting them somewhere.
    pub fn read_text(&mut self, r: Result<String, String>) {
        match r {
            Ok(t) if t.is_empty() => self.say(tr("No text in this picture"), ""),
            Ok(t) => {
                self.copy(&t);
                self.keep(StashKind::Text(t.clone()));
                self.say(tr("Text copied"), &t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect::<String>());
            }
            Err(e) => self.say(tr("The text could not be read"), &e),
        }
    }
    pub fn backed_up(&mut self, e: crate::backup::Event) {
        use crate::backup::Event;
        match e {
            Event::Saved(p) => self.say(tr("Everything is in the backup"), &p),
            Event::Failed(why) => self.say(tr("The backup"), why),
            Event::Read(m, missing) => {
                // A field that is being written in would put the old text back.
                self.close(true);
                let crate::backup::Mine { cfg, todos, own } = *m;
                (self.st.todos, self.st.own) = (todos, own);
                (self.unsaved.todos, self.unsaved.own) = (true, true);
                self.set(|c| *c = cfg);
                // The folders may have other pictures now.
                self.st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
                self.st.undo_import = crate::backup::undo_path().exists();
                self.save();
                self.after(Tick::Restyle, 0);
                self.later(Tick::Pins, 300);
                self.dirty = topic::ALL;
                let rest = match missing {
                    0 => String::new(),
                    n => format!(
                        "{} {}",
                        tr("Not on this computer:"),
                        smooth_core::i18n::plural(n as u64, "button of the bar", "buttons of the bar", ["przycisk paska", "przyciski paska", "przycisków paska"])
                    ),
                };
                self.say(tr("Everything is as in the backup"), &rest);
            }
        }
    }
    /// Where a button is on the bar of a screen.
    pub fn button_place(&self, monitor: isize, key: &str) -> Option<Rect> {
        let screen = self.screens.iter().find(|s| s.m.id == monitor)?;
        [Island::Apps, Island::Files].into_iter().find_map(|i| {
            let bar = screen.surface(Slot::Bar(i))?;
            let spot = bar.page.out.spots.iter().find(|s| s.drag.as_deref() == Some(key))?;
            Some(spot.r.offset(bar.rect.x, bar.rect.y))
        })
    }
    /// More for the panel of a folder; they stay where they are.
    pub fn add_links(&mut self, pin: &str, files: Vec<String>) {
        let new: Vec<String> = files.into_iter().filter(|f| f.contains(":\\")).map(|f| crate::shortcuts::keep(&f).unwrap_or(f)).collect();
        self.set(|c| c.bar.links.entry(pin.into()).or_default().extend(new));
    }
    /// Files and folders dropped on one of these islands stay there.
    pub fn pin_files(&mut self, files: Vec<String>, to: Island) {
        let mut pins = self.st.pins().to_vec();
        let mut apart = self.st.cfg.bar.files.clone();
        let mut refused = false;
        for f in files {
            // Only what has a drive can be started by its path.
            if f.get(1..3) != Some(":\\") {
                refused = true;
                continue;
            }
            let link = f.to_lowercase().ends_with(".lnk");
            let real = (!link).then(|| f.clone()).or_else(|| apps::link_target(&f)).unwrap_or_default();
            // A program that is among the apps already goes by its name there.
            let app = self.st.apps.iter().find(|a| real.to_lowercase().ends_with(".exe") && a.target.eq_ignore_ascii_case(&real)).map(|a| a.id.clone());
            // The desktop it comes from may be tidied up.
            let id = app.or_else(|| crate::shortcuts::keep(&f)).unwrap_or(f);
            apart.retain(|a| *a != id);
            // Without the island this is for the day it appears.
            if to == Island::Files || !self.st.files_apart() && Self::leads_to_file(&id) {
                apart.push(id.clone());
            }
            if !pins.contains(&id) {
                pins.push(id);
            }
        }
        if refused {
            self.say(tr("This cannot be pinned"), tr("Only files on a drive with a letter"));
        }
        self.set(|c| {
            c.bar.hidden_apps.retain(|h| !pins.contains(h));
            (c.bar.pins, c.bar.files) = (Some(pins), apart)
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    fn dismiss(&mut self, id: u32) {
        if id != 0 {
            let _ = self.to.notes.send(notify::Cmd::Remove(id));
            self.st.notes.retain(|n| n.id != id);
        }
        if self.st.toast.as_ref().is_some_and(|t| t.note.id == id) {
            self.st.toast = None;
        }
        if self.st.high.note.as_ref().is_some_and(|t| t.note.id == id) {
            self.st.high.note = None;
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let x = screen.m.x + (at.x * screen.scale).round() as i32;
            let y = screen.m.y + (at.y * screen.scale).round() as i32;
            // Some programs open their menu with the left button too.
            if c == tray::Click::Right || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            tray::click(&t, c, x, y);
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    /// Done, or not after all.
    pub fn check_off(&mut self, i: usize) {
        if let Some(t) = self.st.todos.get_mut(i) {
            t.done ^= true;
        }
        self.todos_changed();
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let mut text = self.st.draft(f).trim().to_string();
        let mut level = 0;
        if f == Field::Todo {
            (text, level) = smooth_core::store::level_of(&text);
        }
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Space => {
                clear(self);
                self.keep_space(text);
            }
            Field::Search | Field::Filter | Field::Clips | Field::Note => {}
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                let Some(e) = quickadd::parse(&text, today) else { return };
                // On another day's page a day has to be named only to mean a different one.
                let day = if f == Field::Agenda && e.day == today { self.st.day } else { e.day };
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day, level });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(s, false);
                }
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                let url = text.replacen("webcal://", "https://", 1);
                if url.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if url.starts_with("https://") {
                    // Leaving the field is what saves it.
                    self.set_field(None);
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Rename => self.close(true),
            Field::Find => {}
            Field::Name | Field::Hello(_) | Field::Font | Field::DeskFont | Field::Github | Field::Shots | Field::Group(_) => self.set_field(None),
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::Hello(n) => self.set(|c| c.general.hello.words[n as usize] = t),
            Field::Font => self.set(|c| c.look.font = t),
            Field::DeskFont => self.set(|c| c.desk.font = t),
            Field::Rename => {
                let Some(id) = self.st.renaming.clone() else { return };
                let own = !t.is_empty() && t != self.st.given_name(&id);
                self.set(|c| match own {
                    true => drop(c.bar.names.insert(id, t)),
                    false => drop(c.bar.names.remove(&id)),
                })
            }
            Field::Group(id) => self.set(|c| c.bar.groups.iter_mut().filter(|g| g.id == id).for_each(|g| g.name = t.clone())),
            Field::Shots => self.set(|c| c.shots.prefix = t),
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            // Pasted and left without Enter counts too. An address that was only begun has no path yet.
            Field::Calendar => {
                let url = t.replacen("webcal://", "https://", 1);
                if url.strip_prefix("https://").is_some_and(|u| u.contains('/')) {
                    self.st.drafts.insert(f, Default::default());
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                }
            }
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(smooth_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}

/// Whether it was a folder, the file window itself or the Recycle Bin, and has been opened.
fn places(id: &str, own: bool) -> bool {
    use smooth_core::folders::{APP_ID, BIN_ID};
    match id {
        APP_ID => crate::explorer::open(None),
        // Only Explorer can show where things in it came from.
        BIN_ID => util::run("explorer.exe", "shell:RecycleBinFolder", false),
        _ if !own || !id.contains(":\\") => false,
        _ => {
            let to = if id.to_lowercase().ends_with(".lnk") { apps::link_target(id).unwrap_or_default() } else { id.to_string() };
            std::path::Path::new(&to).is_dir() && crate::explorer::open(Some(&to))
        }
    }
}
