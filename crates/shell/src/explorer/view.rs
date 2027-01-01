//! Draws the file window and writes down where everything is.
use super::model::*;
use crate::ui::{bytes, draw_mark, g};
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::folders::{self as f, By, Entry, Kind};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::util;

/// The size of names and fields.
pub const TEXT: f32 = 13.5;
const SMALL: f32 = 12.0;
const ROW: f32 = 32.0;
const PAD: f32 = 14.0;
const MARGIN: f32 = 8.0;

const MIN: char = '\u{E921}';
const MAX: char = '\u{E922}';
const RESTORE: char = '\u{E923}';
const SHUT: char = '\u{E8BB}';
const CLOUD: char = '\u{E753}';

/// Where the text of a field begins in its box.
pub fn inset(h: &Hit) -> f32 {
    match h {
        Hit::Seek => 38.0,
        Hit::PathBar => 14.0,
        _ => 6.0,
    }
}

pub fn folder(p: &Painter, r: Rect, col: Color) {
    let r = r.center(r.w.min(r.h * 1.25), r.h.min(r.w / 1.25));
    let q = (r.w * 0.1).max(1.5);
    p.fill(rect(r.x, r.y, r.w * 0.48, r.h * 0.6), q, col.mix(Color::BLACK, 0.25));
    p.fill(rect(r.x, r.y + r.h * 0.12, r.w, r.h * 0.5), q, col.mix(Color::BLACK, 0.25));
    p.fill(rect(r.x, r.y + r.h * 0.26, r.w, r.h * 0.74), q, col);
}
fn sheet(p: &Painter, r: Rect, col: Color) {
    let r = r.center(r.w.min(r.h * 0.8), r.h.min(r.w / 0.8));
    let q = (r.w * 0.14).max(1.5);
    p.fill(r, q, col);
    let c = r.w * 0.36;
    p.fill(rect(r.right() - c, r.y, c, c), q * 0.8, col.mix(Color::WHITE, 0.4));
}

struct V<'a, 'b> {
    p: &'a mut Painter<'b>,
    m: &'a Model,
    c: Palette,
    spots: Vec<Spot>,
    now: i64,
}

fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
    TextStyle { size, weight, align, color, wrap: false }
}

impl V<'_, '_> {
    fn text(&self, s: &str, r: Rect, size: f32, weight: u16, col: Color) {
        self.p.text(s, r, style(size, weight, col, Align::Left));
    }
    fn end(&self, s: &str, r: Rect, size: f32, weight: u16, col: Color) {
        self.p.text(s, r, style(size, weight, col, Align::Right));
    }
    fn mid(&self, s: &str, r: Rect, size: f32, weight: u16, col: Color) {
        self.p.text(s, r, style(size, weight, col, Align::Center));
    }
    fn hot(&self, h: &Hit) -> bool {
        self.m.hover.as_ref() == Some(h)
    }
    fn spot(&mut self, r: Rect, hit: Hit) {
        self.spots.push(Spot { r, hit });
    }
    /// A glyph one can click.
    fn knob(&mut self, r: Rect, glyph: char, size: f32, on: bool, hit: Hit) {
        if on && self.hot(&hit) {
            self.p.fill(r, 9.0, self.c.track);
        }
        self.p.icon(glyph, r, size, if on { self.c.text } else { self.c.faint });
        if on {
            self.spot(r, hit);
        }
    }
    fn button(&mut self, r: Rect, label: &str, strong: bool, hit: Hit) {
        let hot = self.hot(&hit);
        let (back, col) = if strong { (self.c.accent, self.c.on_accent) } else { (self.c.track, self.c.text) };
        self.p.fill(
            r,
            10.0,
            if !hot {
                back
            } else if strong {
                back.mix(self.c.text, 0.14)
            } else {
                self.c.raised
            },
        );
        self.mid(label, r, 13.0, 600, col);
        self.spot(r, hit);
    }
    fn typing(&self, r: Rect, at: f32) {
        let Some((_, t)) = &self.m.field else { return };
        let sh = self.p.shared();
        let x = |n: usize| r.x + at + sh.measure(&t.before(n), TEXT, 400, None).0;
        let (a, b) = t.selection();
        // The end of a long text is what is being written.
        if a != b {
            self.p.fill(rect(x(a), r.cy() - 10.0, x(b) - x(a), 20.0), 3.0, self.c.accent.alpha(0.35));
        }
        self.text(&t.text, rect(r.x + at, r.y, r.w - at - 6.0, r.h), TEXT, 400, self.c.text);
        if self.m.active {
            self.p.fill(rect(x(t.caret) - 0.5, r.cy() - 9.0, 1.5, 18.0), 0.0, self.c.accent);
        }
    }
    fn folder_colour(&self, path: &str) -> Color {
        rgb(f::folder_colour(&self.m.kept.colours, path))
    }
    /// The picture somebody gave to this folder, once it is there.
    fn own(&self, path: &str, marked: bool) -> Option<std::rc::Rc<smooth_compose::Bitmap>> {
        if let Some(i) = self.m.chosen_icon(path) {
            return self.picture(format!("bar:{i}"));
        }
        marked.then(|| self.picture(own_key(path))).flatten()
    }
    /// One of the small pictures, or `None` while it is not there yet and when there is none.
    fn picture(&self, key: String) -> Option<std::rc::Rc<smooth_compose::Bitmap>> {
        let have = self.m.pics.borrow().get(&key).cloned();
        if have.is_none() {
            self.m.wanted.borrow_mut().push(key);
        }
        have.flatten()
    }
    fn folder(&self, r: Rect, path: &str, marked: bool, col: Color) {
        match self.own(path, marked) {
            Some(b) => self.p.image_fit(&b, r.center(r.w.max(r.h) + 1.0, r.w.max(r.h) + 1.0), col.a),
            None => folder(self.p, r, col),
        }
    }
    /// The small picture before a name.
    fn symbol(&self, r: Rect, path: &str, e: &Entry) {
        let fade = if e.hidden || self.m.cut.contains(path) { 0.45 } else { 1.0 };
        if e.folder {
            return self.folder(r, path, e.marked, self.folder_colour(path).alpha(fade));
        }
        let k = f::kind(&e.name);
        if k == Kind::Program {
            let key = format!("icon:{path}");
            match self.m.pics.borrow().get(&key) {
                Some(Some(b)) => return self.p.image_fit(b, r.center(r.w + 1.0, r.w + 1.0), fade),
                Some(None) => {}
                None => self.m.wanted.borrow_mut().push(key),
            }
        }
        sheet(self.p, r.inset(0.0, -r.h * 0.08), rgb(k.colour()).alpha(fade));
    }
    fn faded(&self, path: &str, e: &Entry) -> bool {
        e.hidden || self.m.cut.contains(path)
    }
}

