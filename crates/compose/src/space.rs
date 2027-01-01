//! Windows as cards in space: where they are, how they get somewhere else, and what of that the eye sees.
//! Only numbers; `stage` hands them to Windows.
//!
//! From "Windows All-in-One Utility" by rafatahmed210907 (GPL-3.0), which is based on Smooth.
use smooth_motion::{Animated, Spring};
use std::time::{Duration, Instant};

/// Who looks: at the middle of a screen of this size, in pixels, from `far` in front of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub w: f32,
    pub h: f32,
    pub far: f32,
}

/// Where the middle of a card is, from the middle of the screen, in pixels. `z` goes away from the eye.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Around the upright axis, in radians. More than 0 takes the right side away from the eye.
    pub turn: f32,
    pub size: f32,
    /// How much of it can be seen, how dark it is, and how strong what it leaves around it: its shadow, or on a floor its
    /// reflection. 0 to 1.
    pub show: f32,
    pub shade: f32,
    pub mirror: f32,
}

type Eight = [f32; 8];
/// From here on the numbers are shares, not places.
const SHARES: usize = 5;

impl Pose {
    /// On the screen itself, as a window is.
    pub const fn flat(x: f32, y: f32) -> Pose {
        Pose { x, y, z: 0.0, turn: 0.0, size: 1.0, show: 1.0, shade: 0.0, mirror: 0.0 }
    }
    pub fn unseen(self) -> Pose {
        Pose { show: 0.0, mirror: 0.0, ..self }
    }
    fn all(&self) -> Eight {
        [self.x, self.y, self.z, self.turn, self.size, self.show, self.shade, self.mirror]
    }
    fn of(v: &Eight) -> Pose {
        Pose { x: v[0], y: v[1], z: v[2], turn: v[3], size: v[4], show: v[5], shade: v[6], mirror: v[7] }
    }
    /// For rows of points of the card, its middle being 0, to the screen, its upper left corner being 0.
    pub fn matrix(&self, c: &Camera) -> [[f32; 4]; 4] {
        lay(&self.all(), &[0.0; 8], c).0
    }
    /// The corners of a card of this size on the screen, from the upper left one around.
    pub fn corners(&self, c: &Camera, (w, h): (f32, f32)) -> [(f32, f32); 4] {
        let m = self.matrix(c);
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(u, v): (f32, f32)| {
            let (u, v) = (u * w / 2.0, v * h / 2.0);
            let k = u * m[0][3] + v * m[1][3] + m[3][3];
            ((u * m[0][0] + v * m[1][0] + m[3][0]) / k, (u * m[0][1] + v * m[1][1] + m[3][1]) / k)
        })
    }
}

/// Is a point inside this shape without dents?
pub fn inside(q: &[(f32, f32); 4], x: f32, y: f32) -> bool {
    let side = |i: usize| {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0) >= 0.0
    };
    (0..4).all(side)
}

/// The matrix, and how fast each part of it changes while the numbers change this fast.
fn lay(p: &Eight, v: &Eight, c: &Camera) -> ([[f32; 4]; 4], [[f32; 4]; 4]) {
    let (sin, cos) = p[3].sin_cos();
    // What a step along the card is across the screen, and away from the eye.
    let (across, away) = (p[4] * cos, p[4] * sin);
    let (dacross, daway) = (v[4] * cos - p[4] * sin * v[3], v[4] * sin + p[4] * cos * v[3]);
    let (cx, cy, f) = (c.w / 2.0, c.h / 2.0, 1.0 / c.far);
    let put = |x: f32, y: f32, z: f32, across: f32, away: f32, size: f32, one: f32| {
        let w = one + z * f;
        let u = away * f;
        [[across + cx * u, cy * u, away, u], [0.0, size, 0.0, 0.0], [0.0, 0.0, one, 0.0], [x + cx * w, y + cy * w, z, w]]
    };
    (put(p[0], p[1], p[2], across, away, p[4], 1.0), put(v[0], v[1], v[2], dacross, daway, v[4], 0.0))
}

/// The parts of the matrix that move, row and column.
pub(crate) const PARTS: [(usize, usize); 9] = [(0, 0), (0, 1), (0, 2), (0, 3), (1, 1), (3, 0), (3, 1), (3, 2), (3, 3)];

/// A card on its way.
#[derive(Clone, Copy)]
pub struct Way([Animated; 8]);

