//! Apps that share one button on the bar.
use crate::tasks::Task;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub id: u32,
    /// Empty: it goes by the names of its apps.
    pub name: String,
    pub apps: Vec<String>,
}
impl Group {
    /// What its button is called among those of the apps.
    pub fn key(&self) -> String {
        format!("group:{}", self.id)
    }
}
pub fn find<'a>(groups: &'a [Group], key: &str) -> Option<&'a Group> {
    let id = key.strip_prefix("group:")?.parse::<u32>().ok()?;
    groups.iter().find(|g| g.id == id)
}
/// The button an app is found under.
pub fn button_of(groups: &[Group], app: &str) -> String {
    groups.iter().find(|g| g.apps.iter().any(|a| a == app)).map_or(app.into(), Group::key)
}
/// The apps behind a button.
/// `id` takes the place of the one at `to`; the others make room.
pub fn put(list: &mut Vec<String>, id: &str, to: usize) -> bool {
    let Some(from) = list.iter().position(|x| x == id).filter(|f| *f != to && to < list.len()) else { return false };
    let x = list.remove(from);
    list.insert(to, x);
    true
}
pub fn members(groups: &[Group], key: &str) -> Vec<String> {
    find(groups, key).map_or(vec![key.into()], |g| g.apps.clone())
}

/// Whether a button belongs on the island of files. A group does when all of it does.
pub fn is_file(groups: &[Group], files: &[String], key: &str) -> bool {
    members(groups, key).iter().all(|m| files.contains(m))
}