/// Where each of the `n` rows of a list is, and the scroll that goes with it.
fn scrolled(m: &Model, key: &str, view: f32, total: f32, chosen: Option<(f32, f32)>) -> f32 {
    let mut all = m.scroll.borrow_mut();
    let s = all.entry(key.into()).or_insert(0.0);
    if let Some((top, h)) = chosen {
        *s = s.min(top - 4.0).max(top + h + 4.0 - view);
    }
    *s = s.clamp(0.0, (total - view).max(0.0));
    *s
}

pub fn paint(p: &mut Painter, m: &Model) -> Vec<Spot> {
    let c = m.pal;
    let area = p.area();
    let mut v = V { p, m, c, spots: vec![], now: util::local_now() };
    let solid = !util::system_look().transparency;
    let ground = |x: Color| if solid { c.solid } else { x };
    v.p.fill_gradient(area, 0.0, &[(0.0, ground(c.tint.1)), (1.0, ground(c.tint.0))], false);
    if m.tabs.is_empty() {
        return v.spots;
    }
    let mut a = area;
    top(&mut v, a.cut_top(52.0));
    let mut a = a.inset(PAD, 0.0);
    bar(&mut v, a.cut_top(40.0));
    a.cut_top(12.0);
    foot(&mut v, a.cut_bottom(38.0));
    let side = a.cut_left(208.0);
    sides(&mut v, side);
    a.cut_left(10.0);
    let t = m.t();
    let mut edge = None;
    match t.mode {
        Mode::Two => {
            for (i, r) in a.columns(2, 10.0).into_iter().enumerate() {
                pane(&mut v, i, r);
            }
        }
        mode => {
            if a.w > 620.0 {
                let wide = f::preview_width(m.kept.preview, a.w);
                m.preview.set(wide);
                let r = a.cut_right(wide);
                preview(&mut v, r);
                edge = Some(a.cut_right(10.0));
            }
            v.p.fill(a, 14.0, c.card.alpha(c.card.a * 0.6));
            let at = t.place().at.clone();
            if t.seek.is_some() || mode == Mode::Columns && a.w < 200.0 {
                found(&mut v, 0, a, &at);
            } else if mode == Mode::Grid {
                grid(&mut v, a, &at);
            } else {
                columns(&mut v, a);
            }
        }
    }
    if let Some(r) = edge {
        // Last, so that it lies over what is beside it.
        if v.hot(&Hit::Edge) || m.press.as_ref().is_some_and(|p| p.hit == Hit::Edge) {
            v.p.fill(r.center(3.0, r.h - 28.0), 1.5, c.accent);
        }
        v.spot(r, Hit::Edge);
    }
    v.spots
}

