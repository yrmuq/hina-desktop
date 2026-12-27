use crate::store::*;
use serde_json::Value as V;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Default)]
pub struct Navigation {
    pub inactive: HashSet<String>,
    pub totals: HashMap<String, usize>,
    show_completed: bool,
    pub counts: HashMap<String, usize>,
    pub tags: BTreeMap<String, usize>,
    pub positions: HashMap<String, usize>,
    pub children: HashMap<String, Vec<usize>>,
    pub late: bool,
    pub timed: bool,
    today: String,
    minute: i64,
}

impl Navigation {
    pub fn refresh(&mut self, state: &V, today: &str, tomorrow: &str, show_completed: bool) {
        let minute = chrono::Local::now().timestamp() / 60;
        if self.show_completed == show_completed
            && self.today == today
            && (!self.timed || self.minute == minute)
        {
            return;
        }
        *self = Self {
            today: today.to_owned(),
            minute,
            show_completed,
            ..Default::default()
        };
        let deleted = deleted_ancestor_ids(state);
        let inbox = bound(state, "inbox");
        let projects: Vec<_> = rows(state, "projects").iter().collect();
        let tree = project_tree(&projects, &HashSet::new());
        for (p, _, _) in &tree {
            if p["archived"] == true
                || p["deleted"] == true
                || self.inactive.contains(txt(p, "parent"))
            {
                self.inactive.insert(txt(p, "id").to_owned());
            }
        }
        let show_done: HashSet<_> = rows(state, "projects")
            .iter()
            .filter(|p| show_completed || p["shared"] == true || p["showCompleted"] == true)
            .map(|p| txt(p, "id"))
            .collect();
        let mut add = |key: &str| {
            if let Some(n) = self.counts.get_mut(key) {
                *n += 1
            } else {
                self.counts.insert(key.to_owned(), 1);
            }
        };
        for (i, t) in rows(state, "tasks").iter().enumerate() {
            let id = txt(t, "id");
            self.positions.insert(id.to_owned(), i);
            if t["deleted"] == true {
                add("trash");
                continue;
            }
            let parent = txt(t, "parent");
            if !parent.is_empty() {
                self.children.entry(parent.to_owned()).or_default().push(i)
            }
            if deleted.contains(id) {
                continue;
            }
            let pid = txt(t, "project");
            if self.inactive.contains(pid) {
                continue;
            }
            if t["done"] == true {
                add("completed");
                if t["daily"] != true && show_done.contains(pid) && pid != inbox {
                    add(pid)
                }
                continue;
            }
            if pid == inbox {
                add("inbox")
            } else {
                add(pid)
            }
            if t["daily"] == true {
                add("recurring")
            }
            for tag in task_tags(t) {
                *self.tags.entry(tag).or_default() += 1;
            }
            let due = display_day(t);
            if due.is_empty() {
                continue;
            }
            self.timed |= !txt(t, "time").is_empty();
            if due.as_ref() <= today {
                add("today");
                self.late |= !self.late && is_overdue(t, today)
            }
            if due.as_ref() == tomorrow {
                add("tomorrow")
            }
            if due.as_ref() >= tomorrow {
                add("next")
            }
        }
        for (project, depth, _) in tree.into_iter().rev() {
            if self.inactive.contains(txt(project, "id")) {
                continue;
            }
            let id = txt(project, "id");
            let total = self.totals.entry(id.to_owned()).or_default();
            *total += self.counts.get(id).copied().unwrap_or_default();
            if depth > 0 {
                let count = *total;
                *self
                    .totals
                    .entry(txt(project, "parent").to_owned())
                    .or_default() += count;
            }
        }
    }
}

pub fn project_tree<'a>(
    projects: &[&'a V],
    collapsed: &HashSet<String>,
) -> Vec<(&'a V, usize, bool)> {
    let ids: HashSet<_> = projects.iter().map(|p| txt(p, "id")).collect();
    let mut children: HashMap<&str, Vec<&V>> = HashMap::new();
    for &p in projects {
        let parent = txt(p, "parent");
        let key = if ids.contains(parent) { parent } else { "" };
        children.entry(key).or_default().push(p);
    }
    for list in children.values_mut() {
        list.sort_by_key(|p| (txt(p, "sortOrder"), txt(p, "name"), txt(p, "id")));
    }
    let mut result = Vec::new();
    let mut stack: Vec<_> = children
        .remove("")
        .unwrap_or_default()
        .into_iter()
        .rev()
        .map(|p| (p, 0))
        .collect();
    while let Some((p, depth)) = stack.pop() {
        let id = txt(p, "id");
        let kids = children.remove(id).unwrap_or_default();
        result.push((p, depth, !kids.is_empty()));
        if !collapsed.contains(id) {
            stack.extend(kids.into_iter().rev().map(|c| (c, depth + 1)))
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn nested_and_omitted_parents() {
        let ps = json!([{"id":"a"},{"id":"b","parent":"a"},{"id":"c","parent":"b"},{"id":"z","parent":"hidden"}]);
        let refs: Vec<_> = ps.as_array().unwrap().iter().collect();
        let all = project_tree(&refs, &HashSet::new());
        assert_eq!(all.len(), 4);
        assert_eq!(all[2].1, 2);
        let some = project_tree(&refs, &HashSet::from(["b".into()]));
        assert_eq!(some.len(), 3);
        assert_eq!(some[2].0["id"], "z");
    }
    #[test]
    fn counts_keep_done_and_trashed_separate() {
        let state = json!({"id":"local","preferences":{"inboxProject":"inbox"},"projects":[{"id":"inbox","name":"inbox"}],"tasks":[{"id":"1","project":"inbox","day":"2027-01-02","tags":["x"]},{"id":"2","project":"inbox","done":true},{"id":"3","project":"inbox","deleted":true}]});
        let mut n = Navigation::default();
        n.refresh(&state, "2027-01-01", "2027-01-02", false);
        for key in ["completed", "inbox", "trash", "next", "tomorrow"] {
            assert_eq!(n.counts[key], 1)
        }
        assert_eq!(n.tags["x"], 1);
    }

    #[test]
    fn parent_totals_exclude_archives_and_refresh_on_preference_change() {
        let state = json!({"projects":[{"id":"a"},{"id":"b","parent":"a"},{"id":"c","parent":"b"},{"id":"z","parent":"a","archived":true}],
 "tasks":[{"id":"1","project":"c"},{"id":"2","project":"b","done":true},{"id":"3","project":"z"}]});
        let mut n = Navigation::default();
        n.refresh(&state, "2027-01-01", "2027-01-02", false);
        assert_eq!(n.totals["a"], 1);
        n.refresh(&state, "2027-01-01", "2027-01-02", true);
        assert_eq!(n.totals["a"], 2);
        assert_eq!(n.totals["b"], 2);
        assert_eq!(n.counts["b"], 1);
    }
}
