//! The menu Windows has for files, with everything other programs have added to it, and a few lines of our own above.
use crate::util::hwnd;
use std::cell::RefCell;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Line {
    /// A number below 1000, and what it says.
    Item(u32, String, bool),
    /// Lines of a smaller menu; with a tick or without.
    More(String, Vec<(u32, String, bool)>),
    Gap,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    Nothing,
    Own(u32),
    /// Something Windows has a word for and we do ourselves.
    Word(String),
    /// Windows has done it.
    Done,
}
pub enum About<'a> {
    Files(&'a [String]),
    /// The empty space of a folder.
    Space(&'a str),
    /// Only our own lines.
    None,
}

const FIRST: u32 = 1000;
const LAST: u32 = 0x7fff;

thread_local! {
    static LIVE: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}
/// Some of its smaller menus are filled and drawn by whoever added them.
pub fn message(m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if !matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        return None;
    }
    // Not held on to: it may start something that sends messages.
    let c = LIVE.with_borrow(|c| c.clone())?;
    unsafe {
        if let Ok(c) = c.cast::<IContextMenu3>() {
            let mut r = LRESULT(0);
            return c.HandleMenuMsg2(m, w, l, Some(&mut r)).is_ok().then_some(r);
        }
        c.cast::<IContextMenu2>().ok()?.HandleMenuMsg(m, w, l).is_ok().then_some(LRESULT(0))
    }
}

/// Dark menus for a dark window. Windows has no name for this, only a number, so it is asked for with care.
pub fn dark(on: bool) {
    unsafe {
        let Ok(lib) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return };
        let by = |n: usize| GetProcAddress(lib, PCSTR(n as _));
        // SetPreferredAppMode and FlushMenuThemes, since build 18362.
        if let (Some(set), Some(flush)) = (by(135), by(136)) {
            let set: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(set);
            let flush: unsafe extern "system" fn() = std::mem::transmute(flush);
            const FORCE_DARK: i32 = 2;
            const FORCE_LIGHT: i32 = 3;
            set(if on { FORCE_DARK } else { FORCE_LIGHT });
            flush();
        }
    }
}

fn of(owner: isize, about: &About) -> Option<IContextMenu> {
    unsafe {
        match about {
            About::Files(v) => data(v).ok()?.0.BindToHandler(None, &BHID_SFUIObject).ok(),
            About::Space(dir) => {
                let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(*dir), None).ok()?;
                let f: IShellFolder = i.BindToHandler(None, &BHID_SFObject).ok()?;
                f.CreateViewObject(hwnd(owner)).ok()
            }
            About::None => None,
        }
    }
}
/// The files as Windows hands them around.
pub struct Items(pub IShellItemArray);
pub fn data(files: &[String]) -> Result<Items> {
    unsafe {
        let id = |p: &String| ILCreateFromPathW(&HSTRING::from(p.replace('/', "\\"))) as *const Common::ITEMIDLIST;
        let ids: Vec<_> = files.iter().map(id).filter(|p| !p.is_null()).collect();
        if ids.is_empty() {
            return Err(E_FAIL.into());
        }
        let all = SHCreateShellItemArrayFromIDLists(&ids);
        ids.iter().for_each(|p| ILFree(Some(*p)));
        all.map(Items)
    }
}