fn top(v: &mut V, a: Rect) {
    let (m, c) = (v.m, v.c);
    v.spot(a, Hit::Caption);
    draw_mark(v.p, &c, rect(a.x + 18.0, a.cy() - 9.0, 18.0, 18.0));
    let mut r = a;
    let w = 46.0;
    let names = [(SHUT, Hit::Close), (if m.full { RESTORE } else { MAX }, Hit::Maximise), (MIN, Hit::Minimise)];
    for (glyph, hit) in names {
        let b = r.cut_right(w);
        let b = rect(b.x, b.y, b.w, 40.0);
        let shut = hit == Hit::Close;
        if v.hot(&hit) {
            v.p.fill(b, 0.0, if shut { rgb(0xc42b1c) } else { c.track });
        }
        v.p.icon(glyph, b, 10.0, if shut && v.hot(&hit) { Color::WHITE } else { c.text });
        v.spot(b, hit);
    }
    let from = a.x + 52.0;
    let room = r.right() - 60.0 - from;
    let n = m.tabs.len() as f32;
    let most = ((room - 6.0 * n) / n).clamp(52.0, 220.0);
    let mut x = from;
    for (i, t) in m.tabs.iter().enumerate() {
        let on = i == m.tab;
        let at = &t.place().at;
        let name = if t.mode == Mode::Two { format!("{} | {}", m.shown_name(&t.places[0].at), m.shown_name(&t.places[1].at)) } else { m.shown_name(at) };
        let w = (v.p.measure(&name, 13.0, 600) + 78.0).clamp(52.0, most);
        let b = rect(x, a.cy() - 16.0, w, 34.0);
        let (hit, shut) = (Hit::Tab(i), Hit::CloseTab(i));
        let hot = v.hot(&hit) || v.hot(&shut);
        if on || hot || m.drop.as_deref() == Some(at) {
            v.p.fill(b, 10.0, if on { c.track } else { c.glow });
        }
        v.folder(rect(b.x + 12.0, b.cy() - 7.0, 17.0, 14.0), at, true, v.folder_colour(at));
        let close = w > 90.0;
        v.text(&name, rect(b.x + 38.0, b.y, w - 38.0 - if close { 32.0 } else { 6.0 }, b.h), 13.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
        v.spot(b, hit);
        if close && (on || hot) {
            let q = rect(b.right() - 28.0, b.cy() - 11.0, 22.0, 22.0);
            v.knob(q, g::CLOSE, 9.0, true, shut);
        }
        x += w + 6.0;
        if x > r.right() - 60.0 {
            break;
        }
    }
    v.knob(rect(x, a.cy() - 16.0, 34.0, 34.0), g::ADD, 11.0, true, Hit::NewTab);
}

fn bar(v: &mut V, a: Rect) {
    let (m, c) = (v.m, v.c);
    let t = m.t();
    let mut r = a;
    let p = t.place();
    for (glyph, on, hit) in [(g::BACK, !p.back.is_empty(), Hit::Back), ('\u{E72A}', !p.forward.is_empty(), Hit::Forward), ('\u{E74A}', f::parent(&p.at).is_some(), Hit::Up)] {
        let b = r.cut_left(34.0);
        v.knob(b.center(32.0, 32.0), glyph, 13.0, on, hit);
    }
    r.cut_left(8.0);
    // The search, and before it how to look at things.
    let s = r.cut_right(if a.w > 900.0 { 220.0 } else { 160.0 });
    r.cut_right(10.0);
    let s = s.center(s.w, 36.0);
    v.p.fill(s, 12.0, c.card);
    v.p.icon(g::SEARCH, rect(s.x + 8.0, s.y, 24.0, s.h), 13.0, c.dim);
    v.spot(s, Hit::Seek);
    let typing = matches!(m.field, Some((Field::Seek, _)));
    if typing {
        v.p.clip(s);
        v.typing(s, inset(&Hit::Seek));
        v.p.unclip();
        v.p.stroke(s, 12.0, 1.0, c.accent.alpha(0.7));
    } else {
        let hint = tr("Search in {}").replace("{}", &m.shown_name(&p.at));
        let (text, col) = t.seek.as_ref().map_or((hint, c.dim), |s| (s.query.clone(), c.text));
        v.text(&text, rect(s.x + 38.0, s.y, s.w - 70.0, s.h), 13.0, 400, col);
    }
    if t.seek.is_some() {
        v.knob(rect(s.right() - 32.0, s.cy() - 13.0, 26.0, 26.0), g::CLOSE, 10.0, true, Hit::EndSeek);
    }
    let modes = [(tr("Columns"), Mode::Columns), (tr("Two folders"), Mode::Two), (tr("Grid"), Mode::Grid)];
    let wide: Vec<f32> = modes.iter().map(|x| v.p.measure(x.0, 13.0, 600) + 26.0).collect();
    let b = r.cut_right(wide.iter().sum::<f32>() + 6.0);
    r.cut_right(10.0);
    let b = b.center(b.w, 36.0);
    v.p.fill(b, 12.0, c.card);
    let mut x = b.x + 3.0;
    for ((name, mode), w) in modes.into_iter().zip(wide) {
        let k = rect(x, b.y + 3.0, w, b.h - 6.0);
        let (on, hit) = (t.mode == mode, Hit::Mode(mode));
        if on || v.hot(&hit) {
            v.p.fill(k, 9.0, if on { c.accent } else { c.glow });
        }
        v.mid(name, k, 13.0, if on { 600 } else { 400 }, if on { c.on_accent } else { c.text });
        v.spot(k, hit);
        x += w;
    }
    let r = r.center(r.w, 36.0);
    let typing = matches!(m.field, Some((Field::Path, _)));
    if t.mode == Mode::Two && !typing {
        // Each side has its own path; this is how it works.
        v.text(tr("Drag from one side to the other, or use Ctrl+C, Ctrl+X and Ctrl+V. Tab changes sides."), r, 13.0, 400, c.dim);
        return;
    }
    v.p.fill(r, 12.0, c.card);
    v.spot(r, Hit::PathBar);
    if typing {
        v.p.clip(r);
        v.typing(r, inset(&Hit::PathBar));
        v.p.unclip();
        v.p.stroke(r, 12.0, 1.0, c.accent.alpha(0.7));
    } else {
        crumbs(v, rect(r.x + 8.0, r.y, r.w - 24.0, r.h), t.side, &p.at);
    }
}

/// The way to a folder; what does not fit is left out at the beginning.
fn crumbs(v: &mut V, r: Rect, side: usize, path: &str) {
    let (m, c) = (v.m, v.c);
    const GAP: f32 = 14.0;
    let all = f::chain_from(&m.top(&m.t().places[side]), path);
    let last = all.len() - 1;
    let wide: Vec<(String, f32)> = all
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let n = m.shown_name(p);
            let w = v.p.measure(&n, TEXT, if i == last { 600 } else { 400 }) + 12.0;
            (n, w)
        })
        .collect();
    let mut from = 0;
    while from < last && wide[from..].iter().map(|w| w.1 + GAP).sum::<f32>() - GAP > r.w {
        from += 1;
    }
    let mut x = r.x;
    for i in from..all.len() {
        let (n, w) = &wide[i];
        let b = rect(x, r.cy() - 13.0, w.min(r.right() - x), 26.0);
        let hit = Hit::Crumb(side, all[i].clone());
        if v.hot(&hit) {
            v.p.fill(b, 7.0, c.track);
        }
        v.text(n, rect(b.x + 6.0, b.y, b.w - 8.0, b.h), TEXT, if i == last { 600 } else { 400 }, if i == last { c.text } else { c.dim });
        v.spot(b, hit);
        x += w;
        if i < last {
            v.p.icon(g::RIGHT, rect(x, r.y, GAP, r.h), 8.0, c.faint);
            x += GAP;
        }
    }
}

