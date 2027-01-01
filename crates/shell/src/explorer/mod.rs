//! The file window. It is a program of its own, started from the same file: a mistake here, or in one of the many things other
//! programs add to the menus of files, leaves the bar alone.
mod drag;
mod model;
pub mod view;
pub mod work;

use model::{After, Mode, Model};
use smooth_compose::effect::Effect;
use smooth_compose::glass::ui_color;
use smooth_compose::{Gfx, Layer};
use smooth_core::color::Color;
use smooth_core::config::{Config, Glass};
use smooth_core::folders::{self as f, Kept, APP_ID, COLOURS};
use smooth_core::i18n::tr;
use smooth_core::store;
use smooth_platform::clipboard::{self, Clip};
use smooth_platform::menu::{self, About, Chosen, Line};
use smooth_platform::util::{self, data_dir, hwnd, id};
use smooth_platform::{wins, Post};
use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use windows::core::*;
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

const CLASS: PCWSTR = w!("SmoothFiles");
const WAKE: u32 = WM_APP + 1;
/// `WM_COPYDATA`: show this folder.
const OPEN: usize = 0x534D_4601;
const NOTE: usize = 1;

/// Start it, or let the one that is open show this folder too.
pub fn open(path: Option<&str>) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let mut c = std::process::Command::new(exe);
    c.arg("--files");
    if let Some(p) = path {
        c.arg(p);
    }
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    c.spawn().is_ok()
}

/// What happened to the window.
pub enum In {
    Move(i32, i32),
    Leave,
    Press(i32, i32, bool),
    Release(i32, i32),
    Right(i32, i32),
    Middle(i32, i32),
    Side(bool),
    Wheel(f32, i32, i32),
    Key(u16),
    Char(char),
    Size,
    Active(bool),
    /// The settings of Windows or ours may be different now.
    Look,
    Wake,
    Tick,
    Open(String),
    Over(Option<String>),
    Dropped(Vec<String>, String, bool),
    /// The mouse was taken away.
    Lost,
}

