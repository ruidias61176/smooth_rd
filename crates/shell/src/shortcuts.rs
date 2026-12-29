//! Shortcuts dropped on the bar. Smooth keeps a copy of its own, so that the desktop they came from can be tidied up. Files and
//! folders are never copied: there would be two of them.
use smooth_core::tasks::KEPT;
use smooth_platform::util::data_dir;
use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    data_dir().join(KEPT.trim_matches('\\'))
}
/// A shortcut somebody could tidy away. Windows looks after those of its taskbar and of Start.
fn loose(id: &str) -> bool {
    let id = id.to_lowercase();
    id.contains(":\\") && [".lnk", ".url"].iter().any(|e| id.ends_with(e)) && ![KEPT, r"\user pinned\", r"\start menu\"].iter().any(|d| id.contains(d))
}
/// Copy it into a folder of its own, where it can keep its name. `None`: it needs no copy, or there can be none.
pub fn keep(id: &str) -> Option<String> {
    keep_in(&dir(), id)
}
fn keep_in(dir: &Path, id: &str) -> Option<String> {
    if !loose(id) {
        return None;
    }
    let from = Path::new(id);
    let to = place(dir, id, from.file_name()?)?;
    std::fs::copy(from, &to).ok()?;
    Some(to.to_string_lossy().into_owned())
}
/// The copy of one from another computer, for the data in that folder.
pub fn put(data: &Path, id: &str, bytes: &[u8]) -> Option<String> {
    let name = smooth_core::folders::name(id);
    if !smooth_core::folders::valid(name) {
        return None;
    }
    let to = place(&data.join(KEPT.trim_matches('\\')), id, name.as_ref())?;
    std::fs::write(&to, bytes).ok()?;
    Some(to.to_string_lossy().into_owned())
}
fn place(dir: &Path, id: &str, name: &std::ffi::OsStr) -> Option<PathBuf> {
    let sum = id.to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let to = dir.join(format!("{sum:016x}"));
    std::fs::create_dir_all(&to).ok()?;
    Some(to.join(name))
}
/// The copy has done its duty.
pub fn forget(id: &str) {
    let at = Path::new(id);
    if let Some(own) = at.parent().filter(|p| p.parent() == Some(&dir())) {
        let _ = std::fs::remove_file(at);
        // Only when nothing else is in it.
        let _ = std::fs::remove_dir(own);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_copy_outlives_the_original() {
        let base = std::env::temp_dir().join(format!("smooth-kept-{}", std::process::id()));
        let (desk, own) = (base.join("desk"), base.join(KEPT.trim_matches('\\')));
        std::fs::create_dir_all(&desk).unwrap();
        let link = desk.join("Home.lnk");
        std::fs::write(&link, b"one").unwrap();
        let id = link.to_string_lossy().into_owned();
        let kept = keep_in(&own, &id).unwrap();
        assert!(kept.ends_with(r"\Home.lnk") && kept.contains(KEPT), "{kept}");
        assert_eq!(keep_in(&own, &id).as_deref(), Some(kept.as_str()), "the same one, not another");
        assert_eq!(keep_in(&own, &kept), None, "no copy of a copy");
        std::fs::remove_file(&link).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), b"one");
        assert_eq!(keep_in(&own, &id), None, "too late");
        assert_eq!(std::fs::read(&kept).unwrap(), b"one");
        std::fs::remove_dir_all(&base).unwrap();
    }
    #[test]
    fn only_loose_shortcuts() {
        assert!(loose(r"C:\Users\a\Desktop\X.LNK") && loose(r"D:\b.url"));
        for id in [r"C:\a\Plan.docx", r"C:\Work", "MSEdge", r"C:\Users\a\AppData\Roaming\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\Word.lnk"] {
            assert!(!loose(id), "{id}");
        }
    }
}