fn sides(v: &mut V, mut a: Rect) {
    let (m, c) = (v.m, v.c);
    v.p.clip(a);
    let head = |v: &mut V, a: &mut Rect, n: usize, row: f32, title: &str| -> Rect {
        let r = a.cut_top(28.0 + n as f32 * row + 8.0);
        a.cut_top(10.0);
        v.p.fill(r, 14.0, c.card.alpha(c.card.a * 0.7));
        v.text(title, rect(r.x + 16.0, r.y + 6.0, r.w - 24.0, 22.0), SMALL, 600, c.dim);
        rect(r.x + 8.0, r.y + 28.0, r.w - 16.0, r.h - 28.0)
    };
    let here = &m.t().place().at;
    let one = |v: &mut V, r: Rect, name: &str, path: &str, dir: bool, icon: Option<&str>| {
        let hit = Hit::Side(path.into(), dir);
        let (on, over) = (dir && f::same(path, here), m.drop.as_deref() == Some(path));
        if on || over || v.hot(&hit) {
            v.p.fill(r, 9.0, if on { c.accent.alpha(0.24) } else { c.glow });
        }
        if over {
            v.p.stroke(r, 9.0, 1.5, c.accent);
        }
        let e = Entry { name: f::name(path).into(), folder: dir, marked: dir, ..Default::default() };
        let at = rect(r.x + 8.0, r.cy() - 7.5, 18.0, 15.0);
        match icon.and_then(|i| v.picture(format!("bar:{i}"))) {
            Some(b) => v.p.image_fit(&b, at.center(19.0, 19.0), 1.0),
            None => v.symbol(at, path, &e),
        }
        v.text(name, rect(r.x + 36.0, r.y, r.w - 42.0, r.h), TEXT, 400, c.text);
        v.spot(r, hit);
    };
    let fav = m.favourites().to_vec();
    if !fav.is_empty() {
        let r = head(v, &mut a, fav.len(), ROW, tr("Favourites"));
        for (i, p) in fav.iter().enumerate() {
            one(v, rect(r.x, r.y + i as f32 * ROW, r.w, ROW), &m.shown_name(p), p, true, None);
        }
    }
    if !m.on_bar.is_empty() {
        let r = head(v, &mut a, m.on_bar.len(), ROW, tr("On the bar of Smooth"));
        for (i, x) in m.on_bar.iter().enumerate() {
            one(v, rect(r.x, r.y + i as f32 * ROW, r.w, ROW), &x.name, &x.path, x.folder, x.icon.as_deref());
        }
    }
    if !m.drives.is_empty() {
        const TALL: f32 = 38.0;
        let r = head(v, &mut a, m.drives.len(), TALL, tr("Drives"));
        for (i, d) in m.drives.iter().enumerate() {
            let b = rect(r.x, r.y + i as f32 * TALL, r.w, TALL);
            let hit = Hit::Side(d.root.clone(), true);
            let over = m.drop.as_deref() == Some(&d.root);
            if v.hot(&hit) || over {
                v.p.fill(b, 9.0, c.glow);
            }
            let letter = d.root.trim_end_matches('\\');
            let name = if d.label.is_empty() { letter.to_string() } else { format!("{letter} {}", d.label) };
            let free = tr("{} free").replace("{}", &bytes(d.free));
            let w = v.p.measure(&free, SMALL, 400) + 4.0;
            v.text(&name, rect(b.x + 8.0, b.y + 4.0, b.w - w - 20.0, 20.0), 13.0, 400, c.text);
            v.end(&free, rect(b.right() - w - 8.0, b.y + 4.0, w, 20.0), SMALL, 400, c.dim);
            let line = rect(b.x + 8.0, b.y + 28.0, b.w - 16.0, 4.0);
            let used = 1.0 - d.free as f32 / d.total.max(1) as f32;
            v.p.fill(line, 2.0, c.track);
            v.p.fill(rect(line.x, line.y, line.w * used, 4.0), 2.0, if used > 0.92 { c.bad } else { c.accent });
            v.spot(b, hit);
        }
    }
    v.p.unclip();
}

