//! Pictures of the screen: all of it with one key, or a part chosen with the mouse. Both keys have a
//! thread to themselves, which also has the window in which the part is chosen.
use crate::image::{from_hbitmap, Pixels};
use crate::util::{self, earn_foreground, monitors};
use crate::Post;
use smooth_core::shots::{hide, place, Area, Grip, Select};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    /// The mouse pointer belongs into the picture.
    pub pointer: bool,
    pub magnify: bool,
    /// Offer to make parts unreadable.
    pub hide: bool,
    /// `0xrrggbb`
    pub accent: u32,
    /// What to do, in the language of the user.
    pub help: String,
}
pub enum Event {
    Taken(Pixels),
    /// Whether another program has Ctrl+4.
    Busy(bool),
    /// Windows gave no picture.
    Failed,
}

static THREAD: AtomicU32 = AtomicU32::new(0);
/// The thread that sees Print Screen before anybody else.
static WATCH: AtomicU32 = AtomicU32::new(0);
static CHOOSING: AtomicBool = AtomicBool::new(false);
/// Is a part being chosen right now? The window for that takes the keyboard, but only for a moment.
pub fn choosing() -> bool {
    CHOOSING.load(SeqCst)
}
static OPTIONS: Mutex<Options> = Mutex::new(Options { pointer: false, magnify: false, hide: false, accent: 0, help: String::new() });
const TAKE: u32 = WM_APP + 1;
const SCREEN: usize = 1;
const PART: usize = 2;
const KEYS: [(usize, HOT_KEY_MODIFIERS, VIRTUAL_KEY); 2] = [(SCREEN, HOT_KEY_MODIFIERS(0), VK_SNAPSHOT), (PART, MOD_CONTROL, VK_4)];
/// How often to ask for a key that another program has.
const AGAIN: u32 = 5000;

fn options() -> std::sync::MutexGuard<'static, Options> {
    OPTIONS.lock().unwrap_or_else(|e| e.into_inner())
}
/// Listen to the keys, or only change the options when that is already the case.
pub fn start(o: Options, post: Post<Event>) {
    *options() = o;
    if THREAD.load(SeqCst) != 0 {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    util::thread("screenshots", move || unsafe {
        // A thread has a queue once it has looked into it.
        let mut m = MSG::default();
        let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), SeqCst);
        let _ = tx.send(());
        watch();
        listen(&post);
        let _ = PostThreadMessageW(WATCH.swap(0, SeqCst), WM_QUIT, WPARAM(0), LPARAM(0));
        THREAD.store(0, SeqCst);
    });
    let _ = rx.recv_timeout(Duration::from_secs(2));
}
pub fn stop() {
    tell(WM_QUIT, 0);
    for _ in 0..50 {
        if THREAD.load(SeqCst) == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}
/// The same as pressing a key, a moment later, when the panel with the button has gone.
pub fn take(part: bool) {
    tell(TAKE, if part { PART } else { SCREEN });
}
fn tell(what: u32, w: usize) {
    let t = THREAD.load(SeqCst);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, what, WPARAM(w), LPARAM(0));
        }
    }
}

