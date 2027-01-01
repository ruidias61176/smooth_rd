//! What is in a folder, what changes in it, and a first look into a file.
use crate::image::{self, Pixels};
use crate::util::{take, text};
use crate::Post;
use smooth_core::folders::{self, Entry, Kind};
use std::os::windows::fs::MetadataExt;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;

const EPOCH: i64 = 11_644_473_600;

fn entry(name: String, m: &std::fs::Metadata) -> Entry {
    let a = m.file_attributes();
    Entry {
        name,
        folder: a & FILE_ATTRIBUTE_DIRECTORY.0 != 0,
        size: m.file_size(),
        changed: (m.last_write_time() / 10_000_000) as i64 - EPOCH,
        hidden: a & FILE_ATTRIBUTE_HIDDEN.0 != 0,
        marked: a & (FILE_ATTRIBUTE_READONLY.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0,
        away: a & (FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0 | FILE_ATTRIBUTE_RECALL_ON_OPEN.0 | FILE_ATTRIBUTE_OFFLINE.0) != 0,
    }
}
/// Unsorted. What Windows hides as its own is left out in any case.
pub fn read(dir: &str, hidden: bool) -> std::io::Result<Vec<Entry>> {
    const SYSTEM: u32 = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;
    Ok(std::fs::read_dir(dir)?
        .flatten()
        .filter_map(|e| {
            // All of it came with the list; nothing is opened here.
            let m = e.metadata().ok()?;
            (m.file_attributes() & SYSTEM != SYSTEM).then(|| entry(e.file_name().to_string_lossy().into_owned(), &m))
        })
        .filter(|e| hidden || !e.hidden)
        .collect())
}
pub fn one(path: &str) -> Option<Entry> {
    std::fs::symlink_metadata(path).ok().map(|m| entry(folders::name(path).to_string(), &m))
}

/// The name Windows shows for a folder: `Transferências` for `Downloads`.
pub fn shown_name(path: &str) -> Option<String> {
    unsafe {
        let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        i.GetDisplayName(SIGDN_NORMALDISPLAY).ok().map(take).filter(|n| !n.is_empty())
    }
}
/// Desktop, downloads, documents, pictures: wherever the user has moved them.
pub fn usual() -> Vec<String> {
    usual_named().into_iter().map(|u| u.1).collect()
}
/// The same with what they are, whatever Windows calls them here.
pub fn usual_named() -> Vec<(&'static str, String)> {
    [("desktop", &FOLDERID_Desktop), ("downloads", &FOLDERID_Downloads), ("documents", &FOLDERID_Documents), ("pictures", &FOLDERID_Pictures)]
        .into_iter()
        .filter_map(|(k, id)| unsafe {
            let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as _));
            Some((k, s?))
        })
        .filter(|p| !p.1.is_empty())
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub root: String,
    pub label: String,
    pub free: u64,
    pub total: u64,
    /// A disk inside the computer; others can be pulled out or lose their network.
    pub fixed: bool,
}
/// Can take long when a network drive does not answer.
pub fn drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(|i| unsafe {
            let root = format!("{}:\\", (b'A' + i) as char);
            let h = HSTRING::from(&root);
            let (mut free, mut total) = (0u64, 0u64);
            // An empty card reader has nothing to say.
            GetDiskFreeSpaceExW(&h, Some(&mut free), Some(&mut total), None).ok()?;
            let mut b = [0u16; 64];
            let _ = GetVolumeInformationW(&h, Some(&mut b), None, None, None, None);
            Some(Drive { fixed: fixed(&root), root, label: text(&b), free, total })
        })
        .collect()
}
fn fixed(path: &str) -> bool {
    const FIXED: u32 = 3;
    path.get(1..3) == Some(":\\") && unsafe { GetDriveTypeW(&HSTRING::from(&path[..3])) } == FIXED
}