/// Nothing to show, and why.
fn empty(v: &V, a: Rect, dir: &str) -> bool {
    let text = match (v.m.seeking(dir), v.m.listing(dir).map(|l| &l.look)) {
        _ if !v.m.list(dir).is_empty() => return false,
        (Some(s), _) if s.done => tr("Nothing found"),
        (Some(_), _) => tr("Searching…"),
        (_, Some(Look::Failed(e))) => e,
        (_, Some(Look::Ready)) => tr("This folder is empty"),
        _ => return false,
    };
    let mut t = style(13.0, 400, v.c.dim, Align::Center);
    t.wrap = true;
    v.p.text(text, rect(a.x + 16.0, a.y + 40.0, a.w - 32.0, 80.0), t);
    true
}
fn thumb(v: &V, a: Rect, scroll: f32, total: f32) {
    if total > a.h + 1.0 {
        let h = (a.h * a.h / total).max(28.0);
        let y = a.y + (a.h - h) * scroll / (total - a.h);
        v.p.fill(rect(a.right() - 5.0, y + 2.0, 3.0, h - 4.0), 1.5, v.c.text.alpha(0.22));
    }
}
/// The part of `r` that can be seen in `a`.
fn cut(r: Rect, a: Rect) -> Rect {
    let (x, y) = (r.x.max(a.x), r.y.max(a.y));
    rect(x, y, (r.right().min(a.right()) - x).max(0.0), (r.bottom().min(a.bottom()) - y).max(0.0))
}

/// How a row looks: nothing, on the way to what is open, chosen, chosen where the keyboard is.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    No,
    Way,
    Chosen,
    Full,
}

/// A list of names; `cols` adds size and date.
fn rows(v: &mut V, n: usize, a: Rect, dir: &str, way: Option<&str>, front: bool, cols: bool) {
    let (m, c) = (v.m, v.c);
    v.spot(a, Hit::Space(n, dir.into()));
    if m.drop.as_deref().is_some_and(|d| f::same(d, dir)) {
        v.p.stroke(a.inset(2.0, 2.0), 12.0, 1.5, c.accent);
    }
    if empty(v, a, dir) {
        return;
    }
    let list = m.list(dir);
    let total = list.len() as f32 * ROW + 2.0 * MARGIN;
    let picks = &m.t().place().picks;
    let follow = (front && m.follow.get()).then(|| picks.at.as_ref().and_then(|at| list.iter().position(|e| e.name == *at))).flatten();
    // The way to what is open should be in sight as well, when the column has just come up.
    let key = scroll_key(n, dir);
    let fresh = !m.scroll.borrow().contains_key(&key);
    let follow = follow.or_else(|| way.filter(|_| fresh).and_then(|w| list.iter().position(|e| f::same(&e.name, w))));
    let s = scrolled(m, &key, a.h, total, follow.map(|i| (MARGIN + i as f32 * ROW, ROW)));
    v.p.clip(a);
    let first = ((s - MARGIN) / ROW).max(0.0) as usize;
    let seeking = m.seeking(dir).is_some();
    for (i, e) in list.iter().enumerate().skip(first).take((a.h / ROW) as usize + 2) {
        let r = rect(a.x + MARGIN, a.y + MARGIN + i as f32 * ROW - s, a.w - 2.0 * MARGIN, ROW);
        let path = f::join(dir, &e.name);
        let hit = Hit::Row(n, dir.into(), e.name.clone());
        let mark = if front && picks.has(&e.name) {
            if cols || picks.len() > 1 {
                Mark::Chosen
            } else {
                Mark::Full
            }
        } else if way.is_some_and(|w| f::same(w, &e.name)) {
            Mark::Way
        } else {
            Mark::No
        };
        let back = r.inset(0.0, 0.5);
        match mark {
            Mark::Full => v.p.fill(back, 9.0, c.accent),
            Mark::Chosen => v.p.fill(back, 9.0, c.accent.alpha(0.26)),
            Mark::Way => v.p.fill(back, 9.0, c.accent.alpha(0.18)),
            Mark::No if v.hot(&hit) => v.p.fill(back, 9.0, c.glow),
            Mark::No => {}
        }
        if m.drop.as_deref() == Some(&path) {
            v.p.stroke(back, 9.0, 1.5, c.accent);
        }
        let full = mark == Mark::Full;
        let sym = rect(r.x + 8.0, r.cy() - 7.5, 18.0, 15.0);
        // A symbol of the same colour as the row would be lost on it.
        if full && e.folder {
            v.folder(sym, &path, e.marked, if v.own(&path, e.marked).is_some() { c.text } else { c.on_accent.alpha(0.75) });
        } else {
            v.symbol(sym, &path, e);
        }
        let (mut col, mut dim) = if full { (c.on_accent, c.on_accent.alpha(0.75)) } else { (c.text, c.dim) };
        if v.faded(&path, e) {
            (col, dim) = (col.alpha(col.a * 0.6), dim.alpha(dim.a * 0.6));
        }
        let mut t = rect(r.x + 36.0, r.y, r.w - 44.0, r.h);
        let small_date = !cols && !e.folder && a.w >= 230.0;
        if cols {
            let w = 92.0;
            v.end(&f::when(util::to_local(e.changed), v.now, m.h24), t.cut_right(w), SMALL, 400, dim);
            if a.w > 330.0 {
                let r = t.cut_right(80.0);
                if !e.folder {
                    v.end(&bytes(e.size), r, SMALL, 400, dim);
                }
            }
            t.cut_right(8.0);
        } else if e.folder {
            v.p.icon(g::RIGHT, t.cut_right(10.0), 8.0, dim);
            t.cut_right(6.0);
        } else if small_date {
            v.end(&f::when(util::to_local(e.changed), v.now, m.h24), t.cut_right(74.0), SMALL, 400, dim);
            t.cut_right(8.0);
        }
        if e.away {
            v.p.icon(CLOUD, t.cut_right(16.0), 11.0, dim);
            t.cut_right(4.0);
        }
        let seen = cut(r, a);
        v.spot(seen, hit);
        if front && matches!(&m.field, Some((Field::Rename(x), _)) if *x == e.name) {
            let b = rect(t.x - 6.0, r.y + 2.0, r.right() - t.x + 2.0, r.h - 4.0);
            v.p.fill(b, 7.0, c.solid);
            v.p.stroke(b, 7.0, 1.0, c.accent);
            v.p.clip(b);
            v.typing(b, inset(&Hit::Name));
            v.p.unclip();
            v.spot(cut(b, a), Hit::Name);
            continue;
        }
        let name = f::name(&e.name);
        let weight = if full || mark == Mark::Chosen && cols { 600 } else { 400 };
        if let (true, Some(up)) = (seeking, f::parent(&e.name)) {
            // Where it was found, after the name.
            let w = (v.p.measure(name, TEXT, weight) + 10.0).min(t.w);
            v.text(up, rect(t.x + w, t.y, t.w - w, t.h), SMALL, 400, dim);
            t.w = w;
        }
        v.text(name, t, TEXT, weight, col);
    }
    thumb(v, a, s, total);
    v.p.unclip();
}

