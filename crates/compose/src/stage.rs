//! A screen full of windows in space, with live pictures of them. All movement runs in the compositor of
//! Windows: it is told once where everything goes, and this thread sleeps until the next key.
//!
//! From "Windows All-in-One Utility" by rafatahmed210907 (GPL-3.0), which is based on Smooth.
use crate::space::{Camera, Card, Cross, Curve, Deck, Pose, Want, Way, PARTS};
use crate::thumbs::shared;
use crate::{Bitmap, Gfx, Painter};
use smooth_motion::{Animated, Spring};
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::System::Performance::QueryPerformanceCounter;
use windows_numerics::{Matrix3x2, Matrix4x4};

/// How much of the light a window gives comes back from the floor.
const GLOSS: f32 = 0.42;

struct Face {
    visual: IDCompositionVisual2,
    matrix: IDCompositionMatrixTransform3D,
    group: IDCompositionEffectGroup,
    dark: IDCompositionEffectGroup,
    /// The shadow or the reflection.
    mirror: Option<IDCompositionEffectGroup>,
    pictures: Vec<isize>,
}
impl Drop for Face {
    fn drop(&mut self) {
        for id in &self.pictures {
            unsafe {
                let _ = DwmUnregisterThumbnail(*id);
            }
        }
    }
}

/// Something that fades by itself.
struct Veil {
    visual: IDCompositionVisual2,
    group: IDCompositionEffectGroup,
    curve: Curve,
    since: Instant,
}
impl Veil {
    fn value(&self, now: Instant) -> f32 {
        self.curve.value(now.saturating_duration_since(self.since).as_secs_f32())
    }
    fn over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since).as_secs_f32() >= self.curve.end
    }
}

/// Something painted that lies in front of the windows.
struct Tag {
    slot: u8,
    veil: Veil,
    x: Animated,
}

pub struct Stage {
    win: HWND,
    gfx: Rc<Gfx>,
    dev: IDCompositionDesktopDevice,
    paint: IDCompositionSurfaceFactory,
    _target: IDCompositionTarget,
    root: Veil,
    back: Veil,
    hall: IDCompositionVisual2,
    /// What hides the end of the reflections.
    fog: Option<Veil>,
    front: IDCompositionVisual2,
    ink: IDCompositionSurface,
    shadow: Option<IDCompositionSurface>,
    camera: Camera,
    deck: Deck<Face>,
    tags: Vec<Tag>,
    leaving: Vec<Tag>,
    /// Windows that have a picture, but not as a visual.
    refused: Cell<usize>,
}
/// Once Windows has given one away, it can. What fails after that is the matter of a single window.
static GIVES: AtomicBool = AtomicBool::new(false);
/// Is this a Windows that has no pictures for us, or are there just windows without one? One window says nothing.
fn gives_none(gave: bool, refused: usize) -> bool {
    !gave && refused > 1
}

fn now_there() -> (Instant, i64) {
    let mut t = 0;
    let now = Instant::now();
    unsafe {
        let _ = QueryPerformanceCounter(&mut t);
    }
    (now, t)
}
fn scaled(kx: f32, ky: f32, x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 { M11: kx, M12: 0.0, M21: 0.0, M22: ky, M31: x, M32: y }
}
/// The size of what darkens a card. A single pixel, stretched that far, would run over the edges.
const INK: f32 = 32.0;
/// How far the shadow of a card reaches, as a share of its size.
const REACH: f32 = 0.075;