struct Screen {
    h: isize,
    layer: Layer,
    back: SpriteVisual,
    gfx: std::rc::Rc<Gfx>,
    _target: DesktopWindowTarget,
    scale: f32,
}
struct App {
    m: Model,
    s: Screen,
    rx: Receiver<work::Msg>,
    pics: Sender<String>,
    asked: HashSet<String>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<In>> = const { RefCell::new(VecDeque::new()) };
    static AT_WORK: Cell<bool> = const { Cell::new(false) };
    static WATCHED: Cell<bool> = const { Cell::new(false) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
}

/// Everything goes through here, one after the other. Menus and dragging run loops of their own in which more happens, so
/// they are started only when nothing is in the middle of anything.
pub fn feed(e: In) {
    QUEUE.with_borrow_mut(|q| q.push_back(e));
    if AT_WORK.replace(true) {
        return;
    }
    while let Some(e) = QUEUE.with_borrow_mut(VecDeque::pop_front) {
        APP.with_borrow_mut(|a| {
            if let Some(a) = a {
                a.on(e);
            }
        });
    }
    AT_WORK.set(false);
    let (after, h) = APP.with_borrow_mut(|a| a.as_mut().map_or((vec![], 0), |a| (std::mem::take(&mut a.m.after), a.s.h)));
    for x in after {
        then(h, x);
    }
}
/// The folder under a point of the window, for something dragged over it.
pub fn target(x: i32, y: i32) -> Option<String> {
    APP.with(|a| a.try_borrow().ok()?.as_ref().and_then(|a| a.m.target(x as f32 / a.s.scale, y as f32 / a.s.scale)))
}
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

impl App {
    fn on(&mut self, e: In) {
        let k = self.s.scale;
        let at = |x: i32, y: i32| (x as f32 / k, y as f32 / k);
        let m = &mut self.m;
        // The first folder comes a moment after the window.
        if m.tabs.is_empty() && matches!(e, In::Press(..) | In::Release(..) | In::Right(..) | In::Middle(..) | In::Side(_) | In::Key(_) | In::Char(_) | In::Dropped(..)) {
            return;
        }
        match e {
            In::Move(x, y) => {
                m.move_to(Some(at(x, y)));
                // Windows has just put the arrow there again.
                let edge = m.press.as_ref().map_or(m.hover == Some(model::Hit::Edge), |p| p.hit == model::Hit::Edge);
                if edge {
                    unsafe {
                        if let Ok(c) = LoadCursorW(None, IDC_SIZEWE) {
                            SetCursor(Some(c));
                        }
                    }
                }
            }
            In::Leave => m.move_to(None),
            In::Press(x, y, twice) => {
                let (x, y) = at(x, y);
                m.press(x, y, twice);
                unsafe {
                    SetCapture(hwnd(self.s.h));
                }
            }
            In::Release(x, y) => {
                let (x, y) = at(x, y);
                m.release(x, y);
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
            In::Right(x, y) => {
                let (x, y) = at(x, y);
                m.right(x, y);
            }
            In::Middle(x, y) => {
                let (x, y) = at(x, y);
                m.middle(x, y);
            }
            In::Side(back) => m.key(if back { VK_BROWSER_BACK } else { VK_BROWSER_FORWARD }.0),
            In::Wheel(by, x, y) => {
                let (x, y) = at(x, y);
                m.wheel(by, x, y);
            }
            In::Key(k) => m.key(k),
            In::Char(c) => m.char(c),
            In::Size => {
                m.full = unsafe { IsZoomed(hwnd(self.s.h)).as_bool() };
                m.dirty = true;
            }
            In::Active(on) => {
                m.active = on;
                m.dirty = true;
                if on {
                    m.refresh();
                    // Somebody may have given a folder another picture. The old ones stay until the new ones are here.
                    for k in m.pics.borrow().keys().filter(|k| k.starts_with("own:") || k.starts_with("bar:")) {
                        let _ = self.pics.send(k.clone());
                    }
                    self.look();
                }
            }
            In::Look => self.look(),
            In::Wake => {
                while let Ok(x) = self.rx.try_recv() {
                    let look = matches!(&x, work::Msg::Look(p, _, c) if **p != self.m.pal || **c != self.m.cfg);
                    let note = self.m.note.is_some();
                    let icon = matches!(x, work::Msg::Icon(..));
                    self.m.hear(x);
                    if look {
                        self.s.dress(&self.m);
                    }
                    if icon {
                        self.icons_changed();
                    }
                    if self.m.note.is_some() && !note {
                        self.remind();
                    }
                }
            }
            In::Tick => {}
            In::Open(p) => work::look_at(self.m.post.clone(), p, true),
            In::Over(to) => {
                if to != m.drop {
                    m.drop = to;
                    m.dirty = true;
                }
            }
            In::Dropped(files, to, copy) => m.send(files, &to, copy),
            In::Lost => {
                if m.press.take().is_some() {
                    m.dirty = true;
                }
            }
        }
        self.m.settle();
        if self.m.note.is_some() {
            self.remind();
        }
        if self.m.dirty {
            unsafe {
                let _ = InvalidateRect(Some(hwnd(self.s.h)), None, false);
            }
        }
    }
    /// What is said at the bottom goes away by itself.
    fn remind(&self) {
        let left = self.m.note.as_ref().map_or(0, |n| n.until.saturating_duration_since(std::time::Instant::now()).as_millis() as u32);
        unsafe {
            SetTimer(Some(hwnd(self.s.h)), NOTE, left + 20, None);
        }
    }
    fn look(&self) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(hwnd(self.s.h), &mut r);
        }
        work::look(self.m.post.clone(), ((r.left + r.right) / 2, (r.top + r.bottom) / 2));
    }
    fn paint(&mut self) {
        self.m.dirty = false;
        if self.m.pics.borrow().len() > 1200 {
            self.m.pics.borrow_mut().clear();
            self.asked.clear();
        }
        let (w, h) = self.s.size();
        if w == 0 || h == 0 {
            return;
        }
        let k = self.s.scale;
        let _ = self.s.back.SetSize(Vector2 { X: w as f32, Y: h as f32 });
        let m = &self.m;
        let mut spots = vec![];
        let r = self.s.layer.paint(w as f32 / k, h as f32 / k, k, |p| spots = view::paint(p, m));
        if r.is_err() && self.s.gfx.recover() {
            let _ = self.s.layer.paint(w as f32 / k, h as f32 / k, k, |p| spots = view::paint(p, m));
        }
        self.m.spots = spots;
        // Something else may be under the pointer now.
        let was = self.m.hover.clone();
        self.m.move_to(self.m.mouse);
        if was != self.m.hover {
            unsafe {
                let _ = InvalidateRect(Some(hwnd(self.s.h)), None, false);
            }
        }
        for k in work::unasked(&self.asked, self.m.wanted.take()) {
            self.asked.insert(k.clone());
            let _ = self.pics.send(k);
        }
        if let Some((at, name)) = self.m.tabs.get(self.m.tab).map(|t| t.place().at.clone()).map(|at| (at.clone(), self.m.shown_name(&at))) {
            let h = hwnd(self.s.h);
            if wins::title(self.s.h) != name {
                smooth_platform::arrange::say_folder(self.s.h, &at);
                unsafe {
                    let _ = SetWindowTextW(h, &HSTRING::from(name));
                }
            }
        }
    }
    /// The bar shows the same folders with the same pictures, and reads them from what is saved.
    fn icons_changed(&mut self) {
        self.save();
        crate::win::pin(&[]);
    }
    fn save(&mut self) {
        let h = hwnd(self.s.h);
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        unsafe {
            if GetWindowPlacement(h, &mut p).is_ok() {
                let r = p.rcNormalPosition;
                self.m.kept.place = Some([r.left, r.top, r.right - r.left, r.bottom - r.top]);
                self.m.kept.full = IsZoomed(h).as_bool() || IsIconic(h).as_bool() && p.flags.contains(WPF_RESTORETOMAXIMIZED);
            }
        }
        let _ = store::save(&store_path(), &self.m.keep());
    }
}
fn store_path() -> std::path::PathBuf {
    data_dir().join("explorer.json")
}