fn columns(v: &mut V, a: Rect) {
    let m = v.m;
    let all = m.columns();
    let at = &m.t().place().at;
    // The one with what is chosen and the one before it matter most.
    let fit = ((a.w / 210.0) as usize).clamp(1, 5);
    let from = all.len().saturating_sub(fit);
    let shown = &all[from..];
    let narrow = 210.0f32.min(a.w / shown.len() as f32);
    let mut r = a;
    for (i, dir) in shown.iter().enumerate() {
        let last = i + 1 == shown.len();
        let col = if last { r } else { r.cut_left(narrow) };
        if !last {
            v.p.fill(rect(col.right() - 0.5, col.y, 1.0, col.h), 0.0, v.c.line);
        }
        let way = all.get(from + i + 1).map(|p| f::name(p).to_string());
        rows(v, from + i, col, dir, way.as_deref(), f::same(dir, at), false);
    }
    v.m.follow.set(false);
}
fn found(v: &mut V, n: usize, a: Rect, dir: &str) {
    rows(v, n, a, dir, None, true, true);
    v.m.follow.set(false);
}

fn heads(v: &mut V, r: Rect) {
    let (m, c) = (v.m, v.c);
    let mut r = rect(r.x + 16.0, r.y, r.w - 32.0, r.h);
    let date = r.cut_right(92.0);
    let size = (r.w > 200.0).then(|| r.cut_right(80.0));
    for (r, name, by, right) in [(Some(r), tr("Name"), By::Name, false), (size, tr("Size"), By::Size, true), (Some(date), tr("Changed"), By::Changed, true)] {
        let Some(r) = r else { continue };
        let hit = Hit::Sort(by);
        let on = m.kept.by == by;
        let col = if on || v.hot(&hit) { c.text } else { c.dim };
        let arrow = if m.kept.down { g::DOWN } else { g::UP };
        let w = v.p.measure(name, SMALL, 500);
        if right {
            v.end(name, r, SMALL, 500, col);
        } else {
            v.text(name, r, SMALL, 500, col);
        }
        if on {
            let x = if right { r.right() - w - 14.0 } else { r.x + w + 4.0 };
            v.p.icon(arrow, rect(x, r.y, 10.0, r.h), 7.0, col);
        }
        v.spot(r, hit);
    }
}
fn pane(v: &mut V, i: usize, r: Rect) {
    let (m, c) = (v.m, v.c);
    let t = m.t();
    let front = t.side == i;
    let at = t.places[i].at.clone();
    v.p.fill(r, 14.0, c.card.alpha(c.card.a * if front { 0.85 } else { 0.5 }));
    v.p.stroke(r, 14.0, 1.0, if front { c.accent.alpha(0.55) } else { c.line });
    let mut a = r;
    let mut h = a.cut_top(42.0).inset(12.0, 0.0);
    let f0 = h.cut_left(22.0);
    v.folder(f0.center(19.0, 16.0), &at, true, v.folder_colour(&at));
    h.cut_left(4.0);
    crumbs(v, h, i, &at);
    heads(v, a.cut_top(26.0));
    let foot = a.cut_bottom(28.0);
    let picks = &t.places[i].picks;
    let list = m.listing(&at).map_or(&[][..], |l| &l.all);
    v.text(&count(list, |e| picks.has(&e.name)), foot.inset(16.0, 0.0), SMALL, 400, c.dim);
    rows(v, i, a, &at, None, front, true);
    if i == 1 {
        v.m.follow.set(false);
    }
}

