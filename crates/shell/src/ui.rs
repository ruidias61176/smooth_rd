//! The controls. A view is a function that draws itself and says what can be clicked;
//! anything that has to move is declared here and carried out by the compositor.
use crate::state::*;
use smooth_compose::{Align, Bitmap, Painter, TextStyle};
use smooth_core::color::{Color, Palette};
use smooth_core::config::StartIcon;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub mod g {
    //! Glyphs of Segoe Fluent Icons.
    pub const SETTINGS: char = '\u{E713}';
    pub const SEARCH: char = '\u{E721}';
    pub const WIFI: [char; 5] = ['\u{EB5E}', '\u{E872}', '\u{E873}', '\u{E874}', '\u{E701}'];
    pub const ETHERNET: char = '\u{E839}';
    pub const OFFLINE: char = '\u{F384}';
    pub const BLUETOOTH: char = '\u{E702}';
    pub const VOLUME: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
    pub const MUTE: char = '\u{E74F}';
    pub const POWER: char = '\u{E7E8}';
    pub const LOCK: char = '\u{E72E}';
    pub const MOON: char = '\u{E708}';
    pub const RESTART: char = '\u{E777}';
    pub const SIGN_OUT: char = '\u{F3B1}';
    pub const PLAY: char = '\u{F5B0}';
    pub const PAUSE: char = '\u{F8AE}';
    pub const NEXT: char = '\u{F8AD}';
    pub const PREV: char = '\u{F8AC}';
    pub const BELL: char = '\u{EA8F}';
    pub const CALENDAR: char = '\u{E787}';
    pub const ADD: char = '\u{E710}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const DELETE: char = '\u{E74D}';
    pub const PIN: char = '\u{E718}';
    pub const UNPIN: char = '\u{E77A}';
    pub const CLOSE: char = '\u{E711}';
    pub const CHECK: char = '\u{E73E}';
    pub const RIGHT: char = '\u{E76C}';
    pub const LEFT: char = '\u{E76B}';
    pub const DOWN: char = '\u{E70D}';
    pub const UP: char = '\u{E70E}';
    pub const BACK: char = '\u{E72B}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const FILE: char = '\u{E8A5}';
    pub const GLOBE: char = '\u{E774}';
    pub const CALC: char = '\u{E8EF}';
    pub const COPY: char = '\u{E8C8}';
    pub const PASTE: char = '\u{E77F}';
    pub const CAMERA: char = '\u{E722}';
    pub const MIC: char = '\u{E720}';
    pub const SUN: char = '\u{E706}';
    pub const NIGHT: char = '\u{F08C}';
    pub const TIMER: char = '\u{E916}';
    pub const CLOCK: char = '\u{E823}';
    pub const CPU: char = '\u{E950}';
    pub const MEMORY: char = '\u{EEA0}';
    pub const DISK: char = '\u{EDA2}';
    pub const NETWORK: char = '\u{E968}';
    pub const HEADPHONES: char = '\u{E7F6}';
    pub const SPEAKER: char = '\u{E7F5}';
    pub const SPACES: char = '\u{ECA5}';
    pub const SYNC: char = '\u{E72C}';
    pub const MOUSE: char = '\u{E962}';
    pub const KEYBOARD: char = '\u{E765}';
    pub const PERSON: char = '\u{E77B}';
    pub const BRUSH: char = '\u{E771}';
    pub const APPS: char = '\u{E71D}';
    pub const INFO: char = '\u{E946}';
    pub const LINK: char = '\u{E71B}';
    pub const SHIELD: char = '\u{EA18}';
    pub const PICTURE: char = '\u{E8B9}';
    pub const TEXT: char = '\u{E8D2}';
    pub const MORE: char = '\u{E712}';
    pub const LEAF: char = '\u{EC0A}';
    pub const SPEED: char = '\u{EC4A}';
    pub const CODE: char = '\u{E943}';
    pub const HOME: char = '\u{E80F}';
    pub const WARNING: char = '\u{E7BA}';
    pub const HIDE: char = '\u{ED1A}';
    pub const WINDOW: char = '\u{E8A7}';
    pub const FOCUS: char = '\u{F272}';
    pub const FLAG: char = '\u{EB4B}';
    pub const FLAG_EMPTY: char = '\u{E7C1}';
    pub const SORT: char = '\u{E8CB}';
    pub const TODO: char = '\u{E9D5}';
    pub const STASH: char = '\u{F0E3}';
    pub const BOLT: char = '\u{E945}';
    pub const SCREEN: char = '\u{E7F4}';
    pub const PLACE: char = '\u{E707}';
    pub const CAST: char = '\u{EC15}';
    pub const PICKER: char = '\u{EF3C}';
    pub const ACCESS: char = '\u{E776}';
    pub const EDIT: char = '\u{E70F}';
    pub const KEY: char = '\u{E8D7}';
    pub const STOP: char = '\u{E71A}';
    pub const BATTERY: [char; 11] = ['\u{E850}', '\u{E851}', '\u{E852}', '\u{E853}', '\u{E854}', '\u{E855}', '\u{E856}', '\u{E857}', '\u{E858}', '\u{E859}', '\u{E83F}'];
    pub const CHARGING: [char; 11] = ['\u{E85A}', '\u{E85B}', '\u{E85C}', '\u{E85D}', '\u{E85E}', '\u{E85F}', '\u{E860}', '\u{E861}', '\u{E862}', '\u{E83E}', '\u{EA93}'];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Button,
    Toggle(bool),
    Radio(bool),
    Slider,
    Field,
}