impl Screen {
    fn new(h: isize) -> Result<Screen> {
        let gfx = Gfx::new()?;
        let c = &gfx.compositor;
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(h), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let back = c.CreateSpriteVisual()?;
        let layer = gfx.layer()?;
        root.Children()?.InsertAtTop(&back)?;
        root.Children()?.InsertAtTop(&layer.visual)?;
        Ok(Screen { h, layer, back, _target: target, scale: unsafe { GetDpiForWindow(hwnd(h)) } as f32 / 96.0, gfx })
    }
    fn size(&self) -> (i32, i32) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd(self.h), &mut r);
        }
        (r.right, r.bottom)
    }
    /// Glass, title and typeface as they are now.
    fn dress(&self, m: &Model) {
        let c = &self.gfx.compositor;
        let glass = || -> Result<()> {
            if m.cfg.look.glass != Glass::Solid && util::win11() && util::system_look().transparency {
                let src = CompositionEffectSourceParameter::Create(h!("behind"))?;
                let fx = Effect::saturation(src.cast::<IGraphicsEffectSource>()?, if m.pal.dark { 1.55 } else { 1.35 });
                let brush = c.CreateEffectFactory(&fx)?.CreateBrush()?;
                brush.SetSourceParameter(h!("behind"), &c.CreateHostBackdropBrush()?)?;
                self.back.SetBrush(&brush)
            } else {
                self.back.SetBrush(&c.CreateColorBrushWithColor(ui_color(m.pal.solid))?)
            }
        };
        if glass().is_err() {
            if let Ok(b) = c.CreateColorBrushWithColor(ui_color(m.pal.solid)) {
                let _ = self.back.SetBrush(&b);
            }
        }
        self.gfx.shared.set_family(&m.cfg.look.font);
        menu::dark(m.pal.dark);
        let dark = BOOL::from(m.pal.dark);
        unsafe {
            let _ = DwmSetWindowAttribute(hwnd(self.h), DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        }
    }
}

