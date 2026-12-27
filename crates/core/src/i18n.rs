//! English is the source language; the key is the English text itself.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tongue {
    #[default]
    En,
    Pl,
    Pt,
}
use Tongue::*;

static TONGUE: AtomicU8 = AtomicU8::new(En as u8);

pub fn set(t: Tongue) {
    TONGUE.store(t as u8, Ordering::Relaxed);
}
pub fn tongue() -> Tongue {
    match TONGUE.load(Ordering::Relaxed) {
        1 => Pl,
        2 => Pt,
        _ => En,
    }
}
/// `1.5` the way it is written in the language of the interface.
pub fn decimal(s: String) -> String {
    if tongue() == En {
        s
    } else {
        s.replace('.', ",")
    }
}

type Table = HashMap<&'static str, &'static str>;
fn table(t: Tongue) -> Option<&'static Table> {
    static PL: OnceLock<Table> = OnceLock::new();
    static PT: OnceLock<Table> = OnceLock::new();
    let (cell, text) = match t {
        En => return None,
        Pl => (&PL, include_str!("pl.txt")),
        Pt => (&PT, include_str!("pt.txt")),
    };
    Some(cell.get_or_init(|| text.lines().filter_map(|l| l.split_once(" = ")).collect()))
}

pub fn tr(en: &'static str) -> &'static str {
    table(tongue()).and_then(|t| t.get(en).copied()).unwrap_or(en)
}
/// Whether every language has it.
pub fn known(en: &str) -> bool {
    [Pl, Pt].iter().all(|t| table(*t).is_some_and(|t| t.contains_key(en)))
}

/// `n` of something, with Polish plural forms: `plural(5, "app", "apps", ["aplikacja", "aplikacje", "aplikacji"])`.
/// Portuguese has two forms like English, and keeps both in its list.
pub fn plural(n: u64, one: &str, many: &str, pl: [&str; 3]) -> String {
    let en = if n == 1 { one } else { many };
    let word = match tongue() {
        En => en,
        Pt => table(Pt).and_then(|t| t.get(en).copied()).unwrap_or(en),
        Pl => match (n, n % 10, n % 100) {
            (1, ..) => pl[0],
            (_, 2..=4, t) if !(12..=14).contains(&t) => pl[1],
            _ => pl[2],
        },
    };
    format!("{n} {word}")
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_PL: [&str; 12] = ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"];
const MONTHS_PL_NOM: [&str; 12] = ["Styczeń", "Luty", "Marzec", "Kwiecień", "Maj", "Czerwiec", "Lipiec", "Sierpień", "Wrzesień", "Październik", "Listopad", "Grudzień"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const DAYS_PL: [&str; 7] = ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"];
const SHORT_PL: [&str; 7] = ["pon.", "wt.", "śr.", "czw.", "pt.", "sob.", "niedz."];

const MONTHS_PT: [&str; 12] = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];
const DAYS_PT: [&str; 7] = ["segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado", "domingo"];
const SHORT_PT: [&str; 7] = ["seg.", "ter.", "qua.", "qui.", "sex.", "sáb.", "dom."];

pub fn weekday(w: usize) -> &'static str {
    match tongue() {
        En => DAYS[w % 7],
        Pl => DAYS_PL[w % 7],
        Pt => DAYS_PT[w % 7],
    }
}
pub fn weekday_short(w: usize) -> &'static str {
    match tongue() {
        En => &DAYS[w % 7][..3],
        Pl => SHORT_PL[w % 7],
        Pt => SHORT_PT[w % 7],
    }
}
/// As a title, above a calendar.
pub fn month(m: u8) -> String {
    let i = (m.max(1) as usize - 1) % 12;
    match tongue() {
        En => MONTHS[i].into(),
        Pl => MONTHS_PL_NOM[i].into(),
        Pt => capital(MONTHS_PT[i]),
    }
}
/// Polish and Portuguese names of days are written small, but not at the beginning of a line.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
/// `Thursday, December 24` / `czwartek, 24 grudnia` / `quinta-feira, 24 de dezembro`.
pub fn long_date(d: crate::date::Date) -> String {
    let i = (d.m.max(1) as usize - 1) % 12;
    let day = weekday(d.weekday());
    match tongue() {
        En => format!("{day}, {} {}", MONTHS[i], d.d),
        Pl => format!("{day}, {} {}", d.d, MONTHS_PL[i]),
        Pt => format!("{day}, {} de {}", d.d, MONTHS_PT[i]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plurals_and_dates() {
        let p = ["plik", "pliki", "plików"];
        let f = |n| plural(n, "file", "files", p);
        assert_eq!((f(1), f(2)), ("1 file".into(), "2 files".into()));
        set(Pl);
        assert_eq!((0..7).map(|d| capital(weekday(d))).collect::<String>(), "PoniedziałekWtorekŚrodaCzwartekPiątekSobotaNiedziela");
        assert_eq!([f(1), f(3), f(5), f(12), f(22)], ["1 plik", "3 pliki", "5 plików", "12 plików", "22 pliki"].map(String::from));
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "czwartek, 24 grudnia");
        set(Pt);
        let f = |n| plural(n, "day", "days", ["", "", ""]);
        assert_eq!([f(0), f(1), f(2)], ["0 dias", "1 dia", "2 dias"].map(String::from));
        assert_eq!((long_date(crate::date::Date::new(2026, 12, 27)), month(3), weekday_short(5)), ("domingo, 27 de dezembro".into(), "Março".into(), "sáb."));
        assert_eq!((tr("To do"), decimal("1.5".into())), ("Tarefas", "1,5".into()));
        set(En);
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "Thursday, December 24");
    }
    /// Every language has the same texts, with the same places to fill in.
    #[test]
    fn the_lists_agree() {
        let (pl, pt) = (table(Pl).unwrap(), table(Pt).unwrap());
        for (k, v) in pt {
            assert_eq!(v.matches("{}").count(), k.matches("{}").count(), "{k}");
            assert!(!v.trim().is_empty(), "{k}");
        }
        let missing: Vec<_> = pl.keys().filter(|k| !pt.contains_key(*k)).collect();
        assert!(missing.is_empty(), "{missing:?}");
        for word in ["window", "agent waits for you", "agent at work", "account with limits", "item", "character", "reset left to use", "day"] {
            assert!(pt.contains_key(word), "{word}");
        }
    }
}