/// Shows it and waits. `ours`: words that are not left to Windows.
pub fn show(owner: isize, about: About, lines: &[Line], at: (i32, i32), more: bool, ours: &[&str]) -> Chosen {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return Chosen::Nothing };
        for l in lines {
            let tick = |on: bool| if on { MF_CHECKED } else { MF_UNCHECKED };
            let _ = match l {
                Line::Item(n, s, on) => AppendMenuW(menu, MF_STRING | tick(*on), *n as usize, &HSTRING::from(s)),
                Line::Gap => AppendMenuW(menu, MF_SEPARATOR, 0, None),
                Line::More(s, v) => match CreatePopupMenu() {
                    Ok(sub) => {
                        for (n, s, on) in v {
                            let _ = AppendMenuW(sub, MF_STRING | tick(*on), *n as usize, &HSTRING::from(s));
                        }
                        // Goes away with the big one.
                        AppendMenuW(menu, MF_POPUP, sub.0 as usize, &HSTRING::from(s))
                    }
                    Err(e) => Err(e),
                },
            };
        }
        let theirs = of(owner, &about);
        if let Some(c) = &theirs {
            if !lines.is_empty() {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            }
            let how = CMF_EXPLORE | if matches!(about, About::Files(_)) { CMF_CANRENAME } else { CMF_NODEFAULT } | if more { CMF_EXTENDEDVERBS } else { 0 };
            let _ = c.QueryContextMenu(menu, GetMenuItemCount(Some(menu)) as u32, FIRST, LAST, how);
        }
        LIVE.set(theirs.clone());
        let n = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, at.0, at.1, hwnd(owner), None).0 as u32;
        let out = match (n, &theirs) {
            (0, _) => Chosen::Nothing,
            (1..FIRST, _) => Chosen::Own(n),
            (_, Some(c)) => {
                let word = word(c, n - FIRST);
                if ours.contains(&word.as_str()) {
                    Chosen::Word(word)
                } else {
                    let dir = match about {
                        About::Space(d) => d.to_string(),
                        About::Files(v) => v.first().and_then(|p| smooth_core::folders::parent(p)).unwrap_or_default().to_string(),
                        About::None => String::new(),
                    };
                    invoke(c, owner, n - FIRST, &dir, at);
                    Chosen::Done
                }
            }
            _ => Chosen::Nothing,
        };
        LIVE.set(None);
        let _ = DestroyMenu(menu);
        out
    }
}
fn word(c: &IContextMenu, n: u32) -> String {
    let mut b = [0u16; 128];
    // Some programs write nothing and still say it went well.
    let r = unsafe { c.GetCommandString(n as usize, GCS_VERBW, None, PSTR(b.as_mut_ptr() as _), b.len() as u32) };
    if r.is_ok() {
        crate::util::text(&b).to_lowercase()
    } else {
        String::new()
    }
}
fn invoke(c: &IContextMenu, owner: isize, n: u32, dir: &str, at: (i32, i32)) {
    let wide = HSTRING::from(dir);
    let narrow: Vec<u8> = dir.bytes().map(|b| if b.is_ascii() { b } else { b'?' }).chain([0]).collect();
    let known = !dir.is_empty();
    let i = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        // CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE | CMIC_MASK_ASYNCOK
        fMask: 0x4000 | 0x2000_0000 | 0x0010_0000,
        hwnd: hwnd(owner),
        lpVerb: PCSTR(n as usize as _),
        lpVerbW: PCWSTR(n as usize as _),
        lpDirectory: if known { PCSTR(narrow.as_ptr()) } else { PCSTR::null() },
        lpDirectoryW: if known { PCWSTR(wide.as_ptr()) } else { PCWSTR::null() },
        nShow: SW_SHOWNORMAL.0,
        ptInvoke: POINT { x: at.0, y: at.1 },
        ..Default::default()
    };
    unsafe {
        let _ = c.InvokeCommand(&i as *const _ as _);
    }
}
/// Do what this word means to Windows, as `properties`.
pub fn ask(owner: isize, files: &[String], what: &str) -> bool {
    unsafe {
        let run = || -> Result<()> {
            let c: IContextMenu = data(files)?.0.BindToHandler(None, &BHID_SFUIObject)?;
            // It answers to words only after it was asked what it has.
            let menu = CreatePopupMenu()?;
            let _ = c.QueryContextMenu(menu, 0, FIRST, LAST, CMF_NORMAL);
            let w: Vec<u8> = what.bytes().chain([0]).collect();
            let i = CMINVOKECOMMANDINFO { cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32, hwnd: hwnd(owner), lpVerb: PCSTR(w.as_ptr()), nShow: SW_SHOWNORMAL.0, ..Default::default() };
            let r = c.InvokeCommand(&i);
            let _ = DestroyMenu(menu);
            r
        };
        run().is_ok()
    }
}