/// Things that wait for somebody or call others.
fn then(h: isize, a: After) {
    unsafe {
        let w = hwnd(h);
        match a {
            After::Close => {
                let _ = PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            After::Minimise => {
                let _ = ShowWindow(w, SW_MINIMIZE);
            }
            After::Zoom => {
                let _ = ShowWindow(w, if IsZoomed(w).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
            }
            After::Drag(v) => {
                let _ = ReleaseCapture();
                drag::out(h, &v);
            }
            After::Copy(v, cut) => {
                let r = drag::put(&v, cut);
                with(|a| {
                    a.m.cut = if cut && r.is_ok() { v.into_iter().collect() } else { HashSet::new() };
                    if let Err(e) = r {
                        a.m.say(&e.message(), true);
                    }
                });
                feed(In::Tick);
            }
            After::Paste(to) => {
                let (v, cut) = drag::get();
                if v.is_empty() {
                    with(|a| a.m.say(tr("There are no files on the clipboard"), true));
                } else {
                    if cut {
                        drag::clear();
                    }
                    with(|a| {
                        a.m.cut.clear();
                        a.m.send(v, &to, !cut);
                    });
                }
                feed(In::Tick);
            }
            After::CopyText(s) => {
                clipboard::write(h, &Clip::Text(s));
            }
            After::PasteText => {
                if let Some(Clip::Text(s)) = clipboard::read(h) {
                    with(|a| a.m.insert(&s));
                    feed(In::Tick);
                }
            }
            After::Properties(v) => {
                menu::ask(h, &v, "properties");
            }
            After::Pin(v) => {
                let ok = crate::win::pin(&v);
                with(|a| {
                    a.m.say(if ok { tr("It is on the bar now") } else { tr("Smooth is not running, so there is no bar to pin it to") }, !ok);
                    // The bar writes it down a moment later.
                    let post = a.m.post.clone();
                    util::thread("later", move || {
                        std::thread::sleep(std::time::Duration::from_millis(1500));
                        work::sides(post);
                    });
                });
                feed(In::Tick);
            }
            After::MenuFiles(v) => files_menu(h, v),
            After::MenuSpace(dir) => space_menu(h, dir),
            After::MenuSide(p) => side_menu(h, p),
        }
    }
}

const NEW_TAB: u32 = 1;
const STAR: u32 = 2;
const PIN: u32 = 3;
const NEW_FOLDER: u32 = 4;
const ICON: u32 = 5;
const NO_ICON: u32 = 6;
const BY: u32 = 10;
const HIDDEN: u32 = 14;
const COLOUR: u32 = 100;

/// Lines about a folder: the same in a list and at the side.
fn folder_lines(p: &str) -> Vec<Line> {
    let low = p.to_lowercase();
    let (star, colour, icon) = with(|a| (a.m.is_favourite(p), a.m.kept.colours.get(&low).copied(), a.m.kept.icons.contains_key(&low))).unwrap_or_default();
    let colours = COLOURS.iter().enumerate().map(|(i, c)| (COLOUR + i as u32, colour_name(c.1).to_string(), colour == Some(i)));
    let mut v = vec![
        Line::Item(NEW_TAB, tr("Open in a new tab").into(), false),
        Line::Item(STAR, if star { tr("Remove from favourites") } else { tr("Add to favourites") }.into(), false),
        Line::More(tr("Colour of the folder").into(), colours.chain([(COLOUR + COLOURS.len() as u32, tr("As the folder it is in").into(), colour.is_none())]).collect()),
        Line::Item(ICON, tr("Change icon…").into(), false),
    ];
    if icon {
        v.push(Line::Item(NO_ICON, tr("Original icon").into(), false));
    }
    v
}
fn colour_name(n: &str) -> &'static str {
    match n {
        "Amber" => tr("Amber"),
        "Blue" => tr("Blue"),
        "Green" => tr("Green"),
        "Violet" => tr("Violet"),
        "Red" => tr("Red"),
        "Pink" => tr("Pink"),
        "Turquoise" => tr("Turquoise"),
        _ => tr("Grey"),
    }
}
/// Whether it was one of the lines above.
fn folder_done(p: &str, n: u32) {
    with(|a| match n {
        NEW_TAB => a.m.add_tab(p),
        STAR => a.m.favourite(p),
        ICON => work::choose_icon(a.m.post.clone(), p.into()),
        NO_ICON => {
            a.m.set_icon(p, None);
            a.icons_changed();
        }
        n if n >= COLOUR => a.m.colour(p, Some((n - COLOUR) as usize).filter(|i| *i < COLOURS.len())),
        _ => {}
    });
}
fn files_menu(h: isize, v: Vec<String>) {
    let one = with(|a| a.m.single().filter(|s| s.0.folder).map(|s| s.1)).flatten();
    let mut lines = one.as_deref().map(folder_lines).unwrap_or_default();
    if v.iter().all(|p| p.contains(":\\")) {
        lines.push(Line::Item(PIN, tr("Pin to the bar of Smooth").into(), false));
    }
    let more = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    let mut ours = vec!["rename", "delete", "cut", "copy", "paste"];
    if one.is_some() {
        ours.push("open");
    }
    match menu::show(h, About::Files(&v), &lines, util::cursor(), more, &ours) {
        Chosen::Own(PIN) => then(h, After::Pin(v)),
        Chosen::Own(n) => {
            if let Some(p) = one {
                folder_done(&p, n);
            }
        }
        Chosen::Word(w) => match w.as_str() {
            "rename" => drop(with(|a| {
                if let Some(n) = a.m.t().place().picks.single().map(str::to_string) {
                    a.m.rename(&n);
                }
            })),
            "delete" => feed(In::Key(VK_DELETE.0)),
            "open" => drop(with(|a| a.m.open_chosen())),
            "cut" | "copy" => then(h, After::Copy(v, w == "cut")),
            // Into the folder itself.
            "paste" => then(h, After::Paste(one.unwrap_or_else(|| f::parent(&v[0]).unwrap_or_default().into()))),
            _ => {}
        },
        _ => {}
    }
    feed(In::Tick);
}
fn space_menu(h: isize, dir: String) {
    let Some((by, down, hidden)) = with(|a| (a.m.kept.by, a.m.kept.down, a.m.kept.hidden)) else { return };
    let all = [f::By::Name, f::By::Size, f::By::Changed];
    let sorted = [tr("Name"), tr("Size"), tr("Changed")]
        .iter()
        .enumerate()
        .map(|(i, n)| {
            (
                BY + i as u32,
                format!(
                    "{n}{}",
                    if all[i] != by {
                        ""
                    } else if down {
                        " ↓"
                    } else {
                        " ↑"
                    }
                ),
                all[i] == by,
            )
        })
        .collect();
    let lines = [Line::Item(NEW_FOLDER, tr("New folder").into(), false), Line::More(tr("Sort by").into(), sorted), Line::Item(HIDDEN, tr("Show hidden files").into(), hidden)];
    match menu::show(h, About::Space(&dir), &lines, util::cursor(), false, &["paste"]) {
        Chosen::Own(NEW_FOLDER) => drop(with(|a| a.m.new_folder())),
        Chosen::Own(HIDDEN) => drop(with(|a| a.m.hide())),
        Chosen::Own(n) if (BY..BY + 3).contains(&n) => drop(with(|a| a.m.sort(all[(n - BY) as usize]))),
        Chosen::Word(_) => then(h, After::Paste(dir)),
        _ => {}
    }
    feed(In::Tick);
}
fn side_menu(h: isize, p: String) {
    if let Chosen::Own(n) = menu::show(h, About::None, &folder_lines(&p), util::cursor(), false, &[]) {
        folder_done(&p, n);
    }
    feed(In::Tick);
}

fn frame(h: HWND) -> i32 {
    unsafe {
        let d = GetDpiForWindow(h);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d)
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        if let Some(r) = menu::message(m, w, l) {
            return r;
        }
        match m {
            // The frame keeps its sides, where the window is pulled larger, and its shadow; the title is ours.
            WM_NCCALCSIZE if w.0 != 0 => {
                let r = &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                let top = r.top;
                let out = DefWindowProcW(h, m, w, l);
                if out.0 != 0 {
                    return out;
                }
                r.top = top + if IsZoomed(h).as_bool() { frame(h) } else { 0 };
                return LRESULT(0);
            }
            WM_NCHITTEST => {
                let out = DefWindowProcW(h, m, w, l);
                if out.0 != HTCLIENT as isize && out.0 != HTCAPTION as isize && out.0 != HTTOP as isize {
                    return out;
                }
                let mut p = POINT { x, y };
                let _ = ScreenToClient(h, &mut p);
                if p.y < frame(h) * 2 / 3 && !IsZoomed(h).as_bool() {
                    return LRESULT(HTTOP as isize);
                }
                let hit = APP.with(|a| a.try_borrow().ok().and_then(|a| a.as_ref().and_then(|a| a.m.hit(p.x as f32 / a.s.scale, p.y as f32 / a.s.scale).cloned())));
                return LRESULT(match hit {
                    Some(model::Hit::Caption) => HTCAPTION,
                    // Windows 11 shows its layouts there.
                    Some(model::Hit::Maximise) => HTMAXBUTTON,
                    _ => HTCLIENT,
                } as isize);
            }
            WM_NCMOUSEMOVE => {
                let mut p = POINT { x, y };
                let _ = ScreenToClient(h, &mut p);
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                feed(In::Move(p.x, p.y));
                return DefWindowProcW(h, m, w, l);
            }
            WM_NCMOUSELEAVE => {
                feed(In::Leave);
                return DefWindowProcW(h, m, w, l);
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w.0 == HTMAXBUTTON as usize => return LRESULT(0),
            WM_NCLBUTTONUP if w.0 == HTMAXBUTTON as usize => {
                then(id(h), After::Zoom);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let _ = ValidateRect(Some(h), None);
                with(App::paint);
            }
            WM_SIZE => {
                feed(In::Size);
                // Now, not when there is time: the window would show the old picture while it is being pulled.
                with(App::paint);
            }
            WM_GETMINMAXINFO => {
                let i = &mut *(l.0 as *mut MINMAXINFO);
                let k = GetDpiForWindow(h) as i32;
                (i.ptMinTrackSize.x, i.ptMinTrackSize.y) = (760 * k / 96, 460 * k / 96);
            }
            WM_DPICHANGED => {
                with(|a| {
                    a.s.scale = (w.0 & 0xffff) as f32 / 96.0;
                });
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                feed(In::Size);
            }
            WM_MOUSEMOVE => {
                if !WATCHED.replace(true) {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
                feed(In::Move(x, y));
            }
            WM_MOUSELEAVE => {
                WATCHED.set(false);
                feed(In::Leave);
            }
            WM_LBUTTONDOWN => feed(In::Press(x, y, false)),
            WM_LBUTTONDBLCLK => feed(In::Press(x, y, true)),
            WM_LBUTTONUP => feed(In::Release(x, y)),
            WM_RBUTTONUP => feed(In::Right(x, y)),
            WM_MBUTTONUP => feed(In::Middle(x, y)),
            WM_XBUTTONUP => {
                feed(In::Side(w.0 >> 16 & 0xffff == 1));
                return LRESULT(1);
            }
            WM_CAPTURECHANGED => feed(In::Lost),
            WM_MOUSEWHEEL => {
                let mut p = POINT { x, y };
                let _ = ScreenToClient(h, &mut p);
                feed(In::Wheel((w.0 >> 16) as i16 as f32 / 120.0, p.x, p.y));
            }
            WM_KEYDOWN => feed(In::Key(w.0 as u16)),
            WM_SYSKEYDOWN => {
                // Alt with an arrow or Enter is ours; Alt+F4 and Alt+Space are not.
                if [VK_LEFT, VK_RIGHT, VK_UP, VK_RETURN].iter().any(|k| k.0 as usize == w.0) {
                    feed(In::Key(w.0 as u16));
                } else {
                    return DefWindowProcW(h, m, w, l);
                }
            }
            WM_CHAR => {
                let u = w.0 as u16;
                if (0xD800..0xDC00).contains(&u) {
                    HIGH.set(u);
                } else {
                    let pair = [HIGH.take(), u];
                    let s = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
                    if let Some(Ok(c)) = char::decode_utf16(s.iter().copied()).next() {
                        feed(In::Char(c));
                    }
                }
            }
            WM_ACTIVATE => {
                feed(In::Active(w.0 & 0xffff != WA_INACTIVE as usize));
                return DefWindowProcW(h, m, w, l);
            }
            WM_SETTINGCHANGE => feed(In::Look),
            WM_TIMER if w.0 == NOTE => {
                let _ = KillTimer(Some(h), NOTE);
                feed(In::Tick);
            }
            WM_COPYDATA => {
                let d = &*(l.0 as *const COPYDATASTRUCT);
                if d.dwData != OPEN {
                    return LRESULT(0);
                }
                // Without a folder it is only wanted in front.
                if d.cbData >= 2 && !d.lpData.is_null() {
                    feed(In::Open(String::from_utf16_lossy(std::slice::from_raw_parts(d.lpData as *const u16, d.cbData as usize / 2))));
                }
                if IsIconic(h).as_bool() {
                    let _ = ShowWindow(h, SW_RESTORE);
                }
                let _ = SetForegroundWindow(h);
                return LRESULT(1);
            }
            WM_CLOSE => {
                let busy = with(|a| a.m.busy.is_some()).unwrap_or(false);
                if busy {
                    // It would be cut off in the middle.
                    with(|a| a.m.say(tr("Something else is still being done"), true));
                    feed(In::Tick);
                    return LRESULT(0);
                }
                with(App::save);
                drag::leave();
                let _ = DestroyWindow(h);
            }
            WM_ENDSESSION if w.0 != 0 => {
                with(App::save);
            }
            WM_DESTROY => {
                let _ = windows::Win32::System::Ole::RevokeDragDrop(h);
                PostQuitMessage(0);
            }
            WAKE => feed(In::Wake),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

/// Ask the window to close and wait a moment for it: it would keep the program's file from being replaced or deleted. It
/// stays if it is in the middle of copying something: then this is `false`.
pub fn leave() -> bool {
    for _ in 0..30 {
        unsafe {
            let Ok(h) = FindWindowW(CLASS, None) else { return true };
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}
/// What the file window keeps. Only written while it is closed.
pub fn kept() -> Kept {
    store::load(&store_path())
}
pub fn put(k: &Kept) -> std::io::Result<()> {
    store::save(&store_path(), k)
}
/// The picture chosen in the file window for a folder.
pub fn icon_of(path: &str) -> Option<String> {
    store::load::<Kept>(&store_path()).icons.remove(&path.to_lowercase())
}
/// Give the folder to a window that is already open.
fn hand_over(path: &str) -> bool {
    unsafe {
        let Ok(h) = FindWindowW(CLASS, None) else { return false };
        let t: Vec<u16> = path.encode_utf16().collect();
        let d = COPYDATASTRUCT { dwData: OPEN, cbData: t.len() as u32 * 2, lpData: t.as_ptr() as _ };
        let mut out = 0usize;
        util::earn_foreground();
        let _ = AllowSetForegroundWindow(wins::pid(h));
        SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 3000, Some(&mut out)).0 != 0 && out == 1
    }
}

pub fn run(path: &str) {
    let path = f::tidy(path);
    if hand_over(&path) {
        return;
    }
    std::panic::set_hook(Box::new(|p| {
        let text = format!("{} {}\n{p}\n{}\n", smooth_core::APP, env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture());
        let _ = std::fs::write(data_dir().join("crash-files.txt"), text);
    }));
    let r = std::panic::catch_unwind(|| start(&path));
    if !matches!(r, Ok(Ok(()))) {
        if let Ok(Err(e)) = r {
            let _ = std::fs::write(data_dir().join("crash-files.txt"), format!("{} {}\n{e:?}\n", smooth_core::APP, env!("CARGO_PKG_VERSION")));
        }
        // Nobody should be left without their files.
        util::run("explorer.exe", &if path.is_empty() { String::new() } else { format!("\"{path}\"") }, false);
        std::process::exit(1);
    }
}

fn start(path: &str) -> Result<()> {
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_ID));
        OleInitialize(None)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE })?;
        let kept: Kept = store::load(&store_path());
        let cfg = Config::load(&data_dir().join("config.toml"));
        let (pal, h24) = work::colours(&cfg, Color::parse(&kept.accent));

        let hi = GetModuleHandleW(None)?;
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc),
            hInstance: hi.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(hi.into()), PCWSTR(1 as _)).unwrap_or_default(),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(Error::from_thread());
        }
        let (x, y, w, h) = place(&kept);
        let win = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, CLASS, w!("Smooth"), WS_OVERLAPPEDWINDOW, x, y, w, h, None, None, Some(hi.into()), None)?;
        let me = id(win);
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(win, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
        let _ = wins::name_app(me, APP_ID);
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(win, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
        work::OWNER.store(me, Relaxed);

        let s = Screen::new(me)?;
        let (tx, rx) = channel();
        let post: Post<work::Msg> = Arc::new(move |m| {
            if tx.send(m).is_ok() {
                let _ = PostMessageW(Some(hwnd(work::OWNER.load(Relaxed))), WAKE, WPARAM(0), LPARAM(0));
            }
        });
        let mut m = Model::new(pal, h24, cfg, kept, s.gfx.shared.clone(), post.clone(), true);
        for t in m.kept.tabs.clone() {
            if !t.is_empty() {
                m.add_tab(&t);
            }
        }
        m.turn_to(m.kept.tab);
        s.dress(&m);
        let full = m.kept.full;
        APP.set(Some(App { m, s, rx, pics: work::pictures(post.clone()), asked: HashSet::new() }));
        work::sides(post.clone());
        // Without the frame at the top, which only a new look at the window brings about.
        let _ = SetWindowPos(win, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE);
        drag::accept(me);
        if !path.is_empty() {
            feed(In::Open(path.into()));
        }
        feed(In::Look);
        let _ = ShowWindow(win, if full { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL });
        util::earn_foreground();
        let _ = SetForegroundWindow(win);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        APP.set(None);
        Ok(())
    }
}
/// Where it was, if that is still on a screen; otherwise in the middle of the main one.
fn place(k: &Kept) -> (i32, i32, i32, i32) {
    let all = util::monitors();
    if let Some([x, y, w, h]) = k.place.filter(|p| p[2] > 200 && p[3] > 200) {
        if all.iter().any(|m| x + w / 2 > m.x && x + w / 2 < m.x + m.w && y + 20 > m.y && y + 20 < m.y + m.h) {
            return (x, y, w, h);
        }
    }
    let Some(m) = all.first() else { return (100, 100, 1200, 760) };
    let (w, h) = (((1320.0 * m.scale) as i32).min(m.w * 9 / 10), ((800.0 * m.scale) as i32).min(m.h * 8 / 10));
    (m.x + (m.w - w) / 2, m.y + (m.h - h) / 2, w, h)
}