#[derive(Clone)]
pub struct Spot {
    pub r: Rect,
    pub act: Act,
    /// Right click.
    pub alt: Act,
    /// For screen readers.
    pub label: String,
    /// What it shows at the moment, also for them; may change while the button is held.
    pub detail: String,
    pub role: Role,
    /// Corner radius of the hover highlight; `None`: no highlight.
    pub glow: Option<f32>,
    /// A slider's value.
    pub value: f32,
    /// Shown in a bubble while hovering.
    pub tip: Option<String>,
    /// Can be dragged along the bar.
    pub drag: Option<String>,
    /// Something of the stash that can be dragged into other programs.
    pub take: Option<u64>,
    /// The sprite that gives way when this is pressed.
    pub pic: Option<String>,
}

/// What an app wants to say on its icon.
#[derive(Clone)]
pub enum Badge {
    /// Painted by the program.
    Picture(Rc<Bitmap>),
    /// To be painted by us; empty for a plain dot.
    Number(String),
    /// How many windows it has.
    Windows(usize),
}
impl PartialEq for Badge {
    fn eq(&self, o: &Self) -> bool {
        match (self, o) {
            (Badge::Picture(a), Badge::Picture(b)) => Rc::ptr_eq(a, b),
            (Badge::Number(a), Badge::Number(b)) => a == b,
            (Badge::Windows(a), Badge::Windows(b)) => a == b,
            _ => false,
        }
    }
}
impl Badge {
    /// Where it goes on an icon: over the upper right corner and a little beyond, large enough to read a number, small
    /// enough to leave the icon recognisable.
    pub fn place(&self, icon: Rect) -> Rect {
        let n = (icon.w * 0.62).round();
        let (w, h) = match self {
            Badge::Number(t) if t.is_empty() => (n * 0.65, n * 0.65),
            Badge::Number(t) => (n * [1.0, 1.0, 1.25, 1.6][t.len().min(3)], n),
            Badge::Picture(_) => (n, n),
            Badge::Windows(_) => (n * 0.84, n * 0.84),
        };
        rect((icon.right() + icon.w * 0.2 - w).round(), (icon.y - icon.w * 0.16).round(), w.round(), h.round())
    }
    pub fn draw(&self, p: &Painter, r: Rect) {
        match self {
            Badge::Picture(b) => p.image_fit(b, r, 1.0),
            // Quieter than what asks for attention.
            Badge::Windows(n) => {
                p.fill(r, r.h * 0.34, COUNT);
                p.stroke(r, r.h * 0.34, 1.0, Color::WHITE.alpha(0.3));
                p.text(&if *n > 9 { "9+".into() } else { n.to_string() }, r, Ui::style(r.h * if *n > 9 { 0.56 } else { 0.72 }, 700, Color::WHITE, Align::Center));
            }
            Badge::Number(t) => {
                p.fill(r, r.h / 2.0, BADGE);
                p.text(t, r, Ui::style(r.h * 0.68, 700, Color::WHITE, Align::Center));
            }
        }
    }
}
const COUNT: Color = smooth_core::color::rgb(0x3a4150);
/// The red that programs use for theirs, dark enough for white letters.
const BADGE: Color = smooth_core::color::rgb(0xd92d3a);

