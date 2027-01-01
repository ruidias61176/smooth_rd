//! Downloads of browsers. They write to a file with an ending of their own and give it its name at the end.

const UNFINISHED: [&str; 5] = [".crdownload", ".part", ".partial", ".opdownload", ".download"];

/// The name without that ending, if the file is still on its way.
pub fn unfinished(name: &str) -> Option<&str> {
    let end = UNFINISHED.iter().find(|e| name.len() > e.len() && name.is_char_boundary(name.len() - e.len()) && name[name.len() - e.len()..].eq_ignore_ascii_case(e))?;
    Some(&name[..name.len() - end.len()])
}
/// What to call it before it has its name: nothing while the browser itself has only a number for it.
pub fn working_name(name: &str) -> &str {
    unfinished(name).filter(|n| !n.starts_with("Unconfirmed ") && !n.starts_with("Não confirmado ")).unwrap_or("")
}
/// Whether a file that was called `from` and is now called `to` has just been downloaded.
pub fn complete(from: &str, to: &str) -> bool {
    unfinished(from).is_some() && unfinished(to).is_none()
}
/// Whether opening the file starts something, which nobody should do by a click on what has just come up.
pub fn starts_something(name: &str) -> bool {
    // Also what is carried out by another program, and disks, which show up as a drive.
    const PROGRAMS: &str = "exe com scr pif cpl msc msi msp msix msixbundle appx appxbundle appinstaller application appref-ms \
        bat cmd ps1 psm1 vbs vbe js jse wsf wsh ws wsc sct hta chm jar jnlp py pyw ahk xll reg inf diagcab \
        lnk url rdp website library-ms search-ms settingcontent-ms iso img vhd vhdx";
    name.rsplit_once('.').is_some_and(|(_, end)| PROGRAMS.split_whitespace().any(|p| p == end.trim_end().to_lowercase()))
}
/// Which browser a program or a button of the bar is. Not the pages it shows in windows of their own.
pub fn browser(id: &str) -> Option<&'static str> {
    let low = id.to_lowercase();
    if low.contains('!') || low.contains("crx") {
        return None;
    }
    let name = low.rsplit('\\').next().unwrap_or(&low);
    let known = [("msedge", "Edge"), ("chrome", "Chrome"), ("brave", "Brave"), ("opera", "Opera"), ("comet", "Comet"), ("firefox", "Firefox")];
    known.iter().find(|k| name.starts_with(k.0)).map(|k| k.1)
}
/// How far all of them are together: `None` if there is none, `Some(None)` if nobody knows. Never quite there, as only the
/// browser can say so.
pub fn together(all: impl Iterator<Item = (u64, Option<u64>)>) -> Option<Option<f32>> {
    let all: Vec<_> = all.collect();
    let (done, total) = all.iter().filter_map(|d| Some((d.0, d.1?))).fold((0, 0), |s, d| (s.0 + d.0, s.1 + d.1));
    (!all.is_empty()).then(|| share(done, Some(total)).map(|v| v.min(0.99)))
}
/// How far it is, if anybody knows how much there is to come.
pub fn share(done: u64, total: Option<u64>) -> Option<f32> {
    total.filter(|t| *t > 0).map(|t| (done as f64 / t as f64).min(1.0) as f32)
}
/// Seconds until it is done.
pub fn left(done: u64, total: Option<u64>, speed: f64) -> Option<i64> {
    let t = total.filter(|t| *t > done && speed > 16_384.0)?;
    Some(((t - done) as f64 / speed).ceil() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn programs_are_not_opened_by_a_click() {
        assert!(["setup.exe", "photo.jpg.SCR", "tool.PS1", "game.url", "disk.iso"].iter().all(|n| starts_something(n)));
        assert!(["report.pdf", "exe", "notes.exe.txt", "archive.zip"].iter().all(|n| !starts_something(n)));
    }
    #[test]
    fn complete_when_it_gets_its_name() {
        assert!(complete("Unconfirmed 482913.crdownload", "report.pdf"));
        assert!(complete("setup.x7Kd.exe.part", "setup.exe"));
        assert!(!complete("Unconfirmed 482913.crdownload", "report.pdf.crdownload"), "still on its way");
        assert!(!complete("report.pdf", "report (old).pdf"), "somebody tidies up");
        assert!(!complete("~WRD0001.tmp", "Ata.docx"), "Word saves like this");
    }
    #[test]
    fn browsers_and_what_they_get() {
        assert_eq!(
            ["MSEdge", r"C:\Program Files\Google\Chrome\Application\chrome.exe", "Brave.Default", r"C:\P\Comet\Application\comet.exe", "Firefox-308046B0AF4A39CB"].map(browser),
            [Some("Edge"), Some("Chrome"), Some("Brave"), Some("Comet"), Some("Firefox")]
        );
        assert_eq!(["Chrome._crx_abc", "Word", r"C:\chrome\notes.exe", "Some.App!Edge"].map(browser), [None; 4]);
        let t = |v: &[(u64, Option<u64>)]| together(v.iter().copied());
        assert_eq!((t(&[]), t(&[(5, None)]), t(&[(5, None), (10, Some(40))]), t(&[(40, Some(40))])), (None, Some(None), Some(Some(0.25)), Some(Some(0.99))));
    }
    #[test]
    fn names_on_the_way() {
        assert_eq!((working_name("Unconfirmed 1.crdownload"), working_name("Ação.pdf.CRDOWNLOAD"), working_name("ção")), ("", "Ação.pdf", ""));
        assert_eq!(unfinished(".part"), None);
    }
    #[test]
    fn how_far_it_is() {
        assert_eq!((share(50, Some(200)), share(9, Some(3)), share(5, None), share(0, Some(0))), (Some(0.25), Some(1.0), None, None));
        assert_eq!((left(0, Some(1 << 20), 262_144.0), left(0, None, 1e6), left(0, Some(100), 3.0)), (Some(4), None, None));
    }
}