/// Windows, OneDrive and others like to have Print Screen for themselves, and whoever asked first keeps it. A hook sees
/// the key before all of them. It has its own thread, because every key waits for it, and a picture takes a moment.
fn watch() {
    let (tx, rx) = std::sync::mpsc::channel();
    util::thread("print screen", move || unsafe {
        let mut m = MSG::default();
        let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
        WATCH.store(GetCurrentThreadId(), SeqCst);
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(print_screen), None, 0);
        let _ = tx.send(());
        while GetMessageW(&mut m, None, 0, 0).as_bool() {}
        if let Ok(h) = hook {
            let _ = UnhookWindowsHookEx(h);
        }
    });
    let _ = rx.recv_timeout(Duration::from_secs(2));
}
unsafe extern "system" fn print_screen(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    /// It is down, and we have kept that to ourselves.
    static KEPT: AtomicBool = AtomicBool::new(false);
    unsafe {
        if code == HC_ACTION as i32 && (*(l.0 as *const KBDLLHOOKSTRUCT)).vkCode == VK_SNAPSHOT.0 as u32 {
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            // With Alt or Win it means something else, which stays with Windows.
            let alone = ![VK_MENU, VK_LWIN, VK_RWIN, VK_CONTROL, VK_SHIFT].iter().any(|k| GetAsyncKeyState(k.0 as i32) < 0);
            let was = KEPT.load(SeqCst);
            if down && (alone || was) {
                KEPT.store(true, SeqCst);
                // Holding it down is still one picture.
                if !was {
                    tell(WM_HOTKEY, SCREEN);
                }
                return LRESULT(1);
            }
            if !down && was {
                KEPT.store(false, SeqCst);
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

unsafe fn listen(post: &Post<Event>) {
    unsafe {
        let mut held = [false; 2];
        let mut ask = || {
            for (have, (id, mods, key)) in held.iter_mut().zip(KEYS) {
                *have = *have || RegisterHotKey(None, id as i32, mods | MOD_NOREPEAT, key.0 as u32).is_ok();
            }
            // Print Screen comes from the hook as well. This is for windows that run as administrator, whose keys a hook does
            // not see, and it is no reason to keep asking.
            held[1]
        };
        // It belongs to us, or we ask again until it does.
        let mut timer = 0;
        let mut have = ask();
        if !have {
            timer = SetTimer(None, 0, AGAIN, None);
        }
        post(Event::Busy(!have));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            match m.message {
                WM_TIMER if !have && m.wParam.0 == timer => {
                    have = ask();
                    if have {
                        let _ = KillTimer(None, timer);
                        post(Event::Busy(false));
                    }
                }
                WM_HOTKEY => shoot(m.wParam.0 == PART, post),
                TAKE => {
                    std::thread::sleep(Duration::from_millis(350));
                    shoot(m.wParam.0 == PART, post);
                }
                _ => {
                    DispatchMessageW(&m);
                }
            }
        }
        for (id, ..) in KEYS {
            let _ = UnregisterHotKey(None, id as i32);
        }
    }
}
fn shoot(part: bool, post: &Post<Event>) {
    let o = options().clone();
    let all = desktop();
    let Some(p) = grab(all, o.pointer) else { return post(Event::Failed) };
    if !part {
        post(Event::Taken(p));
    } else if let Some(p) = choose(p, (all.x0, all.y0), o) {
        post(Event::Taken(p));
    }
}

/// All screens together, in their own coordinates.
pub fn desktop() -> Area {
    unsafe { Area::new(GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) }
}
/// What can be seen there now.
pub fn grab(a: Area, pointer: bool) -> Option<Pixels> {
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, a.w(), a.h());
        let old = SelectObject(dc, bmp.into());
        let ok = BitBlt(dc, 0, 0, a.w(), a.h(), Some(screen), a.x0, a.y0, SRCCOPY | CAPTUREBLT).is_ok();
        if pointer {
            draw_pointer(dc, a);
        }
        SelectObject(dc, old);
        let p = ok.then(|| from_hbitmap(bmp)).flatten();
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        let mut p = p?;
        // The screen knows nothing of transparency.
        p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|q| q[3] = 255);
        Some(p)
    }
}
unsafe fn draw_pointer(dc: HDC, a: Area) {
    unsafe {
        let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        if GetCursorInfo(&mut c).is_err() || c.flags != CURSOR_SHOWING {
            return;
        }
        let icon = HICON(c.hCursor.0);
        let mut i = ICONINFO::default();
        if GetIconInfo(icon, &mut i).is_ok() {
            let _ = DeleteObject(i.hbmColor.into());
            let _ = DeleteObject(i.hbmMask.into());
            let (x, y) = (c.ptScreenPos.x - a.x0 - i.xHotspot as i32, c.ptScreenPos.y - a.y0 - i.yHotspot as i32);
            let _ = DrawIconEx(dc, x, y, icon, 0, 0, 0, None, DI_NORMAL);
        }
    }
}