/// A picture that keeps its identity between redraws, so it can glide to its new place.
#[derive(Clone)]
pub struct Sprite {
    pub key: String,
    pub r: Rect,
    pub draw: Drawn,
    pub badge: Option<Badge>,
    /// Grows when the pointer comes near.
    pub magnify: bool,
    /// It is on the island of files, which has a lens of its own.
    pub file: bool,
}
/// How thick a ring is.
pub const RING: f32 = 2.6;
/// How far its light reaches.
pub const SHINE: f32 = 6.0;
#[derive(Clone)]
pub enum Drawn {
    Icon(Rc<Bitmap>, f32),
    /// Name to take a letter from while there is no icon.
    Letter(String),
    /// What it stands for is not there any more.
    Missing,
    /// The file window of Smooth.
    Files,
    Dot(Color),
    /// How far something is, or that nobody knows. The part that is there moves by itself.
    Ring(Option<f32>, Color),
    /// The picture of Start, in the colour of the user.
    Mark(StartIcon),
    /// The first few apps of a group.
    Group(Vec<Drawn>),
}
impl PartialEq for Drawn {
    fn eq(&self, o: &Self) -> bool {
        match (self, o) {
            (Drawn::Icon(a, x), Drawn::Icon(b, y)) => Rc::ptr_eq(a, b) && x == y,
            (Drawn::Letter(a), Drawn::Letter(b)) => a == b,
            (Drawn::Dot(a), Drawn::Dot(b)) => a == b,
            (Drawn::Ring(a, x), Drawn::Ring(b, y)) => a == b && x == y,
            (Drawn::Mark(a), Drawn::Mark(b)) => a == b,
            (Drawn::Missing, Drawn::Missing) | (Drawn::Files, Drawn::Files) => true,
            (Drawn::Group(a), Drawn::Group(b)) => a == b,
            _ => false,
        }
    }
}

/// Everything a view declares besides what it paints.
#[derive(Default, Clone)]
pub struct Out {
    pub spots: Vec<Spot>,
    /// Where the scrolled part goes and how tall it is.
    pub body: Option<(Rect, f32)>,
    pub caret: Option<Rect>,
    /// The selection frame; it glides between places.
    pub ring: Option<(Rect, f32)>,
    pub sprites: Vec<Sprite>,
    pub wave: Option<(Rect, Color)>,
    pub thumbs: Vec<(isize, Rect)>,
    /// Text too long for its place: it scrolls by.
    pub marquee: Option<(Rect, String, TextStyle)>,
    /// Text fields: where the text starts, how wide it is, its size.
    pub edits: Vec<(Field, Rect, f32)>,
}

pub struct Ui<'a, 'p> {
    pub p: &'a mut Painter<'p>,
    pub st: &'a State,
    pub c: Palette,
    pub out: Out,
    pub ctx: Ctx,
}

/// What depends on the screen the view is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ctx {
    /// How many app buttons fit in the bar.
    pub apps: usize,
    /// And how many of files.
    pub files: usize,
    /// And how many of the open ones within groups.
    pub inside: usize,
    pub monitor: isize,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Normal,
    Quiet,
}

