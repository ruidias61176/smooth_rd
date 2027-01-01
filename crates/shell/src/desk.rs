//! The clock on the desktop, with the next events and what is to do. A window behind all the others.
use crate::app::App;
use crate::state::*;
use crate::views::bar::{degrees, sky_glyph};
use crate::views::home::level_colour;
use crate::views::widgets::sky_name;
use crate::win::{push, Ev};
use smooth_compose::painter::Shared;
use smooth_compose::{Align, Gfx, Layer, Painter, TextStyle};
use smooth_core::color::{rgb, Color};
use smooth_core::config::{self, Ground, Ink};
use smooth_core::date::{minutes, Date};
use smooth_core::i18n::{capital, long_date, tr, weekday};
use smooth_core::{rect, Rect};
use smooth_platform::util::{hwnd, id, Monitor};
use smooth_platform::wins;
use std::cell::Cell;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    Click(i32, i32),
    Menu,
    /// It was put somewhere else: left and top.
    Moved(i32, i32),
}

/// What a click on a line does.
#[derive(Clone, Debug, PartialEq)]
enum Do {
    Home(Date),
    Weather,
    Link(String),
    Tick(usize),
    /// All that is to do.
    List,
    Add,
    Note,
}
#[derive(Clone, Debug, PartialEq)]
enum Look {
    Big,
    Head,
    Year,
    /// The time before an event, or empty.
    Event(String),
    /// Whether it is done, and its priority.
    Todo(bool, u8),
    /// What the lines below are. With a plus, something can be added there.
    Section(bool),
    /// The sky as a picture, and how warm it is.
    Sky(&'static str, String),
    Quiet,
    Plain,
}
#[derive(Clone, Debug, PartialEq)]
struct Line {
    text: String,
    look: Look,
    gap: f32,
    act: Do,
}

const EVENTS: usize = 4;
const TODOS: usize = 6;
const NOTE: usize = 5;
const PAD: f32 = 16.0;
const SMALL: f32 = 14.0;

fn lines(st: &State) -> Vec<Line> {
    let d = &st.cfg.desk;
    let today = st.today();
    let mut v = vec![];
    let mut add = |text: String, look, gap, act| v.push(Line { text, look, gap, act });
    if d.clock {
        add(st.clock(minutes(st.now)), Look::Big, 0.0, Do::Home(today));
    }
    if d.date {
        add(capital(weekday(today.weekday())), Look::Head, 0.0, Do::Home(today));
        let long = long_date(today);
        add(long.split_once(", ").map_or(long.clone(), |x| x.1.to_string()), Look::Head, 0.0, Do::Home(today));
    }
    if d.year {
        add(today.y.to_string(), Look::Year, 0.0, Do::Home(today));
    }
    if let Some(w) = st.weather.as_ref().filter(|_| d.weather) {
        let mut text = sky_name(w.sky).to_string();
        if let Some((_, low, high, _)) = w.days.iter().find(|x| x.0 == today) {
            text += &format!(" · {}", tr("high {} · low {}").replacen("{}", &degrees(st, *high), 1).replacen("{}", &degrees(st, *low), 1));
        }
        add(text, Look::Sky(sky_glyph(w.sky, w.day), degrees(st, w.temp)), 6.0, Do::Weather);
    }
    if d.agenda {
        let mut n = 0;
        for day in [today, today.add(1)] {
            for e in st.agenda(day).into_iter().filter(|e| e.end.max(e.start + 1) > st.now) {
                // What goes on for days is told once.
                if n == EVENTS || day != today && e.start < day.at(0) {
                    continue;
                }
                let whole = e.end - e.start >= smooth_core::date::DAY;
                let mut at = if whole { String::new() } else { st.clock(minutes(e.start)) };
                if day != today {
                    at = format!("{} {at}", tr("tomorrow")).trim().to_string();
                } else if whole {
                    at = tr("today").into();
                }
                let act = if e.link.is_empty() { Do::Home(day) } else { Do::Link(e.link.clone()) };
                if n == 0 {
                    add(tr("Agenda").to_uppercase(), Look::Section(false), 16.0, Do::Home(today));
                }
                add(e.title.clone(), Look::Event(at), 0.0, act);
                n += 1;
            }
        }
    }
    if d.todo {
        let open: Vec<usize> = smooth_core::store::todo_order(&st.todos, st.cfg.home.todo_by).into_iter().filter(|i| !st.todos[*i].done || st.todos[*i].day == today).collect();
        add(tr("To do").to_uppercase(), Look::Section(true), 16.0, Do::Add);
        for i in open.iter().take(TODOS) {
            let t = &st.todos[*i];
            add(t.text.clone(), Look::Todo(t.done, t.level), 0.0, Do::Tick(*i));
        }
        let more = open.len().saturating_sub(TODOS);
        if more > 0 {
            add(tr("{} more").replace("{}", &more.to_string()), Look::Quiet, 0.0, Do::List);
        }
    }
    if d.note {
        add(tr("Note").to_uppercase(), Look::Section(true), 16.0, Do::Note);
        // As it is written, as far as there is room.
        let text = st.draft(Field::Note);
        for l in text.lines().filter(|l| !l.trim().is_empty()).take(NOTE) {
            let mut s: String = l.trim().chars().take(44).collect();
            if l.trim().chars().count() > 44 {
                s = s.trim_end().to_string() + "…";
            }
            add(s, Look::Plain, 0.0, Do::Note);
        }
    }
    v
}
fn height(l: &Look) -> f32 {
    match l {
        Look::Big => 76.0,
        Look::Head => 28.0,
        Look::Year => 26.0,
        Look::Section(_) => 30.0,
        Look::Sky(..) => 28.0,
        _ => 25.0,
    }
}
/// How big it gets, in units of the interface.
fn size(st: &State, sh: &Shared, v: &[Line]) -> (f32, f32) {
    let (k, font) = (st.cfg.desk.size.factor(), &st.cfg.desk.font);
    let small = |t: &str| sh.measure(t, SMALL, 500, None).0;
    let w = v.iter().map(|l| match &l.look {
        Look::Big => sh.width_in(font, &l.text, 72.0, 600),
        Look::Head | Look::Year => sh.width_in(font, &l.text, 21.0, 500),
        Look::Event(at) => small(at) + 10.0 + small(&l.text),
        Look::Todo(..) => 24.0 + small(&l.text),
        Look::Quiet | Look::Plain => small(&l.text),
        Look::Section(plus) => small(&l.text) + if *plus { 26.0 } else { 0.0 },
        Look::Sky(sky, warm) => sh.measure(sky, 17.0, 400, None).0 + sh.measure(warm, 17.0, 600, None).0 + 16.0 + small(&l.text),
    });
    let w = w.fold(120.0, f32::max).min(420.0) + 2.0 * PAD + 4.0;
    let h = v.iter().map(|l| l.gap + height(&l.look)).sum::<f32>() + 2.0 * PAD;
    ((w * k).ceil(), (h * k).ceil())
}

fn draw(p: &mut Painter, st: &State, v: &[Line]) -> Vec<(Rect, Do)> {
    let d = &st.cfg.desk;
    let (k, c) = (d.size.factor(), st.pal);
    let ink = match d.ink {
        Ink::White => Color::WHITE,
        Ink::Accent => c.accent,
        Ink::Black => rgb(0x101014),
    };
    let dark = d.ink == Ink::Black;
    let area = p.area();
    // Barely there, but enough for Windows to send the clicks between the letters here too.
    let ground = match d.ground {
        Ground::Clear => Color::BLACK.alpha(0.01),
        Ground::Shade => if dark { Color::WHITE } else { Color::BLACK }.alpha(0.38),
        Ground::Card => if dark { rgb(0xf2f4f3) } else { c.solid }.alpha(0.92),
    };
    p.fill(area, 20.0, ground);
    let (align, a) = (
        match d.align {
            config::Align::Left => Align::Left,
            config::Align::Center => Align::Center,
            config::Align::Right => Align::Right,
        },
        area.inset(PAD * k, PAD * k),
    );
    let write = |p: &Painter, font: &str, s: &str, r: Rect, size: f32, weight: u16, col: Color, align: Align| {
        let t = TextStyle { size: size * k, weight, align, color: col, wrap: false };
        if d.ground == Ground::Clear {
            // Something light may be behind it.
            let under = if dark { Color::WHITE } else { Color::BLACK };
            for (x, y, o) in [(0.0, 1.0, 0.5), (0.0, 2.0, 0.25), (1.0, 1.0, 0.25), (-1.0, 1.0, 0.25)] {
                p.text_in(font, s, r.offset(x, y), TextStyle { color: under.alpha(o * col.a), ..t });
            }
        }
        p.text_in(font, s, r, t);
    };
    let mut out = vec![];
    let mut y = a.y;
    for l in v {
        y += l.gap * k;
        let r = rect(a.x, y, a.w, height(&l.look) * k);
        y += r.h;
        out.push((r, l.act.clone()));
        let wide = |p: &Painter, s: &str| p.measure(s, SMALL * k, 500);
        // The first part of a line, so that both together stand at the side they belong to.
        let start = |w: f32| match align {
            Align::Left => r.x,
            Align::Center => (r.cx() - w / 2.0).max(r.x),
            Align::Right => (r.right() - w).max(r.x),
        };
        match &l.look {
            Look::Big => write(p, &d.font, &l.text, r, 72.0, 600, ink, align),
            Look::Head => write(p, &d.font, &l.text, r, 21.0, 500, ink, align),
            Look::Year => write(p, &d.font, &l.text, r, 21.0, 500, ink.alpha(0.6), align),
            Look::Quiet => write(p, "", &l.text, r, SMALL, 400, ink.alpha(0.6), align),
            Look::Plain => write(p, "", &l.text, r, SMALL, 500, ink, align),
            Look::Section(false) => write(p, "", &l.text, r, 13.0, 700, ink.alpha(0.8), align),
            Look::Sky(sky, warm) => {
                let (a, b) = (p.measure(sky, 17.0 * k, 400) + 7.0 * k, p.measure(warm, 17.0 * k, 600) + 9.0 * k);
                let x = start(a + b + wide(p, &l.text) + 2.0);
                p.text(sky, rect(x, r.y, a, r.h), TextStyle { size: 17.0 * k, weight: 400, align: Align::Left, color: ink, wrap: false });
                write(p, "", warm, rect(x + a, r.y, b, r.h), 17.0, 600, ink, Align::Left);
                write(p, "", &l.text, rect(x + a + b, r.y, r.right() - x - a - b, r.h), SMALL, 500, ink.alpha(0.85), Align::Left);
            }
            Look::Section(true) => {
                let first = p.measure(&l.text, 13.0 * k, 700) + 8.0 * k;
                let x = start(first + 18.0 * k);
                write(p, "", &l.text, rect(x, r.y, first, r.h), 13.0, 700, ink.alpha(0.8), Align::Left);
                let b = rect(x + first, r.cy() - 9.0 * k, 18.0 * k, 18.0 * k);
                p.fill(b, 6.0 * k, c.accent);
                for (w, h) in [(9.0, 1.8), (1.8, 9.0)] {
                    p.fill(b.center(w * k, h * k), 0.9 * k, c.on_accent);
                }
            }
            Look::Event(at) => {
                let first = wide(p, at) + 10.0 * k;
                let x = start(first + wide(p, &l.text) + 2.0);
                let col = if d.ink == Ink::White { c.accent } else { ink.alpha(0.7) };
                write(p, "", at, rect(x, r.y, first, r.h), SMALL, 600, col, Align::Left);
                write(p, "", &l.text, rect(x + first, r.y, r.right() - x - first, r.h), SMALL, 500, ink, Align::Left);
            }
            Look::Todo(done, level) => {
                let first = 24.0 * k;
                let x = start(first + wide(p, &l.text) + 2.0);
                let b = rect(x, r.cy() - 7.5 * k, 15.0 * k, 15.0 * k);
                let col = if *level > 0 { level_colour(&c, *level) } else { ink.alpha(0.8) };
                if *done {
                    p.fill(b, 4.0 * k, ink.alpha(0.55));
                } else {
                    p.fill(b, 4.0 * k, col.alpha(if *level > 0 { 0.35 } else { 0.08 }));
                    p.stroke(b, 4.0 * k, 1.6 * k, col);
                }
                write(p, "", &l.text, rect(x + first, r.y, r.right() - x - first, r.h), SMALL, 500, ink.alpha(if *done { 0.5 } else { 1.0 }), Align::Left);
            }
        }
    }
    out
}

pub struct Desk {
    h: isize,
    layer: Layer,
    _target: DesktopWindowTarget,
    scale: f32,
    /// What it was painted from.
    shown: Option<(Vec<Line>, config::Desk, smooth_core::color::Palette, Monitor)>,
    spots: Vec<(Rect, Do)>,
}

thread_local! {
    /// The window right after which it stands, or one of Windows' own words for a place.
    static AFTER: Cell<isize> = const { Cell::new(LAST) };
    /// Where the pointer took hold of it, and whether it has moved since.
    static HELD: Cell<Option<(i32, i32, bool)>> = const { Cell::new(None) };
}
/// `HWND_BOTTOM` and `HWND_TOP`.
const LAST: isize = 1;
const FIRST: isize = 0;
const CLASS: PCWSTR = w!("SmoothDesk");

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        match m {
            // Whoever wants it in front gets it behind everything.
            WM_WINDOWPOSCHANGING => {
                let p = &mut *(l.0 as *mut WINDOWPOS);
                p.hwndInsertAfter = hwnd(AFTER.get());
                p.flags &= !SWP_NOZORDER;
            }
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONDOWN => {
                HELD.set(Some((x, y, false)));
                SetCapture(h);
            }
            WM_MOUSEMOVE => {
                if let Some((fx, fy, moved)) = HELD.get() {
                    if moved || (x - fx).abs().max((y - fy).abs()) > 5 {
                        HELD.set(Some((fx, fy, true)));
                        let mut r = RECT::default();
                        let _ = GetWindowRect(h, &mut r);
                        let _ = SetWindowPos(h, None, r.left + x - fx, r.top + y - fy, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
                    }
                }
            }
            WM_LBUTTONUP => {
                let was = HELD.take();
                let _ = ReleaseCapture();
                match was {
                    Some((_, _, true)) => {
                        let mut r = RECT::default();
                        let _ = GetWindowRect(h, &mut r);
                        push(Ev::Desk(Touch::Moved(r.left, r.top)));
                    }
                    Some(_) => push(Ev::Desk(Touch::Click(x, y))),
                    None => {}
                }
            }
            WM_CAPTURECHANGED => HELD.set(None),
            WM_RBUTTONUP => push(Ev::Desk(Touch::Menu)),
            WM_CLOSE => {}
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

impl Desk {
    fn new(gfx: &Rc<Gfx>) -> Result<Desk> {
        unsafe {
            let hi = GetModuleHandleW(None)?;
            let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            // The second time it is there already.
            RegisterClassW(&wc);
            AFTER.set(LAST);
            let h = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS,
                &HSTRING::from(tr("On the desktop")),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                Some(hi.into()),
                None,
            )?;
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
            let make = || -> Result<(DesktopWindowTarget, Layer)> {
                let t = gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, false)?;
                let layer = gfx.layer()?;
                t.SetRoot(&layer.visual)?;
                Ok((t, layer))
            };
            match make() {
                Ok((_target, layer)) => Ok(Desk { h: id(h), layer, _target, scale: 1.0, shown: None, spots: vec![] }),
                Err(e) => {
                    let _ = DestroyWindow(h);
                    Err(e)
                }
            }
        }
    }
    /// With "show desktop" the desktop comes before all windows, and this has to stay right above it. The same is true when
    /// it is only clicked, and then it is behind them all.
    pub fn beside(&self, front: isize) {
        let before = || unsafe { GetWindow(hwnd(front), GW_HWNDPREV) }.map_or(FIRST, id);
        let after = if wins::desktop(front) { before() } else { LAST };
        // It is right there.
        if after == self.h {
            return;
        }
        AFTER.set(after);
        unsafe {
            let _ = SetWindowPos(hwnd(self.h), None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
    fn update(&mut self, st: &State, sh: &Shared, m: &Monitor) -> Result<()> {
        let now = (lines(st), st.cfg.desk.clone(), st.pal, m.clone());
        if self.shown.as_ref() == Some(&now) && !self.layer.stale() {
            return Ok(());
        }
        let d = &st.cfg.desk;
        self.scale = m.scale;
        let (w, h) = size(st, sh, &now.0);
        let px = ((w * m.scale).ceil() as i32, (h * m.scale).ceil() as i32);
        let at = |from: i32, room: i32, k: f32| from + (room.max(0) as f32 * k).round() as i32;
        let mut spots = vec![];
        self.layer.paint(w, h, m.scale, |p| spots = draw(p, st, &now.0))?;
        self.spots = spots;
        unsafe {
            if HELD.get().is_none() {
                let _ = SetWindowPos(hwnd(self.h), None, at(m.x, m.w - px.0, d.x), at(m.y, m.h - px.1, d.y), px.0, px.1, SWP_NOACTIVATE);
            }
            let _ = ShowWindow(hwnd(self.h), SW_SHOWNOACTIVATE);
        }
        self.shown = Some(now);
        Ok(())
    }
}
impl Drop for Desk {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(hwnd(self.h));
        }
    }
}

/// The screen a point of the desktop is on, or else the one closest to it.
fn nearest(all: &[Monitor], (x, y): (i32, i32)) -> Option<&Monitor> {
    let off = |at: i32, from: i32, size: i32| (from - at).max(at - (from + size - 1)).max(0) as i64;
    all.iter().min_by_key(|m| off(x, m.x, m.w).pow(2) + off(y, m.y, m.h).pow(2))
}

impl App {
    /// Where it was put, or the main screen while that one is not there.
    fn desk_screen(&self) -> Option<Monitor> {
        let (all, name) = (smooth_platform::util::monitors(), &self.st.cfg.desk.screen);
        all.iter().find(|m| m.name == *name).cloned().or_else(|| self.screens.first().map(|s| s.m.clone()))
    }
    /// Bring it in line with the state; nothing is painted when nothing on it is different.
    pub fn show_desk(&mut self) {
        if !self.st.cfg.desk.on || self.run.hands_off {
            self.desk = None;
            return;
        }
        let Some(m) = self.desk_screen() else { return };
        if self.desk.is_none() {
            self.desk = Desk::new(&self.gfx).ok();
        }
        if let Some(d) = &mut self.desk {
            if d.update(&self.st, &self.gfx.shared, &m).is_err() {
                d.shown = None;
            }
        }
    }
    pub fn desk_touched(&mut self, t: Touch) {
        let Some(d) = &self.desk else { return };
        match t {
            Touch::Menu => self.open(What::Settings(Page::Desk), None, None),
            Touch::Moved(x, y) => {
                let mut r = RECT::default();
                unsafe {
                    let _ = GetWindowRect(hwnd(d.h), &mut r);
                }
                // Whichever screen has the middle of it, or is next to it.
                let all = smooth_platform::util::monitors();
                let Some(m) = nearest(&all, ((r.left + r.right) / 2, (r.top + r.bottom) / 2)) else { return };
                let part = |at: i32, room: i32| (at as f32 / room.max(1) as f32).clamp(0.0, 1.0);
                let to = (part(x - m.x, m.w - (r.right - r.left)), part(y - m.y, m.h - (r.bottom - r.top)));
                let name = m.name.clone();
                self.set(|c| {
                    (c.desk.x, c.desk.y) = to;
                    c.desk.screen = name;
                });
                self.show_desk();
            }
            Touch::Click(x, y) => {
                let (x, y) = (x as f32 / d.scale, y as f32 / d.scale);
                let Some(act) = d.spots.iter().find(|s| s.0.contains(x, y)).map(|s| s.1.clone()) else { return };
                match act {
                    Do::Home(day) => {
                        self.st.day = day;
                        self.open(What::Home, None, None);
                    }
                    Do::Note => self.open(What::Note, None, None),
                    Do::Weather => self.open(What::Weather, None, None),
                    Do::Link(u) => {
                        smooth_platform::util::thread("open", move || {
                            smooth_platform::util::open(&u);
                        });
                    }
                    Do::Tick(i) => self.check_off(i),
                    Do::List => {
                        self.st.tab = Tab::Todo;
                        self.open(What::Home, None, None);
                    }
                    Do::Add => {
                        self.st.tab = Tab::Todo;
                        self.open(What::Home, None, None);
                        self.set_field(Some(Field::Todo));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::store::Todo;
    #[test]
    fn it_goes_to_the_screen_it_is_dropped_on() {
        let m = |name: &str, x, y| Monitor { id: 1, name: name.into(), x, y, w: 1920, h: 1080, scale: 1.0, primary: x == 0 };
        let all = [m("one", 0, 0), m("two", 1920, 0), m("left", -1920, 200)];
        let at = |p| nearest(&all, p).unwrap().name.clone();
        assert_eq!((at((10, 10)), at((1919, 500)), at((1920, 500)), at((-1, 900))), ("one".into(), "one".into(), "two".into(), "left".into()));
        assert_eq!(at((-500, 50)), "left", "above it, where no screen is");
        assert_eq!(nearest(&[], (0, 0)), None);
    }

    /// `SMOOTH_DRAW=folder` keeps the pictures.
    #[test]
    fn what_is_on_the_desktop() {
        let mut st = crate::render::demo(true, None, Some(rgb(0x7fd6a6)));
        let today = st.today();
        let todo = |t: &str, level, done| Todo { text: t.into(), done, day: today, level };
        st.todos = vec![todo("Water the plants", 0, false), todo("Send the invoice", 3, false), todo("Done", 0, true)];
        st.drafts.insert(Field::Note, smooth_core::edit::TextBox::new("Ring the plumber\n\nCode of the door is new"));
        let v = lines(&st);
        assert_eq!(v.iter().filter(|l| l.look == Look::Plain).count(), 2);
        let todos: Vec<&str> = v.iter().filter(|l| matches!(l.look, Look::Todo(..))).map(|l| l.text.as_str()).collect();
        let head = v.iter().position(|l| l.look == Look::Section(true)).unwrap();
        assert!(matches!(v[head + 1].look, Look::Todo(..)) && v[head].act == Do::Add, "adding comes first");
        assert_eq!(todos, ["Send the invoice", "Water the plants", "Done"]);
        assert!(v.iter().filter(|l| matches!(l.look, Look::Event(_))).count() <= EVENTS);
        let first = v.iter().position(|l| matches!(l.look, Look::Event(_))).unwrap();
        assert_eq!(v[first - 1].look, Look::Section(false), "it says what they are");
        assert!(v.iter().any(|l| matches!(&l.look, Look::Sky(_, t) if t.ends_with('°')) && l.act == Do::Weather));
        let clock = &v[0].text;
        assert_eq!(clock.matches(':').count(), 1, "no seconds: {clock}");
        let mut none = st.cfg.clone();
        (none.desk.clock, none.desk.date, none.desk.year) = (false, false, false);
        (none.desk.weather, none.desk.agenda, none.desk.todo, none.desk.note) = (false, false, false, false);
        let was = std::mem::replace(&mut st.cfg, none);
        assert!(lines(&st).is_empty());
        st.cfg = was;

        let Ok(studio) = smooth_compose::Studio::new() else { return };
        for (name, ground) in [("clear", Ground::Clear), ("card", Ground::Card)] {
            st.cfg.desk.ground = ground;
            let (w, h) = size(&st, &studio.shared, &v);
            let px = studio.offscreen(w as u32, h as u32, 1.0, |p| assert_eq!(draw(p, &st, &v).len(), v.len())).unwrap();
            if let Ok(d) = std::env::var("SMOOTH_DRAW") {
                unsafe {
                    let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
                }
                let p = smooth_platform::image::Pixels { w: w as u32, h: h as u32, bgra: px };
                smooth_platform::image::save_png(&std::path::Path::new(&d).join(format!("desk-{name}.png")), &p).unwrap();
            }
        }
    }
}