impl Stage {
    /// Fails where Windows does not give away live pictures as visuals.
    pub fn new(gfx: &Rc<Gfx>, win: isize, camera: Camera, shadow: f32) -> Result<Stage> {
        let win = HWND(win as _);
        shared().ok_or(Error::from(E_NOTIMPL))?;
        unsafe {
            let (dev, paint) = gfx.space()?;
            let target = dev.CreateTargetForHwnd(win, true)?;
            let root = veil(&dev, 1.0)?;
            target.SetRoot(&root.visual)?;
            let back = veil(&dev, 0.0)?;
            let (hall, front) = (dev.CreateVisual()?, dev.CreateVisual()?);
            // Turned edges would be stairs, and small pictures grain.
            hall.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
            hall.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            for v in [&back.visual, &hall, &front] {
                root.visual.AddVisual(v, false, None)?;
            }
            let ink = surface(gfx, &paint, (INK as u32, INK as u32), 1.0, |p| p.fill(p.area(), 0.0, Color::BLACK))?;
            let shadow = (shadow > 0.0).then(|| surface(gfx, &paint, (160, 100), 1.0, |p| soft(p, shadow))).transpose()?;
            Ok(Stage {
                win,
                gfx: gfx.clone(),
                dev,
                paint,
                _target: target,
                root,
                back,
                hall,
                fog: None,
                front,
                ink,
                shadow,
                camera,
                deck: Deck::default(),
                tags: vec![],
                leaving: vec![],
                refused: Cell::new(0),
            })
        }
    }

    /// How large the picture of a window is that Windows has.
    pub fn picture_size(&self, source: isize) -> Option<(f32, f32)> {
        unsafe {
            let id = DwmRegisterThumbnail(self.win, HWND(source as _)).ok()?;
            let size = DwmQueryThumbnailSourceSize(id);
            let _ = DwmUnregisterThumbnail(id);
            size.ok().filter(|s| s.cx > 0 && s.cy > 0).map(|s| (s.cx as f32, s.cy as f32))
        }
    }

    /// What is behind everything, painted at a fraction `k` of the size of the screen. With a floor, in pixels from the
    /// top, reflections end `deep` pixels below it.
    pub fn backdrop(&mut self, k: f32, floor: Option<(f32, f32)>, draw: impl Fn(&mut Painter)) -> Result<()> {
        let (w, h) = ((self.camera.w * k).ceil(), (self.camera.h * k).ceil());
        let zoom = 1.0 / k;
        unsafe {
            let s = surface(&self.gfx, &self.paint, (w as u32, h as u32), 1.0, |p| draw(p))?;
            let v = &self.back.visual;
            v.SetContent(&s)?;
            v.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            v.SetTransform2(&scaled(zoom, zoom, 0.0, 0.0))?;
            if let Some((floor, deep)) = floor {
                let top = (floor * k).floor();
                let rest = (h - top).max(1.0);
                // The same picture once more over the floor, clear at its beginning.
                let s = surface(&self.gfx, &self.paint, (w as u32, rest as u32), 1.0, |p| {
                    fade_in(p, deep * k, |p| p.inner(rect(0.0, -top, w, h), |p| draw(p)));
                })?;
                let fog = veil(&self.dev, 0.0)?;
                fog.visual.SetContent(&s)?;
                fog.visual.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
                fog.visual.SetTransform2(&scaled(zoom, zoom, 0.0, top * zoom))?;
                self.root.visual.AddVisual(&fog.visual, true, &self.hall)?;
                self.fog = Some(fog);
            }
        }
        Ok(())
    }

    /// Fade what is behind everything, and the end of the reflections.
    pub fn dim(&mut self, back: (f32, Duration, Duration), fog: (f32, Duration, Duration)) -> Result<()> {
        let at = now_there();
        self.back.fade(&self.dev, at, back)?;
        self.fog.as_mut().map_or(Ok(()), |f| f.fade(&self.dev, at, fog))
    }
    /// All of it, with the windows.
    pub fn vanish(&mut self, after: Duration, time: Duration) -> Result<()> {
        self.root.fade(&self.dev, now_there(), (0.0, after, time))?;
        self.commit()
    }