impl Way {
    pub fn at(p: Pose) -> Way {
        Way(p.all().map(Animated::new))
    }
    /// What can be seen of it follows sooner than the card itself, and never swings.
    pub fn go(&mut self, now: Instant, to: Pose, on: Option<Spring>) {
        let soft = on.map(|s| Spring::new(s.omega * 1.35, 1.0));
        for (i, (a, to)) in self.0.iter_mut().zip(to.all()).enumerate() {
            a.go(now, to, if i < SHARES { on } else { soft });
        }
    }
    /// The same place and speed, but not to be seen.
    pub fn hidden(mut self) -> Way {
        self.0[5].set(0.0);
        self.0[7].set(0.0);
        self
    }
    fn sample(&self, now: Instant) -> (Eight, Eight) {
        let v = self.0.each_ref().map(|a| a.at(now));
        let mut out = (v.map(|x| x.0), v.map(|x| x.1));
        for i in SHARES..8 {
            if !(0.0..=1.0).contains(&out.0[i]) {
                (out.0[i], out.1[i]) = (out.0[i].clamp(0.0, 1.0), 0.0);
            }
        }
        out
    }
    pub fn pose(&self, now: Instant) -> Pose {
        Pose::of(&self.sample(now).0)
    }
    pub fn target(&self) -> Pose {
        Pose::of(&self.0.each_ref().map(|a| a.target()))
    }
    /// How long until it is there, for all the eye can tell.
    pub fn left(&self, now: Instant) -> Duration {
        let near = [0.25, 0.25, 0.5, 0.0004, 0.0003, 0.004, 0.004, 0.004];
        self.0.iter().zip(near).map(|(a, eps)| a.left(now, eps)).max().unwrap_or_default()
    }
    /// How long until nothing of it can be seen, when it is on its way there.
    fn unseen_in(&self, now: Instant) -> Duration {
        self.0[5].left(now, 0.008)
    }
    pub(crate) fn moves(&self, now: Instant) -> bool {
        self.0[..SHARES].iter().any(|a| !a.settled(now))
    }
    /// The nine parts of the matrix from now on.
    pub(crate) fn curves(&self, now: Instant, c: &Camera) -> [Curve; 9] {
        let times = beats(self.end(now));
        let laid: Vec<_> = times
            .iter()
            .map(|t| {
                let (p, v) = self.sample(now + Duration::from_secs_f32(*t));
                lay(&p, &v, c)
            })
            .collect();
        let last = self.target().matrix(c);
        PARTS.map(|(r, k)| Curve::through(times.iter().zip(&laid).map(|(t, (m, d))| (*t, m[r][k], d[r][k])), last[r][k]))
    }
    /// One of the shares: 5 is `show`, 6 `shade`, 7 `mirror`. `None` while it rests.
    pub(crate) fn share(&self, now: Instant, i: usize) -> std::result::Result<Curve, f32> {
        let a = &self.0[i];
        if a.settled(now) {
            return Err(a.target());
        }
        let times = beats(self.end(now));
        Ok(Curve::through(
            times.iter().map(|t| {
                let (p, v) = self.sample(now + Duration::from_secs_f32(*t));
                (*t, p[i], v[i])
            }),
            a.target(),
        ))
    }
    fn end(&self, now: Instant) -> f32 {
        self.left(now).as_secs_f32().max(0.02)
    }
}

const BEATS: usize = 14;
/// When to look at a movement of this length: more often at its beginning, where most happens.
fn beats(end: f32) -> Vec<f32> {
    (0..=BEATS).map(|i| end * (i as f32 / BEATS as f32).powf(1.4)).collect()
}

/// A movement in pieces, each a cubic: when it begins, and its four factors from the constant up.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub pieces: Vec<(f32, [f32; 4])>,
    pub end: f32,
    pub last: f32,
}
impl Curve {
    /// Through these values with these slopes. `(time, value, slope)`.
    fn through(points: impl Iterator<Item = (f32, f32, f32)>, last: f32) -> Curve {
        let all: Vec<_> = points.collect();
        let pieces = all
            .windows(2)
            .map(|w| {
                let ((t0, a, va), (t1, b, vb)) = (w[0], w[1]);
                let d = t1 - t0;
                (t0, [a, va, (3.0 * (b - a) / d - 2.0 * va - vb) / d, (2.0 * (a - b) / d + va + vb) / (d * d)])
            })
            .collect();
        Curve { pieces, end: all.last().map_or(0.0, |p| p.0), last }
    }
    /// From one value to another without a jerk, after a while.
    pub fn soft(from: f32, to: f32, after: f32, time: f32) -> Curve {
        let d = to - from;
        let rest = (after > 0.0).then_some((0.0, [from, 0.0, 0.0, 0.0]));
        let pieces = rest.into_iter().chain([(after, [from, 0.0, 3.0 * d / (time * time), -2.0 * d / (time * time * time)])]).collect();
        Curve { pieces, end: after + time, last: to }
    }
    pub fn value(&self, t: f32) -> f32 {
        if t >= self.end {
            return self.last;
        }
        let Some((t0, k)) = self.pieces.iter().rev().find(|p| p.0 <= t).or(self.pieces.first()) else { return self.last };
        let t = (t - t0).max(0.0);
        k[0] + t * (k[1] + t * (k[2] + t * k[3]))
    }
}