/// Whether something is in the Recycle Bin of this user. Windows reads all of it to say so.
pub fn bin_full() -> bool {
    let mut i = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(None, &mut i).is_ok() && i.i64NumItems > 0 }
}
/// Another number whenever something comes into the bin or leaves it. It costs next to nothing, but cannot say whose things those
/// are: what an earlier Windows left on a disk is there as well.
pub fn bin_mark() -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    for l in crate::stats::fixed() {
        let people = std::fs::read_dir(format!("{l}:\\$Recycle.Bin")).into_iter().flatten().flatten();
        for f in people.filter_map(|p| std::fs::read_dir(p.path()).ok()).flatten().flatten() {
            f.file_name().hash(&mut h);
        }
    }
    h.finish()
}
/// Windows asks first.
pub fn empty_bin() -> bool {
    unsafe { SHEmptyRecycleBinW(None, None, 0).is_ok() }
}

/// The picture somebody has given to a folder. Windows writes down in the folder itself which one it is. A yellow folder with
/// something small on it, as programs give to theirs, is none: here folders have a look of their own.
///
/// `Err`: it should have one, but it cannot be read now.
pub fn own_icon(dir: &str, px: i32) -> Result<Option<Pixels>> {
    let b = match std::fs::read(folders::join(dir, "desktop.ini")) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let Some(from) = icon_file(&words(&b)) else { return Ok(None) };
    if from.to_lowercase().ends_with(".ico") {
        let path = if from.contains(':') || from.starts_with("\\\\") { from } else { folders::join(dir, &from) };
        // Straight from the file: Windows goes on showing the old one for a while.
        if let Ok(p) = image::load(&path, px as u32) {
            return Ok(Some(image::trim(p)));
        }
        // The file may be gone or written in a way we cannot read; Windows often still knows what it looked like.
        return crate::apps::icon(dir, px).filter(|p| !yellow(p)).map(Some).ok_or(E_FAIL.into());
    }
    Ok(crate::apps::icon(dir, px).filter(|p| !yellow(p)))
}
/// The file named as its picture.
fn icon_file(ini: &[String]) -> Option<String> {
    let find = |want: &str| ini.iter().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim().eq_ignore_ascii_case(want)).map(|(_, v)| v.trim());
    let v = find("IconResource").filter(|v| !v.is_empty()).or_else(|| find("IconFile"))?;
    // Which one of those in the file comes after a comma.
    let v = match v.rsplit_once(',') {
        Some((f, n)) if n.trim().parse::<i32>().is_ok() => f,
        _ => v,
    };
    let v = v.trim().trim_matches('"');
    // `%SystemRoot%\...`
    let v = match v.strip_prefix('%').and_then(|r| r.split_once('%')) {
        Some((name, rest)) => std::env::var(name).map_or(v.to_string(), |x| x + rest),
        None => v.to_string(),
    };
    (!v.is_empty()).then_some(v)
}
/// Whether this is the folder everybody knows, with or without something on it.
fn yellow(p: &Pixels) -> bool {
    let (mut all, mut like, mut black) = (0u32, 0u32, 0u32);
    for c in p.bgra.as_chunks::<4>().0.iter().filter(|c| c[3] > 200) {
        let [b, g, r] = [c[0] as i32, c[1] as i32, c[2] as i32];
        all += 1;
        // A warning sign is yellow too.
        black += (r.max(g).max(b) < 70) as u32;
        // Red and green well above blue, red the most: from amber to pale yellow.
        like += (r > 150 && r >= g && g * 10 > r * 6 && g - b > 40) as u32;
    }
    all > 0 && like * 10 > all * 7 && black * 33 < all
}
/// The picture a pin on the bar has: chosen there, or that of its shortcut.
pub fn pin_icon(key: &str, px: i32) -> Option<Pixels> {
    let end = key.to_lowercase();
    if [".png", ".jpg", ".jpeg", ".ico", ".webp", ".bmp"].iter().any(|e| end.ends_with(e)) {
        return image::load(key, px as u32).ok().map(image::trim);
    }
    crate::apps::icon(key, px).filter(|p| !yellow(p))
}

