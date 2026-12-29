//! Files coming in from other programs and going out to them, and through the clipboard.
use super::{feed, In};
use crate::drop::{files, format};
use smooth_core::folders as f;
use smooth_platform::menu;
use smooth_platform::util::hwnd;
use std::cell::{Cell, RefCell};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::*;

#[implement(IDropTarget)]
struct Target {
    win: isize,
    held: RefCell<Vec<String>>,
    copy: Cell<bool>,
    helper: Option<IDropTargetHelper>,
}
impl Target {
    /// Where it would go, and what the pointer should say.
    fn over(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, allowed: DROPEFFECT) -> (Option<String>, DROPEFFECT) {
        let mut p = POINT { x: pt.x, y: pt.y };
        unsafe {
            let _ = ScreenToClient(hwnd(self.win), &mut p);
        }
        let held = self.held.borrow();
        let Some(to) = super::target(p.x, p.y).filter(|_| !held.is_empty()) else { return (None, DROPEFFECT_NONE) };
        let copy = if keys.contains(MK_CONTROL) {
            true
        } else if keys.contains(MK_SHIFT) {
            false
        } else {
            !held.iter().all(|h| f::same_drive(h, &to))
        };
        // What may only be copied is copied.
        let copy = copy || allowed & DROPEFFECT_MOVE == DROPEFFECT_NONE;
        let home = |h: &String| f::parent(h).is_some_and(|d| f::same(d, &to));
        if held.iter().any(|h| f::within(&to, h)) || !copy && held.iter().all(home) {
            return (None, DROPEFFECT_NONE);
        }
        self.copy.set(copy);
        (Some(to), if copy { DROPEFFECT_COPY } else { DROPEFFECT_MOVE })
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        self.held.replace(d.as_ref().map(files).unwrap_or_default());
        let (to, e) = self.over(keys, pt, unsafe { *out });
        unsafe { *out = e };
        feed(In::Over(to));
        if let (Some(h), Some(d)) = (&self.helper, d.as_ref()) {
            unsafe {
                let _ = h.DragEnter(hwnd(self.win), d, &POINT { x: pt.x, y: pt.y }, e);
            }
        }
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        let (to, e) = self.over(keys, pt, unsafe { *out });
        unsafe { *out = e };
        feed(In::Over(to));
        if let Some(h) = &self.helper {
            unsafe {
                let _ = h.DragOver(&POINT { x: pt.x, y: pt.y }, e);
            }
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.held.take();
        feed(In::Over(None));
        if let Some(h) = &self.helper {
            unsafe {
                let _ = h.DragLeave();
            }
        }
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        let (to, e) = self.over(keys, pt, unsafe { *out });
        if let (Some(h), Some(d)) = (&self.helper, d.as_ref()) {
            unsafe {
                let _ = h.Drop(d, &POINT { x: pt.x, y: pt.y }, e);
            }
        }
        // Moving is our own work. Told of a move, the other program would delete what it gave us, before we are done with it.
        unsafe { *out = if e == DROPEFFECT_COPY { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        feed(In::Over(None));
        let held = self.held.take();
        if let Some(to) = to {
            feed(In::Dropped(held, to, self.copy.get()));
        }
        Ok(())
    }
}

pub fn accept(win: isize) {
    unsafe {
        let helper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
        let t: IDropTarget = Target { win, held: Default::default(), copy: Cell::new(false), helper }.into();
        let _ = RegisterDragDrop(hwnd(win), &t);
    }
}

fn object(v: &[String]) -> Result<IDataObject> {
    unsafe { menu::data(v)?.0.BindToHandler(None, &BHID_DataObject) }
}
/// Until the button is let go.
pub fn out(win: isize, v: &[String]) {
    if let Ok(d) = object(v) {
        unsafe {
            let _ = SHDoDragDrop(Some(hwnd(win)), &d, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK);
        }
    }
}

/// Says whether what is on the clipboard was cut or copied.
fn wish() -> FORMATETC {
    let mut e = format(CF_HDROP);
    e.cfFormat = unsafe { RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) } as u16;
    e
}
pub fn put(v: &[String], cut: bool) -> Result<()> {
    unsafe {
        let d = object(v)?;
        let g = GlobalAlloc(GMEM_MOVEABLE, 4)?;
        let p = GlobalLock(g) as *mut u32;
        if p.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        *p = if cut { DROPEFFECT_MOVE.0 } else { DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0 };
        let _ = GlobalUnlock(g);
        let m = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: g }, ..Default::default() };
        // The object owns the memory from here on.
        d.SetData(&wish(), &m, true)?;
        OleSetClipboard(&d)
    }
}
/// The files on the clipboard, and whether they were cut.
pub fn get() -> (Vec<String>, bool) {
    unsafe {
        let Ok(d) = OleGetClipboard() else { return (vec![], false) };
        let cut = d.GetData(&wish()).is_ok_and(|mut m| {
            let mut e = 0;
            if m.tymed == TYMED_HGLOBAL.0 as u32 && GlobalSize(m.u.hGlobal) >= 4 {
                let p = GlobalLock(m.u.hGlobal) as *const u32;
                if !p.is_null() {
                    e = p.read_unaligned();
                    let _ = GlobalUnlock(m.u.hGlobal);
                }
            }
            ReleaseStgMedium(&mut m);
            e & DROPEFFECT_MOVE.0 != 0 && e & DROPEFFECT_COPY.0 == 0
        });
        (files(&d), cut)
    }
}
/// What was cut can be pasted only once.
pub fn clear() {
    unsafe {
        let _ = OleSetClipboard(None);
    }
}
/// Others can still paste it when this program has ended.
pub fn leave() {
    unsafe {
        let _ = OleFlushClipboard();
    }
}