    /// See `Deck::arrange`. `blank` paints a card without a picture.
    pub fn arrange(&mut self, wants: &[Want], exits: &[(isize, Pose)], on: Option<Spring>, cross: Cross, blank: &dyn Fn(isize, &mut Painter)) -> Result<()> {
        let mut deck = std::mem::take(&mut self.deck);
        // Those that come nearer the middle get a reflection on their way.
        for c in deck.cards.iter_mut().filter(|c| c.gone.is_none()) {
            if let Some(w) = wants.iter().find(|w| w.source == c.source && w.to.mirror > 0.0) {
                let _ = self.shine(&mut c.face, w);
            }
        }
        let mut at = now_there();
        let done = deck.arrange(
            wants,
            exits,
            on,
            cross,
            |w| self.face(w, blank),
            || {
                at = now_there();
                at.0
            },
        );
        self.deck = deck;
        done?;
        // One that Windows will not move is put where it belongs. That a single one is missing is no reason to have none.
        let sent: Vec<Result<()>> = self.deck.cards.iter().map(|c| self.send(c, at.0, at.1).or_else(|_| self.put(c))).collect();
        if sent.iter().all(|r| r.is_err()) {
            sent.into_iter().collect::<Result<()>>()?;
        }
        self.stack()?;
        self.commit()
    }
    /// A card at the end of its way at once.
    fn put(&self, c: &Card<Face>) -> Result<()> {
        let to = c.way.target();
        unsafe {
            c.face.matrix.SetMatrix(&four(&to.matrix(&self.camera)))?;
            c.face.dark.SetOpacity2(to.shade)?;
            if let Some(m) = &c.face.mirror {
                m.SetOpacity2(to.mirror)?;
            }
            c.face.group.SetOpacity2(to.show)
        }
    }
    /// This Windows does not give away live pictures as visuals.
    pub fn no_pictures(&self) -> bool {
        gives_none(GIVES.load(Relaxed), self.refused.get())
    }
    /// The visuals in the order of the list.
    fn stack(&self) -> Result<()> {
        unsafe {
            self.hall.RemoveAllVisuals()?;
            for c in &self.deck.cards {
                // "Above nobody" means behind all that are there.
                self.hall.AddVisual(&c.face.visual, true, None)?;
            }
        }
        Ok(())
    }
    /// Tell Windows how a card moves from now on.
    fn send(&self, c: &Card<Face>, now: Instant, there: i64) -> Result<()> {
        unsafe {
            if c.way.moves(now) {
                for (curve, (row, col)) in c.way.curves(now, &self.camera).iter().zip(PARTS) {
                    c.face.matrix.SetMatrixElement(row as i32, col as i32, &movement(&self.dev, curve, there)?)?;
                }
            } else {
                c.face.matrix.SetMatrix(&four(&c.way.target().matrix(&self.camera)))?;
            }
            for (i, group) in [(5, Some(&c.face.group)), (6, Some(&c.face.dark)), (7, c.face.mirror.as_ref())] {
                let Some(group) = group else { continue };
                match c.way.share(now, i) {
                    Ok(curve) => group.SetOpacity(&movement(&self.dev, &curve, there)?)?,
                    Err(v) => group.SetOpacity2(v)?,
                }
            }
        }
        Ok(())
    }
    fn commit(&self) -> Result<()> {
        unsafe { self.dev.Commit() }
    }

