//! AIMP does not tell Windows what it plays. It has an interface of its own instead: a window that answers questions,
//! and a piece of shared memory with the song. The numbers are those of `apiRemote.h` in its SDK.
use crate::image::{self, Pixels};
use crate::media::{About, Cmd, Track};
use crate::util::{self, hwnd, id};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Both the class of its window and the name of the shared memory.
const NAME: PCWSTR = w!("AIMP2_RemoteInfo");
const SHARED: usize = 2048;

const COMMAND: u32 = WM_USER + 0x75;
const NOTIFY: u32 = WM_USER + 0x76;
const PROPERTY: u32 = WM_USER + 0x77;
const COVER_ID: usize = 0x4149_5043;

const REGISTER: usize = 11;
const UNREGISTER: usize = 12;
const PLAY_PAUSE: usize = 14;
const NEXT: usize = 17;
const PREV: usize = 18;
const GET_COVER: usize = 29;

const POSITION: usize = 0x20;
const DURATION: usize = 0x30;
const STATE: usize = 0x40;
const SET: usize = 1;

/// Something has changed; look at it outside of the message that says so.
const LOOK: u32 = WM_APP + 1;
/// How often to see whether the program is there. It does not announce itself.
const SEEK_EVERY: u32 = 3000;

static PLAYER: AtomicIsize = AtomicIsize::new(0);
static NOW: Mutex<Option<Track>> = Mutex::new(None);

thread_local! {
    /// The picture that came in answer to a question.
    static COVER: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
    /// A look is already on its way.
    static DUE: Cell<bool> = const { Cell::new(false) };
}

/// What it plays, or has paused.
pub fn track() -> Option<Track> {
    NOW.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
pub fn press(c: Cmd) {
    match c {
        Cmd::Toggle => tell(COMMAND, PLAY_PAUSE, 0),
        Cmd::Next => tell(COMMAND, NEXT, 0),
        Cmd::Prev => tell(COMMAND, PREV, 0),
        Cmd::Seek(t) => tell(PROPERTY, POSITION | SET, (t.max(0.0) * 1000.0) as isize),
        _ => {}
    }
}
fn tell(msg: u32, w: usize, l: isize) {
    let h = PLAYER.load(Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(hwnd(h)), msg, WPARAM(w), LPARAM(l));
        }
    }
}
/// A player that hangs must not hold us up for long.
fn ask(h: isize, msg: u32, w: usize, l: isize) -> Option<usize> {
    let mut out = 0;
    let r = unsafe { SendMessageTimeoutW(hwnd(h), msg, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 800, Some(&mut out)) };
    (r.0 != 0).then_some(out)
}

#[derive(Debug, PartialEq)]
struct Song {
    title: String,
    artist: String,
    about: About,
}
/// How often to ask for a picture that is not there yet: the player gets it after it has begun to play.
const ASKS: u32 = 5;
/// Fifteen numbers, some of them unused, then six texts one after the other without anything between them.
fn parse(b: &[u8]) -> Option<Song> {
    let n = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize);
    let mut at = n(0).filter(|size| (88..=512).contains(size)).unwrap_or(88);
    let about = About { bitrate: n(8)? as u32, channels: n(12)? as u32, bytes: u64::from_le_bytes(b.get(20..28)?.try_into().ok()?), rate: n(32)? as u32, number: n(36)? as u32, ..Default::default() };
    // The song may be too long for the memory. What comes after the cut is missing then.
    let mut text = |len: usize| {
        let end = at.saturating_add(len.saturating_mul(2));
        let s = b.get(at..end.min(b.len())).unwrap_or_default();
        at = end;
        let s: Vec<u16> = s.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        String::from_utf16_lossy(&s).trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string()
    };
    let (album, artist) = (text(n(40)?), text(n(44)?));
    let year = text(n(48)?);
    let file = text(n(52)?);
    let genre = text(n(56)?);
    let mut title = text(n(60)?);
    if title.is_empty() {
        let name = file.rsplit(['\\', '/']).next().unwrap_or("");
        title = name.rsplit_once('.').map_or(name, |s| s.0).to_string();
    }
    Some(Song { title, artist, about: About { album, year, genre, file, ..about } })
}
fn song() -> Option<Song> {
    unsafe {
        let map = OpenFileMappingW(FILE_MAP_READ.0, false, NAME).ok()?;
        let view = MapViewOfFile(map, FILE_MAP_READ, 0, 0, SHARED);
        let s = (!view.Value.is_null()).then(|| std::slice::from_raw_parts(view.Value as *const u8, SHARED).to_vec());
        if !view.Value.is_null() {
            let _ = UnmapViewOfFile(view);
        }
        let _ = CloseHandle(map);
        parse(&s?)
    }
}
fn cover(player: isize, own: isize) -> Option<Pixels> {
    COVER.with(|c| c.take());
    ask(player, COMMAND, GET_COVER, own)?;
    let b = COVER.with(|c| c.take())?;
    image::decode(&b, 400).ok()
}
/// The picture inside the file, or the one beside it. Web radio has neither.
fn cover_of(file: &str) -> Option<Pixels> {
    let path = std::path::Path::new(file);
    if !path.is_absolute() {
        return None;
    }
    let beside = || ["cover", "folder", "front"].iter().flat_map(|n| ["jpg", "jpeg", "png"].map(|e| path.with_file_name(format!("{n}.{e}")))).find(|p| p.is_file());
    crate::folder::thumbnail(file, 400).or_else(|| image::load(beside()?.to_str()?, 400).ok())
}