impl<'a, 'p> Ui<'a, 'p> {
    pub fn new(p: &'a mut Painter<'p>, st: &'a State, ctx: Ctx) -> Self {
        Ui { p, st, c: st.pal, out: Out::default(), ctx }
    }
    pub fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
        TextStyle { size, weight, align, color, wrap: false }
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Left));
    }
    pub fn center(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Center));
    }
    pub fn right(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Right));
    }
    /// Wrapped text. Returns its height.
    pub fn para(&self, s: &str, r: Rect, size: f32, color: Color) -> f32 {
        let h = self.p.shared().measure(s, size, 400, Some(r.w)).1;
        self.p.text(s, rect(r.x, r.y, r.w, h.min(r.h) + 1.0), TextStyle { size, weight: 400, align: Align::Left, color, wrap: true });
        h
    }
    pub fn card(&self, r: Rect) {
        self.p.fill(r, 16.0, self.c.card);
    }
    /// Make an area clickable.
    pub fn spot(&mut self, r: Rect, label: &str, glow: f32, act: Act) -> &mut Spot {
        self.out.spots.push(Spot {
            r,
            act,
            alt: Act::None,
            label: label.into(),
            detail: String::new(),
            role: Role::Button,
            glow: Some(glow),
            value: 0.0,
            tip: None,
            drag: None,
            take: None,
            pic: None,
        });
        self.out.spots.last_mut().unwrap()
    }
    pub fn icon_button(&mut self, r: Rect, glyph: char, label: &str, act: Act) -> &mut Spot {
        self.p.icon(glyph, r, 15.0, self.c.dim);
        self.spot(r, label, r.h / 2.0, act)
    }
    /// One for a corner.
    pub fn icon_small(&mut self, r: Rect, glyph: char, label: &str, act: Act) -> &mut Spot {
        self.p.icon(glyph, r, 8.0, self.c.dim);
        self.spot(r, label, r.h / 2.0, act)
    }
    pub fn button(&mut self, r: Rect, glyph: Option<char>, label: &str, kind: Kind, act: Act) -> &mut Spot {
        let (bg, fg) = match kind {
            Kind::Primary => (self.c.accent, self.c.on_accent),
            Kind::Normal => (self.c.track, self.c.text),
            Kind::Quiet => (Color::BLACK.alpha(0.0), self.c.dim),
        };
        let q = (r.h / 2.0).min(14.0);
        self.p.fill(r, q, bg);
        match glyph {
            Some(gl) if label.is_empty() => self.p.icon(gl, r, 14.0, fg),
            Some(gl) => {
                let w = self.p.measure(label, 13.0, 600) + 22.0;
                let mut row = r.center(w.min(r.w - 12.0), r.h);
                self.p.icon(gl, row.cut_left(16.0), 14.0, fg);
                row.cut_left(6.0);
                self.text(label, row, 13.0, 600, fg);
            }
            None => self.center(label, r.inset(8.0, 0.0), 13.0, 600, fg),
        }
        self.spot(r, label, q, act)
    }
    /// The whole row is interactive. Padding positions only the switch itself.
    pub fn toggle(&mut self, r: Rect, pad: f32, radius: f32, on: bool, label: &str, act: Act) {
        self.draw_toggle(r, pad, on);
        self.spot(r, label, radius, act).role = Role::Toggle(on);
    }
    fn draw_toggle(&self, r: Rect, pad: f32, on: bool) {
        let t = rect(r.right() - pad - 42.0, r.cy() - 12.0, 42.0, 24.0);
        self.p.fill(t, 12.0, if on { self.c.accent } else { self.c.track });
        let x = if on { t.right() - 12.0 } else { t.x + 12.0 };
        self.p.circle(x, t.cy(), 8.5, if on { self.c.on_accent } else { self.c.dim });
    }
    /// A thick slider with an icon inside.
    pub fn slider(&mut self, r: Rect, value: f32, glyph: Option<char>, label: &str, slide: Slide) {
        let v = value.clamp(0.0, 1.0);
        let q = r.h / 2.0;
        self.p.fill(r, q, self.c.track);
        let fill = rect(r.x, r.y, (r.h + (r.w - r.h) * v).max(r.h), r.h);
        self.p.fill(fill, q, self.c.accent);
        if let Some(gl) = glyph {
            self.p.icon(gl, rect(r.x, r.y, r.h, r.h), (r.h * 0.44).min(17.0), self.c.on_accent);
        }
        let s = self.spot(r, label, q, Act::Slide(slide));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
    pub fn segments(&mut self, r: Rect, items: &[(String, bool, Act)]) {
        self.p.fill(r, 12.0, self.c.well);
        let cells = r.inset(3.0, 3.0).columns(items.len(), 3.0);
        for ((label, on, act), cell) in items.iter().zip(cells) {
            if *on {
                self.p.fill(cell, 9.5, self.c.raised);
            }
            self.center(label, cell.inset(4.0, 0.0), 12.5, if *on { 600 } else { 400 }, if *on { self.c.text } else { self.c.dim });
            let s = self.spot(cell, label, 9.5, act.clone());
            s.role = Role::Radio(*on);
        }
    }
    pub fn field(&mut self, r: Rect, f: Field, placeholder: &str, glyph: Option<char>, size: f32) {
        let on = self.st.field == Some(f);
        self.p.fill(r, (r.h / 2.0).min(14.0), if on { self.c.raised } else { self.c.well });
        let mut a = r.inset(14.0, 0.0);
        if let Some(gl) = glyph {
            self.p.icon(gl, a.cut_left(18.0), 15.0, self.c.dim);
            a.cut_left(8.0);
        }
        let s = self.spot(r, placeholder, 14.0, Act::Field(f));
        s.role = Role::Field;
        s.glow = None;
        self.edit(a, f, placeholder, size);
    }
    /// The text of a field, its selection and caret.
    pub fn edit(&mut self, a: Rect, f: Field, placeholder: &str, size: f32) {
        let empty = Default::default();
        let t = self.st.drafts.get(&f).unwrap_or(&empty);
        let on = self.st.field == Some(f);
        let secret = f == Field::WifiPassword;
        let mask = |s: String| if secret { "•".repeat(s.chars().count()) } else { s };
        let shown = mask(t.text.clone());
        if shown.is_empty() {
            self.text(placeholder, a, size, 400, self.c.faint);
        }
        let x = |at: usize| self.p.measure(&mask(t.before(at)), size, 400);
        let caret = x(t.caret);
        let marked = t.selection();
        let marked = (marked.0 != marked.1).then(|| (x(marked.0), x(marked.1)));
        // Keep the caret in view.
        let shift = (caret - a.w + 4.0).max(0.0);
        self.out.edits.push((f, rect(a.x - shift, a.y, a.w + shift, a.h), size));
        self.p.clip(a.inset(-1.0, 0.0));
        if let Some((l, r)) = marked.filter(|_| on) {
            self.p.fill(rect(a.x + l - shift, a.cy() - size * 0.75, r - l, size * 1.5), 4.0, self.c.accent.alpha(0.35));
        }
        if !shown.is_empty() {
            self.text(&shown, rect(a.x - shift, a.y, a.w + shift + 1000.0, a.h), size, 400, self.c.text);
        }
        self.p.unclip();
        if on {
            self.out.caret = Some(rect(a.x + caret - shift, a.cy() - size * 0.7, 1.6, size * 1.4));
        }
    }
    /// Draw an app or file picture, or its first letter until it arrives.
    pub fn picture(&self, i: &IconRef, r: Rect) {
        // Out of sight there is no need to load anything either.
        if !self.p.sees(r) {
            return;
        }
        match i {
            IconRef::Glyph(gl) => self.p.icon(*gl, r, r.h * 0.56, self.c.text),
            IconRef::App(k) | IconRef::File(k) => match self.st.icon(k) {
                Some(b) => self.p.image_fit(&b, r, 1.0),
                None => letter(self.p, &self.c, &self.st.app_name(k), r),
            },
        }
    }
    /// Who a notification is from: their picture with the app in the corner, or just the app.
    pub fn sender(&self, n: &smooth_platform::notify::Note, r: Rect) {
        if let Some(own) = n.aumid.strip_prefix(crate::app::OWN) {
            return match own.strip_prefix("battery:").and_then(|b| b.split_once(':')) {
                Some((level, kind)) => self.battery(level.parse().ok(), kind, false, r),
                None => match self.st.apps.iter().find(|a| a.name.eq_ignore_ascii_case(own)) {
                    Some(a) => self.picture(&IconRef::App(a.id.clone()), r),
                    None => self.p.icon(g::BOLT, r, r.h * 0.56, self.c.accent),
                },
            };
        }
        let app = if n.aumid.is_empty() { IconRef::Glyph(g::BELL) } else { IconRef::App(self.st.sender(n)) };
        match n.face.as_ref().filter(|_| self.p.sees(r)).and_then(|f| Some((self.st.icon(&format!("{}{}", crate::icons::FACE, f.path))?, f.round))) {
            Some((b, round)) => {
                self.p.image(&b, r, if round { r.h / 2.0 } else { r.h * 0.26 }, 1.0);
                if !n.aumid.is_empty() {
                    let s = (r.h * 0.5).round();
                    self.picture(&app, rect(r.right() - s + 3.0, r.bottom() - s + 3.0, s, s));
                }
            }
            None => self.picture(&app, r),
        }
    }
    /// What a device is, in a ring that says how full it is.
    /// `charging`: with a bolt in the corner.
    pub fn battery(&self, level: Option<u8>, kind: &str, charging: bool, r: Rect) {
        let sign = match kind {
            "sound" => g::HEADPHONES,
            "mouse" => g::MOUSE,
            "keyboard" => g::KEYBOARD,
            "power" => g::BOLT,
            _ => g::BLUETOOTH,
        };
        let line = (r.h * 0.09).max(1.8);
        if let Some(b) = level {
            self.p.ring(r.cx(), r.cy(), (r.h - line) / 2.0, line, b as f32 / 100.0, charge_color(&self.c, b), self.c.track);
        }
        self.p.icon(sign, r, r.h * if level.is_some() { 0.44 } else { 0.56 }, self.c.text);
        if charging {
            let s = (r.h * 0.46).max(10.0);
            let b = rect(r.right() - s * 0.8, r.bottom() - s * 0.8, s, s);
            self.p.fill(b, s / 2.0, self.c.good);
            self.p.icon(g::BOLT, b, s * 0.74, smooth_core::color::rgb(0x10241a));
        }
    }
    pub fn empty(&self, r: Rect, glyph: char, title: &str, sub: &str) {
        let a = r.center(r.w - 40.0, 78.0);
        self.p.icon(glyph, rect(a.x, a.y, a.w, 26.0), 22.0, self.c.faint);
        self.center(title, rect(a.x, a.y + 32.0, a.w, 20.0), 13.0, 600, self.c.dim);
        self.center(sub, rect(a.x, a.y + 52.0, a.w, 18.0), 12.0, 400, self.c.faint);
    }
}

