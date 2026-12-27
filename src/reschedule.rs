use super::*;
use chrono::{DateTime, Local, NaiveDate, NaiveTime};
use std::collections::HashMap;

struct Shift {
    old: NaiveDate,
    new: NaiveDate,
    time: String,
    zone: String,
    project: String,
}

pub(super) struct Batch {
    pub(super) title: String,
    profile: String,
    changes: HashMap<String, Shift>,
}

struct Scope<'a> {
    projects: HashSet<&'a str>,
    hidden_tasks: HashSet<&'a str>,
}

impl<'a> Scope<'a> {
    fn new(state: &'a V) -> Self {
        let me = txt(state, "login");
        let mut projects = HashSet::new();
        let mut children = HashMap::<&str, Vec<&str>>::new();
        let mut blocked = Vec::new();
        for p in rows(state, "projects") {
            let id = txt(p, "id");
            projects.insert(id);
            children.entry(txt(p, "parent")).or_default().push(id);
            if p["archived"] == true
                || p["deleted"] == true
                || p["hidden"] == true
                || p["role"] == "viewer"
                || rows(p, "members")
                    .iter()
                    .any(|m| !me.is_empty() && m["login"] == me && m["role"] == "viewer")
            {
                blocked.push(id);
            }
        }
        // Project visibility and permissions also apply to nested projects.
        while let Some(id) = blocked.pop() {
            if projects.remove(id)
                && let Some(nested) = children.remove(id)
            {
                blocked.extend(nested);
            }
        }
        Self {
            projects,
            hidden_tasks: deleted_ancestor_ids(state),
        }
    }

    fn includes(&self, task: &V) -> bool {
        !txt(task, "id").is_empty()
            && task["done"] != true
            && task["deleted"] != true
            && task["hidden"] != true
            && self.projects.contains(txt(task, "project"))
            && !self.hidden_tasks.contains(txt(task, "id"))
    }
}

// "Today" is a calendar day in the viewer's time zone, as in display_day().
// A task at 00:30 in another zone can need tomorrow's date there to show up today.
fn new_day(task: &V, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let old: NaiveDate = txt(task, "day").parse().ok()?;
    let time = txt(task, "time");
    let zone = txt(task, "zone");
    if time.is_empty() || zone.is_empty() {
        return (old < today).then_some((old, today));
    }
    let clock = NaiveTime::parse_from_str(time, "%H:%M").ok()?;
    let local_day = |day: NaiveDate| {
        let stamp = notifications::resolve_due_timestamp(day.and_time(clock), zone)?;
        Some(
            DateTime::from_timestamp(stamp, 0)?
                .with_timezone(&Local)
                .date_naive(),
        )
    };
    let shown = local_day(old)?;
    if shown >= today {
        return None;
    }
    let mut next = old.checked_add_signed(today - shown)?;
    // An offset change can shift the local date. Skip impossible wall-time mappings.
    for _ in 0..3 {
        let projected = local_day(next)?;
        if projected == today {
            return Some((old, next));
        }
        next = next.checked_add_signed(today - projected)?;
    }
    None
}

pub(super) fn can_move(state: &V, now: &str) -> bool {
    let Ok(today) = now.parse::<NaiveDate>() else {
        return false;
    };
    let scope = Scope::new(state);
    rows(state, "tasks")
        .iter()
        .any(|t| scope.includes(t) && new_day(t, today).is_some())
}

impl Batch {
    fn plan(state: &V, today: NaiveDate, label: &str) -> Option<Self> {
        let scope = Scope::new(state);
        let mut changes = HashMap::new();
        for task in rows(state, "tasks") {
            if !scope.includes(task) {
                continue;
            }
            let Some((old, new)) = new_day(task, today) else {
                continue;
            };
            let change = Shift {
                old,
                new,
                time: txt(task, "time").to_owned(),
                zone: txt(task, "zone").to_owned(),
                project: txt(task, "project").to_owned(),
            };
            changes.insert(txt(task, "id").to_owned(), change);
        }
        (!changes.is_empty()).then(|| Self {
            title: format!("{label} · {}", changes.len()),
            profile: txt(state, "id").to_owned(),
            changes,
        })
    }

    // One snapshot and one pass over the tasks, even for thousands of pending
    // dates. Never rewrite a task from an old snapshot when undoing the batch.
    fn apply(&self, state: &V, undo: bool) -> Option<V> {
        if txt(state, "id") != self.profile {
            return None;
        }
        let scope = undo.then(|| Scope::new(state));
        let mut seen = HashSet::with_capacity(self.changes.len());
        let mut next = state.clone();
        let mut pending = Vec::new();
        let updated = next["tasks"].as_array_mut()?;
        for (index, task) in rows(state, "tasks").iter().enumerate() {
            let id = txt(task, "id");
            let Some(shift) = self.changes.get(id) else {
                continue;
            };
            let (expected, target) = if undo {
                (shift.new, shift.old)
            } else {
                (shift.old, shift.new)
            };
            if !seen.insert(id)
                || txt(task, "day").parse::<NaiveDate>().ok()? != expected
                || txt(task, "time") != shift.time
                || txt(task, "zone") != shift.zone
                || txt(task, "project") != shift.project
                || scope.as_ref().is_some_and(|s| !s.includes(task))
            {
                return None;
            }
            updated[index]["day"] = json!(target.to_string());
            if self.profile != "local" {
                pending.push(json!({"mutation":uid(),"base":task,"body":updated[index]}));
            }
        }
        if seen.len() != self.changes.len() {
            return None;
        }
        if !pending.is_empty() {
            next["pending"].as_array_mut()?.extend(pending);
        }
        Some(next)
    }
}