/// Which of these numbers can stay where they are while the others are taken out and put in elsewhere, so that all are
/// in rising order: as many as possible.
pub fn stay(order: &[usize]) -> Vec<bool> {
    let mut best: Vec<(usize, Option<usize>)> = vec![];
    for i in 0..order.len() {
        let before = (0..i).filter(|j| order[*j] < order[i]).max_by_key(|j| best[*j].0);
        best.push((before.map_or(1, |j| best[j].0 + 1), before));
    }
    let mut out = vec![false; order.len()];
    let mut at = (0..order.len()).max_by_key(|i| best[*i].0);
    while let Some(i) = at {
        out[i] = true;
        at = best[i].1;
    }
    out
}

/// A window that is to be there.
#[derive(Clone, Copy, Debug)]
pub struct Want {
    pub source: isize,
    /// As large as it is on the screen, and how round its corners are there.
    pub size: (f32, f32),
    pub round: f32,
    /// How far its picture is behind the invisible edges it has to the left and above.
    pub hidden: (f32, f32),
    pub to: Pose,
    /// Where it comes from if it is not there yet.
    pub from: Pose,
    /// It does not go there itself: it leaves to the first place, and comes in again from the second.
    pub jump: Option<(Pose, Pose)>,
    /// Paint something under the picture, as there may be none.
    pub blank: bool,
}

/// How cards change places in front of each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cross {
    /// One is in both places for a moment, and one of the two fades.
    Dissolve,
    /// All at once, after this time: when nobody can see it.
    After(Duration),
}

pub struct Card<F> {
    pub id: u64,
    pub source: isize,
    pub size: (f32, f32),
    pub way: Way,
    /// On its way out, and when nothing of it is left.
    pub gone: Option<Instant>,
    /// What it looks like.
    pub face: F,
}

/// All cards, from the front to the back.
pub struct Deck<F> {
    pub cards: Vec<Card<F>>,
    next: u64,
    /// The order that comes later.
    later: Option<(Instant, Vec<u64>)>,
}
impl<F> Default for Deck<F> {
    fn default() -> Self {
        Deck { cards: vec![], next: 1, later: None }
    }
}

