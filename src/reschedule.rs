use super::view_options::ViewOptions;
use super::*;
use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveTime};
use gpui_component::{
    button::Button,
    popover::{Popover, PopoverState},
};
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

// The overdue cutoff and target are both calendar days in the viewer's zone.
// A task at 00:30 in another zone can need tomorrow's date there to show up today.
fn new_day(task: &V, today: NaiveDate, target: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let old: NaiveDate = txt(task, "day").parse().ok()?;
    let time = txt(task, "time");
    let zone = txt(task, "zone");
    if time.is_empty() || zone.is_empty() {
        return (old < today && old != target).then_some((old, target));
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
    if shown >= today || shown == target {
        return None;
    }
    let mut next = old.checked_add_signed(target - shown)?;
    // An offset change can shift the local date. Skip impossible wall-time mappings.
    for _ in 0..3 {
        let projected = local_day(next)?;
        if projected == target {
            return Some((old, next));
        }
        next = next.checked_add_signed(target - projected)?;
    }
    None
}

pub(super) fn can_move(state: &V, now: &str, options: &ViewOptions) -> bool {
    let Ok(today) = now.parse::<NaiveDate>() else {
        return false;
    };
    let scope = Scope::new(state);
    rows(state, "tasks")
        .iter()
        .any(|t| scope.includes(t) && options.matches(t) && new_day(t, today, today).is_some())
}

impl Batch {
    fn plan(
        state: &V,
        today: NaiveDate,
        target: NaiveDate,
        label: &str,
        options: &ViewOptions,
    ) -> Option<Self> {
        let scope = Scope::new(state);
        let mut changes = HashMap::new();
        for task in rows(state, "tasks") {
            if !scope.includes(task) || !options.matches(task) {
                continue;
            }
            let Some((old, new)) = new_day(task, today, target) else {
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

/// One date selector for inline tasks, detail panes and overdue batches.
/// The month cursor exists only while the popover is on screen.
pub(super) fn date_picker(
    h: &Hina,
    pal: Palette,
    cx: &Context<Hina>,
    id: &'static str,
    trigger: Button,
    selected: Option<NaiveDate>,
    on_pick: impl Fn(&mut Hina, NaiveDate, &mut Window, &mut Context<Hina>) + 'static,
) -> Popover {
    let owner = cx.weak_entity();
    let on_pick = std::rc::Rc::new(on_pick);
    let weekdays = h.t(343).to_owned();
    let months = h.t(375).to_owned();
    let shortcuts = [3, 4, 374].map(|key| h.t(key).to_owned());
    Popover::new(id)
        .trigger(trigger)
        .anchor(Anchor::TopRight)
        .content(move |_, w, cx| {
            let today = Local::now().date_naive();
            let cursor = w.use_keyed_state(id, cx, |_, _| {
                selected.unwrap_or(today).with_day(1).unwrap()
            });
            let month = *cursor.read(cx);
            let name = months
                .split_whitespace()
                .nth(month.month0() as usize)
                .unwrap_or_default();
            let pick = |day: NaiveDate| {
                let owner = owner.clone();
                let on_pick = on_pick.clone();
                cx.listener(move |popup: &mut PopoverState, _: &ClickEvent, w, cx| {
                    popup.dismiss(w, cx);
                    _ = owner.update(cx, |h, cx| {
                        on_pick(h, day, w, cx);
                        cx.notify();
                    });
                })
            };
            let step = |next: bool| {
                let cursor = cursor.clone();
                let (key, icon, target) = if next {
                    (
                        "month-next",
                        "icons/chevron-right.svg",
                        month.checked_add_months(chrono::Months::new(1)),
                    )
                } else {
                    (
                        "month-previous",
                        "icons/chevron-left.svg",
                        month.checked_sub_months(chrono::Months::new(1)),
                    )
                };
                row()
                    .id(key)
                    .size(px(30.))
                    .justify_center()
                    .rounded_full()
                    .child(icons::icon(icon, 16., pal.ink))
                    .when_some(target, |d, month| {
                        d.cursor_pointer()
                            .hover(move |d| d.bg(rgb(pal.card_hover)))
                            .on_click(move |_, _, cx| {
                                cursor.update(cx, |date, cx| {
                                    *date = month;
                                    cx.notify();
                                })
                            })
                    })
            };
            let mut menu = column().gap_0().text_size(px(14.)).text_color(rgb(pal.ink));
            for (i, (days, icon, color)) in [
                (0, "icons/star-outline.svg", 0x27ad69),
                (1, "icons/sunrise.svg", 0xf29631),
                (7, "icons/month.svg", 0xa35ac4),
            ]
            .into_iter()
            .enumerate()
            {
                menu = menu.child(
                    row()
                        .id(("date-shortcut", i))
                        .w_full()
                        .h(px(30.))
                        .px_2()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(move |d| d.bg(rgb(pal.card_hover)))
                        .child(icons::icon(icon, 16., color))
                        .child(shortcuts[i].clone())
                        .on_click(pick(today + chrono::Days::new(days))),
                );
            }
            menu = menu
                .child(
                    row()
                        .pt_1()
                        .mt_1()
                        .border_t_1()
                        .border_color(rgb(pal.border))
                        .child(step(false))
                        .child(
                            div()
                                .flex_1()
                                .text_center()
                                .font_weight(FontWeight::BOLD)
                                .child(format!("{name} {}", month.year())),
                        )
                        .child(step(true)),
                )
                .child(
                    row()
                        .h(px(24.))
                        .gap_0()
                        .text_size(px(12.))
                        .text_color(rgb(pal.muted))
                        .children(
                            weekdays
                                .split_whitespace()
                                .map(|d| div().text_center().w(px(32.)).child(d.to_owned())),
                        ),
                );
            let offset = month.weekday().num_days_from_monday() as i64;
            for week in 0usize..6 {
                let mut line = row().gap_0();
                for weekday in 0..7 {
                    let ix = week * 7 + weekday;
                    let day = month.checked_add_signed(chrono::Duration::days(ix as i64 - offset));
                    let cell = row().size(px(32.)).justify_center().rounded_full();
                    line = line.child(if let Some(day) = day {
                        cell.id(("date-day", ix))
                            .cursor_pointer()
                            .hover(move |d| d.bg(rgb(pal.card_hover)).text_color(rgb(pal.ink)))
                            .when(day.month() != month.month(), |d| {
                                d.text_color(rgb(pal.muted))
                            })
                            .when(day == today, |d| {
                                d.font_weight(FontWeight::BOLD).text_color(rgb(pal.accent))
                            })
                            .when(selected == Some(day), |d| {
                                d.bg(rgb(pal.accent)).text_color(rgb(0xffffff))
                            })
                            .child(day.day().to_string())
                            .on_click(pick(day))
                            .into_any_element()
                    } else {
                        cell.into_any_element()
                    });
                }
                menu = menu.child(line);
            }
            menu
        })
}

impl Hina {
    pub(super) fn reschedule_today(&mut self, cx: &mut Context<Self>) {
        self.reschedule_to(Local::now().date_naive(), cx);
    }

    pub(super) fn reschedule_to(&mut self, target: NaiveDate, cx: &mut Context<Self>) {
        if self.screen != "list"
            || self.view != "today"
            || !self.search.is_empty()
            || !self.leave_detail(cx)
        {
            return;
        }
        if self.selected_task_id.is_some() {
            self.back();
        }
        let today = Local::now().date_naive();
        let label = if target == today {
            self.t(341).to_owned()
        } else {
            format!("{} · {target}", self.t(371))
        };
        let Some(batch) = Batch::plan(&self.state, today, target, &label, &self.view_options)
        else {
            return;
        };
        let Some(next) = batch.apply(&self.state, false) else {
            self.message = format!("HINA-DESK12 {}", self.t(219));
            return;
        };
        if self.save(next) {
            self.show_undo(LastUndo::Today(batch), cx);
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
            self.show_undo(LastUndo::Today(batch), cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Batch, V, ViewOptions, can_move, display_day, empty, json, rows};

    fn plan(state: &V) -> Batch {
        Batch::plan(
            state,
            "2026-06-18".parse().unwrap(),
            "2026-06-18".parse().unwrap(),
            "Today",
            &ViewOptions::default(),
        )
        .unwrap()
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
        assert!(
            Batch::plan(
                &moved,
                "2026-06-18".parse().unwrap(),
                "2026-06-18".parse().unwrap(),
                "",
                &ViewOptions::default(),
            )
            .is_none()
        );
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
        assert!(
            Batch::plan(
                &moved,
                "2026-06-18".parse().unwrap(),
                "2026-06-18".parse().unwrap(),
                "",
                &ViewOptions::default(),
            )
            .is_none()
        );
        assert_eq!(batch.apply(&moved, true).unwrap(), state);
    }

    #[test]
    fn later_target_never_sweeps_in_today_or_future_tasks() {
        let mut state = empty();
        state["tasks"] = json!([
            {"id":"late","project":"date","day":"2026-06-08","time":"00:30","zone":"+1400"},
            {"id":"current","project":"date","day":"2026-06-18"},
            {"id":"future","project":"date","day":"2026-06-20"}
        ]);
        let batch = Batch::plan(
            &state,
            "2026-06-18".parse().unwrap(),
            "2026-07-07".parse().unwrap(),
            "Later",
            &ViewOptions::default(),
        )
        .unwrap();
        let moved = batch.apply(&state, false).unwrap();
        assert_eq!(display_day(&moved["tasks"][0]), "2026-07-07");
        assert_eq!(rows(&moved, "tasks")[1..], rows(&state, "tasks")[1..]);
        assert_eq!(batch.apply(&moved, true).unwrap(), state);
    }

    #[test]
    fn only_overdue_tasks_matching_active_filters_are_rescheduled() {
        let mut state = empty();
        state["tasks"] = json!([
            {"id":"p","project":"date","day":"2026-06-08","priority":1},
            {"id":"tag","project":"date","day":"2026-06-06","tags":["work"]},
            {"id":"hidden","project":"date","day":"2026-06-04","priority":2},
            {"id":"done","project":"date","day":"2026-06-04","priority":1,"done":true}
        ]);
        let mut options = ViewOptions::default();
        options.priorities.insert(1);
        options.labels.insert("work".into());
        let today = "2026-06-18".parse().unwrap();
        assert!(can_move(&state, "2026-06-18", &options));
        let batch = Batch::plan(&state, today, today, "Today", &options).unwrap();
        let moved = batch.apply(&state, false).unwrap();
        assert_eq!(moved["tasks"][0]["day"], "2026-06-18");
        assert_eq!(moved["tasks"][1]["day"], "2026-06-18");
        assert_eq!(rows(&moved, "tasks")[2..], rows(&state, "tasks")[2..]);
        assert!(!can_move(&moved, "2026-06-18", &options));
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