/// The colour of what is left in a battery.
pub fn charge_color(c: &Palette, level: u8) -> Color {
    match level {
        0..=10 => c.bad,
        11..=20 => c.warn,
        _ => c.good,
    }
}
pub fn letter(p: &Painter, c: &Palette, name: &str, r: Rect) {
    p.fill(r, r.h * 0.26, c.track);
    let l: String = name.chars().next().unwrap_or('?').to_uppercase().collect();
    p.text(&l, r, Ui::style(r.h * 0.5, 600, c.dim, Align::Center));
}

pub fn draw_sprite(p: &Painter, c: &Palette, d: &Drawn, r: Rect) {
    match d {
        Drawn::Icon(b, o) => p.image_fit(b, r, *o),
        Drawn::Letter(n) => letter(p, c, n, r),
        Drawn::Missing => {
            p.fill(r, r.h * 0.26, c.track);
            p.icon(g::WARNING, r, r.h * 0.56, c.warn);
        }
        Drawn::Files => crate::explorer::view::folder(p, r.center(r.w * 0.94, r.h * 0.8), c.accent),
        Drawn::Ring(v, col) => {
            for (out, a) in smooth_compose::parts::GLOW.into_iter().chain([(0.0, 1.0)]) {
                p.ring(r.cx(), r.cy(), (r.w - RING) / 2.0, RING + 2.0 * SHINE * out, v.unwrap_or(0.25), col.alpha(a), col.alpha(0.0));
            }
        }
        Drawn::Dot(col) => p.fill(r, r.h / 2.0, *col),
        Drawn::Group(v) => {
            // Nearly solid: when it grows out of the bar there is no glass behind it, and the small icons would float.
            p.fill(r, r.h * 0.26, c.tint.0.alpha(1.0).mix(c.text, 0.2).alpha(0.9));
            let (pad, gap) = (r.h * 0.1, r.h * 0.06);
            let s = (r.h - 2.0 * pad - gap) / 2.0;
            // Two are side by side in the middle.
            let top = if v.len() < 3 { (r.h - s) / 2.0 } else { pad };
            for (i, d) in v.iter().take(4).enumerate() {
                draw_sprite(p, c, d, rect(r.x + pad + (i % 2) as f32 * (s + gap), r.y + top + (i / 2) as f32 * (s + gap), s, s));
            }
        }
        // Its corners reach further than those of the icons beside it, so it is a little smaller.
        Drawn::Mark(which) => {
            let r = r.center(r.w.min(r.h) * 0.8, r.w.min(r.h) * 0.8);
            match which {
                StartIcon::Squares => draw_tiles(p, c, r, 2),
                StartIcon::Dots => draw_tiles(p, c, r, 3),
                _ => draw_mark(p, c, r),
            }
        }
    }
}