    /// One window: its shadow, its reflection, and the picture with something dark over it. Whatever of it cannot be had is
    /// left out: a window may close at this very moment.
    fn face(&self, w: &Want, blank: &dyn Fn(isize, &mut Painter)) -> Result<Face> {
        let (cw, ch) = w.size;
        unsafe {
            let d = &self.dev;
            let visual = d.CreateVisual()?;
            let (matrix, group, dark) = (d.CreateMatrixTransform3D()?, d.CreateEffectGroup()?, d.CreateEffectGroup()?);
            group.SetTransform3D(&matrix)?;
            visual.SetEffect(&group)?;
            let mut card = Face { visual, matrix, group, dark, mirror: None, pictures: vec![] };
            card.mirror = self.shadow.as_ref().and_then(|s| {
                let v = d.CreateVisual().ok()?;
                v.SetContent(s).ok()?;
                let (gx, gy) = (cw * REACH, ch * REACH);
                v.SetTransform2(&scaled((cw + 2.0 * gx) / 160.0, (ch + 2.0 * gy) / 100.0, -cw / 2.0 - gx, -ch / 2.0 - gy * 0.7)).ok()?;
                let g = d.CreateEffectGroup().ok()?;
                v.SetEffect(&g).ok()?;
                card.visual.AddVisual(&v, false, None).ok()?;
                Some(g)
            });
            let picture = self.picture(w).and_then(|(v, id, size)| match page(d, &v, size, w.round * size.0 / cw) {
                Ok(page) => {
                    card.pictures.push(id);
                    Some((page, size))
                }
                Err(_) => {
                    let _ = DwmUnregisterThumbnail(id);
                    None
                }
            });
            if w.to.mirror > 0.0 {
                let _ = self.shine(&mut card, w);
            }
            if w.blank || picture.is_none() {
                let k = (480.0 / cw.max(ch)).min(1.0);
                let _ = surface(&self.gfx, &self.paint, ((cw * k).ceil() as u32, (ch * k).ceil() as u32), 1.0, |p| blank(w.source, p)).and_then(|s| {
                    let v = d.CreateVisual()?;
                    v.SetContent(&s)?;
                    v.SetTransform2(&scaled(1.0 / k, 1.0 / k, -cw / 2.0, -ch / 2.0))?;
                    card.visual.AddVisual(&v, false, None)
                });
            }
            // Over a card without a picture the dark lies as well.
            let (holder, size) = match picture {
                Some(p) => p,
                None => (d.CreateVisual()?, (cw, ch)),
            };
            holder.SetTransform2(&scaled(cw / size.0, ch / size.1, -cw / 2.0, -ch / 2.0))?;
            let v = d.CreateVisual()?;
            v.SetContent(&self.ink)?;
            v.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
            v.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR)?;
            v.SetTransform2(&scaled(size.0 / INK, size.1 / INK, 0.0, 0.0))?;
            v.SetEffect(&card.dark)?;
            holder.AddVisual(&v, false, None)?;
            card.visual.AddVisual(&holder, false, None)?;
            Ok(card)
        }
    }

    /// The live picture of a window that is to have this size.
    fn picture(&self, w: &Want) -> Option<Live> {
        let got = live(&self.dev, self.win, w.source, |size| {
            // Windows enlarges programs that do not know about scales, and has a small stand-in without edges for a window
            // that was never open.
            let k = size.0 / w.size.0;
            if w.blank && k < 0.6 {
                (0.0, 0.0)
            } else {
                (w.hidden.0 * k, w.hidden.1 * k)
            }
        });
        match got {
            Ok(p) => {
                GIVES.fetch_or(p.is_some(), Relaxed);
                p
            }
            Err(_) => {
                self.refused.set(self.refused.get() + 1);
                None
            }
        }
    }
    /// The window once more, upside down from its lower edge on, if there is a floor and it has none yet.
    fn shine(&self, card: &mut Face, w: &Want) -> Result<()> {
        if self.fog.is_none() || card.mirror.is_some() {
            return Ok(());
        }
        let d = &self.dev;
        let Some((v, id, size)) = self.picture(w) else { return Ok(()) };
        card.pictures.push(id);
        let (kx, ky) = (w.size.0 / size.0, w.size.1 / size.1);
        let page = page(d, &v, size, w.round / kx)?;
        unsafe {
            page.SetTransform2(&scaled(kx, -ky, -w.size.0 / 2.0, w.size.1 * 1.5))?;
            let (holder, g) = (d.CreateVisual()?, d.CreateEffectGroup()?);
            g.SetOpacity2(0.0)?;
            holder.SetEffect(&g)?;
            holder.AddVisual(&page, false, None)?;
            // Below everything else of the card.
            card.visual.AddVisual(&holder, true, None)?;
            card.mirror = Some(g);
        }
        Ok(())
    }

    /// Put something painted in front of everything, in pixels of the screen, or take it away. What was there fades.
    pub fn tag(&mut self, slot: u8, what: Option<Rect>, scale: f32, after: Duration, time: Duration, draw: impl FnOnce(&mut Painter)) -> Result<()> {
        let at = now_there();
        if let Some(i) = self.tags.iter().position(|t| t.slot == slot) {
            let mut t = self.tags.remove(i);
            t.veil.fade(&self.dev, at, (0.0, Duration::ZERO, time / 2))?;
            self.leaving.push(t);
        }
        if let Some(r) = what {
            unsafe {
                let s = surface(&self.gfx, &self.paint, (r.w.ceil() as u32, r.h.ceil() as u32), scale, draw)?;
                let mut veil = veil(&self.dev, 0.0)?;
                veil.visual.SetContent(&s)?;
                veil.visual.SetOffsetX2(r.x.round())?;
                veil.visual.SetOffsetY2(r.y.round())?;
                veil.fade(&self.dev, at, (1.0, after, time))?;
                self.front.AddVisual(&veil.visual, false, None)?;
                self.tags.push(Tag { slot, veil, x: Animated::new(r.x.round()) });
            }
        }
        Ok(())
    }
    /// Something painted glides along to this place.
    pub fn slide(&mut self, slot: u8, x: f32, on: Option<Spring>) -> Result<()> {
        let (now, there) = now_there();
        let Some(t) = self.tags.iter_mut().find(|t| t.slot == slot) else { return Ok(()) };
        t.x.go(now, x.round(), on);
        unsafe {
            if t.x.settled(now) {
                return t.veil.visual.SetOffsetX2(x.round());
            }
            // A way with one number that counts.
            let mut w = Way::at(Pose::flat(t.x.value(now), 0.0));
            w.go(now, Pose::flat(x.round(), 0.0), on);
            let flat = Camera { w: 0.0, h: 0.0, far: 1.0 };
            t.veil.visual.SetOffsetX(&movement(&self.dev, &w.curves(now, &flat)[5], there)?)
        }
    }
    pub fn has_tag(&self, slot: u8) -> bool {
        self.tags.iter().any(|t| t.slot == slot)
    }

    /// Measures text the way it is painted here.
    pub fn shared(&self) -> Rc<crate::painter::Shared> {
        self.gfx.shared.clone()
    }
    pub fn flush(&self) -> Result<()> {
        self.commit()
    }
    /// The last movement of a window has come to its end.
    pub fn left(&self, now: Instant) -> Duration {
        self.deck.left(now)
    }
    /// Take away what has gone. Says when to look again; at rest there is nothing to do.
    pub fn tick(&mut self, now: Instant) -> Result<Option<Instant>> {
        let mut changed = self.deck.tidy(now);
        if changed {
            self.stack()?;
        }
        let gone = self.leaving.iter().filter(|t| t.veil.over(now));
        for t in gone {
            unsafe { self.front.RemoveVisual(&t.veil.visual)? };
            changed = true;
        }
        self.leaving.retain(|t| !t.veil.over(now));
        if changed {
            self.commit()?;
        }
        let ends = self.leaving.iter().map(|t| t.veil.since + Duration::from_secs_f32(t.veil.curve.end + 0.001));
        Ok(self.deck.next().into_iter().chain(ends).min())
    }
    pub fn healthy(&self) -> bool {
        unsafe { self.dev.cast::<IDCompositionDevice>().map_or(true, |d| d.CheckDeviceState().is_ok_and(|ok| ok.as_bool())) }
    }
    /// How many live pictures each window that stays has, from the front to the back: its own and that in the floor.
    pub fn pictures(&self) -> Vec<usize> {
        self.deck.cards.iter().filter(|c| c.gone.is_none()).map(|c| c.face.pictures.len()).collect()
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        self.deck = Deck::default();
        unsafe {
            let _ = self._target.SetRoot(None);
            let _ = self.dev.Commit();
        }
    }
}