/// Tells which of some folders have changed, until it is dropped.
pub struct Watch(HANDLE);
unsafe impl Send for Watch {}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}
/// Only folders on disks inside the computer: watching would keep a stick from being taken out.
pub fn watch(dirs: &[String], post: Post<String>) -> Option<Watch> {
    // Windows waits for 64 things at most.
    let dirs: Vec<String> = dirs.iter().filter(|d| fixed(d)).take(40).cloned().collect();
    unsafe {
        let stop = CreateEventW(None, true, false, None).ok()?;
        let mut theirs = HANDLE::default();
        let me = GetCurrentProcess();
        if DuplicateHandle(me, stop, me, &mut theirs, 0, false, DUPLICATE_SAME_ACCESS).is_err() {
            let _ = CloseHandle(stop);
            return None;
        }
        let theirs = theirs.0 as usize;
        crate::util::thread("folders", move || {
            let stop = HANDLE(theirs as _);
            let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_ATTRIBUTES;
            let live: Vec<(String, HANDLE)> = dirs.into_iter().filter_map(|d| FindFirstChangeNotificationW(&HSTRING::from(&d), false, what).ok().map(|h| (d, h))).collect();
            let all: Vec<HANDLE> = std::iter::once(stop).chain(live.iter().map(|l| l.1)).collect();
            loop {
                let n = WaitForMultipleObjects(&all, false, INFINITE).0 as usize;
                if n == 0 || n > live.len() {
                    break;
                }
                // Many changes come in one go; one look is enough for them.
                if WaitForSingleObject(stop, 120) == WAIT_OBJECT_0 {
                    break;
                }
                post(live[n - 1].0.clone());
                if FindNextChangeNotification(live[n - 1].1).is_err() {
                    break;
                }
            }
            for l in &live {
                let _ = FindCloseChangeNotification(l.1);
            }
            let _ = CloseHandle(stop);
        });
        Some(Watch(stop))
    }
}

