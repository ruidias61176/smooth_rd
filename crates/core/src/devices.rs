//! Batteries of what is connected by Bluetooth: what they are, and when they are worth a word.
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Sound,
    Mouse,
    Keyboard,
    #[default]
    Other,
}
/// `says`: what Windows knows, such as `Input.Mouse` or `Audio.Headphone`. Some devices only have a name.
pub fn kind(says: &[String], name: &str) -> Kind {
    let of = |s: &str| {
        let s = s.to_lowercase();
        let has = |w: &[&str]| w.iter().any(|w| s.contains(w));
        if has(&["mouse", "rato", "mx master", "mx anywhere", "mx ergo", "trackball", "lift"]) {
            Kind::Mouse
        } else if has(&["keyboard", "teclado", "mx keys", "mx mechanical", "keychron", "craft"]) {
            Kind::Keyboard
        } else if has(&["audio", "headphone", "headset", "earbud", "airpods", "buds", "speaker", "soundcore", "wh-", "wf-", "jbl", "bose", "sennheiser", "auscultador", "auricular"]) {
            Kind::Sound
        } else {
            Kind::Other
        }
    };
    says.iter().map(|s| of(s)).find(|k| *k != Kind::Other).unwrap_or_else(|| of(name))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub name: String,
    pub kind: Kind,
    pub connected: bool,
    /// 0–100, for those that say.
    pub battery: Option<u8>,
    /// `None`: nobody knows.
    pub charging: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    Connected,
    Gone,
    Low,
    /// Charged to the brim, and still on the wire.
    Full,
}

const STEPS: [u8; 3] = [20, 10, 5];
/// From here on it was charged, and may be told of again.
const CHARGED: u8 = 30;
/// And from here down it was used.
const USED: u8 = 95;

/// What has been said already.
#[derive(Default)]
pub struct Watch {
    before: Option<Vec<Device>>,
    /// The step each of them was last told of.
    told: HashMap<String, u8>,
    /// Those that were said to be full, until they are used again.
    full: HashSet<String>,
}
impl Watch {
    /// What is new about them. Mice and keyboards fall asleep and come back all day, so only their batteries count.
    pub fn look(&mut self, now: &[Device]) -> Vec<(News, Device)> {
        let mut out = vec![];
        for d in now {
            let was = self.before.as_ref().map(|b| b.iter().any(|x| x.name == d.name && x.connected));
            if was == Some(!d.connected) && d.kind == Kind::Sound {
                out.push((if d.connected { News::Connected } else { News::Gone }, d.clone()));
            }
            let Some(level) = d.battery.filter(|_| d.connected) else { continue };
            if level >= CHARGED {
                self.told.remove(&d.name);
            }
            if level < USED {
                self.full.remove(&d.name);
            }
            if d.charging == Some(true) {
                // What is on the wire does not have to be told that it is low. Before the first look nobody saw it fill.
                if level == 100 && self.full.insert(d.name.clone()) && self.before.is_some() {
                    out.push((News::Full, d.clone()));
                }
                continue;
            }
            let step = STEPS.into_iter().filter(|s| level <= *s).min();
            if let Some(s) = step.filter(|s| self.told.get(&d.name).is_none_or(|t| s < t)) {
                self.told.insert(d.name.clone(), s);
                // One line about it is enough.
                out.retain(|o| o.1.name != d.name);
                out.push((News::Low, d.clone()));
            }
        }
        self.before = Some(now.to_vec());
        out
    }
}

/// The battery of the computer itself, in the same steps. `told` is the last one that was said.
pub fn own_step(level: u8, plugged: bool, told: &mut Option<u8>) -> bool {
    if plugged || level >= CHARGED {
        *told = None;
        return false;
    }
    match STEPS.into_iter().filter(|s| level <= *s).min() {
        Some(s) if told.is_none_or(|t| s < t) => {
            *told = Some(s);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dev(name: &str, connected: bool, battery: Option<u8>) -> Device {
        Device { name: name.into(), kind: kind(&[], name), connected, battery, charging: None }
    }
    #[test]
    fn full_is_said_once() {
        let mut w = Watch::default();
        let mut at = |n, on| w.look(&[Device { charging: Some(on), ..dev("MX Keys", true, Some(n)) }]).iter().map(|x| x.0).collect::<Vec<_>>();
        assert!(at(15, true).is_empty(), "low, but on the wire");
        assert_eq!((at(100, true), at(100, true)), (vec![News::Full], vec![]));
        assert_eq!((at(98, false), at(100, true)), (vec![], vec![]), "a moment without the wire");
        assert_eq!((at(60, false), at(100, true)), (vec![], vec![News::Full]));
    }
    #[test]
    fn what_they_are() {
        for (says, name, k) in [
            ("Input.Mouse", "M720", Kind::Mouse),
            ("", "MX Keys S", Kind::Keyboard),
            ("", "MX Master 3S", Kind::Mouse),
            ("Audio.Headphone", "Xyz", Kind::Sound),
            ("", "WH-1000XM5", Kind::Sound),
            ("Communication.Phone", "Pixel 11 Pro XL", Kind::Other),
        ] {
            assert_eq!(kind(&[says.to_string()], name), k, "{name}");
        }
    }
    #[test]
    fn each_step_is_said_once() {
        let mut w = Watch::default();
        let mut at = |n| w.look(&[dev("MX Master 3S", true, Some(n))]).len();
        assert_eq!([60, 21, 20, 18, 10, 9, 4, 3].map(&mut at), [0, 0, 1, 0, 1, 0, 1, 0]);
        // Charged a little is not charged.
        assert_eq!([25, 19, 80, 15].map(&mut at), [0, 0, 0, 1]);
    }
    #[test]
    fn only_sound_comes_and_goes() {
        let mut w = Watch::default();
        assert!(w.look(&[dev("WH-1000XM5", true, None), dev("MX Keys", true, None)]).is_empty(), "what is there from the start is no news");
        let now = [dev("WH-1000XM5", false, None), dev("MX Keys", false, None)];
        assert_eq!(w.look(&now).iter().map(|n| n.0).collect::<Vec<_>>(), [News::Gone]);
        assert!(w.look(&now).is_empty());
        // It is back with little left: only that matters.
        assert_eq!(w.look(&[dev("WH-1000XM5", true, Some(9))]).iter().map(|n| n.0).collect::<Vec<_>>(), [News::Low]);
    }
    #[test]
    fn the_computer_too() {
        let mut told = None;
        let mut at = |l, p| own_step(l, p, &mut told);
        assert_eq!([at(50, false), at(20, false), at(19, false), at(10, false), at(10, true), at(10, false)], [false, true, false, true, false, true]);
    }
}
