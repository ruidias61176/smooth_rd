//! Screenshots: what the files are called, choosing a part of the screen, making a part unreadable.
//!
//! How it behaves follows Lightscreen by Christian Kaiser (GPL 2 or later), whose area mode is based on
//! KSnapshot by Luca Gugelmann. This is written anew.

/// `rd.7` after `rd.6.png`: one more than the highest number there is, whatever the kind of file.
pub fn next_name<'a>(prefix: &str, names: impl Iterator<Item = &'a str>) -> String {
    let start = prefix.to_lowercase();
    let highest = names
        .filter_map(|n| {
            let n = n.to_lowercase();
            n.rsplit_once('.')?.0.strip_prefix(&start)?.parse::<u32>().ok()
        })
        .max();
    format!("{prefix}{}", highest.unwrap_or(0).saturating_add(1))
}
/// Without what Windows does not allow in the name of a file.
pub fn clean_prefix(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c)).take(60).collect::<String>().trim_start().into()
}

/// Pixels from `x0` up to, but without, `x1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}
impl Area {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Area {
        Area { x0: x, y0: y, x1: x + w, y1: y + h }
    }
    /// Two corners in any order.
    fn between(a: (i32, i32), b: (i32, i32)) -> Area {
        Area { x0: a.0.min(b.0), y0: a.1.min(b.1), x1: a.0.max(b.0), y1: a.1.max(b.1) }
    }
    pub fn w(&self) -> i32 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> i32 {
        self.y1 - self.y0
    }
    pub fn has(&self, x: i32, y: i32) -> bool {
        (self.x0..self.x1).contains(&x) && (self.y0..self.y1).contains(&y)
    }
    fn holds(&self, o: &Area) -> bool {
        self.x0 <= o.x0 && self.y0 <= o.y0 && self.x1 >= o.x1 && self.y1 >= o.y1
    }
    /// What both have; `None` when that is nothing.
    pub fn both(&self, o: &Area) -> Option<Area> {
        let a = Area { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) };
        (a.w() > 0 && a.h() > 0).then_some(a)
    }
    fn moved(&self, x: i32, y: i32) -> Area {
        Area { x0: self.x0 + x, y0: self.y0 + y, x1: self.x1 + x, y1: self.y1 + y }
    }
}

/// What the pointer has hold of. For an edge or a corner: left, top, right, bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    New,
    Move,
    Edge(bool, bool, bool, bool),
    /// A part to be made unreadable.
    Cover,
}
#[derive(Clone, Copy, Debug)]
struct Drag {
    grip: Grip,
    from: (i32, i32),
    /// The area when it began.
    was: Area,
}

/// Choosing a part of a picture with the mouse.
#[derive(Clone, Debug)]
pub struct Select {
    whole: Area,
    /// How far from an edge it can still be taken hold of.
    reach: i32,
    pub area: Option<Area>,
    drag: Option<Drag>,
    pub covering: bool,
    pub covers: Vec<Area>,
    /// The one being drawn.
    pub cover: Option<Area>,
}
impl Select {
    /// Less than this is a slip of the hand.
    const LEAST: i32 = 3;