/// The mark of the app, in the colour of the user.
pub fn draw_mark(p: &Painter, c: &Palette, r: Rect) {
    let k = p.scale;
    // Not counted in pixels: the bar is drawn finer than it is shown, and its lines would become too thin.
    let n = smooth_core::mark::cells(r.w);
    // A line is a whole number of pixels wide.
    let u = (r.w * k / n as f32).floor().max(1.0) / k;
    let r = r.center(u * n as f32, u * n as f32);
    let (x, y) = ((r.x * k).round() / k, (r.y * k).round() / k);
    let parts: Vec<Rect> = smooth_core::mark::lines(n).iter().map(|l| rect(x + l[0] as f32 * u, y + l[1] as f32 * u, l[2] as f32 * u, l[3] as f32 * u)).collect();
    let (light, dark) = (c.accent.mix(smooth_core::color::rgb(0xffffff), 0.18), c.accent.mix(smooth_core::color::rgb(0), 0.22));
    p.fill_between(&parts, &[(0.0, light), (1.0, dark)], (x, y), (x + r.w, y + r.h));
}

/// Two by two squares, or three by three dots.
fn draw_tiles(p: &Painter, c: &Palette, r: Rect, n: usize) {
    let (k, dots) = (p.scale, n > 2);
    let gap = ((r.w * if dots { 0.17 } else { 0.1 }) * k).round().max(1.0) / k;
    let w = (r.w - gap * (n - 1) as f32) / n as f32;
    let (light, dark) = (c.accent.mix(smooth_core::color::rgb(0xffffff), 0.18), c.accent.mix(smooth_core::color::rgb(0), 0.22));
    for i in 0..n * n {
        let (x, y) = (i % n, i / n);
        // From light to dark across all of them, as the spiral.
        let t = (x + y) as f32 / (2 * (n - 1)) as f32;
        p.fill(rect(r.x + x as f32 * (w + gap), r.y + y as f32 * (w + gap), w, w), if dots { w / 2.0 } else { w * 0.16 }, light.mix(dark, t));
    }
}

