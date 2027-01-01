//! The desktop picture: which it is, what it looks like, and changing it.
use crate::image::{self, Pixels};
use crate::util::take;
use crate::Post;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use windows::core::*;
use windows::Win32::Foundation::{HANDLE, RECT, WAIT_FAILED};
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForMultipleObjects};
use windows::Win32::UI::Shell::*;

fn desktop() -> Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

/// The picture shown at a point of the desktop, or a plain colour if there is none.
pub enum Picture {
    File(String),
    Colour(u8, u8, u8),
}
pub fn current(x: i32, y: i32) -> Picture {
    let read = || -> Result<Picture> {
        unsafe {
            let d = desktop()?;
            let mut path = String::new();
            for i in 0..d.GetMonitorDevicePathCount()? {
                let m = d.GetMonitorDevicePathAt(i)?;
                let r: RECT = d.GetMonitorRECT(PCWSTR(m.0)).unwrap_or_default();
                let here = x >= r.left && x < r.right && y >= r.top && y < r.bottom;
                let p = if here { d.GetWallpaper(PCWSTR(m.0)).map(take).unwrap_or_default() } else { String::new() };
                CoTaskMemFree(Some(m.0 as _));
                if here {
                    path = p;
                    break;
                }
            }
            if path.is_empty() {
                path = d.GetWallpaper(PCWSTR::null()).map(take).unwrap_or_default();
            }
            if !path.is_empty() && std::path::Path::new(&path).is_file() {
                return Ok(Picture::File(path));
            }
            // Live wallpapers leave a copy of a frame here, and so does Windows itself.
            if let Some(p) = copy().filter(|p| !path.is_empty() && p.is_file()) {
                return Ok(Picture::File(p.to_string_lossy().into_owned()));
            }
            let c = d.GetBackgroundColor()?.0;
            Ok(Picture::Colour(c as u8, (c >> 8) as u8, (c >> 16) as u8))
        }
    };
    read().unwrap_or(Picture::Colour(20, 22, 30))
}

/// Where Windows keeps its own copy of the picture.
fn copy() -> Option<PathBuf> {
    Some(Path::new(&std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"))
}

/// Which pictures there are, and how old: different after any change.
fn mark() -> Vec<(String, Option<SystemTime>)> {
    let age = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let mut v: Vec<String> = vec![];
    unsafe {
        if let Ok(d) = desktop() {
            for i in 0..d.GetMonitorDevicePathCount().unwrap_or(0) {
                let Ok(m) = d.GetMonitorDevicePathAt(i) else { continue };
                v.push(d.GetWallpaper(PCWSTR(m.0)).map(take).unwrap_or_default());
                CoTaskMemFree(Some(m.0 as _));
            }
            v.push(d.GetWallpaper(PCWSTR::null()).map(take).unwrap_or_default());
            v.push(format!("colour {}", d.GetBackgroundColor().map_or(0, |c| c.0)));
        }
    }
    let mut out: Vec<_> = v.into_iter().map(|p| (p.clone(), age(Path::new(&p)))).collect();
    out.extend(copy().map(|p| (String::new(), age(&p))));
    out
}
/// Says when the desktop has another picture. Not everybody who changes it tells the other programs, and those who do may
/// tell them before it is there: a slide show, a picture for one screen only, other programs.
pub fn watch(post: Post<()>) {
    crate::util::thread("wallpaper watch", move || unsafe {
        let open = |path: PCWSTR| {
            let mut k = HKEY::default();
            RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_NOTIFY | KEY_READ, &mut k).is_ok().then_some(k)
        };
        let keys = [open(w!(r"Control Panel\Desktop")), open(w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers"))];
        let all: Vec<(HKEY, HANDLE)> = keys.into_iter().flatten().filter_map(|k| Some((k, CreateEventW(None, false, false, None).ok()?))).collect();
        let events: Vec<HANDLE> = all.iter().map(|a| a.1).collect();
        let mut last = mark();
        loop {
            for (k, e) in &all {
                let _ = RegNotifyChangeKeyValue(*k, false, REG_NOTIFY_CHANGE_LAST_SET, Some(*e), true);
            }
            // Now and then also without being told.
            let time = Duration::from_secs(60);
            if events.is_empty() || WaitForMultipleObjects(&events, false, time.as_millis() as u32) == WAIT_FAILED {
                std::thread::sleep(time);
            }
            // Until the picture is really there.
            std::thread::sleep(Duration::from_millis(800));
            let now = mark();
            if now != last {
                last = now;
                post(());
            }
        }
    });
}

/// The desktop at `w`×`h`, cropped the way Windows fills the screen.
pub fn pixels(p: &Picture, w: u32, h: u32) -> Pixels {
    let plain = |r: u8, g: u8, b: u8| Pixels { w, h, bgra: [b, g, r, 255].repeat((w * h) as usize) };
    match p {
        Picture::Colour(r, g, b) => plain(*r, *g, *b),
        Picture::File(f) => match image::load(f, w.max(h) * 2) {
            Ok(i) => crop(&i, w, h),
            // A kind of picture we cannot read. Windows made a copy of it that we can.
            Err(_) => match copy().and_then(|p| image::load(p.to_str()?, w.max(h) * 2).ok()) {
                Some(i) => crop(&i, w, h),
                None => plain(20, 22, 30),
            },
        },
    }
}
fn crop(i: &Pixels, w: u32, h: u32) -> Pixels {
    let k = (w as f32 / i.w as f32).max(h as f32 / i.h as f32);
    let (sw, sh) = ((w as f32 / k) as u32, (h as f32 / k) as u32);
    let (x, y) = ((i.w - sw.min(i.w)) / 2, (i.h - sh.min(i.h)) / 2);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for r in 0..h {
        let sy = (y + (r as f32 / k) as u32).min(i.h - 1);
        for c in 0..w {
            let sx = (x + (c as f32 / k) as u32).min(i.w - 1);
            let at = ((sy * i.w + sx) * 4) as usize;
            out.extend_from_slice(&i.bgra[at..at + 4]);
        }
    }
    Pixels { w, h, bgra: out }
}

pub fn set(path: &str) -> bool {
    unsafe { desktop().and_then(|d| d.SetWallpaper(PCWSTR::null(), &HSTRING::from(path))).is_ok() }
}

/// Pictures to choose from: next to the current one, in Pictures\Wallpapers, and the ones that come with Windows.
pub fn choices(max: usize) -> Vec<String> {
    let mut dirs = vec![];
    if let Picture::File(f) = current(0, 0) {
        dirs.extend(std::path::Path::new(&f).parent().filter(|p| !p.ends_with("Themes")).map(|p| p.to_path_buf()));
    }
    if let Some(h) = std::env::var_os("USERPROFILE") {
        dirs.push(std::path::Path::new(&h).join(r"Pictures\Wallpapers"));
    }
    if let Some(w) = std::env::var_os("WINDIR") {
        let web = std::path::Path::new(&w).join(r"Web\Wallpaper");
        dirs.extend(std::fs::read_dir(web).into_iter().flatten().flatten().map(|d| d.path()));
    }
    let mut out: Vec<String> = vec![];
    for d in dirs {
        let mut v: Vec<_> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| ["jpg", "jpeg", "png", "bmp", "webp", "jxl"].contains(&e.to_string_lossy().to_lowercase().as_str())))
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        v.sort();
        for p in v {
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out.truncate(max);
    out
}
