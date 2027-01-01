//! The quick note: a text that is broken into lines as it is shown. Positions count characters, as in `edit`.

/// Where each line begins and ends, without the break itself. `fits` says whether a text is narrow enough for one.
pub fn wrap(text: &str, fits: impl Fn(&str) -> bool) -> Vec<(usize, usize)> {
    let c: Vec<char> = text.chars().collect();
    let (mut out, mut from) = (vec![], 0);
    for part in c.split(|c| *c == '\n') {
        let end = from + part.len();
        while from < end {
            // Word by word, with the spaces behind each.
            let (mut to, mut at) = (from, from);
            while at < end {
                while at < end && !c[at].is_whitespace() {
                    at += 1;
                }
                if !fits(&c[from..at].iter().collect::<String>()) {
                    break;
                }
                while at < end && c[at].is_whitespace() {
                    at += 1;
                }
                to = at;
            }
            if to == from {
                // One word that is longer than a line.
                to += 1;
                while to < at && fits(&c[from..to + 1].iter().collect::<String>()) {
                    to += 1;
                }
            }
            out.push((from, to));
            from = to;
        }
        // An empty line counts too.
        if part.is_empty() {
            out.push((end, end));
        }
        from = end + 1;
    }
    out
}
/// The line a position is in.
pub fn line_of(lines: &[(usize, usize)], at: usize) -> usize {
    lines.iter().rposition(|l| l.0 <= at).unwrap_or(0)
}
/// The first line that is shown when there is only room for so many: the caret is always in view.
pub fn first(lines: &[(usize, usize)], at: usize, room: usize) -> usize {
    (line_of(lines, at) + 1).saturating_sub(room)
}
/// The note with one more line.
pub fn add(note: &str, line: &str) -> String {
    let old = note.trim_end();
    format!("{old}{}{}", if old.is_empty() { "" } else { "\n" }, line.trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lines(t: &str, w: usize) -> Vec<String> {
        let c: Vec<char> = t.chars().collect();
        wrap(t, |s| s.chars().count() <= w).into_iter().map(|(a, b)| c[a..b].iter().collect()).collect()
    }
    #[test]
    fn breaks_between_words() {
        assert_eq!(lines("ligar à Ana amanhã", 9), ["ligar à ", "Ana ", "amanhã"]);
        assert_eq!(lines("a\n\nb\n", 9), ["a", "", "b", ""]);
        assert_eq!(lines("", 9), [""]);
        assert_eq!(lines("comprimento x", 4), ["comp", "rime", "nto ", "x"]);
        assert_eq!(lines("é", 0), ["é"], "never stuck");
    }
    #[test]
    fn nothing_is_lost() {
        let t = "um dois  três\nquatro cinco seis\n\n  sete";
        for w in 1..20 {
            let l = wrap(t, |s| s.chars().count() <= w);
            assert!(l.windows(2).all(|x| x[1].0 == x[0].1 || x[1].0 == x[0].1 + 1), "{w}: {l:?}");
            assert_eq!((l[0].0, l.last().unwrap().1), (0, t.chars().count()));
        }
    }
    #[test]
    fn the_caret_is_in_view() {
        let l = wrap("a\nb\nc\nd", |_| true);
        assert_eq!([0, 1, 2, 7].map(|at| line_of(&l, at)), [0, 0, 1, 3]);
        assert_eq!((first(&l, 7, 2), first(&l, 0, 2)), (2, 0));
        assert_eq!((add("", " a "), add("a\n\n", "b")), ("a".into(), "a\nb".into()));
    }
}