/// The window with made-up files, for looking at it without one.
pub fn demo(p: &mut smooth_compose::Painter, name: &str, pal: smooth_core::color::Palette) {
    use f::{Entry, Picks};
    use model::{Listing, Look, Place};
    let day = 86_400;
    let now = util::now();
    let dir = |n: &str, d: i64| Entry { name: n.into(), folder: true, changed: now - d * day, ..Default::default() };
    let file = |n: &str, kb: u64, d: i64| Entry { name: n.into(), size: kb * 1024, changed: now - d * day, ..Default::default() };
    let kept = Kept { colours: [(r"c:\work\ev".to_string(), 1), (r"c:\work\gaiaform".into(), 2), (r"c:\work\ev\lx2030\dossiers".into(), 3)].into(), ..Default::default() };

    let Ok(fonts) = Gfx::fonts() else { return };
    let sh = std::rc::Rc::new(fonts);
    let mut m = Model::new(pal, true, Config::default(), kept, sh, Arc::new(|_| {}), false);
    m.usual = [r"C:\Work\EV", r"C:\Work\GAIAFORM", r"C:\Users\a\Desktop", r"C:\Users\a\Downloads"].map(String::from).to_vec();
    m.names = [(r"c:\users\a\desktop".to_string(), "Ambiente de trabalho".to_string()), (r"c:\users\a\downloads".into(), "Transferências".into())].into();
    m.on_bar = [r"C:\Work\EV\LX2030\EV_LX2030.xlsx", r"C:\Work\GAIAFORM\GF_LX2030.xlsx"].map(|p| work::Pin { name: util::file_stem(p), path: p.into(), folder: false, icon: None }).into();
    let drive = |r: &str, l: &str, free: u64, total: u64| smooth_platform::folder::Drive { root: r.into(), label: l.into(), free: free << 30, total: total << 30, fixed: true };
    m.drives = vec![drive("C:\\", "Sistema", 185, 476), drive("E:\\", "Dados", 740, 1000)];
    let at = r"C:\Work\EV\LX2030";
    let lx = vec![
        dir("Certificados", 7),
        dir("Cronogramas", 11),
        dir("Dossiers", 14),
        dir("Mapas de controlo", 0),
        dir("Sumários", 26),
        file("Cronograma geral.xlsx", 96, 7),
        file("EV_LX2030.xlsx", 248, 0),
        file("Lista de turmas.docx", 41, 14),
        file("Plano de formação.pdf", 1843, 26),
        file("Resumo mensal.pdf", 620, 400),
    ];
    let mut put = |d: &str, v: Vec<Entry>| {
        m.dirs.insert(d.to_lowercase(), Listing { all: v, look: Look::Ready });
    };
    put("C:\\", vec![dir("Users", 90), dir("Work", 1)]);
    put(r"C:\Work", vec![dir("EV", 0), dir("GAIAFORM", 1), dir("Modelos", 60)]);
    put(r"C:\Work\EV", vec![dir("Cheque-Formação", 3), dir("DGERT", 40), dir("EFA", 9), dir("LX2030", 0), dir("Madeira 2030", 2), dir("Moodle", 1)]);
    put(r"C:\Work\GAIAFORM", vec![dir("Certificados", 10), dir("Cronogramas", 18), file("GF_LX2030.xlsx", 231, 1), file("Lista de turmas.docx", 38, 17)]);
    put(at, lx);
    let known = [("Autores", "Rui Dias"), ("Guardado por último por", "Rui Dias"), ("Data de criação", "03/09/2026 10:12"), ("Data de acesso", "01/01/2027 07:55"), ("Proprietário", "PC\\rui")];
    m.facts = (format!(r"{at}\EV_LX2030.xlsx|{now}"), known.map(|(k, v)| (k.to_string(), v.to_string())).to_vec());
    m.add_tab(at);
    m.add_tab(r"C:\Users\a\Downloads");
    m.turn_to(0);
    let t = &mut m.tabs[0];
    t.places[0].picks = Picks::one("EV_LX2030.xlsx");
    match name {
        "two" => {
            t.mode = Mode::Two;
            t.places[0].picks = Picks::many(["EV_LX2030.xlsx", "Plano de formação.pdf"].map(String::from));
            t.places[1] = Place::new(r"C:\Work\GAIAFORM");
            m.busy = Some(model::Busy { what: format!("{} GAIAFORM", tr("Copying {} to").replace("{}", &model::files_word(2))), part: 0.64, stop: Default::default() });
        }
        "grid" => t.mode = Mode::Grid,
        "rename" => m.rename("EV_LX2030.xlsx"),
        _ => {}
    }
    view::paint(p, &m);
}

#[cfg(test)]
mod tests;