fn grid(v: &mut V, a: Rect, dir: &str) {
    let (m, c) = (v.m, v.c);
    v.spot(a, Hit::Space(0, dir.into()));
    if m.drop.as_deref().is_some_and(|d| f::same(d, dir)) {
        v.p.stroke(a.inset(2.0, 2.0), 12.0, 1.5, c.accent);
    }
    if empty(v, a, dir) {
        return;
    }
    const PIC: f32 = 96.0;
    let b = a.inset(MARGIN + 2.0, MARGIN);
    let across = ((b.w / 136.0) as usize).max(1);
    m.across.set(across);
    let (w, h) = (b.w / across as f32, PIC + 52.0);
    let list = m.list(dir);
    let picks = &m.t().place().picks;
    let total = list.len().div_ceil(across) as f32 * h + 2.0 * MARGIN;
    let at = m.follow.replace(false).then(|| picks.at.as_ref().and_then(|at| list.iter().position(|e| e.name == *at))).flatten();
    let s = scrolled(m, &scroll_key(0, dir), a.h, total, at.map(|i| (MARGIN + (i / across) as f32 * h, h)));
    v.p.clip(a);
    let first = ((s - MARGIN) / h).max(0.0) as usize * across;
    for (i, e) in list.iter().enumerate().skip(first).take(((a.h / h) as usize + 2) * across) {
        let r = rect(b.x + (i % across) as f32 * w, b.y + (i / across) as f32 * h - s, w, h).inset(4.0, 4.0);
        let path = f::join(dir, &e.name);
        let hit = Hit::Row(0, dir.into(), e.name.clone());
        let on = picks.has(&e.name);
        if on || v.hot(&hit) {
            v.p.fill(r, 12.0, if on { c.accent.alpha(0.26) } else { c.glow });
        }
        if m.drop.as_deref() == Some(&path) {
            v.p.stroke(r, 12.0, 1.5, c.accent);
        }
        let pic = rect(r.x + 8.0, r.y + 8.0, r.w - 16.0, PIC - 12.0);
        let mut shown = false;
        if !e.folder && !e.away {
            let key = format!("pic:{path}");
            match m.pics.borrow().get(&key) {
                Some(Some(b)) => {
                    v.p.image_fit(b, pic, if v.faded(&path, e) { 0.45 } else { 1.0 });
                    shown = true;
                }
                Some(None) => {}
                None if matches!(f::kind(&e.name), Kind::Picture | Kind::Pdf | Kind::Film | Kind::Document | Kind::Sheet | Kind::Slides) => m.wanted.borrow_mut().push(key),
                None => {}
            }
        }
        if !shown {
            v.symbol(pic.center(58.0, 48.0), &path, e);
        }
        v.spot(cut(r, a), hit);
        let t = rect(r.x + 6.0, r.bottom() - 34.0, r.w - 12.0, 26.0);
        if matches!(&m.field, Some((Field::Rename(x), _)) if *x == e.name) {
            v.p.fill(t, 7.0, c.solid);
            v.p.stroke(t, 7.0, 1.0, c.accent);
            v.p.clip(t);
            v.typing(t, inset(&Hit::Name));
            v.p.unclip();
            v.spot(cut(t, a), Hit::Name);
        } else {
            v.mid(&e.name, t, 13.0, if on { 600 } else { 400 }, c.text);
        }
    }
    thumb(v, a, s, total);
    v.p.unclip();
}