/// `tx` hears `Cmd::Aimp` when there is something new to `track()`.
pub fn start(tx: Sender<Cmd>) {
    util::thread("aimp", move || unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let class = w!("SmoothAimp");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window), hInstance: module.into(), lpszClassName: class, ..Default::default() });
        let Ok(own) = CreateWindowExW(Default::default(), class, None, WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(module.into()), None) else { return };
        SetTimer(Some(own), 1, SEEK_EVERY, None);
        let mut exe = String::new();
        let mut last: Option<(Song, Option<Arc<Pixels>>)> = None;
        let mut asked = 0;
        let _ = PostMessageW(Some(own), WM_TIMER, WPARAM(1), LPARAM(0));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let mut look = false;
            if m.message == WM_TIMER {
                let h = FindWindowW(NAME, None).map_or(0, id);
                if h != PLAYER.swap(h, Relaxed) {
                    exe = util::process_path(crate::wins::pid(hwnd(h))).filter(|_| h != 0).unwrap_or_default();
                    if h != 0 {
                        ask(h, COMMAND, REGISTER, id(own));
                    }
                    look = true;
                }
                look |= h != 0 && asked < ASKS && last.as_ref().is_some_and(|l| l.1.is_none());
            } else if m.message == LOOK {
                DUE.set(false);
                look = true;
            } else {
                DispatchMessageW(&m);
            }
            if !look {
                continue;
            }
            let player = PLAYER.load(Relaxed);
            let get = |what: usize| ask(player, PROPERTY, what, 0).unwrap_or(0) as u32;
            // 0 is stopped, 1 paused, 2 playing.
            let state = if player == 0 { 0 } else { get(STATE) };
            let now = if state == 0 { None } else { song().filter(|s| !s.title.is_empty()) };
            let now = now.map(|s| {
                if last.as_ref().is_none_or(|l| l.0 != s) {
                    last = Some((s, None));
                    asked = 0;
                }
                if let Some((s, pic @ None)) = last.as_mut().filter(|_| asked < ASKS) {
                    asked += 1;
                    let own = cover(player, id(own));
                    *pic = if own.is_none() && asked == 1 { cover_of(&s.about.file) } else { own }.map(Arc::new);
                }
                let (s, cover) = last.as_ref().unwrap();
                let duration = get(DURATION) as f64 / 1000.0;
                Track {
                    app: exe.clone(),
                    title: s.title.clone(),
                    artist: s.artist.clone(),
                    cover: cover.clone(),
                    playing: state == 2,
                    position: get(POSITION) as f64 / 1000.0,
                    duration,
                    at: Instant::now(),
                    can_next: true,
                    can_prev: true,
                    can_seek: duration > 0.0,
                    sources: 1,
                    about: Arc::new(s.about.clone()),
                }
            });
            let mut held = NOW.lock().unwrap_or_else(|e| e.into_inner());
            if *held != now {
                *held = now;
                drop(held);
                if tx.send(Cmd::Aimp).is_err() {
                    break;
                }
            }
        }
        let player = PLAYER.swap(0, Relaxed);
        if player != 0 {
            ask(player, COMMAND, UNREGISTER, id(own));
        }
    });
}

unsafe extern "system" fn window(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            NOTIFY => {
                if !DUE.replace(true) {
                    let _ = PostMessageW(Some(h), LOOK, WPARAM(0), LPARAM(0));
                }
                LRESULT(0)
            }
            WM_COPYDATA => {
                let c = &*(l.0 as *const COPYDATASTRUCT);
                if c.dwData == COVER_ID && !c.lpData.is_null() && c.cbData < 20_000_000 {
                    let b = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize).to_vec();
                    COVER.with(|x| x.replace(Some(b)));
                }
                LRESULT(1)
            }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shared(texts: [&str; 6]) -> Vec<u8> {
        let mut b = vec![0u8; 88];
        b[0] = 88;
        for (i, t) in texts.iter().enumerate() {
            b[40 + i * 4..44 + i * 4].copy_from_slice(&(t.encode_utf16().count() as u32).to_le_bytes());
        }
        for (at, v) in [(8, 969u32), (12, 2), (20, 30_418_000), (32, 44_100), (36, 2)] {
            b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        b.extend(texts.concat().encode_utf16().flat_map(u16::to_le_bytes));
        b.resize(SHARED.max(b.len()), 0);
        b
    }
    #[test]
    fn songs() {
        let s = parse(&shared(["Eros", "Deftones", "2008", r"D:\Música\02. Margot.mp3", "Metal", "Margot"])).unwrap();
        assert_eq!((s.title.as_str(), s.artist.as_str(), s.about.album.as_str()), ("Margot", "Deftones", "Eros"));
        let a = &s.about;
        assert_eq!((a.year.as_str(), a.genre.as_str(), a.number, a.bitrate, a.rate, a.channels, a.bytes), ("2008", "Metal", 2, 969, 44_100, 2, 30_418_000));
        let s = parse(&shared(["", "", "", r"D:\Música\Canção v1.2.mp3", "", ""])).unwrap();
        assert_eq!(s.title, "Canção v1.2");
        // Cut off, or not what we expect.
        let long = "x".repeat(3000);
        let s = parse(&shared(["Eros", "Deftones", "", &long, "", "Margot"])[..SHARED]).unwrap();
        assert_eq!(s.artist, "Deftones");
        assert!(s.title.len() > 900 && s.title.chars().all(|c| c == 'x'), "the name of the file, as far as it goes");
        assert_eq!(parse(&[1, 2, 3]), None);
        let mut odd = shared(["a"; 6]);
        odd[40..64].fill(0xff);
        assert!(parse(&odd).unwrap().title.is_empty());
    }
}