/// A bitmap whose pixels can be written to.
struct Canvas {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    len: usize,
}
impl Canvas {
    fn new(w: i32, h: i32) -> Option<Canvas> {
        unsafe {
            let i = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(None, &i, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bmp.into());
            Some(Canvas { dc, bmp, old, bits: bits as _, len: w as usize * h as usize * 4 })
        }
    }
    fn pixels(&mut self) -> &mut [u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, self.len)
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Hide,
    Cancel,
    Done,
}
struct Chooser {
    shot: Pixels,
    /// The picture, the same darker, and what is put together before it is shown.
    bright: Canvas,
    dim: Canvas,
    back: Canvas,
    select: Select,
    screens: Vec<Area>,
    /// The screen where it began: there the help is shown.
    home: Area,
    o: Options,
    scale: f32,
    font: HFONT,
    at: (i32, i32),
    /// The button that was pressed.
    down: Option<Button>,
    /// `Some(true)`: keep it. `Some(false)`: forget it.
    done: Option<bool>,
}
impl Drop for Chooser {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.font.into());
        }
    }
}

const CLASS: PCWSTR = w!("SmoothShot");
const DARK: u32 = 0x1c1c20;

/// Let the user choose a part of it; `None` when they gave up. `origin` is where the picture is on the desktop.
pub fn choose(shot: Pixels, origin: (i32, i32), o: Options) -> Option<Pixels> {
    unsafe {
        let (w, h) = (shot.w as i32, shot.h as i32);
        let (mut bright, mut dim) = (Canvas::new(w, h)?, Canvas::new(w, h)?);
        bright.pixels().copy_from_slice(&shot.bgra);
        dim.pixels().iter_mut().zip(&shot.bgra).for_each(|(d, s)| *d = (*s as u32 * 45 / 100) as u8);
        let (px, py) = util::cursor();
        let here = util::monitor_at(px, py);
        let all = monitors();
        let to = |m: &util::Monitor| Area::new(m.x - origin.0, m.y - origin.1, m.w, m.h);
        let near = all.iter().find(|m| m.id == here).or(all.first());
        let scale = near.map_or(1.0, |m| m.scale);
        let size = |v: f32| (v * scale).round() as i32;
        let font = CreateFontW(-size(14.0), 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let mut c = Box::new(Chooser {
            bright,
            dim,
            back: Canvas::new(w, h)?,
            select: Select::new(w, h, size(8.0)),
            screens: all.iter().map(to).collect(),
            home: near.map_or(Area::new(0, 0, w, h), to),
            shot,
            o,
            scale,
            font,
            at: (px - origin.0, py - origin.1),
            down: None,
            done: None,
        });

        let module = GetModuleHandleW(None).ok()?;
        // Does nothing from the second time on.
        RegisterClassW(&WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(window), hInstance: module.into(), lpszClassName: CLASS, ..Default::default() });
        let before = GetForegroundWindow();
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, CLASS, w!("Smooth"), WS_POPUP, origin.0, origin.1, w, h, None, None, Some(module.into()), None).ok()?;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut *c as *mut Chooser as isize);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), origin.0, origin.1, w, h, SWP_SHOWWINDOW);
        CHOOSING.store(true, SeqCst);
        earn_foreground();
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));

        let mut m = MSG::default();
        while c.done.is_none() {
            if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                // The program ends. The loop outside has to hear of it too.
                c.done = Some(false);
                PostQuitMessage(0);
                break;
            }
            // A key that is pressed again meanwhile means nothing.
            if m.hwnd == hwnd {
                DispatchMessageW(&m);
            }
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        let _ = DestroyWindow(hwnd);
        if !before.is_invalid() {
            let _ = SetForegroundWindow(before);
        }
        CHOOSING.store(false, SeqCst);
        let a = c.select.area.filter(|_| c.done == Some(true))?;
        let all = c.bright.pixels();
        let row = |y: i32| (y as usize * w as usize + a.x0 as usize) * 4;
        let bgra = (a.y0..a.y1).flat_map(|y| all[row(y)..row(y) + a.w() as usize * 4].iter().copied()).collect();
        Some(Pixels { w: a.w() as u32, h: a.h() as u32, bgra })
    }
}