impl Veil {
    fn fade(&mut self, d: &IDCompositionDesktopDevice, (now, there): (Instant, i64), (to, after, time): (f32, Duration, Duration)) -> Result<()> {
        let from = self.value(now);
        self.since = now;
        unsafe {
            if time.is_zero() && after.is_zero() || (from - to).abs() < 1e-3 {
                self.curve = Curve { pieces: vec![], end: 0.0, last: to };
                return self.group.SetOpacity2(to);
            }
            self.curve = Curve::soft(from, to, after.as_secs_f32(), time.as_secs_f32().max(0.001));
            self.group.SetOpacity(&movement(d, &self.curve, there)?)
        }
    }
}

fn veil(d: &IDCompositionDesktopDevice, value: f32) -> Result<Veil> {
    unsafe {
        let (visual, group) = (d.CreateVisual()?, d.CreateEffectGroup()?);
        group.SetOpacity2(value)?;
        visual.SetEffect(&group)?;
        Ok(Veil { visual, group, curve: Curve { pieces: vec![], end: 0.0, last: value }, since: Instant::now() })
    }
}
/// As an animation of the compositor. It began at `there` on the clock of Windows, however late it arrives.
fn movement(d: &IDCompositionDesktopDevice, c: &Curve, there: i64) -> Result<IDCompositionAnimation> {
    unsafe {
        let a = d.CreateAnimation()?;
        a.SetAbsoluteBeginTime(there)?;
        for (t, k) in &c.pieces {
            a.AddCubic(*t as f64, k[0], k[1], k[2], k[3])?;
        }
        a.End(c.end as f64, c.last)?;
        Ok(a)
    }
}
fn four(m: &[[f32; 4]; 4]) -> Matrix4x4 {
    let [a, b, c, d] = m;
    Matrix4x4 { M11: a[0], M12: a[1], M13: a[2], M14: a[3], M21: b[0], M22: b[1], M23: b[2], M24: b[3], M31: c[0], M32: c[1], M33: c[2], M34: c[3], M41: d[0], M42: d[1], M43: d[2], M44: d[3] }
}
fn surface(gfx: &Rc<Gfx>, paint: &IDCompositionSurfaceFactory, (w, h): (u32, u32), scale: f32, draw: impl FnOnce(&mut Painter)) -> Result<IDCompositionSurface> {
    let (w, h) = (w.max(1), h.max(1));
    unsafe {
        let s = paint.CreateSurface(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
        let mut at = POINT::default();
        let dc: ID2D1DeviceContext = s.BeginDraw(None, &mut at)?;
        dc.SetDpi(96.0, 96.0);
        let base = scaled(scale, scale, at.x as f32, at.y as f32);
        dc.SetTransform(&base);
        dc.Clear(None);
        draw(&mut Painter::new(&dc, gfx, base, scale, (w as f32 / scale, h as f32 / scale)));
        s.EndDraw()?;
        Ok(s)
    }
}
/// See `live`.
type Live = (IDCompositionVisual2, isize, (f32, f32));
/// The live picture of a window as a visual, with its number and its size. The visual begins with the invisible edges of
/// the window, `hidden` of that size to the left and above, although the size does not count them. Without a picture there
/// is nothing; it is an error if there is one that Windows does not give away like this.
fn live(d: &IDCompositionDesktopDevice, win: HWND, source: isize, hidden: impl Fn((f32, f32)) -> (f32, f32)) -> Result<Option<Live>> {
    const ENABLE_3D: u32 = 0x400_0000;
    let source = HWND(source as _);
    unsafe {
        let f = shared().ok_or(Error::from(E_NOTIMPL))?;
        let Ok(plain) = DwmRegisterThumbnail(win, source) else { return Ok(None) };
        let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
        let _ = DwmUnregisterThumbnail(plain);
        if size.cx <= 0 || size.cy <= 0 {
            return Ok(None);
        }
        let hidden = hidden((size.cx as f32, size.cy as f32));
        let whole = RECT { left: 0, top: 0, right: size.cx + hidden.0.ceil() as i32, bottom: size.cy + hidden.1.ceil() as i32 };
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
            rcDestination: whole,
            rcSource: whole,
            opacity: 255,
            fVisible: true.into(),
            ..Default::default()
        };
        let (mut v, mut id) = (std::ptr::null_mut::<c_void>(), 0isize);
        f(win, source, 2, &p, d.as_raw(), &mut v, &mut id).ok()?;
        if v.is_null() {
            return Err(E_POINTER.into());
        }
        match IUnknown::from_raw(v).cast::<IDCompositionVisual2>() {
            Ok(v) => {
                let _ = v.SetOffsetX2(-hidden.0).and_then(|_| v.SetOffsetY2(-hidden.1));
                Ok(Some((v, id, (size.cx as f32, size.cy as f32))))
            }
            Err(e) => {
                let _ = DwmUnregisterThumbnail(id);
                Err(e)
            }
        }
    }
}
/// The picture with the corners of the window.
fn page(d: &IDCompositionDesktopDevice, v: &IDCompositionVisual2, (w, h): (f32, f32), round: f32) -> Result<IDCompositionVisual2> {
    unsafe {
        let page = d.CreateVisual()?;
        let clip = d.CreateRectangleClip()?;
        clip.SetLeft2(0.0)?;
        clip.SetTop2(0.0)?;
        clip.SetRight2(w)?;
        clip.SetBottom2(h)?;
        if round > 0.0 {
            clip.SetTopLeftRadiusX2(round)?;
            clip.SetTopLeftRadiusY2(round)?;
            clip.SetTopRightRadiusX2(round)?;
            clip.SetTopRightRadiusY2(round)?;
            clip.SetBottomLeftRadiusX2(round)?;
            clip.SetBottomLeftRadiusY2(round)?;
            clip.SetBottomRightRadiusX2(round)?;
            clip.SetBottomRightRadiusY2(round)?;
        }
        page.SetClip(&clip)?;
        page.AddVisual(v, false, None)?;
        Ok(page)
    }
}

