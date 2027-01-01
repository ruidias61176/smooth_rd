//! The numbers of apps from the Store. They do not talk to the taskbar about them: Windows keeps them in the list of its
//! notifications.
use crate::sqlite::Db;
use crate::Post;
use smooth_core::toast::badge;
use std::collections::HashMap;
use std::ffi::CStr;
use std::fs::File;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// What to write on the badge of an app, by its id in small letters. Empty for a sign that only wants to be noticed.
pub type Numbers = HashMap<String, String>;

/// Windows counts tenths of a microsecond since 1601.
const SECOND: i64 = 10_000_000;
const EPOCH: i64 = 11_644_473_600;

fn read(db: &Db, now: i64) -> Option<Numbers> {
    const ALL: &CStr = c"SELECT h.PrimaryId, n.Payload FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Type = 'badge' AND (coalesce(n.ExpiryTime, 0) = 0 OR n.ExpiryTime > ?1) ORDER BY n.ArrivalTime";
    let mut out = Numbers::new();
    for [app, xml] in db.rows(ALL, (now + EPOCH) * SECOND)?.into_iter().filter_map(|r| <[String; 2]>::try_from(r).ok()) {
        // The last one counts, also when it takes the number away.
        match badge(&xml) {
            Some(b) => out.insert(app.to_lowercase(), b),
            None => out.remove(&app.to_lowercase()),
        };
    }
    Some(out)
}

type Stamp = (u64, SystemTime);
/// Changes whenever a notification comes or goes, and costs next to nothing to ask for.
fn stamp(db: &std::path::Path) -> (Option<Stamp>, Option<Stamp>) {
    let of = |p: PathBuf| {
        let m = File::open(p).ok()?.metadata().ok()?;
        Some((m.len(), m.modified().ok()?))
    };
    // New entries go to a second file first, which is not always there.
    (of(db.to_path_buf()), of(db.with_extension("db-wal")))
}

/// The list is only read when something was written to it, and once more after that.
pub fn start(post: Post<Numbers>) {
    crate::util::thread("badges", move || {
        let Some(dir) = std::env::var_os("LOCALAPPDATA") else { return };
        let db = PathBuf::from(dir).join(r"Microsoft\Windows\Notifications\wpndatabase.db");
        let (mut last, mut mark, mut more) = (Numbers::new(), None, 0);
        loop {
            let now = Some(stamp(&db));
            if now != mark {
                (mark, more) = (now, 2);
            }
            if more > 0 {
                more -= 1;
                let all = if crate::tray::badges_wanted() { Db::open(&db).and_then(|d| read(&d, crate::util::now())) } else { Some(Numbers::new()) };
                // When it cannot be read just now, what was there stays.
                if let Some(all) = all.filter(|n| *n != last) {
                    last.clone_from(&all);
                    post(all);
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_number_of_an_app_counts() {
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        assert!(read(&db, 0).is_none(), "a list that looks different is not an empty one");
        for sql in [
            c"CREATE TEMP TABLE NotificationHandler (RecordId, PrimaryId)",
            c"CREATE TEMP TABLE Notification (HandlerId, Type, Payload, ExpiryTime, ArrivalTime)",
            c"INSERT INTO NotificationHandler VALUES (1, 'Mail!App'), (2, 'Chat!App'), (3, 'Old!App'), (4, 'Toast!App')",
            c"INSERT INTO Notification VALUES (1, 'badge', '<badge value=\"3\"/>', 0, 1), (1, 'badge', '<badge value=\"4\"/>', 0, 2), (2, 'badge', '<badge value=\"1\"/>', NULL, 1),
              (2, 'badge', '<badge value=\"0\"/>', NULL, 2), (3, 'badge', '<badge value=\"9\"/>', 5, 1), (4, 'toast', '<badge value=\"9\"/>', 0, 1)",
        ] {
            db.rows(sql, 0).unwrap();
        }
        assert_eq!(read(&db, 0).unwrap(), Numbers::from([("mail!app".into(), "4".into())]));
    }
}