/// What can be seen of a file without opening it.
#[derive(Clone, Debug, PartialEq)]
pub enum Peek {
    Picture(Pixels),
    /// Its first lines.
    Text(Vec<String>),
    /// Only the picture of its kind.
    Icon(Pixels),
    Nothing,
}
/// Slow, so it runs on a thread. `px`: the longer side of a picture.
pub fn peek(path: &str, e: &Entry, px: u32) -> Peek {
    let icon = || crate::apps::icon(path, 96).map_or(Peek::Nothing, Peek::Icon);
    if e.folder || e.away {
        return if e.folder { Peek::Nothing } else { icon() };
    }
    let kind = folders::kind(&e.name);
    let picture = match kind {
        Kind::Program => return icon(),
        Kind::Pdf => page(path, px).ok(),
        // Bigger than any photograph: not worth the memory.
        Kind::Picture if e.size < 200 << 20 => image::load(path, px).ok(),
        k if k.readable() || e.size == 0 => return lines(path).map_or(Peek::Nothing, Peek::Text),
        _ => None,
    };
    if let Some(p) = picture.or_else(|| thumbnail(path, px as i32)) {
        return Peek::Picture(p);
    }
    icon()
}
/// What else Windows knows about it, in its own words: who wrote it, how many pages or how long, the camera. Only what
/// there is. Takes a while for some files.
pub fn facts(path: &str, e: &Entry) -> Vec<(String, String)> {
    use windows::Win32::UI::Shell::PropertiesSystem::*;
    const ALL: [PCWSTR; 27] = [
        w!("System.Title"),
        w!("System.Author"),
        w!("System.Document.LastAuthor"),
        w!("System.Document.PageCount"),
        w!("System.Document.SlideCount"),
        w!("System.Document.WordCount"),
        w!("System.Image.Dimensions"),
        w!("System.Photo.DateTaken"),
        w!("System.Photo.CameraModel"),
        w!("System.Photo.FNumber"),
        w!("System.Photo.ExposureTime"),
        w!("System.Photo.ISOSpeed"),
        w!("System.Music.Artist"),
        w!("System.Music.AlbumTitle"),
        w!("System.Media.Year"),
        w!("System.Media.Duration"),
        w!("System.Video.FrameWidth"),
        w!("System.Video.FrameHeight"),
        w!("System.Audio.EncodingBitrate"),
        w!("System.FileDescription"),
        w!("System.Company"),
        w!("System.FileVersion"),
        w!("System.Keywords"),
        w!("System.Comment"),
        w!("System.DateCreated"),
        w!("System.DateAccessed"),
        w!("System.FileOwner"),
    ];
    // To look into one that is elsewhere would fetch it.
    let flags = if e.away || e.folder { GPS_FASTPROPERTIESONLY } else { GPS_BESTEFFORT };
    let one = |s: &IPropertyStore, name: PCWSTR| -> Result<(String, String)> {
        unsafe {
            let mut k = Default::default();
            PSGetPropertyKeyFromName(name, &mut k)?;
            let v = s.GetValue(&k)?;
            let mut d = std::ptr::null_mut();
            PSGetPropertyDescription(&k, &IPropertyDescription::IID, &mut d)?;
            let d = IPropertyDescription::from_raw(d);
            Ok((take(d.GetDisplayName()?), take(d.FormatForDisplay(&v, PDFF_DEFAULT)?)))
        }
    };
    // Dates come with marks for the direction of writing, which would show as boxes.
    let plain = |s: String| s.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}')).map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string();
    unsafe {
        let store = SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(path), None).and_then(|i| i.GetPropertyStore::<IPropertyStore>(flags));
        let Ok(s) = store else { return vec![] };
        ALL.into_iter().filter_map(|n| one(&s, n).ok()).map(|(k, v)| (plain(k), plain(v))).filter(|f| !f.0.is_empty() && !f.1.is_empty()).collect()
    }
}
/// Only what a program for this kind of file can draw, never its icon.
pub fn thumbnail(path: &str, px: i32) -> Option<Pixels> {
    unsafe {
        let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let f: IShellItemImageFactory = i.cast().ok()?;
        let b = f.GetImage(SIZE { cx: px, cy: px }, SIIGBF_THUMBNAILONLY | SIIGBF_RESIZETOFIT).ok()?;
        let p = image::from_hbitmap(b);
        let _ = windows::Win32::Graphics::Gdi::DeleteObject(b.into());
        p
    }
}
/// The first page of a PDF.
fn page(path: &str, px: u32) -> Result<Pixels> {
    use windows::Data::Pdf::*;
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
    let doc = PdfDocument::LoadFromFileAsync(&file)?.join()?;
    let page = doc.GetPage(0)?;
    let size = page.Size()?;
    let k = px as f32 / size.Width.max(size.Height).max(1.0);
    let o = PdfPageRenderOptions::new()?;
    o.SetDestinationWidth((size.Width * k).max(1.0) as u32)?;
    o.SetDestinationHeight((size.Height * k).max(1.0) as u32)?;
    let out = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&out, &o)?.join()?;
    let n = out.Size()? as u32;
    let r = DataReader::CreateDataReader(&out.GetInputStreamAt(0)?)?;
    r.LoadAsync(n)?.join()?;
    let mut b = vec![0u8; n as usize];
    r.ReadBytes(&mut b)?;
    image::decode(&b, px)
}
fn lines(path: &str) -> Option<Vec<String>> {
    use std::io::Read;
    let mut b = vec![];
    std::fs::File::open(path).ok()?.take(24 * 1024).read_to_end(&mut b).ok()?;
    Some(words(&b))
}
/// The beginning of a text in whatever it is written.
fn words(b: &[u8]) -> Vec<String> {
    let s = if let Some(r) = b.strip_prefix(&[0xFF, 0xFE]) {
        String::from_utf16_lossy(&r.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())
    } else {
        let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
        match std::str::from_utf8(b) {
            Ok(s) => s.to_string(),
            // Cut in the middle of a letter at the end.
            Err(e) if e.valid_up_to() + 4 > b.len() => String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(),
            // Written before UTF-8.
            Err(_) => b.iter().map(|c| *c as char).collect(),
        }
    };
    s.lines().take(80).map(|l| l.replace('\t', "    ").chars().filter(|c| !c.is_control()).take(200).collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_knows_more_about_a_file() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let p = std::env::temp_dir().join(format!("smooth-facts-{}.txt", std::process::id()));
        std::fs::write(&p, "a").unwrap();
        let path = p.to_string_lossy().into_owned();
        let all = facts(&path, &one(&path).unwrap());
        let _ = std::fs::remove_file(&p);
        assert!(all.iter().all(|f| !f.0.is_empty() && !f.1.is_empty() && !f.1.contains('\u{200e}')));
        // Wine knows nothing.
        if cfg!(target_env = "msvc") {
            assert!(!all.is_empty());
        }
    }
    #[test]
    fn reads_a_folder() {
        let d = std::env::temp_dir().join(format!("smooth-folder-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("a.txt"), b"hello").unwrap();
        let p = d.to_string_lossy().into_owned();
        let mut v = read(&p, false).unwrap();
        folders::sort(&mut v, folders::By::Name, false);
        assert_eq!(v.iter().map(|e| (e.name.as_str(), e.folder, e.size)).collect::<Vec<_>>(), [("sub", true, 0), ("a.txt", false, 5)]);
        assert!((crate::util::now() - v[1].changed).abs() < 60);
        assert_eq!(one(&d.join("a.txt").to_string_lossy()).unwrap().size, 5);
        assert!(read(&d.join("no").to_string_lossy(), false).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn hears_of_changes() {
        let d = std::env::temp_dir().join(format!("smooth-watch-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.to_string_lossy().into_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        let w = watch(std::slice::from_ref(&p), std::sync::Arc::new(move |d| drop(tx.send(d)))).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        std::fs::write(d.join("new.txt"), b"x").unwrap();
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap(), p);
        drop(w);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn folders_with_a_picture() {
        let f = |s: &str| icon_file(&s.lines().map(str::to_string).collect::<Vec<_>>());
        assert_eq!(f("[.ShellClassInfo]\r\nIconResource=D:\\icons\\ev, 2.ico,0").as_deref(), Some("D:\\icons\\ev, 2.ico"));
        assert_eq!(f("[.ShellClassInfo]\nIconFile = x.ico\nIconIndex=0").as_deref(), Some("x.ico"));
        assert_eq!(f("[.ShellClassInfo]\nInfoTip=x\nIconResource="), None, "only a tip");
        let of = |c: [u8; 4]| Pixels { w: 8, h: 8, bgra: c.repeat(64) };
        // Windows 10, Windows 11 and what Dropbox draws on.
        assert!(yellow(&of([0x5d, 0xca, 0xff, 255])) && yellow(&of([0x3a, 0xb0, 0xf5, 255])) && yellow(&of([0x80, 0xdd, 0xff, 255])));
        let sign = Pixels { w: 8, h: 8, bgra: [[0x10, 0xc0, 0xff, 255].repeat(54), [0x10, 0x10, 0x10, 255].repeat(10)].concat() };
        assert!(!yellow(&sign), "a warning sign");
        for other in [[0xf0, 0xa0, 0x20, 255], [0x40, 0xa0, 0x30, 255], [0x20, 0x70, 0xe8, 255], [0xff, 0x60, 0x00, 255], [0xf0, 0xf0, 0xf0, 255]] {
            assert!(!yellow(&of(other)), "{other:?}");
        }
    }
    #[test]
    fn old_and_new_text() {
        assert_eq!(words("a\tção\r\nb".as_bytes()), ["a    ção", "b"]);
        assert_eq!(words(b"a\xe7\xe3o e mais texto"), ["ação e mais texto"]);
        assert_eq!(words(&[0xFF, 0xFE, b'h', 0, b'i', 0]), ["hi"]);
        assert_eq!(words(&"ab\u{e7}".as_bytes()[..3]), ["ab"], "half a letter is left out");
    }
}