/// A soft dark shape for all shadows, stretched to each card. `w` and `h` are its pixels.
fn soft(p: &mut Painter, strength: f32) {
    let (w, h) = (p.area().w as u32, p.area().h as u32);
    let reach = REACH / (1.0 + 2.0 * REACH);
    // From nothing at the rim to all of it twice as far in, without a visible beginning or end.
    let one = |i: u32, n: u32| {
        let at = (i as f32 + 0.5) / n as f32;
        let t = (at.min(1.0 - at) / (2.2 * reach)).min(1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            bgra.extend([0, 0, 0, (one(x, w) * one(y, h) * (0.62 * strength).min(1.0) * 255.0).round() as u8]);
        }
    }
    p.raw(w, h, &bgra);
}
/// Draw something that is clear at the top and all there `deep` further down.
fn fade_in(p: &mut Painter, deep: f32, draw: impl FnOnce(&mut Painter)) {
    unsafe {
        let dc = p.dc;
        let end = |a| D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a };
        // Light dies away faster at first.
        let stops = [D2D1_GRADIENT_STOP { position: 0.0, color: end(0.0) }, D2D1_GRADIENT_STOP { position: 0.5, color: end(0.62) }, D2D1_GRADIENT_STOP { position: 1.0, color: end(1.0) }];
        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: windows_numerics::Vector2 { X: 0.0, Y: 0.0 }, endPoint: windows_numerics::Vector2 { X: 0.0, Y: deep.max(1.0) } };
        let brush =
            dc.cast::<ID2D1RenderTarget>().and_then(|t| t.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)).and_then(|s| dc.CreateLinearGradientBrush(&line, None, &s));
        let Ok(brush) = brush else { return };
        let all = D2D_RECT_F { left: 0.0, top: 0.0, right: p.area().w, bottom: p.area().h };
        let layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: all,
            geometricMask: std::mem::ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_ALIASED,
            maskTransform: scaled(1.0, 1.0, 0.0, 0.0),
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(brush.cast().ok()),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        dc.PushLayer(&layer, None);
        draw(p);
        dc.PopLayer();
        drop(std::mem::ManuallyDrop::into_inner(layer.opacityBrush));
    }
}