/// One task for each group, where its first app is.
pub fn fold(tasks: &[Task], groups: &[Group]) -> Vec<Task> {
    let mut out: Vec<Task> = vec![];
    for t in tasks {
        let key = button_of(groups, &t.id);
        match out.iter_mut().find(|o| o.id == key) {
            Some(o) => o.windows.extend(&t.windows),
            None => out.push(Task { id: key, ..t.clone() }),
        }
    }
    out
}
/// Bring the apps of each group together, at the first of them.
pub fn gather(order: &mut Vec<String>, groups: &[Group]) {
    for g in groups {
        let Some(at) = order.iter().position(|o| g.apps.contains(o)) else { continue };
        let there: Vec<String> = g.apps.iter().filter(|a| order.contains(a)).cloned().collect();
        order.retain(|o| !g.apps.contains(o));
        order.splice(at..at, there);
    }
}
/// Move a button to the place of another one, which gives way.
pub fn shift(order: &mut Vec<String>, groups: &[Group], from: &str, to: &str) {
    let (a, b) = (members(groups, from), members(groups, to));
    let place = |o: &[String], v: &[String]| o.iter().position(|x| v.contains(x));
    let (Some(i), Some(j)) = (place(order, &a), place(order, &b)) else { return };
    if from == to {
        return;
    }
    let moved: Vec<String> = order.iter().filter(|o| a.contains(o)).cloned().collect();
    order.retain(|o| !a.contains(o));
    let at = if i < j { order.iter().rposition(|x| b.contains(x)).map_or(order.len(), |x| x + 1) } else { place(order, &b).unwrap_or(0) };
    order.splice(at..at, moved);
}
/// Drop one button on another: both are one group afterwards. An existing one keeps its name.
pub fn join(groups: &mut Vec<Group>, from: &str, to: &str) {
    if from == to {
        return;
    }
    let mut apps = members(groups, to);
    apps.extend(members(groups, from));
    let old = [to, from].into_iter().find_map(|k| find(groups, k)).cloned();
    let id = old.as_ref().map_or_else(|| groups.iter().map(|g| g.id).max().unwrap_or(0) + 1, |g| g.id);
    let (keys, name) = ([from.to_string(), to.to_string()], old.map(|g| g.name).unwrap_or_default());
    groups.retain(|g| !keys.contains(&g.key()));
    groups.push(Group { id, name, apps });
}
pub fn leave(groups: &mut [Group], app: &str) {
    groups.iter_mut().for_each(|g| g.apps.retain(|a| a != app));
}
/// Only pinned apps can be in a group, each in one, and one app alone is none.
pub fn repair(groups: &mut Vec<Group>, pins: Option<&[String]>) {
    let mut seen = std::collections::HashSet::new();
    let mut ids = std::collections::HashSet::new();
    for g in groups.iter_mut() {
        g.apps.retain(|a| pins.is_some_and(|p| p.contains(a)) && seen.insert(a.clone()));
        g.name = g.name.trim().chars().take(40).collect();
    }
    groups.retain(|g| g.apps.len() > 1 && ids.insert(g.id));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(s: &str) -> Vec<String> {
        s.split(' ').map(String::from).collect()
    }
    fn g(id: u32, apps: &str) -> Group {
        Group { id, name: String::new(), apps: v(apps) }
    }
    #[test]
    fn one_button_for_all_of_them() {
        let t = |id: &str, w: &[isize]| Task { id: id.into(), windows: w.to_vec(), pinned: true };
        let f = fold(&[t("a", &[]), t("b", &[1]), t("c", &[2]), t("d", &[3, 4])], &[g(1, "b d")]);
        assert_eq!(f, [t("a", &[]), t("group:1", &[1, 3, 4]), t("c", &[2])]);
        assert_eq!((button_of(&[g(1, "b d")], "d"), button_of(&[g(1, "b d")], "a")), ("group:1".into(), "a".into()));
    }
    #[test]
    fn dropping_makes_and_joins_groups() {
        let mut all = vec![];
        join(&mut all, "a", "b");
        assert_eq!(all, [g(1, "b a")]);
        all[0].name = "Office".into();
        join(&mut all, "c", "group:1");
        assert_eq!((all[0].name.as_str(), all[0].apps.clone()), ("Office", v("b a c")));
        join(&mut all, "d", "e");
        assert_eq!(all[1], g(2, "e d"));
        join(&mut all, "group:1", "x");
        assert_eq!((all.len(), all[1].name.as_str(), all[1].id), (2, "Office", 1), "it keeps its name when it is the one that moves");
        join(&mut all, "group:2", "group:1");
        assert_eq!((all.len(), all[0].apps.clone()), (1, v("x b a c e d")));
        join(&mut all, "group:1", "group:1");
        assert_eq!(all.len(), 1);
    }
    #[test]
    fn a_group_moves_as_one() {
        let groups = [g(1, "b c")];
        let mut o = v("a b c d e");
        shift(&mut o, &groups, "group:1", "d");
        assert_eq!(o, v("a d b c e"));
        shift(&mut o, &groups, "group:1", "a");
        assert_eq!(o, v("b c a d e"));
        shift(&mut o, &groups, "e", "group:1");
        assert_eq!(o, v("e b c a d"));
        shift(&mut o, &groups, "e", "group:1");
        assert_eq!(o, v("b c e a d"));
        let mut o = v("a b d c");
        gather(&mut o, &groups);
        assert_eq!(o, v("a b c d"));
    }
    #[test]
    fn mixed_groups_stay_with_the_apps() {
        let (groups, files) = ([g(1, "a b"), g(2, "c d")], v("a b c x"));
        let on = |k: &str| is_file(&groups, &files, k);
        assert_eq!((on("group:1"), on("group:2"), on("x"), on("y")), (true, false, true, false));
    }
    #[test]
    fn what_makes_no_sense_goes() {
        let mut all = vec![g(1, "a b x"), g(2, "b c"), g(3, "d d"), g(1, "e f")];
        repair(&mut all, Some(&v("a b c d e f")));
        assert_eq!(all, [g(1, "a b")]);
        leave(&mut all, "a");
        repair(&mut all, Some(&v("a b")));
        assert!(all.is_empty());
        let mut all = vec![g(1, "a b")];
        repair(&mut all, None);
        assert!(all.is_empty(), "nobody has arranged anything yet");
    }
    #[test]
    fn a_new_place_in_the_group() {
        let mut v: Vec<String> = ["a", "b", "c", "d"].map(String::from).into();
        assert!(put(&mut v, "a", 2) && v.concat() == "bcad");
        assert!(put(&mut v, "d", 0) && v.concat() == "dbca");
        assert!(!put(&mut v, "d", 0) && !put(&mut v, "x", 1) && !put(&mut v, "a", 9));
        assert_eq!(v.concat(), "dbca");
    }
}