impl<F> Deck<F> {
    /// Exactly these windows, the first in front. `exits`: where those go that are not among them; the others just fade.
    /// `make` gives a card its face. That takes the longest, so `clock` is asked only after it.
    pub fn arrange<E>(
        &mut self,
        wants: &[Want],
        exits: &[(isize, Pose)],
        on: Option<Spring>,
        cross: Cross,
        mut make: impl FnMut(&Want) -> Result<F, E>,
        clock: impl FnOnce() -> Instant,
    ) -> Result<(), E> {
        // Who has to change places with others?
        let places: Vec<(u64, usize)> = self.cards.iter().filter(|c| c.gone.is_none()).filter_map(|c| Some((c.id, wants.iter().position(|w| w.source == c.source && w.jump.is_none())?))).collect();
        let keeps = stay(&places.iter().map(|p| p.1).collect::<Vec<_>>());
        let swaps: Vec<u64> = places.iter().zip(keeps).filter(|(_, k)| !k && cross == Cross::Dissolve && on.is_some()).map(|(p, _)| p.0).collect();
        let mut fresh: Vec<Option<Card<F>>> = vec![];
        for w in wants {
            let old = self.cards.iter().find(|c| c.gone.is_none() && c.source == w.source);
            let again = old.is_none_or(|c| w.jump.is_some() && on.is_some() || swaps.contains(&c.id) || c.size != w.size);
            fresh.push(if again {
                self.next += 1;
                Some(Card { id: self.next, source: w.source, size: w.size, way: Way::at(w.jump.map_or(w.from, |j| j.1)), gone: None, face: make(w)? })
            } else {
                None
            });
        }
        let now = clock();
        // Those that leave, and the old halves of those that are in two places for a moment.
        for c in self.cards.iter_mut().filter(|c| c.gone.is_none()) {
            let want = wants.iter().position(|w| w.source == c.source);
            let to = match want {
                Some(i) if fresh[i].is_none() => continue,
                Some(i) => wants[i].jump.map_or(wants[i].to, |j| j.0),
                None => exits.iter().find(|e| e.0 == c.source).map_or_else(|| Pose { size: c.way.target().size * 0.92, ..c.way.target() }, |e| e.1),
            };
            // The new half goes on from where this one is.
            if let Some(card) = want.filter(|i| wants[*i].jump.is_none()).and_then(|i| fresh[i].as_mut()) {
                card.way = c.way.hidden();
            }
            c.way.go(now, to.unseen(), on);
            c.gone = Some(now + c.way.unseen_in(now));
        }
        // Whoever stays keeps the place among those that leave.
        let mut cursor = 0;
        let mut order = vec![];
        for (w, new) in wants.iter().zip(fresh) {
            let i = match new {
                Some(card) => {
                    let at = if cross == Cross::Dissolve { cursor } else { self.cards.len() };
                    self.cards.insert(at, card);
                    at
                }
                None => self.cards.iter().position(|c| c.gone.is_none() && c.source == w.source).unwrap_or(0),
            };
            self.cards[i].way.go(now, w.to, on);
            order.push(self.cards[i].id);
            cursor = i + 1;
        }
        self.later = None;
        match cross {
            Cross::After(t) if on.is_some() => self.later = Some((now + t, order)),
            _ if on.is_none() => {
                self.cards.retain(|c| c.gone.is_none());
                self.sort(&order);
            }
            _ => {}
        }
        Ok(())
    }
    fn sort(&mut self, order: &[u64]) {
        self.cards.sort_by_key(|c| order.iter().position(|id| *id == c.id).unwrap_or(usize::MAX));
    }
    /// Take away what has gone; `true` when the list has changed.
    pub fn tidy(&mut self, now: Instant) -> bool {
        let before = self.cards.len();
        self.cards.retain(|c| c.gone.is_none_or(|t| t > now));
        let due = self.later.take_if(|(t, _)| *t <= now);
        if let Some((_, order)) = &due {
            self.sort(order);
        }
        due.is_some() || before != self.cards.len()
    }
    /// When to tidy up again.
    pub fn next(&self) -> Option<Instant> {
        self.cards.iter().filter_map(|c| c.gone).chain(self.later.as_ref().map(|o| o.0)).min()
    }
    /// Until those that stay are where they belong.
    pub fn left(&self, now: Instant) -> Duration {
        self.cards.iter().filter(|c| c.gone.is_none()).map(|c| c.way.left(now)).max().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: Camera = Camera { w: 1920.0, h: 1080.0, far: 1824.0 };
    const TILTED: Pose = Pose { x: 200.0, y: 40.0, z: 100.0, turn: 0.5, size: 0.5, show: 1.0, shade: 0.1, mirror: 0.0 };

    #[test]
    fn a_flat_card_lies_where_the_window_is() {
        // 800 × 600 at 100, 50.
        let p = Pose::flat(100.0 + 400.0 - 960.0, 50.0 + 300.0 - 540.0);
        let q = p.corners(&EYE, (800.0, 600.0));
        for (a, b) in q.iter().zip([(100.0, 50.0), (900.0, 50.0), (900.0, 650.0), (100.0, 650.0)]) {
            assert!((a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01, "{q:?}");
        }
        assert_eq!(p.matrix(&EYE)[0][3], 0.0);
    }

    #[test]
    fn what_turns_away_gets_smaller() {
        let q = TILTED.corners(&EYE, (1600.0, 900.0));
        let (left, right) = (q[3].1 - q[0].1, q[2].1 - q[1].1);
        assert!(left > right * 1.2, "the right side is further away: {left} {right}");
        assert!(inside(&q, (q[0].0 + q[2].0) / 2.0, (q[0].1 + q[2].1) / 2.0));
        assert!(!inside(&q, q[0].0 - 1.0, q[0].1) && !inside(&q, 0.0, 0.0));
    }

    #[test]
    fn the_curves_are_the_way() {
        let t0 = Instant::now();
        for zeta in [0.78, 1.0] {
            let mut w = Way::at(Pose::flat(-300.0, 120.0));
            w.go(t0, TILTED, Some(Spring::new(15.0, zeta)));
            // Again from the middle of it, with whatever speed it has then.
            let mid = t0 + Duration::from_millis(85);
            for (now, to) in [(t0, TILTED), (mid, Pose { x: -700.0, turn: -1.0, ..TILTED })] {
                w.go(now, to, Some(Spring::new(15.0, zeta)));
                let curves = w.curves(now, &EYE);
                for ms in (0..900).step_by(7) {
                    let t = now + Duration::from_millis(ms);
                    let m = w.pose(t).matrix(&EYE);
                    let mut got = m;
                    for (c, (r, k)) in curves.iter().zip(PARTS) {
                        got[r][k] = c.value(ms as f32 / 1000.0);
                    }
                    // What counts is where the corners are on the screen.
                    let corner = |m: &[[f32; 4]; 4]| {
                        let (u, v) = (800.0, -450.0);
                        let k = u * m[0][3] + m[3][3];
                        ((u * m[0][0] + m[3][0]) / k, (u * m[0][1] + v * m[1][1] + m[3][1]) / k)
                    };
                    let (a, b) = (corner(&m), corner(&got));
                    assert!((a.0 - b.0).abs() < 1.6 && (a.1 - b.1).abs() < 1.6, "{zeta} {ms}: {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn a_new_target_does_not_make_it_jump() {
        let t0 = Instant::now();
        let mut w = Way::at(Pose::flat(0.0, 0.0));
        w.go(t0, TILTED, Some(Spring::new(22.0, 0.82)));
        let mid = t0 + Duration::from_millis(60);
        let (a, va) = w.sample(mid);
        w.go(mid, Pose::flat(-500.0, 0.0), Some(Spring::new(22.0, 0.82)));
        let (b, vb) = w.sample(mid);
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-2) && (va[0] - vb[0]).abs() < 1.0);
        w.go(mid, TILTED, None);
        assert_eq!(w.pose(mid), TILTED);
        assert!(w.left(mid).is_zero() && !w.moves(mid));
    }

    #[test]
    fn shares_stay_shares() {
        let t0 = Instant::now();
        let mut w = Way::at(TILTED);
        for i in 0..40u64 {
            let t = t0 + Duration::from_millis(i * 20);
            w.go(t, if i % 2 == 0 { TILTED.unseen() } else { TILTED }, Some(Spring::new(28.0, 0.7)));
            assert!((0.0..=1.0).contains(&w.pose(t).show));
            if let Ok(c) = w.share(t, 5) {
                assert!((0..50).all(|i| (-0.01..=1.01).contains(&c.value(i as f32 * 0.01))));
            }
        }
    }

    #[test]
    fn a_fade_waits_and_then_goes_softly() {
        let c = Curve::soft(1.0, 0.0, 0.1, 0.2);
        assert_eq!((c.value(0.0), c.value(0.09), c.value(0.4)), (1.0, 1.0, 0.0));
        assert!((c.value(0.2) - 0.5).abs() < 1e-4);
        assert_eq!(Curve::soft(0.0, 1.0, 0.0, 0.1).pieces.len(), 1);
    }

    #[test]
    fn as_few_as_possible_change_places() {
        assert_eq!(stay(&[0, 1, 2]), [true; 3]);
        assert_eq!(stay(&[1, 2, 3, 0]), [true, true, true, false]);
        assert_eq!(stay(&[3, 0, 1, 2]), [false, true, true, true]);
        assert_eq!(stay(&[]), Vec::<bool>::new());
        assert_eq!(stay(&[2, 1, 0]).iter().filter(|x| **x).count(), 1);
    }

    fn deck(order: &[isize]) -> Deck<()> {
        let mut d = Deck::default();
        d.arrange::<()>(&wants(order), &[], None, Cross::Dissolve, |_| Ok(()), Instant::now).unwrap();
        d
    }
    fn wants(order: &[isize]) -> Vec<Want> {
        let at = |i: usize| Pose::flat(i as f32 * -50.0, 0.0);
        order.iter().enumerate().map(|(i, s)| Want { source: *s, size: (800.0, 600.0), round: 0.0, hidden: (0.0, 0.0), to: at(i), from: at(i), jump: None, blank: false }).collect()
    }
    /// The windows from the front to the back; those that leave have a minus.
    fn seen(d: &Deck<()>) -> Vec<isize> {
        d.cards.iter().map(|c| if c.gone.is_some() { -c.source } else { c.source }).collect()
    }
    const ON: Option<Spring> = Some(Spring::new(22.0, 0.82));

    #[test]
    fn the_window_in_front_dissolves_to_the_back() {
        let mut d = deck(&[1, 2, 3, 4]);
        let t = Instant::now();
        let mut made = vec![];
        let make = |w: &Want| {
            made.push(w.source);
            Ok(())
        };
        d.arrange::<()>(&wants(&[2, 3, 4, 1]), &[], ON, Cross::Dissolve, make, || t).unwrap();
        assert_eq!(made, [1], "only one picture more");
        assert_eq!(seen(&d), [-1, 2, 3, 4, 1]);
        // Both halves are at the same place at any time, and together they are all there.
        for ms in [0, 40, 90, 200] {
            let t = t + Duration::from_millis(ms);
            let (a, b) = (d.cards[0].way.pose(t), d.cards[4].way.pose(t));
            assert!((a.x - b.x).abs() < 0.01 && (a.show + b.show - 1.0).abs() < 0.01, "{a:?} {b:?}");
        }
        assert!(!d.tidy(t));
        let end = d.next().unwrap();
        assert!(end < t + Duration::from_millis(400));
        assert!(d.tidy(end));
        assert_eq!((seen(&d), d.next()), (vec![2, 3, 4, 1], None));
    }

    #[test]
    fn the_first_flies_past_and_comes_in_at_the_back() {
        let mut d = deck(&[1, 2, 3]);
        let t = Instant::now();
        let mut next = wants(&[2, 3, 1]);
        let (out, back) = (Pose::flat(500.0, 0.0), Pose::flat(-150.0, 0.0).unseen());
        next[2].jump = Some((out, back));
        d.arrange::<()>(&next, &[], ON, Cross::Dissolve, |_| Ok(()), || t).unwrap();
        assert_eq!(seen(&d), [-1, 2, 3, 1]);
        assert_eq!((d.cards[0].way.target(), d.cards[3].way.pose(t)), (out.unseen(), back));
        // Again before that is over: the one that leaves goes on leaving.
        let t = t + Duration::from_millis(50);
        let mut next = wants(&[3, 1, 2]);
        next[2].jump = Some((out, back));
        d.arrange::<()>(&next, &[], ON, Cross::Dissolve, |_| Ok(()), || t).unwrap();
        assert_eq!(seen(&d), [-1, -2, 3, 1, 2]);
        // And back: from the end of the stack to its front.
        let mut next = wants(&[2, 3, 1]);
        next[0].jump = Some((back, out.unseen()));
        d.arrange::<()>(&next, &[], ON, Cross::Dissolve, |_| Ok(()), || t).unwrap();
        assert_eq!(seen(&d), [2, -1, -2, 3, 1, -2]);
    }

    #[test]
    fn the_order_can_change_later() {
        let mut d = deck(&[1, 2, 3]);
        let t = Instant::now();
        let soon = Duration::from_millis(80);
        d.arrange::<()>(&wants(&[2, 1, 3, 4]), &[], ON, Cross::After(soon), |_| Ok(()), || t).unwrap();
        assert_eq!(seen(&d), [1, 2, 3, 4]);
        assert_eq!(d.next(), Some(t + soon));
        assert!(!d.tidy(t) && d.tidy(t + soon));
        assert_eq!(seen(&d), [2, 1, 3, 4]);
    }

    #[test]
    fn a_window_that_closes_fades_and_nothing_moves_without_animations() {
        let mut d = deck(&[1, 2, 3]);
        let t = Instant::now();
        d.arrange::<()>(&wants(&[1, 3]), &[], ON, Cross::Dissolve, |_| Ok(()), || t).unwrap();
        assert_eq!(seen(&d), [1, -2, 3]);
        assert_eq!(d.cards[1].way.target().show, 0.0);
        let mut next = wants(&[3, 1]);
        next[1].jump = Some((Pose::flat(9.0, 9.0), Pose::flat(5.0, 5.0)));
        d.arrange::<()>(&next, &[], None, Cross::Dissolve, |_| Ok(()), || t).unwrap();
        assert_eq!((seen(&d), d.next(), d.left(t)), (vec![3, 1], None, Duration::ZERO));
        assert_eq!(d.cards[0].way.pose(t), next[0].to);
    }
}