/// `1,5 GB` style, short.
pub fn bytes(n: u64) -> String {
    let n = n as f64;
    let (v, u) = match n {
        n if n >= 1e12 => (n / 1099511627776.0, "TB"),
        n if n >= 1e9 => (n / 1073741824.0, "GB"),
        n if n >= 1e6 => (n / 1048576.0, "MB"),
        _ => (n / 1024.0, "KB"),
    };
    let s = if v >= 100.0 || u == "KB" { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{} {u}", smooth_core::i18n::decimal(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// `SMOOTH_DRAW=folder` keeps the picture.
    /// Only a real Windows can move things by itself, and has all that this one needs to start.
    #[cfg(target_env = "msvc")]
    #[test]
    fn a_ring_fills() {
        use std::time::Duration;
        use windows::Win32::System::WinRT::*;
        let queue = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let Ok(_queue) = (unsafe { CreateDispatcherQueueController(queue) }) else { return eprintln!("no queue here") };
        let Ok(gfx) = smooth_compose::Gfx::new() else { return eprintln!("no compositor here") };
        let arc = smooth_compose::parts::Arc::new(&gfx, rect(7.0, 7.0, 26.0, 26.0), RING, 0.0, smooth_core::color::rgb(0x7aa2f7)).unwrap();
        for share in [Some(0.0), Some(0.4), None, Some(1.0)] {
            for time in [Some(Duration::from_millis(600)), None] {
                arc.fill(share, time).unwrap();
            }
        }
    }
    #[test]
    fn start_buttons() {
        let all = [StartIcon::Spiral, StartIcon::Squares, StartIcon::Dots];
        assert!(Drawn::Mark(all[0]) == Drawn::Mark(all[0]) && Drawn::Mark(all[0]) != Drawn::Mark(all[1]));
        let Ok(studio) = smooth_compose::Studio::new() else { return };
        let c = Palette::new(true, smooth_core::color::rgb(0x7fd6a6), 0.9);
        let (w, h) = (384u32, 128u32);
        let bgra = studio.offscreen(w, h, 1.0, |p| {
            p.fill(p.area(), 0.0, c.solid);
            for (i, s) in all.into_iter().enumerate() {
                draw_sprite(p, &c, &Drawn::Mark(s), rect(i as f32 * 128.0 + 16.0, 16.0, 96.0, 96.0));
            }
        });
        if let (Ok(d), Ok(bgra)) = (std::env::var("SMOOTH_DRAW"), bgra) {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            smooth_platform::image::save_png(&std::path::Path::new(&d).join("start.png"), &smooth_platform::image::Pixels { w, h, bgra }).unwrap();
        }
    }
}
