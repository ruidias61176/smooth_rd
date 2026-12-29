//! Copying, moving, renaming and deleting. Windows does all of it: it asks before anything is replaced, asks for the rights
//! it needs, and has the Recycle Bin. What was done is written down, so that it can be put back.
use crate::util::{hwnd, take};
use crate::Post;
use smooth_core::folders::{bin_note, join, name, parent, same, Done};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Copy(Vec<String>, String),
    Move(Vec<String>, String),
    /// To the Recycle Bin.
    Bin(Vec<String>),
    /// For good. Windows asks first.
    Erase(Vec<String>),
    Rename(String, String),
    NewFolder(String, String),
    /// Put back what was done.
    Undo(Done),
}

#[derive(Default)]
struct Log {
    /// From, to. From is empty for what is new.
    pairs: Vec<(String, String)>,
}

#[implement(IFileOperationProgressSink)]
struct Sink {
    log: Rc<RefCell<Log>>,
    /// The folder things go to; what happens further down belongs to them.
    into: String,
    /// What was there before, in small letters. If it was replaced, taking the new one away would not bring it back.
    before: HashSet<String>,
    progress: Post<f32>,
    stop: Arc<AtomicBool>,
}
fn path_of(i: Ref<IShellItem>) -> Option<String> {
    unsafe { i.as_ref()?.GetDisplayName(SIGDN_FILESYSPATH).ok().map(take) }
}
impl Sink {
    fn went(&self) -> Result<()> {
        if self.stop.load(Relaxed) {
            Err(E_ABORT.into())
        } else {
            Ok(())
        }
    }
    fn arrived(&self, from: Ref<IShellItem>, hr: HRESULT, new: Ref<IShellItem>) {
        // Left out, or put together with what was there: nothing new has come of it.
        if hr.is_err() || hr == COPYENGINE_S_USER_IGNORED || hr == COPYENGINE_S_MERGE {
            return;
        }
        let Some(to) = path_of(new) else { return };
        if parent(&to).is_some_and(|p| same(p, &self.into)) && !self.before.contains(&to.to_lowercase()) {
            self.log.borrow_mut().pairs.push((path_of(from).unwrap_or_default(), to));
        }
    }
}
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, from: Ref<IShellItem>, _: &PCWSTR, hr: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.arrived(from, hr, new);
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        self.went()
    }
    fn PostMoveItem(&self, _: u32, from: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, hr: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.arrived(from, hr, new);
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        self.went()
    }
    fn PostCopyItem(&self, _: u32, from: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, hr: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.arrived(from, hr, new);
        Ok(())
    }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> Result<()> {
        self.went()
    }
    fn PostDeleteItem(&self, _: u32, from: Ref<IShellItem>, hr: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        // Nothing new: it is gone for good.
        if let (true, Some(from), Some(kept)) = (hr.is_ok() && hr != COPYENGINE_S_USER_IGNORED, path_of(from), path_of(new)) {
            if bin_note(&kept).is_some() {
                self.log.borrow_mut().pairs.push((from, kept));
            }
        }
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, hr: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        if let (true, Some(to)) = (hr.is_ok(), path_of(new)) {
            self.log.borrow_mut().pairs.push((String::new(), to));
        }
        Ok(())
    }
    fn UpdateProgress(&self, all: u32, done: u32) -> Result<()> {
        if all > 0 {
            (self.progress)(done as f32 / all as f32);
        }
        self.went()
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

fn item(path: &str) -> Result<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }
}

/// The way Windows writes it: without the short names some programs still use, as `RUNNER~1`.
fn written(path: &str) -> String {
    unsafe { item(path).and_then(|i| i.GetDisplayName(SIGDN_FILESYSPATH)) }.map(take).ok().filter(|p| !p.is_empty()).unwrap_or_else(|| path.to_string())
}

