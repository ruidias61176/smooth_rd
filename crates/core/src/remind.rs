//! Saying in time that an event is about to start.

/// Minutes before, and the last call.
const FIRST: i64 = 10;
const LAST: i64 = 2;

#[derive(Clone, Copy, Debug)]
pub struct Soon<'a> {
    pub start: i64,
    pub title: &'a str,
    pub link: &'a str,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Reminder {
    pub title: String,
    pub link: String,
    pub start: i64,
    /// Minutes left; 0 when it starts now.
    pub left: i64,
    /// So many more have to be told at the same time.
    pub others: usize,
}

/// What was told already, from the event's start and title.
#[derive(Default)]
pub struct Told(Vec<(i64, String, bool)>);

impl Told {
    /// Asked once a minute. Each event is told twice at most, and once if there is little time left when it is first seen.
    pub fn due<'a>(&mut self, now: i64, events: impl Iterator<Item = Soon<'a>>) -> Option<Reminder> {
        self.0.retain(|t| t.0 > now - 3600);
        let mut due: Vec<Soon> = vec![];
        for e in events {
            let left = (e.start - now + 59).div_euclid(60);
            if !(0..=FIRST).contains(&left) {
                continue;
            }
            let last = left <= LAST;
            match self.0.iter_mut().find(|t| t.0 == e.start && t.1 == e.title) {
                Some(t) if t.2 || !last => continue,
                Some(t) => t.2 = true,
                None => self.0.push((e.start, e.title.into(), last)),
            }
            due.push(e);
        }
        // The next one, and of several at once the one that can be joined.
        let e = due.iter().min_by_key(|e| (e.start, e.link.is_empty()))?;
        Some(Reminder { title: e.title.into(), link: e.link.into(), start: e.start, left: (e.start - now + 59).div_euclid(60), others: due.len() - 1 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(start: i64, title: &str) -> Soon<'_> {
        Soon { start, title, link: "" }
    }
    #[test]
    fn twice_and_no_more() {
        let mut told = Told::default();
        let says: Vec<_> = (0..20).filter_map(|m| told.due(m * 60, [at(900, "a")].into_iter()).map(|r| (m, r.left))).collect();
        assert_eq!(says, [(5, 10), (13, 2)]);
    }
    #[test]
    fn seen_late_or_after_a_nap() {
        let mut told = Told::default();
        assert_eq!(told.due(0, [at(60, "a")].into_iter()).unwrap().left, 1);
        assert_eq!(told.due(30, [at(60, "a")].into_iter()), None);
        assert_eq!(told.due(300, [at(60, "b")].into_iter()), None, "it has begun long ago");
        assert_eq!(told.due(0, [at(400, "c")].into_iter()).unwrap().left, 7);
    }
    #[test]
    fn several_at_once() {
        let mut told = Told::default();
        let r = told.due(0, [at(600, "a"), Soon { start: 600, title: "b", link: "https://x" }].into_iter()).unwrap();
        assert_eq!((r.title.as_str(), r.others), ("b", 1));
        assert_eq!(told.due(60, [at(600, "a")].into_iter()), None, "it was one of the others");
    }
}
