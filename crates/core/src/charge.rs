//! Batteries that are being charged: what devices answer when they are asked, and a guess for those that cannot say.
use crate::devices::Device;
use std::collections::HashMap;

/// Features of HID++, the language of mice and keyboards by Logitech.
pub mod features {
    pub const NAME: u16 = 0x0005;
    pub const LEVEL: u16 = 0x1000;
    pub const UNIFIED: u16 = 0x1004;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Power {
    pub charging: bool,
    pub full: bool,
}

/// "Battery Level Status" of Bluetooth: flags, then two bytes of which bits 5 and 6 tell what the battery does.
pub fn power_state(b: &[u8]) -> Option<bool> {
    let s = u16::from_le_bytes([*b.get(1)?, *b.get(2)?]);
    match s >> 5 & 3 {
        0 => None,
        1 => Some(true),
        _ => Some(false),
    }
}
/// The answer of "unified battery": how full, how it is called, what it does.
pub fn unified(b: &[u8]) -> Option<Power> {
    match b.get(2)? {
        0 => Some(Power { charging: false, full: false }),
        1 | 2 => Some(Power { charging: true, full: false }),
        3 => Some(Power { charging: true, full: true }),
        _ => None,
    }
}
/// The answer of "battery level status", on older ones.
pub fn older(b: &[u8]) -> Option<Power> {
    match b.get(2)? {
        0 => Some(Power { charging: false, full: false }),
        1 | 2 | 4 => Some(Power { charging: true, full: false }),
        3 => Some(Power { charging: true, full: true }),
        _ => None,
    }
}
/// Whether a name a device gives itself belongs to one in the list of Windows.
pub fn same(own: &str, listed: &str) -> bool {
    let (a, b) = (own.to_lowercase(), listed.to_lowercase());
    !a.is_empty() && !b.is_empty() && (a.contains(&b) || b.contains(&a))
}

/// A level that goes up is being charged. For so many seconds after the last step, since some only count in tens.
const LASTS: i64 = 45 * 60;

/// For devices that cannot say it themselves.
#[derive(Default)]
pub struct Rising {
    /// The last level of each, and when it last went up.
    seen: HashMap<String, (u8, Option<i64>)>,
}
impl Rising {
    pub fn look(&mut self, all: &mut [Device], now: i64) {
        for d in all.iter_mut().filter(|d| d.connected && d.charging.is_none()) {
            let Some(level) = d.battery else { continue };
            let (was, mut up) = self.seen.get(&d.name).copied().unwrap_or((level, None));
            // One per cent more can be warmth.
            if level >= was + 2 {
                up = Some(now);
            } else if level < was {
                up = None;
            }
            // Small steps add up.
            let base = if level < was || level >= was + 2 { level } else { was };
            self.seen.insert(d.name.clone(), (base, up));
            if up.is_some_and(|t| now - t < LASTS) {
                d.charging = Some(true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_devices_answer() {
        // Present, on the wire, charging.
        assert_eq!(power_state(&[0, 0b0010_0011, 0]), Some(true));
        assert_eq!(power_state(&[0, 0b0100_0001, 0]), Some(false));
        assert_eq!((power_state(&[0, 1, 0]), power_state(&[0])), (None, None));
        assert_eq!(unified(&[50, 4, 1, 1]), Some(Power { charging: true, full: false }));
        assert_eq!(unified(&[100, 8, 3]), Some(Power { charging: true, full: true }));
        assert_eq!((unified(&[50, 4, 0]).unwrap().charging, unified(&[50, 4, 9]), older(&[])), (false, None, None));
        assert!(same("MX Master 3S", "MX Master 3S B") && same("Wireless Mouse MX Keys", "MX Keys") && !same("", "MX") && !same("MX Keys", "MX Master"));
    }
    #[test]
    fn a_level_that_rises() {
        let mut r = Rising::default();
        let mut at = |level, now| {
            let mut d = [Device { name: "CMF".into(), connected: true, battery: Some(level), ..Default::default() }];
            r.look(&mut d, now);
            d[0].charging
        };
        assert_eq!([at(40, 0), at(41, 60), at(40, 120)], [None, None, None]);
        assert_eq!([at(50, 300), at(50, 900)], [Some(true), Some(true)]);
        assert_eq!(at(50, 300 + LASTS), None, "nothing for a long time");
        assert_eq!([at(60, 9000), at(59, 9060)], [Some(true), None], "it is used again");
        // One at a time is charging too.
        assert_eq!([at(60, 9100), at(61, 9200)], [None, Some(true)]);
    }
}