/// Runs on a thread of its own, with an apartment for windows: Windows may ask something. `Ok(None)`: done or given up, and
/// there is nothing to put back.
pub fn perform(op: &Op, owner: isize, progress: Post<f32>, stop: Arc<AtomicBool>) -> Result<Option<Done>> {
    if let Op::Undo(d) = op {
        return undo(d, owner, progress, stop).map(|()| None);
    }
    unsafe {
        let f: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        f.SetOwnerWindow(hwnd(owner))?;
        // We show how far it is. Questions and errors are still those of Windows.
        let mut flags = FOF_SILENT | FOF_NOCONFIRMMKDIR;
        let mut into = String::new();
        let mut before = HashSet::new();
        match op {
            Op::Copy(v, to) | Op::Move(v, to) => {
                let dir = item(to)?;
                into = written(to);
                if matches!(op, Op::Copy(..)) && v.iter().all(|p| parent(p).is_some_and(|p| same(p, to))) {
                    flags |= FOF_RENAMEONCOLLISION;
                }
                for p in v {
                    let there = join(to, name(p));
                    if std::fs::symlink_metadata(&there).is_ok() {
                        before.insert(join(&into, name(p)).to_lowercase());
                    }
                    if matches!(op, Op::Copy(..)) {
                        f.CopyItem(&item(p)?, &dir, None, None)?;
                    } else if !parent(p).is_some_and(|p| same(p, to)) {
                        f.MoveItem(&item(p)?, &dir, None, None)?;
                    }
                }
            }
            Op::Bin(v) | Op::Erase(v) => {
                if matches!(op, Op::Bin(_)) {
                    // Without a question, unless something is too big for the Recycle Bin or on a drive that has none.
                    flags |= FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING;
                    f.SetOperationFlags(flags | FOFX_RECYCLEONDELETE)?;
                }
                for p in v {
                    f.DeleteItem(&item(p)?, None)?;
                }
            }
            Op::Rename(p, new) => {
                into = written(parent(p).unwrap_or_default());
                f.RenameItem(&item(p)?, &HSTRING::from(new), None)?;
            }
            Op::NewFolder(dir, new) => {
                flags |= FOF_RENAMEONCOLLISION;
                f.NewItem(&item(dir)?, FILE_ATTRIBUTE_DIRECTORY.0, &HSTRING::from(new), None, None)?;
            }
            Op::Undo(_) => {}
        }
        if !matches!(op, Op::Bin(_)) {
            f.SetOperationFlags(flags)?;
        }
        let log = Rc::new(RefCell::new(Log::default()));
        let sink: IFileOperationProgressSink = Sink { log: log.clone(), into, before, progress, stop: stop.clone() }.into();
        let cookie = f.Advise(&sink)?;
        let r = f.PerformOperations();
        let _ = f.Unadvise(cookie);
        let gave_up = stop.load(Relaxed) || f.GetAnyOperationsAborted().is_ok_and(|b| b.as_bool());
        let pairs = std::mem::take(&mut log.borrow_mut().pairs);
        if pairs.is_empty() && !gave_up {
            r?;
        }
        Ok((!pairs.is_empty()).then(|| match op {
            Op::Copy(..) | Op::NewFolder(..) => Done::Made(pairs.into_iter().map(|p| p.1).collect()),
            Op::Bin(_) | Op::Erase(_) => Done::Binned(pairs),
            _ => Done::Moved(pairs),
        }))
    }
}

