//! What browsers are getting into the folder for downloads. Nothing is looked at until a name in it changes. After Smooth 0.7.
use crate::webload;
use crate::Post;
use smooth_core::downloads::{complete, unfinished, working_name};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::UI::Shell::FOLDERID_Downloads;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Download {
    /// The name of the unfinished file.
    pub file: String,
    /// What it will be called, if that is known.
    pub name: String,
    /// The browser, once it is known.
    pub from: &'static str,
    pub done: u64,
    pub total: Option<u64>,
    /// Bytes per second.
    pub speed: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// All that are on their way.
    Running(Vec<Download>),
    /// This one is here.
    Done { path: String, bytes: u64, from: &'static str },
}

/// One that has not grown for this long was left behind, or waits for somebody.
const STILL: Duration = Duration::from_secs(300);
/// The note is not there at once.
const ASK: u32 = 6;

struct One {
    d: Download,
    grew: Instant,
    looked: Instant,
    asked: u32,
}
impl One {
    fn new(dir: &Path, file: &str) -> One {
        let m = std::fs::metadata(dir.join(file)).ok();
        let old = m.as_ref().and_then(|m| m.modified().ok()?.elapsed().ok()).unwrap_or_default();
        let now = Instant::now();
        One {
            d: Download { from: if file.ends_with(".part") { "Firefox" } else { "" }, file: file.into(), name: working_name(file).into(), done: m.map_or(0, |m| m.len()), ..Default::default() },
            grew: now.checked_sub(old).unwrap_or(now),
            looked: now,
            asked: 0,
        }
    }
    fn alive(&self) -> bool {
        self.grew.elapsed() < STILL
    }
    /// `false`: the file is gone.
    fn look(&mut self, dir: &Path) -> bool {
        // The list of the folder would tell its size only once it is closed.
        let Ok(m) = std::fs::metadata(dir.join(&self.d.file)) else { return false };
        let (now, d) = (Instant::now(), &mut self.d);
        let secs = (now - self.looked).as_secs_f64().max(0.05);
        let speed = m.len().saturating_sub(d.done) as f64 / secs;
        // Calm enough to be read.
        d.speed = if d.speed == 0.0 { speed } else { d.speed * 0.7 + speed * 0.3 };
        if m.len() > d.done {
            self.grew = now;
        } else if self.grew.elapsed() > Duration::from_secs(8) {
            d.speed = 0.0;
        }
        (d.done, self.looked) = (m.len(), now);
        if d.total.is_none() && self.asked < ASK && self.grew.elapsed() < STILL {
            self.asked += 1;
            if let Some(n) = webload::find(&d.file) {
                (d.total, d.from) = (n.total, n.from);
                d.name = n.target.unwrap_or(std::mem::take(&mut d.name));
                // It has said all it knows.
                self.asked = ASK;
            }
        }
        true
    }
}

/// Names that changed: what happened, and to which.
fn changes(b: &[u8]) -> Vec<(FILE_ACTION, String)> {
    let word = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let (mut at, mut out) = (0, vec![]);
    while let (Some(next), Some(action), Some(len)) = (word(at), word(at + 4), word(at + 8)) {
        let Some(name) = b.get(at + 12..at + 12 + len as usize) else { break };
        out.push((FILE_ACTION(action), String::from_utf16_lossy(&name.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())));
        if next == 0 {
            break;
        }
        at += next as usize;
    }
    out
}

/// Sleeps until a name in the folder changes, and tells of each. Ends when the folder is gone or nobody listens.
fn names(dir: &Path, to: Sender<(FILE_ACTION, String)>) {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let Ok(folder) = (unsafe { CreateFileW(&HSTRING::from(dir.as_os_str()), FILE_LIST_DIRECTORY.0, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None) }) else { return };
    let folder = unsafe { Owned::new(folder) };
    // Windows wants it aligned like this.
    let mut buffer = vec![0u32; 4096];
    loop {
        let mut n = 0;
        let r = unsafe { ReadDirectoryChangesW(*folder, buffer.as_mut_ptr().cast(), size_of_val(&buffer[..]) as u32, false, FILE_NOTIFY_CHANGE_FILE_NAME, Some(&mut n), None, None) };
        if r.is_err() {
            break;
        }
        let bytes: Vec<u8> = buffer.iter().flat_map(|w| w.to_le_bytes()).take(n as usize).collect();
        if changes(&bytes).into_iter().any(|c| to.send(c).is_err()) {
            break;
        }
    }
}

/// Goes on for as long as the program does.
pub fn watch(post: Post<Event>) {
    let Some(dir) = crate::apps::known_dir(&FOLDERID_Downloads) else { return };
    watch_in(dir, post);
}
fn watch_in(dir: PathBuf, post: Post<Event>) {
    let (tx, rx) = channel();
    let at = dir.clone();
    crate::util::thread("download names", move || names(&at, tx));
    crate::util::thread("downloads", move || {
        let there = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned());
        let mut all: Vec<One> = there.filter(|n| unfinished(n).is_some()).map(|n| One::new(&dir, &n)).collect();
        let (mut from, mut told) = (String::new(), vec![]);
        loop {
            let alive = all.iter().any(One::alive);
            let next = match all.is_empty() {
                true => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                false => rx.recv_timeout(Duration::from_secs(if alive { 1 } else { 20 })),
            };
            match next {
                Ok((FILE_ACTION_RENAMED_OLD_NAME, name)) => {
                    from = name;
                    continue;
                }
                Ok((FILE_ACTION_RENAMED_NEW_NAME, name)) => {
                    let from = std::mem::take(&mut from);
                    let mut was = all.iter().position(|o| o.d.file == from).map(|i| all.remove(i));
                    if unfinished(&name).is_some() {
                        let mut one = was.take().unwrap_or_else(|| One::new(&dir, &name));
                        one.d.name = Some(working_name(&name)).filter(|n| !n.is_empty()).map_or(one.d.name, str::to_string);
                        one.d.file = name;
                        // Under its new name there may be a note.
                        one.asked = 0;
                        all.push(one);
                    } else if complete(&from, &name) {
                        let path = dir.join(name);
                        if let Ok(m) = path.metadata() {
                            post(Event::Done { path: path.to_string_lossy().into_owned(), bytes: m.len(), from: was.map_or("", |o| o.d.from) });
                        }
                    }
                }
                Ok((FILE_ACTION_ADDED, name)) if unfinished(&name).is_some() && all.iter().all(|o| o.d.file != name) => all.push(One::new(&dir, &name)),
                Ok((FILE_ACTION_REMOVED, name)) => all.retain(|o| o.d.file != name),
                Ok(_) => continue,
                Err(RecvTimeoutError::Timeout) => all.retain_mut(|o| o.look(&dir)),
                Err(RecvTimeoutError::Disconnected) => break,
            }
            let now: Vec<Download> = all.iter().filter(|o| o.alive()).map(|o| o.d.clone()).collect();
            if now != told {
                told.clone_from(&now);
                post(Event::Running(now));
            }
        }
        if !told.is_empty() {
            post(Event::Running(vec![]));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    #[test]
    fn reads_what_windows_writes_down() {
        let entry = |next: u32, action: u32, name: &str| {
            let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            [&next.to_le_bytes()[..], &action.to_le_bytes(), &(name.len() as u32).to_le_bytes(), &name].concat()
        };
        let two = [entry(16, 4, "ab"), entry(0, 5, "ż.pdf")].concat();
        assert_eq!(changes(&two), [(FILE_ACTION_RENAMED_OLD_NAME, "ab".into()), (FILE_ACTION_RENAMED_NEW_NAME, "ż.pdf".into())]);
        assert!(changes(&[]).is_empty() && changes(&two[..9]).is_empty());
        assert_eq!(changes(&two[..20]).len(), 1, "cut off in the middle");
    }
    #[test]
    fn follows_a_file_until_it_is_here() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("smooth-downloads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let heard = Arc::new(Mutex::new(vec![]));
        let to = heard.clone();
        watch_in(dir.clone(), Arc::new(move |e| to.lock().unwrap().push(e)));
        let until = |what: &str, ok: &dyn Fn(&[Event]) -> bool| {
            let since = Instant::now();
            while !ok(&heard.lock().unwrap()) {
                assert!(since.elapsed() < Duration::from_secs(12), "{what}: {:?}", heard.lock().unwrap());
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        std::thread::sleep(Duration::from_millis(500));
        let part = dir.join("Unconfirmed 7.crdownload");
        let mut f = std::fs::File::create(&part).unwrap();
        until("it begins", &|e| matches!(e.last(), Some(Event::Running(v)) if v.len() == 1 && v[0].name.is_empty()));
        f.write_all(&[7; 5000]).unwrap();
        until("it grows", &|e| matches!(e.last(), Some(Event::Running(v)) if v[0].done == 5000));
        drop(f);
        std::fs::rename(&part, dir.join("a.pdf.crdownload")).unwrap();
        until("it has a name", &|e| matches!(e.last(), Some(Event::Running(v)) if v[0].name == "a.pdf"));
        std::fs::rename(dir.join("a.pdf.crdownload"), dir.join("a.pdf")).unwrap();
        until("it is here", &|e| e.iter().any(|e| matches!(e, Event::Done { path, bytes: 5000, .. } if path.ends_with("a.pdf"))) && e.last() == Some(&Event::Running(vec![])));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