impl Hina {
    pub(super) fn reschedule_today(&mut self, cx: &mut Context<Self>) {
        if self.view != "today" || !self.search.is_empty() {
            return;
        }
        let Some(batch) = Batch::plan(&self.state, Local::now().date_naive(), self.t(341)) else {
            return;
        };
        let Some(next) = batch.apply(&self.state, false) else {
            self.message = format!("HINA-DESK12 {}", self.t(219));
            return;
        };
        if self.save(next) {
            self.last_undo = Some(LastUndo::Today(batch));
            self.sync(cx);
        }
    }

    pub(super) fn undo_reschedule(&mut self, batch: Batch, cx: &mut Context<Self>) {
        let Some(next) = batch.apply(&self.state, true) else {
            self.message = format!("HINA-DESK12 {}", self.t(219));
            return;
        };
        if self.save(next) {
            self.sync(cx);
        } else {
            self.last_undo = Some(LastUndo::Today(batch));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Batch, V, display_day, empty, json, rows};

    fn plan(state: &V) -> Batch {
        Batch::plan(state, "2026-06-18".parse().unwrap(), "Today").unwrap()
    }

    #[test]
    fn moves_only_visible_past_days_and_preserves_schedule() {
        let mut state = empty();
        state["login"] = json!("visitor");
        state["projects"].as_array_mut().unwrap().extend([
            json!({"id":"archive","archived":true}),
            json!({"id":"nested","parent":"archive"}),
            json!({"id":"read","members":[{"login":"visitor","role":"viewer"}]}),
        ]);
        state["tasks"] = json!([
            {"id":"a","project":"date","day":"2026-06-12","time":"17:12","daily":true,
             "anchorDay":12,"recurrence":{"freq":"MONTHLY","completedCount":3}},
            {"id":"b","project":"date","day":"2026-06-18","time":"00:01"},
            {"id":"c","project":"date","day":"2026-06-19"},
            {"id":"d","project":"date","day":"2026-06-11","done":true},
            {"id":"e","project":"date","day":"2026-06-10","deleted":true},
            {"id":"f","project":"date","day":"2026-06-10","parent":"e"},
            {"id":"g","project":"nested","day":"2026-06-10"},
            {"id":"h","project":"read","day":"2026-06-10"},
            {"id":"i","project":"inbox"},
            {"id":"j","project":"date","day":"2026-06-09","hidden":true}
        ]);
        let batch = plan(&state);
        let moved = batch.apply(&state, false).unwrap();
        let mut expected = state.clone();
        expected["tasks"][0]["day"] = json!("2026-06-18");
        assert_eq!(moved, expected);
        assert!(Batch::plan(&moved, "2026-06-18".parse().unwrap(), "").is_none());
        assert_eq!(batch.apply(&moved, true).unwrap(), state);
    }

    #[test]
    fn zoned_wall_times_land_on_the_viewers_day() {
        let mut state = empty();
        state["tasks"] = json!([
            {"id":"west","project":"date","day":"2026-06-08","time":"23:30","zone":"-1200"},
            {"id":"east","project":"date","day":"2026-06-08","time":"00:30","zone":"+1400"}
        ]);
        let batch = plan(&state);
        let moved = batch.apply(&state, false).unwrap();
        for (i, t) in rows(&moved, "tasks").iter().enumerate() {
            assert_eq!(display_day(t), "2026-06-18");
            assert_eq!(t["time"], state["tasks"][i]["time"]);
            assert_eq!(t["zone"], state["tasks"][i]["zone"]);
        }
        assert!(Batch::plan(&moved, "2026-06-18".parse().unwrap(), "").is_none());
        assert_eq!(batch.apply(&moved, true).unwrap(), state);
    }

    #[test]
    fn bulk_undo_rejects_stale_dates_and_keeps_unrelated_edits() {
        let mut state = empty();
        state["id"] = json!("https://example.test|me");
        state["tasks"] = json!([
            {"id":"a","project":"date","day":"2026-06-08"},
            {"id":"b","project":"date","day":"2026-06-04"}
        ]);
        let batch = plan(&state);
        let mut moved = batch.apply(&state, false).unwrap();
        assert_eq!(rows(&moved, "pending").len(), 2);
        assert_eq!(moved["pending"][0]["base"], state["tasks"][0]);
        assert_eq!(moved["pending"][0]["body"], moved["tasks"][0]);
        let mut changed = moved.clone();
        changed["tasks"][1]["day"] = json!("2026-06-20");
        assert!(batch.apply(&changed, true).is_none());
        changed = moved.clone();
        changed["tasks"][1]["done"] = json!(true);
        assert!(batch.apply(&changed, true).is_none());
        changed = moved.clone();
        changed["tasks"].as_array_mut().unwrap().pop();
        assert!(batch.apply(&changed, true).is_none());
        moved["tasks"][1]["title"] = json!("Remote edit");
        moved["tasks"].as_array_mut().unwrap().reverse();
        let undone = batch.apply(&moved, true).unwrap();
        assert_eq!(undone["tasks"][0]["day"], "2026-06-04");
        assert_eq!(undone["tasks"][0]["title"], "Remote edit");
        assert_eq!(rows(&undone, "pending").len(), 4);
        assert_eq!(undone["pending"][2]["base"], moved["tasks"][0]);
        assert_eq!(undone["pending"][2]["body"], undone["tasks"][0]);
        assert_ne!(
            undone["pending"][2]["mutation"],
            undone["pending"][0]["mutation"]
        );
    }
}
