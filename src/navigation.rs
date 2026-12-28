use crate::store::*;
use serde_json::Value as V;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Default, Clone, Copy)]
struct Progress {
    done: usize,
    total: usize,
}

#[derive(Clone, Copy)]
pub struct ProjectEntry {
    pub index: usize,
    pub depth: usize,
    pub has_children: bool,
    pub can_move_up: bool,
    pub can_move_down: bool,
}

#[derive(Default)]
pub struct Navigation {
    pub inactive: HashSet<String>,
    pub totals: HashMap<String, usize>,
    show_completed: bool,
    pub counts: HashMap<String, usize>,
    pub tags: BTreeMap<String, usize>,
    pub positions: HashMap<String, usize>,
    pub children: HashMap<String, Vec<usize>>,
    progress: HashMap<String, Progress>,
    pub personal: Vec<ProjectEntry>,
    pub shared: Vec<ProjectEntry>,
    pub archived: Vec<ProjectEntry>,
    pub timed: bool,
    today: String,
}

impl Navigation {
    pub fn refresh(&mut self, state: &V, today: &str, tomorrow: &str, show_completed: bool) {
        // The minute timer invalidates the planner's overdue groups. The
        // sidebar counts both overdue and today in one badge until midnight.
        if self.show_completed == show_completed && self.today == today {
            return;
        }
        *self = Self {
            today: today.to_owned(),
            show_completed,
            ..Default::default()
        };
        let deleted = deleted_ancestor_ids(state);
        let inbox = bound(state, "inbox");
        let date = bound(state, "date");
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
        self.index_projects(&projects, &inbox, &date);
        let show_done: HashSet<_> = rows(state, "projects")
            .iter()
            .filter(|p| show_completed || p["shared"] == true || p["showCompleted"] == true)
            .map(|p| txt(p, "id"))
            .collect();
        let mut progress_by_project = HashMap::<&str, Progress>::new();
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
            let progress = progress_by_project.entry(pid).or_default();
            progress.total += 1;
            if t["done"] == true {
                progress.done += 1;
                add("completed");
                if t["daily"] != true && show_done.contains(pid) && pid != inbox {
                    add(pid)
                }
                continue;
            }
            if parent.is_empty() {
                add("all")
            }
            if pid == inbox {
                add("inbox")
            } else {
                add(pid)
            }
            if t["daily"] == true {
                add("recurring")
            }
            let tags = task_tags(t);
            if !tags.is_empty() {
                add("tags")
            }
            for tag in tags {
                *self.tags.entry(tag).or_default() += 1;
            }
            let due = display_day(t);
            if due.is_empty() {
                continue;
            }
            self.timed |= !txt(t, "time").is_empty();
            if due.as_ref() <= today {
                add("today")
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
                if let Some(subtree) = progress_by_project.get(id).copied() {
                    let parent = progress_by_project
                        .entry(txt(project, "parent"))
                        .or_default();
                    parent.done += subtree.done;
                    parent.total += subtree.total;
                }
                *self
                    .totals
                    .entry(txt(project, "parent").to_owned())
                    .or_default() += count;
            }
        }
        self.progress = progress_by_project
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect();
    }

    pub fn fraction_done(&self, id: &str) -> f32 {
        self.progress
            .get(id)
            .map_or(0., |p| p.done as f32 / p.total.max(1) as f32)
    }

    // The order and sibling flags change with the profile, never with a hover
    // or an animation frame. Keep indices so labels still come from the profile.
    fn index_projects(&mut self, projects: &[&V], inbox: &str, date: &str) {
        let mut indices = HashMap::new();
        let mut active = Vec::new();
        for (index, &p) in projects.iter().enumerate() {
            let id = txt(p, "id");
            if p["deleted"] == true
                || matches!(txt(p, "name"), "date" | "inbox")
                || id == inbox
                || id == date
            {
                continue;
            }
            if p["archived"] == true {
                self.archived.push(ProjectEntry {
                    index,
                    depth: 0,
                    has_children: false,
                    can_move_up: false,
                    can_move_down: false,
                });
            } else if !self.inactive.contains(id) {
                indices.insert(id, index);
                active.push(p);
            }
        }
        let mut last = HashMap::new();
        let mut shared = false;
        for (p, depth, has_children) in project_tree(&active, &HashSet::new()) {
            if depth == 0 {
                shared = p["shared"] == true || !rows(p, "members").is_empty();
            }
            let group = if shared {
                &mut self.shared
            } else {
                &mut self.personal
            };
            let previous = last.insert((shared, txt(p, "parent")), group.len());
            if let Some(i) = previous {
                group[i].can_move_down = true;
            }
            group.push(ProjectEntry {
                index: indices[txt(p, "id")],
                depth,
                has_children,
                can_move_up: previous.is_some(),
                can_move_down: false,
            });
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
        for key in [
            "completed",
            "inbox",
            "trash",
            "next",
            "tomorrow",
            "all",
            "tags",
        ] {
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
        assert_eq!(n.counts["all"], 1);
        assert_eq!(n.fraction_done("a"), 0.5);
        assert_eq!(n.fraction_done("b"), 0.5);
        assert_eq!(n.fraction_done("c"), 0.);
        assert_eq!(n.archived[0].index, 3);
        n.refresh(&state, "2027-01-01", "2027-01-02", true);
        assert_eq!(n.totals["a"], 2);
        assert_eq!(n.fraction_done("a"), 0.5);
        assert_eq!(n.totals["b"], 2);
        assert_eq!(n.counts["b"], 1);
    }

    #[test]
    fn sidebar_counts_labeled_tasks_and_top_level_tasks() {
        let state = json!({"projects":[{"id":"a"},{"id":"b","shared":true},{"id":"c","parent":"b"},{"id":"d"}],
         "tasks":[{"id":"1","project":"a","tags":["x","y"]},{"id":"2","project":"b","tags":["x"]},
            {"id":"3","project":"b","parent":"2"},{"id":"4","project":"b","done":true,"tags":["x"]}]});
        let mut n = Navigation::default();
        n.refresh(&state, "2027-01-01", "2027-01-02", false);
        assert_eq!(n.counts["all"], 2);
        assert_eq!(n.counts["tags"], 2);
        assert_eq!(n.tags["x"], 2);
        assert_eq!(n.tags["y"], 1);
        assert_eq!(n.personal.len(), 2);
        assert!(n.personal[0].can_move_down);
        assert!(n.personal[1].can_move_up);
        assert_eq!(n.shared.len(), 2);
        assert_eq!(n.shared[1].depth, 1);
        assert!(n.shared[0].has_children);
        assert!(!n.shared[0].can_move_down);
    }
}