fn colour(rgb: u32) -> COLORREF {
    COLORREF((rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16 & 0xff)
}
fn rect(a: Area) -> RECT {
    RECT { left: a.x0, top: a.y0, right: a.x1, bottom: a.y1 }
}
fn fill(dc: HDC, a: Area, rgb: u32) {
    unsafe {
        let b = CreateSolidBrush(colour(rgb));
        FillRect(dc, &rect(a), b);
        let _ = DeleteObject(b.into());
    }
}
fn frame(dc: HDC, a: Area, wide: i32, rgb: u32) {
    let (x0, y0, x1, y1) = (a.x0 - wide, a.y0 - wide, a.x1 + wide, a.y1 + wide);
    for r in [Area { x0, y0, x1, y1: a.y0 }, Area { x0, y0: a.y1, x1, y1 }, Area { x0, y0, x1: a.x0, y1 }, Area { x0: a.x1, y0, x1, y1 }] {
        fill(dc, r, rgb);
    }
}
fn line(dc: HDC, points: &[(i32, i32)], wide: i32, rgb: u32) {
    unsafe {
        let pen = CreatePen(PS_SOLID, wide, colour(rgb));
        let old = SelectObject(dc, pen.into());
        let _ = Polyline(dc, &points.iter().map(|p| POINT { x: p.0, y: p.1 }).collect::<Vec<_>>());
        SelectObject(dc, old);
        let _ = DeleteObject(pen.into());
    }
}

impl Chooser {
    fn size(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }
    fn buttons(&self) -> Vec<(Button, Area)> {
        let Some(a) = self.select.area.filter(|_| self.select.dragging().is_none()) else { return vec![] };
        let (side, gap) = (self.size(38.0), self.size(10.0));
        let which: &[Button] = if self.o.hide { &[Button::Hide, Button::Cancel, Button::Done] } else { &[Button::Cancel, Button::Done] };
        let all = place(side * which.len() as i32, side, gap, a, &self.screens);
        which.iter().enumerate().map(|(i, b)| (*b, Area::new(all.x0 + side * i as i32, all.y0, side, side))).collect()
    }
    fn button_at(&self, x: i32, y: i32) -> Option<Button> {
        self.buttons().into_iter().find(|b| b.1.has(x, y)).map(|b| b.0)
    }
    fn push(&mut self, b: Button) {
        match b {
            Button::Hide => self.select.covering ^= true,
            Button::Cancel => self.done = Some(false),
            Button::Done => self.done = Some(true),
        }
    }
    /// The picture again, with the parts that are to be unreadable.
    fn cover(&mut self) {
        let w = self.shot.w as usize;
        let px = self.bright.pixels();
        px.copy_from_slice(&self.shot.bgra);
        self.select.covers.iter().for_each(|c| hide(px, w, *c));
    }

    fn label(&self, dc: HDC, text: &str, middle: bool, x: i32, y: i32) {
        unsafe {
            let mut t: Vec<u16> = text.encode_utf16().collect();
            let mut r = RECT { right: self.home.w() * 3 / 4, ..Default::default() };
            DrawTextW(dc, &mut t, &mut r, DT_CALCRECT | DT_NOPREFIX | DT_WORDBREAK);
            let (px, py) = (self.size(10.0), self.size(5.0));
            let (w, h) = (r.right + 2 * px, r.bottom + 2 * py);
            let a = Area::new(if middle { x - w / 2 } else { x }, y, w, h);
            fill(dc, a, DARK);
            let mut r = RECT { left: a.x0 + px, top: a.y0 + py, right: a.x1 - px, bottom: a.y1 - py };
            DrawTextW(dc, &mut t, &mut r, DT_NOPREFIX | DT_WORDBREAK | if middle { DT_CENTER } else { DT_LEFT });
        }
    }
    fn paint(&self, to: HDC) {
        unsafe {
            let (dc, w, h) = (self.back.dc, self.shot.w as i32, self.shot.h as i32);
            let _ = BitBlt(dc, 0, 0, w, h, Some(self.dim.dc), 0, 0, SRCCOPY);
            let font = SelectObject(dc, self.font.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, colour(0xffffff));
            let accent = self.o.accent;
            if let Some(a) = self.select.area {
                let _ = BitBlt(dc, a.x0, a.y0, a.w(), a.h(), Some(self.bright.dc), a.x0, a.y0, SRCCOPY);
                frame(dc, a, self.size(1.0).max(1), accent);
                if let Some(c) = self.select.cover {
                    frame(dc, c, self.size(2.0), 0xffffff);
                }
                let k = self.size(7.0);
                if a.w() > 3 * k && a.h() > 3 * k && !self.select.covering {
                    for (x, y) in [(a.x0, a.y0), ((a.x0 + a.x1) / 2, a.y0), (a.x1, a.y0), (a.x0, (a.y0 + a.y1) / 2), (a.x1, (a.y0 + a.y1) / 2), (a.x0, a.y1), ((a.x0 + a.x1) / 2, a.y1), (a.x1, a.y1)] {
                        let g = Area::new(x - k / 2, y - k / 2, k, k);
                        frame(dc, g, 1, DARK);
                        fill(dc, g, accent);
                    }
                }
                let above = a.y0 - self.size(36.0);
                self.label(dc, &format!("{} × {}", a.w(), a.h()), false, a.x0, if above > 0 { above } else { a.y0 + self.size(8.0) });
                for (b, r) in self.buttons() {
                    self.draw_button(dc, b, r);
                }
            } else {
                self.label(dc, &self.o.help, true, (self.home.x0 + self.home.x1) / 2, self.home.y0 + self.size(56.0));
            }
            if self.o.magnify && self.looking() {
                self.magnifier(dc);
            }
            SelectObject(dc, font);
            let _ = BitBlt(to, 0, 0, w, h, Some(dc), 0, 0, SRCCOPY);
        }
    }
    /// Is it about single pixels right now?
    fn looking(&self) -> bool {
        match self.select.dragging() {
            Some(g) => g != Grip::Move,
            None => self.select.area.is_none() || self.button_at(self.at.0, self.at.1).is_none() && matches!(self.select.grip(self.at.0, self.at.1), Grip::Edge(..)),
        }
    }
    fn magnifier(&self, dc: HDC) {
        unsafe {
            const TIMES: i32 = 4;
            let (x, y) = self.at;
            // An odd number, so that one pixel is in the middle.
            let half = self.size(20.0);
            let n = 2 * half + 1;
            let side = n * TIMES;
            let gap = self.size(26.0);
            let s = self.screens.iter().find(|s| s.has(x, y)).copied().unwrap_or(self.home);
            let left = if x + gap + side < s.x1 { x + gap } else { x - gap - side };
            let top = if y + gap + side < s.y1 { y + gap } else { y - gap - side };
            let a = Area::new(left, top, side, side);
            fill(dc, a, 0);
            SetStretchBltMode(dc, COLORONCOLOR);
            // Beyond the edge of the picture there is nothing to copy.
            if let Some(from) = Area::new(x - half, y - half, n, n).both(&Area::new(0, 0, self.shot.w as i32, self.shot.h as i32)) {
                let (dx, dy) = ((from.x0 - (x - half)) * TIMES, (from.y0 - (y - half)) * TIMES);
                let _ = StretchBlt(dc, left + dx, top + dy, from.w() * TIMES, from.h() * TIMES, Some(self.bright.dc), from.x0, from.y0, from.w(), from.h(), SRCCOPY);
            }
            let m = half * TIMES;
            let thin = |x, y, w, h| fill(dc, Area::new(left + x, top + y, w, h), self.o.accent);
            thin(0, m + TIMES / 2, m, 1);
            thin(m + TIMES, m + TIMES / 2, m, 1);
            thin(m + TIMES / 2, 0, 1, m);
            thin(m + TIMES / 2, m + TIMES, 1, m);
            frame(dc, Area::new(left + m, top + m, TIMES, TIMES), 1, self.o.accent);
            frame(dc, a, self.size(2.0), DARK);
        }
    }
    fn draw_button(&self, dc: HDC, b: Button, r: Area) {
        let over = r.has(self.at.0, self.at.1);
        let on = b == Button::Done || b == Button::Hide && self.select.covering;
        fill(
            dc,
            r,
            if on {
                self.o.accent
            } else if over {
                0x3a3a42
            } else {
                DARK
            },
        );
        let (cx, cy, k, wide) = ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2, self.size(7.0), self.size(2.0).max(2));
        // Dark signs on a light accent.
        let a = self.o.accent;
        let light = (a >> 16 & 0xff) * 3 + (a >> 8 & 0xff) * 6 + (a & 0xff) > 1400;
        let ink = if on && light { DARK } else { 0xffffff };
        match b {
            Button::Done => line(dc, &[(cx - k, cy), (cx - k / 3, cy + k * 2 / 3), (cx + k, cy - k * 2 / 3)], wide, ink),
            Button::Cancel => {
                line(dc, &[(cx - k * 3 / 4, cy - k * 3 / 4), (cx + k * 3 / 4, cy + k * 3 / 4)], wide, ink);
                line(dc, &[(cx + k * 3 / 4, cy - k * 3 / 4), (cx - k * 3 / 4, cy + k * 3 / 4)], wide, ink);
            }
            // A chequerboard, like what it does.
            Button::Hide => {
                let c = self.size(5.0);
                for i in (0..9).step_by(2) {
                    fill(dc, Area::new(cx - c * 3 / 2 + i % 3 * c, cy - c * 3 / 2 + i / 3 * c, c, c), ink);
                }
            }
        }
    }
    fn pointer(&self) -> PCWSTR {
        let (x, y) = self.at;
        if self.select.dragging().is_none() && self.button_at(x, y).is_some() {
            return IDC_HAND;
        }
        match self.select.dragging().unwrap_or_else(|| self.select.grip(x, y)) {
            Grip::New | Grip::Cover => IDC_CROSS,
            Grip::Move => IDC_SIZEALL,
            Grip::Edge(l, t, r, b) => match (l || r, t || b) {
                (true, true) if l == t => IDC_SIZENWSE,
                (true, true) => IDC_SIZENESW,
                (true, _) => IDC_SIZEWE,
                _ => IDC_SIZENS,
            },
        }
    }
    fn key(&mut self, k: VIRTUAL_KEY) {
        let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let (ctrl, step) = (held(VK_CONTROL), if held(VK_SHIFT) { 10 } else { 1 });
        match k {
            VK_ESCAPE => self.done = Some(false),
            VK_RETURN if self.select.area.is_some() => self.done = Some(true),
            VK_LEFT => self.select.nudge(-step, 0, ctrl),
            VK_RIGHT => self.select.nudge(step, 0, ctrl),
            VK_UP => self.select.nudge(0, -step, ctrl),
            VK_DOWN => self.select.nudge(0, step, ctrl),
            VK_M if ctrl => self.o.magnify ^= true,
            VK_Z if ctrl && self.select.covers.pop().is_some() => self.cover(),
            _ => {}
        }
    }
}

