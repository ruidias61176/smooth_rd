//! The address in an event that leads to where it happens. Anybody may have sent the invitation, so only known places count.

/// The address calendars of a Moodle site are fetched from.
const MOODLE: &str = "/calendar/export_execute.php";

/// Name of the host and what follows it. Nothing unusual is allowed in the name, or it might not be what it looks like.
fn parts(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    (!host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')).then_some((host, path))
}

/// Does it lead into a video meeting?
pub fn meets(url: &str) -> bool {
    let Some((host, path)) = parts(url) else { return false };
    let host = host.to_ascii_lowercase();
    let at = |site: &str| host.strip_suffix(site).is_some_and(|h| h.is_empty() || h.ends_with('.'));
    let any = |starts: &[&str]| starts.iter().any(|s| path.len() > s.len() && path.starts_with(s));
    at("zoom.us") && any(&["/j/", "/my/", "/w/", "/s/", "/wc/"])
        || host == "teams.microsoft.com" && any(&["/l/meetup-join/", "/meet/"])
        || host == "teams.live.com" && any(&["/meet/"])
        || at("webex.com") && (path.contains("/j.php") || path.contains("/meet/") || path.contains("/join/"))
        || ["meet.google.com", "meet.jit.si", "whereby.com"].contains(&host.as_str()) && any(&["/"])
}

/// Every `https` address in a text, whether it is plain or HTML.
fn all(text: &str) -> impl Iterator<Item = String> + '_ {
    text.match_indices("https://").map(|(i, _)| {
        let s = &text[i..];
        let end = s.find(|c: char| c.is_whitespace() || c.is_control() || "\"'<>\\^`{}|".contains(c)).unwrap_or(s.len());
        s[..end].replace("&amp;", "&").trim_end_matches(['.', ',', ';', ':', '!', ')', ']']).to_string()
    })
}

/// The Moodle site a calendar comes from.
fn moodle(feed: &str) -> Option<&str> {
    let site = &feed[..feed.find(MOODLE)?];
    parts(site).map(|_| site)
}

/// The best address in these texts, or nothing. A Moodle site may also lead to its own pages.
pub fn pick(texts: &[&str], feed: &str) -> String {
    let own = |u: &String| moodle(feed).is_some_and(|m| u.strip_prefix(m).is_some_and(|r| r.starts_with('/')));
    let found = || texts.iter().flat_map(|t| all(t));
    found().find(|u| meets(u)).or_else(|| found().find(own)).unwrap_or_default()
}

/// Moodle does not say where an event is, but it has a page for each day. `utc`: a moment of that day.
pub fn day(feed: &str, utc: i64) -> Option<String> {
    moodle(feed).map(|m| format!("{m}/calendar/view.php?view=day&time={utc}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_meetings_count() {
        for u in [
            "https://zoom.us/j/123?pwd=a",
            "https://us02web.zoom.us/j/123",
            "https://teams.microsoft.com/l/meetup-join/19%3a",
            "https://teams.live.com/meet/1",
            "https://meet.google.com/abc-defg-hij",
            "https://firm.webex.com/firm/j.php?MTID=1",
        ] {
            assert!(meets(u), "{u}");
        }
        for u in [
            "http://zoom.us/j/1",
            "https://zoom.us.evil.com/j/1",
            "https://evilzoom.us/j/1",
            "https://zoom.us@evil.com/j/1",
            r"https://evil.com\.zoom.us/j/1",
            "https://zoom.us/u/numbers",
            "https://meet.google.com/",
            "https://example.com/zoom.us/j/1",
        ] {
            assert!(!meets(u), "{u}");
        }
    }
    #[test]
    fn found_in_texts() {
        let t = r#"Info: https://example.com/x. <a href="https://zoom.us/j/9?a=1&amp;b=2">Join</a>"#;
        assert_eq!(pick(&["Room 4", t], ""), "https://zoom.us/j/9?a=1&b=2");
        assert_eq!(pick(&["(https://meet.google.com/abc)."], ""), "https://meet.google.com/abc");
        assert_eq!(pick(&["https://example.com/x"], ""), "");
    }
    #[test]
    fn moodle_leads_home() {
        let feed = "https://ev.example.pt/moodle/calendar/export_execute.php?userid=1&authtoken=secret";
        assert_eq!(pick(&["https://ev.example.pt/moodle/mod/bbb/view.php?id=3"], feed), "https://ev.example.pt/moodle/mod/bbb/view.php?id=3");
        assert_eq!(pick(&["https://ev.example.pt/moodlex/a"], feed), "");
        assert_eq!(day(feed, 7).unwrap(), "https://ev.example.pt/moodle/calendar/view.php?view=day&time=7", "without the secret");
        assert_eq!(day("https://calendar.google.com/calendar/ical/x/basic.ics", 7), None);
    }
}