fn undo(d: &Done, owner: isize, progress: Post<f32>, stop: Arc<AtomicBool>) -> Result<()> {
    unsafe {
        match d {
            // It may have been changed since, so it goes to the Recycle Bin.
            Done::Made(v) => {
                let v: Vec<String> = v.iter().filter(|p| std::fs::symlink_metadata(p).is_ok()).cloned().collect();
                if v.is_empty() {
                    return Ok(());
                }
                perform(&Op::Bin(v), owner, progress, stop).map(|_| ())
            }
            Done::Moved(v) => {
                let f: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
                f.SetOwnerWindow(hwnd(owner))?;
                f.SetOperationFlags(FOF_SILENT | FOF_NOCONFIRMMKDIR)?;
                for (from, to) in v.iter().rev() {
                    let Some(dir) = parent(from) else { continue };
                    if parent(to).is_some_and(|p| same(p, dir)) {
                        f.RenameItem(&item(to)?, &HSTRING::from(name(from)), None)?;
                    } else {
                        f.MoveItem(&item(to)?, &item(dir)?, &HSTRING::from(name(from)), None)?;
                    }
                }
                f.PerformOperations()
            }
            Done::Binned(v) => {
                let mut bad = Ok(());
                for (from, kept) in v {
                    // Never over something that has taken its place since.
                    match MoveFileExW(&HSTRING::from(kept), &HSTRING::from(from), MOVE_FILE_FLAGS(0)) {
                        Ok(()) => {
                            if let Some(note) = bin_note(kept) {
                                let _ = std::fs::remove_file(note);
                            }
                            SHChangeNotify(SHCNE_UPDATEDIR, SHCNF_PATHW, Some(HSTRING::from(parent(kept).unwrap_or_default()).as_ptr() as _), None);
                        }
                        Err(e) => bad = Err(e),
                    }
                }
                bad
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    fn run(op: Op) -> Option<Done> {
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            perform(&op, 0, Arc::new(|_| {}), Default::default()).map_err(|e| e.message().to_string())
        })
        .join()
        .unwrap()
        .unwrap()
    }
    fn there(d: &PathBuf) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }
    /// Everything on real files, there and back.
    #[test]
    fn there_and_back() {
        let base = std::fs::canonicalize(std::env::temp_dir()).unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let base = PathBuf::from(base).join(format!("smooth-ops-{}", std::process::id()));
        let (a, b) = (base.join("a"), base.join("b"));
        std::fs::create_dir_all(a.join("dir")).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("x.txt"), b"x").unwrap();
        std::fs::write(a.join("dir").join("in.txt"), b"in").unwrap();
        let s = |p: PathBuf| p.to_string_lossy().into_owned();

        let made = run(Op::Copy(vec![s(a.join("x.txt")), s(a.join("dir"))], s(b.clone()))).unwrap();
        assert_eq!(made, Done::Made(vec![s(b.join("x.txt")), s(b.join("dir"))]), "only what is on top");
        assert_eq!((there(&b), there(&b.join("dir"))), (vec!["dir".to_string(), "x.txt".into()], vec!["in.txt".to_string()]));
        run(Op::Undo(made));
        assert!(there(&b).is_empty());

        let moved = run(Op::Move(vec![s(a.join("x.txt"))], s(b.clone()))).unwrap();
        assert_eq!((there(&a), there(&b)), (vec!["dir".to_string()], vec!["x.txt".to_string()]));
        run(Op::Undo(moved));
        assert_eq!((there(&a), there(&b)), (vec!["dir".to_string(), "x.txt".into()], vec![]));

        let named = run(Op::Rename(s(a.join("x.txt")), "y.txt".into())).unwrap();
        assert_eq!(there(&a), ["dir", "y.txt"]);
        run(Op::Undo(named));
        assert_eq!(there(&a), ["dir", "x.txt"]);

        let new = run(Op::NewFolder(s(a.clone()), "Nova".into())).unwrap();
        assert_eq!(new, Done::Made(vec![s(a.join("Nova"))]));

        let gone = run(Op::Bin(vec![s(a.join("x.txt"))]));
        assert_eq!(there(&a), ["Nova", "dir"]);
        // Some computers have no Recycle Bin.
        if let Some(d) = gone {
            assert!(crate::folder::bin_full());
            let was = crate::folder::bin_mark();
            run(Op::Undo(d));
            assert_eq!(std::fs::read(a.join("x.txt")).unwrap(), b"x");
            assert_ne!(crate::folder::bin_mark(), was);
        }
        std::fs::remove_dir_all(base).unwrap();
    }
}
