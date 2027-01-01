//! Tabs of browsers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tab {
    pub name: String,
    /// The one its window shows.
    pub on: bool,
}

/// Browsers tell screen readers more than the title: how much memory a tab takes, for one.
pub fn clean(name: &str) -> String {
    let mut s = name.trim();
    if let Some((head, tail)) = s.rsplit_once(" - ") {
        let t = tail.to_lowercase();
        let size = (t.ends_with(" mb") || t.ends_with(" gb") || t.ends_with("\u{a0}mb") || t.ends_with("\u{a0}gb")) && t.chars().any(|c| c.is_ascii_digit());
        if size {
            // `Title - Memory usage - 120 MB`, in whatever language.
            s = head.rsplit_once(" - ").map_or(head, |h| h.0);
        }
    }
    s.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_title_stays() {
        for (from, to) in [
            ("Moodle - Memory usage - 312 MB", "Moodle"),
            ("A - B - Utilização da memória - 1,2 GB", "A - B"),
            ("Folha de cálculo - Google Sheets", "Folha de cálculo - Google Sheets"),
            (" Correio ", "Correio"),
            ("iPhone - 256 GB", "iPhone"),
        ] {
            assert_eq!(clean(from), to);
        }
    }
}