    pub fn new(w: i32, h: i32, reach: i32) -> Select {
        Select { whole: Area::new(0, 0, w, h), reach, area: None, drag: None, covering: false, covers: vec![], cover: None }
    }
    pub fn dragging(&self) -> Option<Grip> {
        self.drag.map(|d| d.grip)
    }
    pub fn grip(&self, x: i32, y: i32) -> Grip {
        let Some(a) = self.area else { return Grip::New };
        if self.covering && a.has(x, y) {
            return Grip::Cover;
        }
        let k = self.reach;
        let near = Area { x0: a.x0 - k, y0: a.y0 - k, x1: a.x1 + k, y1: a.y1 + k };
        if !near.has(x, y) {
            return Grip::New;
        }
        // In a small one the middle has to remain, or it could not be moved.
        let (kx, ky) = (k.min(a.w() / 4), k.min(a.h() / 4));
        let (l, t) = (x < a.x0 + kx, y < a.y0 + ky);
        let (r, b) = (!l && x >= a.x1 - kx, !t && y >= a.y1 - ky);
        if l || t || r || b {
            Grip::Edge(l, t, r, b)
        } else {
            Grip::Move
        }
    }
    pub fn press(&mut self, x: i32, y: i32) {
        let (x, y) = self.inside(x, y);
        let grip = self.grip(x, y);
        if grip == Grip::New {
            self.area = None;
            self.covers.clear();
        }
        self.drag = Some(Drag { grip, from: (x, y), was: self.area.unwrap_or(Area::new(x, y, 0, 0)) });
    }
    pub fn drag(&mut self, x: i32, y: i32) {
        let Some(d) = self.drag else { return };
        let (x, y) = self.inside(x, y);
        let (dx, dy) = (x - d.from.0, y - d.from.1);
        match d.grip {
            Grip::New => self.area = Some(Area::between(d.from, (x, y))),
            Grip::Cover => self.cover = Area::between(d.from, (x, y)).both(&d.was),
            Grip::Move => self.area = Some(self.held(d.was, dx, dy)),
            Grip::Edge(l, t, r, b) => {
                let w = d.was;
                let to = |on: bool, v: i32, by: i32| if on { v + by } else { v };
                let a = Area::between((to(l, w.x0, dx), to(t, w.y0, dy)), (to(r, w.x1, dx), to(b, w.y1, dy)));
                self.area = a.both(&self.whole).or(self.area);
            }
        }
    }
    /// `true` when there is something new to make unreadable.
    pub fn release(&mut self) -> bool {
        let Some(d) = self.drag.take() else { return false };
        if self.area.is_some_and(|a| a.w() < Self::LEAST || a.h() < Self::LEAST) {
            self.area = None;
        }
        let new = self.cover.take().filter(|c| d.grip == Grip::Cover && c.w() >= Self::LEAST && c.h() >= Self::LEAST);
        self.covers.extend(new);
        new.is_some()
    }
    /// With the arrow keys: move it, or its lower right corner.
    pub fn nudge(&mut self, dx: i32, dy: i32, size: bool) {
        let Some(a) = self.area.filter(|_| self.drag.is_none()) else { return };
        self.area = Some(if size {
            let far = |v: i32, least: i32, most: i32| v.max(least + Self::LEAST).min(most);
            Area { x1: far(a.x1 + dx, a.x0, self.whole.x1), y1: far(a.y1 + dy, a.y0, self.whole.y1), ..a }
        } else {
            self.held(a, dx, dy)
        });
    }
    fn inside(&self, x: i32, y: i32) -> (i32, i32) {
        (x.clamp(0, self.whole.x1), y.clamp(0, self.whole.y1))
    }
    /// Moved, but not out of the picture.
    fn held(&self, a: Area, dx: i32, dy: i32) -> Area {
        a.moved(dx.clamp(-a.x0, self.whole.x1 - a.x1), dy.clamp(-a.y0, self.whole.y1 - a.y1))
    }
}

/// Where the buttons go: below the area, above it, or in its corner, but on one of the screens.
pub fn place(w: i32, h: i32, gap: i32, a: Area, screens: &[Area]) -> Area {
    let x = a.x1 - w;
    let tries = [(x, a.y1 + gap), (a.x0, a.y1 + gap), (x, a.y0 - gap - h), (a.x0, a.y0 - gap - h), (x - gap, a.y1 - gap - h)].map(|(x, y)| Area::new(x, y, w, h));
    tries.into_iter().find(|t| screens.iter().any(|s| s.holds(t))).unwrap_or_else(|| {
        // Wherever it is, it must be possible to reach it.
        let s = screens.iter().find(|s| s.both(&a).is_some()).or(screens.first()).copied().unwrap_or(a);
        Area::new((a.x1 - w).clamp(s.x0, (s.x1 - w).max(s.x0)), (a.y1 - h).clamp(s.y0, (s.y1 - h).max(s.y0)), w, h)
    })
}