/// The same picture without a compositor, for looking at it: one card, on a painter whose units are pixels.
pub fn draw_card(p: &mut Painter, camera: &Camera, pose: &Pose, size: (f32, f32), b: &Bitmap, shadow: f32) {
    let to = |x: f32, y: f32, kx: f32, ky: f32| {
        let m = pose.matrix(camera);
        // Pixels of the picture, then of the card.
        let row = |i: usize| [m[0][i] * kx, m[1][i] * ky, m[2][i], m[0][i] * x + m[1][i] * y + m[3][i]];
        let r = [row(0), row(1), row(2), row(3)];
        [0, 1, 2, 3].map(|a| [r[0][a], r[1][a], r[2][a], r[3][a]])
    };
    let (w, h) = size;
    let (kx, ky) = (w / b.w as f32, h / b.h as f32);
    if shadow > 0.0 {
        let (gx, gy) = (w * REACH, h * REACH);
        if let Some(s) = p.sheet(160, 100, |p| soft(p, shadow)) {
            p.in_space(&s, to(-w / 2.0 - gx, -h / 2.0 - gy * 0.7, (w + 2.0 * gx) / 160.0, (h + 2.0 * gy) / 100.0), pose.show * pose.mirror, 0.0);
        }
    }
    let Some(img) = p.upload(b) else { return };
    if shadow <= 0.0 && pose.mirror > 0.0 {
        p.in_space(&img, to(-w / 2.0, h * 1.5, kx, -ky), pose.show * pose.mirror, 0.0);
    }
    p.in_space(&img, to(-w / 2.0, -h / 2.0, kx, ky), pose.show, pose.shade);
}
/// And the end of the reflections; see `backdrop`.
pub fn draw_fog(p: &mut Painter, floor: f32, deep: f32, draw: impl FnOnce(&mut Painter)) {
    let a = p.area();
    p.inner(rect(0.0, floor, a.w, a.h - floor), |p| fade_in(p, deep, |p| p.inner(rect(0.0, -floor, a.w, a.h), draw)));
}
/// How strong a reflection is at the place where it begins.
pub const fn gloss() -> f32 {
    GLOSS
}

