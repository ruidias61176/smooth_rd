//! What is open in the windows of other programs, and putting windows where they were.
use crate::util::hwnd;
use crate::wins;
use smooth_core::spaces::{address, Window};
use smooth_core::{rect, Rect};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const FOLDER: PCWSTR = w!("SmoothFolder");

/// Our file window says which folder it shows, for whoever arranges the windows.
pub fn say_folder(h: isize, path: &str) {
    unsafe {
        let old = RemovePropW(hwnd(h), FOLDER).map_or(0, |p| p.0 as usize as u16);
        if old != 0 {
            GlobalDeleteAtom(old);
        }
        // A longer name has no room there.
        if !path.is_empty() && path.encode_utf16().count() < 255 {
            let a = GlobalAddAtomW(&HSTRING::from(path));
            if a != 0 {
                let _ = SetPropW(hwnd(h), FOLDER, Some(HANDLE(a as usize as _)));
            }
        }
    }
}
fn said_folder(h: isize) -> Option<String> {
    unsafe {
        let p = GetPropW(hwnd(h), FOLDER);
        let mut b = [0u16; 256];
        let n = if p.is_invalid() { 0 } else { GlobalGetAtomNameW(p.0 as usize as u16, &mut b) };
        (n > 0).then(|| String::from_utf16_lossy(&b[..n as usize]))
    }
}
/// The folders in the windows of Explorer.
fn explorers() -> Vec<(isize, String)> {
    let list = || -> Result<Vec<(isize, String)>> {
        unsafe {
            let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
            let mut out = vec![];
            for i in 0..all.Count()? {
                let Ok(one) = all.Item(&VARIANT::from(i)) else { continue };
                let Ok(b) = one.cast::<IWebBrowser2>() else { continue };
                let (h, url) = (b.HWND()?.0, b.LocationURL().map(|u| u.to_string()).unwrap_or_default());
                let mut path = [0u16; 1024];
                let mut n = path.len() as u32;
                if !url.is_empty() && PathCreateFromUrlW(&HSTRING::from(url), PWSTR(path.as_mut_ptr()), &mut n, 0).is_ok() {
                    out.push((h, String::from_utf16_lossy(&path[..n as usize])));
                }
            }
            Ok(out)
        }
    };
    list().unwrap_or_default()
}
/// What stands in the address field of a browser. Only asked for when the user keeps a workspace.
fn page(ui: &IUIAutomation, h: isize) -> Option<String> {
    unsafe {
        let w = ui.ElementFromHandle(hwnd(h)).ok()?;
        let field = ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_EditControlTypeId.0)).ok()?;
        let e = w.FindFirst(TreeScope_Descendants, &field).ok()?;
        let v: IUIAutomationValuePattern = e.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
        address(&v.CurrentValue().ok()?.to_string())
    }
}

const BROWSERS: [&str; 9] = ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "comet.exe", "arc.exe", "zen.exe"];
pub fn browser(exe: &str) -> bool {
    let name = exe.rsplit('\\').next().unwrap_or("").to_lowercase();
    BROWSERS.contains(&name.as_str())
}

/// The room for windows on a screen.
fn room(m: HMONITOR) -> Option<(Rect, String)> {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    unsafe { GetMonitorInfoW(m, &mut i as *mut _ as _).as_bool() }.then(|| {
        let r = i.monitorInfo.rcWork;
        let n = i.szDevice.iter().position(|c| *c == 0).unwrap_or(i.szDevice.len());
        (rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32), String::from_utf16_lossy(&i.szDevice[..n]))
    })
}

/// All these windows as they are now: window, app and program. May take a moment.
pub fn look(list: &[(isize, String, String)]) -> Vec<Window> {
    let (folders, recent) = (explorers(), crate::apps::recent(60));
    let ui: Option<IUIAutomation> = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok();
    let mut out = vec![];
    for (h, app, exe) in list {
        let Some(s) = wins::seat(*h) else { continue };
        let Some((work, screen)) = room(unsafe { MonitorFromWindow(hwnd(*h), MONITOR_DEFAULTTONEAREST) }) else { continue };
        let title = wins::title(*h);
        let folder = said_folder(*h).or_else(|| folders.iter().find(|f| f.0 == *h).map(|f| f.1.clone()));
        let open = match folder {
            Some(f) => f,
            None if browser(exe) => ui.as_ref().and_then(|u| page(u, *h)).unwrap_or_default(),
            None => smooth_core::spaces::file_of(&title, &recent).unwrap_or_default(),
        };
        out.push(Window { app: app.clone(), title, open, screen, at: smooth_core::spaces::share(s.seen, work), maximised: s.maximised, minimised: s.minimised });
    }
    out
}

/// Put a window where it belongs, on its screen or else on the main one.
pub fn put(h: isize, w: &Window) {
    unsafe {
        let all = crate::util::monitors();
        let Some(m) = all.iter().find(|m| m.name == w.screen).or_else(|| all.iter().find(|m| m.primary)).or(all.first()) else { return };
        let Some((work, _)) = room(HMONITOR(m.id as _)) else { return };
        let to = smooth_core::spaces::place(w.at, work);
        let win = hwnd(h);
        if IsIconic(win).as_bool() || IsZoomed(win).as_bool() {
            let _ = ShowWindowAsync(win, SW_SHOWNOACTIVATE);
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        // On a screen with another scale it changes its size by itself, so it is told twice.
        for _ in 0..2 {
            // The edges one cannot see.
            let [l, t, r, b] = wins::seat(h).filter(|s| !s.minimised && !s.maximised).map_or([0.0; 4], |s| {
                let (a, q) = (s.whole, s.seen);
                [q.x - a.x, q.y - a.y, a.right() - q.right(), a.bottom() - q.bottom()].map(|e| e.clamp(0.0, 40.0))
            });
            let _ = SetWindowPos(win, None, (to.x - l) as i32, (to.y - t) as i32, (to.w + l + r) as i32, (to.h + t + b) as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        if w.maximised {
            let _ = ShowWindowAsync(win, SW_MAXIMIZE);
        }
        if w.minimised {
            wins::minimize(h);
        }
    }
}
/// Open an address in a window of its own of this browser.
pub fn browse(exe: &str, url: &str) -> bool {
    let flag = if exe.to_lowercase().ends_with("firefox.exe") || exe.to_lowercase().ends_with("zen.exe") { "-new-window" } else { "--new-window" };
    // Nothing in an address can end the argument it is in.
    browser(exe) && !url.contains('"') && crate::util::run(exe, &format!("{flag} \"{url}\""), false) || crate::util::open(url)
}