/// Make a part unreadable for good. Blocks are bigger than letters, and their colours rounded, because
/// a mere blur can be turned back into the text it was.
pub fn hide(bgra: &mut [u8], w: usize, a: Area) {
    const BLOCK: usize = 24;
    let h = bgra.len() / (w * 4).max(1);
    let Some(a) = a.both(&Area::new(0, 0, w as i32, h as i32)) else { return };
    let (x0, y0, x1, y1) = (a.x0 as usize, a.y0 as usize, a.x1 as usize, a.y1 as usize);
    // No narrow ones at the end: they would show what is under them.
    let cuts = |from: usize, to: usize| {
        let n = ((to - from) / BLOCK).max(1);
        (0..n).map(move |i| (from + (to - from) * i / n, from + (to - from) * (i + 1) / n))
    };
    for (by, ey) in cuts(y0, y1) {
        for (bx, ex) in cuts(x0, x1) {
            let mut sum = [0u32; 3];
            for y in by..ey {
                for p in bgra[(y * w + bx) * 4..(y * w + ex) * 4].as_chunks::<4>().0 {
                    (0..3).for_each(|i| sum[i] += p[i] as u32);
                }
            }
            let n = ((ex - bx) * (ey - by)) as u32;
            let c = sum.map(|s| (s / n) as u8 & 0xe0 | 0x10);
            for y in by..ey {
                for p in bgra[(y * w + bx) * 4..(y * w + ex) * 4].as_chunks_mut::<4>().0 {
                    p[..3].copy_from_slice(&c);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        let n = |v: &[&str]| next_name("rd.", v.iter().copied());
        assert_eq!(n(&["rd.1.png", "rd.6.png", "rd.3.jpg", "Dropbox", "rd.final.png", "xrd.90.png", "rd.8"]), "rd.7");
        assert_eq!(n(&["RD.10.PNG", "rd.9.png"]), "rd.11");
        assert_eq!(n(&[]), "rd.1");
        assert_eq!(next_name("", ["4.png", "a.png"].into_iter()), "5");
        assert_eq!(clean_prefix(r#" a\b:c*"rd. "#), "abcrd. ");
    }
    const A: Area = Area { x0: 100, y0: 50, x1: 300, y1: 150 };
    fn chosen() -> Select {
        let mut s = Select::new(1000, 500, 8);
        s.press(300, 150);
        s.drag(100, 50);
        s.release();
        assert_eq!(s.area, Some(A), "drawn from the lower right");
        s
    }
    #[test]
    fn moves_and_stays_inside() {
        let mut s = chosen();
        assert_eq!(s.grip(200, 100), Grip::Move);
        s.press(200, 100);
        s.drag(-500, 5000);
        assert_eq!(s.area, Some(Area::new(0, 350, 200, 100).moved(0, 50)));
        s.release();
        s.nudge(-5, 5, false);
        assert_eq!(s.area.map(|a| (a.x0, a.y1)), Some((0, 500)));
        s.nudge(-5000, -10, true);
        assert_eq!(s.area.map(|a| (a.w(), a.h())), Some((3, 90)));
    }
    #[test]
    fn edges() {
        let mut s = chosen();
        assert_eq!(s.grip(98, 52), Grip::Edge(true, true, false, false));
        assert_eq!(s.grip(305, 100), Grip::Edge(false, false, true, false));
        s.press(300, 100);
        s.drag(420, 400);
        s.release();
        assert_eq!(s.area, Some(Area { x1: 420, ..A }), "only the right one");
        // Over the opposite edge.
        s.press(420, 100);
        s.drag(40, 100);
        s.release();
        assert_eq!(s.area, Some(Area { x0: 40, x1: 100, ..A }));
    }
    #[test]
    fn a_click_is_no_area() {
        let mut s = chosen();
        s.press(800, 400);
        s.drag(801, 401);
        s.release();
        assert_eq!(s.area, None);
    }
    #[test]
    fn covers_belong_to_the_area() {
        let mut s = chosen();
        s.covering = true;
        s.press(290, 60);
        s.drag(900, 90);
        assert!(s.release());
        assert_eq!((s.covers.clone(), s.area), (vec![Area { x0: 290, y0: 60, x1: 300, y1: 90 }], Some(A)));
        s.press(150, 100);
        assert!(!s.release(), "a click covers nothing");
        s.press(700, 400);
        assert!(s.covers.is_empty(), "a new area begins without any");
    }
    #[test]
    fn buttons_can_always_be_reached() {
        let screens = [Area::new(0, 0, 500, 500), Area::new(500, 0, 500, 400)];
        let p = |a| place(120, 40, 8, a, &screens);
        assert_eq!(p(A), Area::new(180, 158, 120, 40));
        assert_eq!(p(Area::new(100, 300, 300, 200)), Area::new(280, 252, 120, 40), "above");
        assert_eq!(p(Area::new(0, 0, 500, 500)), Area::new(372, 452, 120, 40), "in the corner");
        for a in [Area::new(0, 0, 1000, 500), Area::new(998, 0, 2, 2), Area::new(0, 0, 3, 500), Area::new(495, 396, 10, 4)] {
            assert!(screens.iter().any(|s| s.holds(&p(a))), "{a:?}");
        }
    }
    #[test]
    fn hidden_is_gone() {
        // Two different texts, as far as a picture knows: they must look the same afterwards.
        let text = |k: usize| -> Vec<u8> { (0..60 * 40).flat_map(|i| if (i + k).is_multiple_of(3) { [0, 0, 0, 255] } else { [255, 255, 255, 255] }).collect() };
        let (mut a, mut b) = (text(1), text(2));
        let part = Area::new(5, 5, 50, 30);
        assert!(a != b);
        let edge = a[..60 * 4 * 5].to_vec();
        hide(&mut a, 60, part);
        hide(&mut b, 60, part);
        let inside = |v: &[u8]| (5..35).flat_map(|y| v[(y * 60 + 5) * 4..(y * 60 + 55) * 4].to_vec()).collect::<Vec<u8>>();
        assert!(inside(&a) == inside(&b));
        assert!(a[..60 * 4 * 5] == edge, "nothing else has changed");
        hide(&mut a, 60, Area::new(-10, 30, 500, 500));
    }
}