fn preview(v: &mut V, r: Rect) {
    let (m, c) = (v.m, v.c);
    v.p.fill(r, 14.0, c.card.alpha(c.card.a * 0.85));
    let mut a = r.inset(14.0, 14.0);
    let many = m.t().place().picks.len();
    let Some((e, path)) = m.single() else {
        let text = if many > 1 { files_word(many) } else { tr("Choose a file to see it here").to_string() };
        let mut t = style(13.0, if many > 1 { 600 } else { 400 }, if many > 1 { c.text } else { c.dim }, Align::Center);
        t.wrap = true;
        v.p.text(&text, rect(a.x, a.y + 60.0, a.w, 60.0), t);
        return;
    };
    let keys = a.cut_bottom(148.0);
    let key = format!("{path}|{}", e.changed);
    let seen = m.peek.as_ref().filter(|p| p.0 == key).and_then(|p| p.1.as_ref());
    // An icon needs less room than a page, which leaves more for what there is to read.
    let pic = a.cut_top(if matches!(seen, Some(Seen::Picture(_) | Seen::Text(_))) { (a.h * 0.46).clamp(110.0, 320.0) } else { 130.0 });
    if e.folder {
        v.folder(pic.center(110.0, 88.0), &path, e.marked, v.folder_colour(&path));
    } else {
        match seen {
            Some(Seen::Picture(b)) => {
                // Pages and pictures with rounded corners; the frame has their shape.
                let k = (pic.w / b.w as f32).min(pic.h / b.h as f32).min(2.0);
                v.p.image(b, pic.center(b.w as f32 * k, b.h as f32 * k), 8.0, 1.0);
            }
            Some(Seen::Text(lines)) => {
                v.p.fill(pic, 10.0, c.well);
                v.p.clip(pic.inset(12.0, 10.0));
                for (i, l) in lines.iter().enumerate().take((pic.h / 16.0) as usize) {
                    v.text(l, rect(pic.x + 12.0, pic.y + 10.0 + i as f32 * 16.0, pic.w - 24.0, 16.0), 11.0, 400, c.dim);
                }
                v.p.unclip();
            }
            Some(Seen::Icon(b)) => v.p.image_fit(b, pic.center(80.0, 80.0), 1.0),
            Some(Seen::Nothing) => v.symbol(pic.center(90.0, 100.0), &path, e),
            None => v.symbol(pic.center(90.0, 100.0), &path, e),
        }
    }
    a.cut_top(14.0);
    let mut t = style(15.0, 600, c.text, Align::Left);
    t.wrap = true;
    let name = f::name(&e.name);
    let h = v.p.height(name, 15.0, 600, a.w).min(60.0);
    v.p.text(name, a.cut_top(h + 2.0), t);
    let what = if e.folder { tr("Folder") } else { f::kind(&e.name).label() };
    v.text(what, a.cut_top(20.0), 13.0, 400, c.dim);
    a.cut_top(8.0);
    let mut lines = vec![];
    if e.folder {
        if let Some(l) = m.listing(&path).filter(|l| matches!(l.look, Look::Ready)) {
            lines.push((tr("Contains"), files_word(l.all.len())));
        }
    } else {
        lines.push((tr("Size"), bytes(e.size)));
    }
    lines.push((tr("Changed"), f::when(util::to_local(e.changed), v.now, m.h24)));
    if e.away {
        lines.push((tr("Where"), tr("Only in the cloud").into()));
    }
    let more = if m.facts.0 == key { &m.facts.1[..] } else { &[] };
    let all = || lines.iter().map(|(k, x)| (*k, x)).chain(more.iter().map(|(k, x)| (k.as_str(), x)));
    // As wide as the longest of them needs, if that leaves enough for what they say.
    let left = all().map(|(k, _)| v.p.measure(k, 12.5, 400)).fold(70.0, f32::max).min(a.w * 0.5).ceil();
    // The last ones are left out where there is no room: all of them are under the button.
    for (k, x) in all() {
        if a.h < 22.0 {
            break;
        }
        let r = a.cut_top(22.0);
        v.text(k, rect(r.x, r.y, left + 1.0, r.h), 12.5, 400, c.dim);
        v.text(x, rect(r.x + left + 10.0, r.y, r.w - left - 10.0, r.h), 12.5, 400, c.text);
    }
    let mut k = keys;
    v.button(k.cut_top(42.0), tr("Open"), true, Hit::Open);
    k.cut_top(10.0);
    v.button(k.cut_top(42.0), tr("Pin to the bar"), false, Hit::Pin);
    k.cut_top(10.0);
    v.button(k.cut_top(42.0), tr("Properties"), false, Hit::Properties);
}

/// `8 ficheiros, 1 selecionado, 248 KB`
fn count(list: &[Entry], chosen: impl Fn(&Entry) -> bool) -> String {
    let mut s = files_word(list.len());
    let (n, size) = list.iter().filter(|e| chosen(e)).fold((0u64, 0), |a, e| (a.0 + 1, a.1 + if e.folder { 0 } else { e.size }));
    if n > 0 {
        s += &format!(", {}", if n == 1 { tr("1 selected").to_string() } else { tr("{} selected").replace("{}", &n.to_string()) });
        if size > 0 {
            s += &format!(", {}", bytes(size));
        }
    }
    s
}
fn foot(v: &mut V, a: Rect) {
    let (m, c) = (v.m, v.c);
    let mut a = a.inset(8.0, 0.0);
    if let Some(b) = m.busy.as_ref().filter(|b| !b.what.is_empty()) {
        let k = a.cut_right(90.0);
        v.button(k.center(k.w, 28.0), tr("Cancel"), false, Hit::Stop);
        a.cut_right(12.0);
        v.end(&format!("{:.0} %", b.part * 100.0), a.cut_right(44.0), 13.0, 400, c.dim);
        a.cut_right(12.0);
        let w = (v.p.measure(&b.what, 13.0, 400) + 14.0).min(a.w * 0.6);
        v.text(&b.what, a.cut_left(w), 13.0, 400, c.text);
        let line = a.center(a.w, 6.0);
        v.p.fill(line, 3.0, c.track);
        v.p.fill(rect(line.x, line.y, line.w * b.part.clamp(0.0, 1.0), 6.0), 3.0, c.accent);
        return;
    }
    if let Some(n) = &m.note {
        if !m.undo.is_empty() && !n.bad {
            let w = v.p.measure(tr("Undo"), 13.0, 600) + 30.0;
            let k = a.cut_right(w);
            v.button(k.center(k.w, 28.0), tr("Undo"), false, Hit::Undo);
            a.cut_right(12.0);
        }
        v.text(&n.text, a, 13.0, 400, if n.bad { c.warn } else { c.text });
        return;
    }
    let t = m.t();
    if t.mode != Mode::Two {
        let p = t.place();
        v.text(&count(m.list(&p.at), |e| p.picks.has(&e.name)), a, SMALL, 400, c.dim);
    }
}