unsafe extern "system" fn window(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let c = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Chooser;
        if c.is_null() {
            return DefWindowProcW(h, msg, w, l);
        }
        // Nothing below sends a message that would come back here while this is in use,
        // apart from WM_CAPTURECHANGED, which is answered before.
        if msg == WM_CAPTURECHANGED {
            return LRESULT(0);
        }
        let point = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
        match msg {
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                (*c).paint(dc);
                let _ = EndPaint(h, &p);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_SETCURSOR => {
                if let Ok(p) = LoadCursorW(None, (*c).pointer()) {
                    SetCursor(Some(p));
                }
                return LRESULT(1);
            }
            WM_MOUSEMOVE => {
                (*c).at = point;
                (*c).select.drag(point.0, point.1);
            }
            WM_LBUTTONDOWN => {
                (*c).at = point;
                (*c).down = (*c).button_at(point.0, point.1);
                if (*c).down.is_none() {
                    let had = !(*c).select.covers.is_empty();
                    (*c).select.press(point.0, point.1);
                    if had && (*c).select.covers.is_empty() {
                        (*c).cover();
                    }
                    SetCapture(h);
                }
            }
            WM_LBUTTONUP => {
                (*c).at = point;
                if let Some(b) = (*c).down.take() {
                    if (*c).button_at(point.0, point.1) == Some(b) {
                        (*c).push(b);
                    }
                } else {
                    if (*c).select.release() {
                        (*c).cover();
                    }
                    let _ = ReleaseCapture();
                }
            }
            WM_LBUTTONDBLCLK => {
                if (*c).select.grip(point.0, point.1) == Grip::Move && (*c).button_at(point.0, point.1).is_none() {
                    (*c).done = Some(true);
                } else {
                    (*c).down = (*c).button_at(point.0, point.1);
                }
            }
            WM_RBUTTONUP | WM_MBUTTONUP | WM_CLOSE | WM_DISPLAYCHANGE => (*c).done = Some(false),
            WM_KEYDOWN => (*c).key(VIRTUAL_KEY(w.0 as u16)),
            _ => return DefWindowProcW(h, msg, w, l),
        }
        let _ = InvalidateRect(Some(h), None, false);
        LRESULT(0)
    }
}