impl Painter<'_> {
    fn sheet(&self, w: u32, h: u32, draw: impl FnOnce(&mut Painter)) -> Option<ID2D1Bitmap1> {
        unsafe {
            let list = self
                .dc
                .CreateCompatibleRenderTarget(Some(&D2D_SIZE_F { width: w as f32, height: h as f32 }), Some(&D2D_SIZE_U { width: w, height: h }), None, D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE)
                .ok()?;
            let dc: ID2D1DeviceContext = list.cast().ok()?;
            dc.BeginDraw();
            dc.Clear(None);
            draw(&mut self.like(&dc, (w as f32, h as f32)));
            dc.EndDraw(None, None).ok()?;
            list.GetBitmap().ok()?.cast().ok()
        }
    }
    fn in_space(&self, img: &ID2D1Bitmap1, m: [[f32; 4]; 4], show: f32, shade: f32) {
        let set = |e: &ID2D1Effect, i: i32, kind, v: &[f32]| unsafe { e.SetValue(i as u32, kind, std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 4)) };
        let draw = || -> Result<()> {
            unsafe {
                let light = self.dc.CreateEffect(&CLSID_D2D1ColorMatrix)?;
                light.SetInput(0, img, true);
                let k = 1.0 - shade;
                let mut c = [0.0f32; 20];
                (c[0], c[5], c[10], c[15]) = (k, k, k, show);
                set(&light, D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0, D2D1_PROPERTY_TYPE_MATRIX_5X4, &c)?;
                let turn = self.dc.CreateEffect(&CLSID_D2D13DTransform)?;
                turn.SetInput(0, &light.GetOutput()?, true);
                set(&turn, D2D1_3DTRANSFORM_PROP_TRANSFORM_MATRIX.0, D2D1_PROPERTY_TYPE_MATRIX_4X4, m.as_flattened())?;
                turn.SetValue(D2D1_3DTRANSFORM_PROP_INTERPOLATION_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &D2D1_3DTRANSFORM_INTERPOLATION_MODE_ANISOTROPIC.0.to_ne_bytes())?;
                self.dc.DrawImage(&turn.GetOutput()?, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                Ok(())
            }
        };
        let _ = draw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_window_without_a_picture_says_nothing_about_windows() {
        assert!(!gives_none(false, 0), "all are minimised, or there is none");
        assert!(!gives_none(false, 1), "it may just be closing");
        assert!(gives_none(false, 2));
        assert!(!gives_none(true, 9), "it has worked before");
    }
}
