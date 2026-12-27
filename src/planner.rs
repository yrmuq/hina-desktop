use super::*;
use chrono::Datelike;
use gpui_component::scroll::ScrollableElement;
use std::collections::{BTreeMap, HashMap};

enum Item {
    Note(String),
    Appointment(usize, bool, bool),
    Header {
        key: String,
        title: String,
        project: Option<String>,
        icon: String,
        count: usize,
    },
    Task(usize, usize),
}

#[derive(Default)]
pub(super) struct TaskLayout {
    ordered: Vec<Item>,
    hidden_sub_counts: HashMap<usize, usize>,
    branches: HashSet<usize>,
    member_colors: HashMap<(String, String), u32>,
    project_names: HashMap<String, String>,
    is_date_view: bool,
    is_manual: bool,
    can_reschedule: bool,
    height: f32,
}

fn family<'a>(state: &'a V, view: &str) -> Vec<&'a V> {
    let projects = rows(state, "projects");
    if !projects
        .iter()
        .any(|p| p["id"] == view && !is_hidden_project(state, p))
    {
        return vec![];
    }
    let active: Vec<_> = projects
        .iter()
        .filter(|p| p["deleted"] != true && (p["archived"] != true || p["id"] == view))
        .collect();
    let tree = navigation::project_tree(&active, &HashSet::new());
    let Some(pos) = tree.iter().position(|(p, _, _)| p["id"] == view) else {
        return vec![];
    };
    let depth = tree[pos].1;
    tree[pos..]
        .iter()
        .enumerate()
        .take_while(|(i, (_, d, _))| *i == 0 || *d > depth)
        .map(|(_, (p, _, _))| *p)
        .collect()
}

fn group_key<'a>(task: &'a V, view: &str, now: &str, project: bool) -> std::borrow::Cow<'a, str> {
    if project {
        return txt(task, "project").into();
    }
    match view {
        "today" if display_day(task).as_ref() < now => "late".into(),
        "today" => "today".into(),
        "next" => display_day(task),
        _ => "".into(),
    }
}

impl Hina {
    pub(super) fn today_label(&self) -> String {
        let d = chrono::Local::now().date_naive();
        let wd = self
            .t(343)
            .split_whitespace()
            .nth(d.weekday().num_days_from_monday() as usize)
            .unwrap_or_default();
        if self.is_ru() {
            format!(
                "{wd}, {} {}.",
                d.day(),
                MONTH_SHORT_RU[d.month0() as usize].to_lowercase()
            )
        } else {
            format!("{wd}, {} {}", MONTH_SHORT_EN[d.month0() as usize], d.day())
        }
    }

    fn planner_day(&self, raw: &str, now: &str, next: &str) -> String {
        if raw == now {
            self.t(3).to_owned()
        } else if raw == next {
            self.t(4).to_owned()
        } else if let Ok(d) = raw.parse::<chrono::NaiveDate>() {
            if d.succ_opt().is_some_and(|prev| prev.to_string() == now) {
                self.t(305).to_owned()
            } else if self.is_ru() {
                format!(
                    "{} {}",
                    d.day(),
                    MONTH_SHORT_RU[d.month0() as usize].to_lowercase()
                )
            } else {
                format!("{} {}", MONTH_SHORT_EN[d.month0() as usize], d.day())
            }
        } else {
            raw.to_owned()
        }
    }

    fn build_layout(&self, now: &str, next: &str, sort_mode: &str) -> TaskLayout {
        let mut layout = TaskLayout::default();
        let view = if self.search.is_empty() {
            self.view.as_str()
        } else {
            "search"
        };
        let family = family(&self.state, view);
        let ids: HashSet<_> = family.iter().map(|p| txt(p, "id")).collect();
        let tasks = rows(&self.state, "tasks");
        let removed = deleted_ancestor_ids(&self.state);
        let inbox = bound(&self.state, "inbox");
        let date = bound(&self.state, "date");
        let mut done = HashSet::new();
        let inactive = &self.navigation.inactive;
        for p in rows(&self.state, "projects") {
            let id = txt(p, "id");
            if self.local_cfg.show_completed || p["shared"] == true || p["showCompleted"] == true {
                done.insert(id);
            }
            if family.is_empty() && id != inbox && id != date {
                layout
                    .project_names
                    .insert(id.to_owned(), txt(p, "name").to_owned());
            }
            for m in rows(p, "members") {
                if let Some(c) = theme::parse_hex_color(txt(m, "color")) {
                    layout
                        .member_colors
                        .insert((id.to_owned(), txt(m, "login").to_owned()), c);
                }
            }
        }
        let mut groups = BTreeMap::<_, Vec<usize>>::new();
        let mut times = Vec::new();
        layout.is_date_view = matches!(view, "today" | "next" | "tomorrow");
        layout.is_manual = sort_mode == "manual" && self.search.is_empty() && view != "trash";
        for (i, t) in tasks.iter().enumerate() {
            let pid = txt(t, "project");
            if view != "trash" && inactive.contains(pid) && !ids.contains(pid) {
                continue;
            }
            let matches = if view == "search" {
                t["deleted"] != true
                    && !removed.contains(txt(t, "id"))
                    && (["title", "description"]
                        .iter()
                        .any(|k| txt(t, k).to_lowercase().contains(&self.search))
                        || task_tags(t)
                            .iter()
                            .any(|tag| tag.to_lowercase().contains(&self.search)))
            } else {
                matches_view_indexed(
                    t,
                    if ids.contains(pid) { pid } else { view },
                    now,
                    next,
                    &removed,
                    &inbox,
                    &date,
                    &done,
                )
            };
            if !matches {
                continue;
            }
            let key = group_key(t, view, now, !ids.is_empty());
            if key == "today" && view == "today" && !txt(t, "time").is_empty() {
                times.push(i)
            }
            groups.entry(key).or_default().push(i);
        }
        times.sort_by_cached_key(|&i| display_time(&tasks[i]));
        for (pos, &i) in times.iter().enumerate() {
            layout
                .ordered
                .push(Item::Appointment(i, pos == 0, pos + 1 == times.len()));
        }
        if let Some(p) = family.first() {
            layout
                .ordered
                .push(Item::Note(txt(p, "description").to_owned()));
        }
        let mut sections = Vec::new();
        if !family.is_empty() {
            for p in &family {
                let key = txt(p, "id");
                if key == view && family.len() > 1 && !groups.contains_key(key) {
                    continue;
                }
                let (title, icon) = if key == view {
                    (self.t(226), "")
                } else {
                    (txt(p, "name"), txt(p, "icon"))
                };
                sections.push((
                    key.to_owned(),
                    title.to_owned(),
                    icon.to_owned(),
                    Some(key.to_owned()),
                ));
            }
        } else if view == "today" {
            if groups.contains_key("late") {
                layout.can_reschedule = reschedule::can_move(&self.state, now);
                sections.push(("late".into(), self.t(15).to_owned(), String::new(), None))
            }
            sections.push(("today".into(), self.t(3).to_owned(), String::new(), None));
        } else {
            for k in groups.keys() {
                let name = match view {
                    "next" => self.planner_day(k, now, next),
                    "search" => format!("{} · {}", self.t(344), self.search),
                    _ => self.nav_parts(view).1,
                };
                sections.push((k.to_string(), name, String::new(), None));
            }
        }
        let mut visited = HashSet::new();
        for (key, title, icon, project) in sections {
            let mut members = groups.remove(key.as_str()).unwrap_or_default();
            let key = if key.is_empty() { view.to_owned() } else { key };
            let closed = self.collapsed_groups.contains(&key);
            layout.ordered.push(Item::Header {
                key,
                title,
                icon,
                project,
                count: members.len(),
            });
            if closed {
                continue;
            }
            match sort_mode {
                "priority" => members.sort_by_key(|&i| {
                    (
                        tasks[i]["priority"].as_i64().unwrap_or(4),
                        txt(&tasks[i], "day"),
                    )
                }),
                "title" => members.sort_by_cached_key(|&i| txt(&tasks[i], "title").to_lowercase()),
                "date" => members.sort_by_key(|&i| {
                    (
                        txt(&tasks[i], "day").is_empty(),
                        txt(&tasks[i], "day"),
                        tasks[i]["priority"].as_i64().unwrap_or(4),
                    )
                }),
                _ => members.sort_by_key(|&i| (txt(&tasks[i], "sortOrder"), txt(&tasks[i], "day"))),
            }
            let member_ids: HashSet<_> = members.iter().map(|&i| txt(&tasks[i], "id")).collect();
            let mut children: HashMap<&str, Vec<usize>> = HashMap::new();
            let mut stack = Vec::new();
            for i in members {
                let parent = txt(&tasks[i], "parent");
                if member_ids.contains(parent) {
                    children.entry(parent).or_default().push(i)
                } else {
                    stack.push((i, 0, false))
                }
            }
            stack.reverse();
            while let Some((i, depth, all)) = stack.pop() {
                if !visited.insert(i) {
                    continue;
                }
                let id = txt(&tasks[i], "id");
                layout.ordered.push(Item::Task(i, depth.min(4)));
                let mut kids = children.remove(id).unwrap_or_default();
                let expanded = if layout.is_date_view {
                    self.expanded_date_tasks.contains(id)
                } else {
                    !self.collapsed_tasks.contains(id)
                };
                let all = all || self.show_all_subtasks_tasks.contains(id);
                if layout.is_date_view
                    && let Some(subs) = self.navigation.children.get(id)
                {
                    let mut hidden = 0;
                    for &j in subs {
                        let sub = &tasks[j];
                        if member_ids.contains(txt(sub, "id"))
                            || removed.contains(txt(sub, "id"))
                            || sub["done"] == true
                            || inactive.contains(txt(sub, "project"))
                        {
                            continue;
                        }
                        if all || txt(sub, "day").is_empty() {
                            kids.push(j)
                        } else {
                            hidden += 1
                        }
                    }
                    if hidden > 0 {
                        layout.hidden_sub_counts.insert(i, hidden);
                    }
                }
                if !kids.is_empty() || layout.hidden_sub_counts.contains_key(&i) {
                    layout.branches.insert(i);
                    if expanded {
                        stack.extend(kids.into_iter().rev().map(|j| (j, depth + 1, all)))
                    }
                }
            }
        }
        layout.height = 95.
            + layout
                .ordered
                .iter()
                .map(|item| match item {
                    Item::Note(_) => 42.,
                    Item::Appointment(..) => 30.,
                    Item::Header { .. } => 43.,
                    Item::Task(..) => {
                        if self.local_cfg.compact {
                            26.
                        } else {
                            30.
                        }
                    }
                })
                .sum::<f32>();
        layout
    }

    pub(super) fn planner(
        &mut self,
        pal: Palette,
        now: &str,
        next: &str,
        sort_mode: &str,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let narrow = f32::from(viewport.width) <= 700.;
        let key = format!(
            "{:p}|{:?}",
            std::sync::Arc::as_ptr(&self.state),
            (
                &self.view,
                &self.search,
                now,
                sort_mode,
                self.local_cfg.show_completed,
                self.local_cfg.compact,
                self.local_cfg.language.as_str(),
                narrow
            )
        );
        let layout = if let Some((_, cached)) = self.layout.as_ref().filter(|(k, _)| *k == key) {
            cached.clone()
        } else {
            let new = std::rc::Rc::new(self.build_layout(now, next, sort_mode));
            self.task_list.reset(new.ordered.len());
            self.layout = Some((key, new.clone()));
            new
        };
        let mut list = column().flex_1().id("tasks").min_h_0().gap_0();
        if self.view == "trash" && self.search.is_empty() {
            let trashed_projs: Vec<&V> = rows(&self.state, "projects")
                .iter()
                .filter(|p| p["deleted"] == true)
                .collect();
            list = list.child(row().justify_end().child(self.btn(
                "purge_trash",
                self.t(141).to_owned(),
                false,
                pal,
                cx,
            )));
            if !trashed_projs.is_empty() {
                list = list.child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(pal.muted))
                        .child(self.t(143).to_owned()),
                );
                let mut deleted_projects = column()
                    .id("deleted-projects")
                    .max_h(px(156.))
                    .overflow_y_scroll()
                    .gap_1();
                for tp in trashed_projs {
                    let tpid = txt(tp, "id");
                    deleted_projects = deleted_projects.child(
                        row()
                            .p_2()
                            .rounded_xl()
                            .bg(rgb(pal.card_bg))
                            .border_1()
                            .border_color(rgb(pal.border))
                            .justify_between()
                            .child(div().text_sm().child(txt(tp, "name").to_owned()))
                            .child(self.btn(
                                &format!("restore_project:{tpid}"),
                                self.t(68).to_owned(),
                                false,
                                pal,
                                cx,
                            )),
                    );
                }
                list = list.child(deleted_projects);
            }
        }

        if layout.ordered.is_empty() {
            list = list.child(
                div()
                    .py_8()
                    .text_sm()
                    .text_color(rgb(pal.muted))
                    .child(self.t(16).to_owned()),
            );
        }

        let entity = cx.entity();
        let now = now.to_owned();
        let next = next.to_owned();
        let state = self.state.clone();
        let tasks = gpui::list(self.task_list.clone(), move |ix, _, app| {
            entity.update(app, |h, cx| {
                let mut v = column()
                    .gap_0()
                    .w_full()
                    .pl(px(if narrow { 32. } else { 39. }))
                    .pr(px(if narrow {
                        10.
                    } else if layout.height > f32::from(viewport.height) - 46. {
                        30.
                    } else {
                        20.
                    }));
                let tasks = rows(&state, "tasks");
                match &layout.ordered[ix] {
                    Item::Note(text) => {
                        v = v.child(
                            div()
                                .id("edit-note")
                                .h(px(42.))
                                .pt(px(3.))
                                .line_height(px(21.))
                                .cursor_pointer()
                                .text_color(rgb(pal.muted))
                                .truncate()
                                .child(if text.is_empty() {
                                    h.t(342).to_owned()
                                } else {
                                    text.to_owned()
                                })
                                .on_click(cx.listener(|h, _, w, cx| h.act("edit_project", w, cx))),
                        );
                    }
                    Item::Appointment(i, first, last) => {
                        let t = &tasks[*i];
                        let k = format!("edit:{}", txt(t, "id"));
                        v = v
                            .when(*first, |d| d.pt(px(10.)))
                            .when(*last, |d| d.pb(px(12.)))
                            .child(
                                row()
                                    .id(("appointment", *i))
                                    .w_full()
                                    .px(px(14.))
                                    .gap(px(8.))
                                    .cursor_pointer()
                                    .h(px(27.
                                        + if *first { 3. } else { 0. }
                                        + if *last { 3. } else { 0. }))
                                    .text_size(px(14.))
                                    .bg(rgba(if h.dark { 0xffffff10 } else { 0x0000000c }))
                                    .when(*first, |d| d.pt(px(3.)).rounded_t(px(5.)))
                                    .when(*last, |d| d.pb(px(3.)).rounded_b(px(5.)))
                                    .child(
                                        div()
                                            .text_color(rgb(pal.muted))
                                            .child(display_time(t).into_owned()),
                                    )
                                    .child(
                                        div()
                                            .border_l_2()
                                            .pl(px(8.))
                                            .border_color(rgb(if *first {
                                                0x20bd78
                                            } else {
                                                pal.accent
                                            }))
                                            .flex_1()
                                            .truncate()
                                            .child(txt(t, "title").to_owned()),
                                    )
                                    .on_click(cx.listener(move |h, _, w, cx| h.act(&k, w, cx))),
                            );
                    }
                    Item::Header {
                        key,
                        title,
                        icon,
                        count,
                        project,
                    } => {
                        if ix > 0
                            && matches!(
                                layout.ordered[ix - 1],
                                Item::Task(..) | Item::Header { .. }
                            )
                        {
                            v = v.pt(px(4.))
                        }
                        let action = format!("toggle_group:{key}");
                        let open = !h.collapsed_groups.contains(key);
                        let mut header = row()
                            .relative()
                            .w_full()
                            .h(px(38.))
                            .mb(px(5.))
                            .gap_0()
                            .border_b_1()
                            .border_color(rgb(pal.border))
                            .child(arrow(action.clone(), open, pal, cx))
                            .child(
                                row()
                                    .id(SharedString::from(action.clone()))
                                    .gap(px(6.))
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .cursor_pointer()
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .font_weight(FontWeight::BOLD)
                                            .child(title.to_owned()),
                                    )
                                    .when(!icon.is_empty(), |r| {
                                        r.child(emoji_span(icon.to_owned(), 16.))
                                    })
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .text_color(rgb(pal.muted))
                                            .child(count.to_string()),
                                    )
                                    .on_click(
                                        cx.listener(move |h, _, w, cx| h.act(&action, w, cx)),
                                    ),
                            );
                        if let Some(pid) = project {
                            header = header
                                .child(h.icon_btn(
                                    &format!("add_to:{pid}"),
                                    "icons/plus.svg",
                                    18.,
                                    pal.ink,
                                    pal,
                                    cx,
                                ))
                                .child(h.icon_btn(
                                    &format!("section_menu:{pid}"),
                                    "icons/more.svg",
                                    18.,
                                    pal.ink,
                                    pal,
                                    cx,
                                ));
                        } else if key == "late" && layout.can_reschedule {
                            header = header.child(
                                row()
                                    .id("reschedule-today")
                                    .px(px(8.))
                                    .h(px(32.))
                                    .rounded(px(7.))
                                    .cursor_pointer()
                                    .hover(move |d| d.bg(rgb(pal.card_hover)))
                                    .child(icons::icon("icons/calendar.svg", 16., pal.ink))
                                    .child(h.t(341).to_owned())
                                    .on_click(
                                        cx.listener(|h, _, w, cx| h.act("reschedule_today", w, cx)),
                                    ),
                            );
                        }
                        v = v.child(header);
                    }
                    Item::Task(index, depth) => {
                        let t = &tasks[*index];
                        let id = txt(t, "id");
                        let done = t["done"] == true;
                        let by = txt(t, "byName");
                        let strike = layout
                            .member_colors
                            .get(&(txt(t, "project").to_owned(), by.to_owned()))
                            .copied()
                            .unwrap_or(pal.accent);
                        let prio = theme::priority_color(&pal, t["priority"].as_i64().unwrap_or(4));
                        let trash = h.view == "trash" && h.search.is_empty();
                        let check_key = format!("{}:{id}", if trash { "trash" } else { "check" });
                        let checkbox = div()
                            .id(SharedString::from(check_key.clone()))
                            .size(px(18.))
                            .flex_shrink_0()
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .when(!trash, |d| {
                                d.border_2()
                                    .border_color(rgb(if done { strike } else { pal.p4 }))
                                    .group_hover("task-row", move |s| {
                                        s.border_color(rgb(if done { strike } else { prio }))
                                    })
                                    .hover(move |s| s.border_color(rgb(pal.accent)))
                            })
                            .when(done && !trash, |d| {
                                d.bg(rgb(strike)).child(icons::icon(
                                    "icons/check.svg",
                                    14.,
                                    0xffffff,
                                ))
                            })
                            .when(trash, |d| {
                                d.child(icons::icon("icons/rotate-ccw.svg", 16., pal.ink))
                            })
                            .on_click(cx.listener(move |h, _, w, cx| h.act(&check_key, w, cx)));
                        let due = display_day(t);
                        let badge = (!due.is_empty()).then(|| {
                            let date = h.planner_day(&due, &now, &next);
                            let time = display_time(t);
                            let label = format!(
                                "{date}{}{}{}",
                                count(t, &now),
                                if time.is_empty() { "" } else { " " },
                                time
                            );
                            let (bg, fg) = if due.as_ref() < now.as_str() && !done {
                                (if h.dark { 0x241217 } else { 0xf9e4e4 }, pal.danger)
                            } else if due.as_ref() == now {
                                if h.dark {
                                    (0x183729, 0x36d884)
                                } else {
                                    (0xd8f0e2, 0x168551)
                                }
                            } else {
                                (if h.dark { 0x202020 } else { 0xeeeeee }, pal.ink)
                            };
                            div()
                                .h(px(25.))
                                .px(px(6.))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .rounded(px(5.))
                                .text_size(px(13.))
                                .text_color(rgb(fg))
                                .bg(rgb(bg))
                                .child(label)
                        });
                        let edit = format!("edit:{id}");
                        let expanded = if layout.is_date_view {
                            h.expanded_date_tasks.contains(id)
                        } else {
                            !h.collapsed_tasks.contains(id)
                        };
                        let mut card = row()
                            .relative()
                            .group("task-row")
                            .id(("task", *index))
                            .h(px(if narrow {
                                38.
                            } else if h.local_cfg.compact {
                                26.
                            } else {
                                30.
                            }))
                            .ml(px(*depth as f32 * if narrow { 16. } else { 28. }))
                            .pr(px(6.))
                            .gap(px(6.))
                            .rounded(px(6.))
                            .hover(move |d| d.bg(rgb(pal.card_hover)))
                            .when(layout.branches.contains(index), |c| {
                                c.child(arrow(
                                    format!("toggle_task_collapse:{id}"),
                                    expanded,
                                    pal,
                                    cx,
                                ))
                            })
                            .child(checkbox)
                            .when_some(badge, |d, b| d.child(b))
                            .when_some(theme::parse_hex_color(txt(t, "color")), |c, col| {
                                c.child(div().size(px(8.)).rounded_full().bg(rgb(col)))
                            })
                            .child(
                                div()
                                    .id(SharedString::from(edit.clone()))
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .child(
                                        div()
                                            .w_full()
                                            .truncate()
                                            .text_size(px(17.))
                                            .when(done, |x| {
                                                x.line_through().text_color(rgb(pal.muted))
                                            })
                                            .child(txt(t, "title").to_owned()),
                                    )
                                    .on_click(cx.listener(move |h, _, w, cx| h.act(&edit, w, cx))),
                            )
                            .when(done && !by.is_empty(), |d| {
                                d.child(
                                    div()
                                        .px_1p5()
                                        .rounded_full()
                                        .text_size(px(12.))
                                        .bg(rgb(strike))
                                        .text_color(rgb(0xffffff))
                                        .child(initials(by)),
                                )
                            })
                            .when(t["daily"] == true, |d| {
                                d.child(icons::icon("icons/repeat-2.svg", 16., pal.ink))
                            })
                            .when(!narrow, |d| {
                                d.when_some(
                                    layout.project_names.get(txt(t, "project")),
                                    |d, name| {
                                        d.child(
                                            div()
                                                .max_w(relative(0.26))
                                                .truncate()
                                                .text_size(px(13.))
                                                .text_color(rgb(pal.muted))
                                                .child(name.clone()),
                                        )
                                    },
                                )
                            });
                        if layout.is_date_view && expanded {
                            let hidden = layout
                                .hidden_sub_counts
                                .get(index)
                                .copied()
                                .unwrap_or_default();
                            let show_all = h.show_all_subtasks_tasks.contains(id);
                            if hidden > 0 || show_all {
                                let key = format!("toggle_task_show_all_subs:{id}");
                                card = card.child(
                                    div()
                                        .id(SharedString::from(key.clone()))
                                        .cursor_pointer()
                                        .text_size(px(13.))
                                        .text_color(rgb(pal.accent))
                                        .child(if show_all {
                                            h.t(206).to_owned()
                                        } else {
                                            format!("{} (+{hidden})", h.t(205))
                                        })
                                        .on_click(
                                            cx.listener(move |h, _, w, cx| h.act(&key, w, cx)),
                                        ),
                                );
                            }
                        }
                        if trash {
                            card = card.child(h.icon_btn(
                                &format!("purge_task:{id}"),
                                "icons/trash-2.svg",
                                16.,
                                pal.danger,
                                pal,
                                cx,
                            ));
                        }
                        if layout.is_manual {
                            let mut controls = row()
                                .absolute()
                                .right_0()
                                .gap_0()
                                .rounded_md()
                                .bg(rgb(pal.card_hover))
                                .invisible()
                                .group_hover("task-row", |d| d.visible());
                            for (action, symbol) in [("move_task_up", "↑"), ("move_task_down", "↓")]
                            {
                                let key = format!("{action}:{id}");
                                controls = controls.child(
                                    div()
                                        .id(SharedString::from(key.clone()))
                                        .px(px(7.))
                                        .cursor_pointer()
                                        .child(symbol)
                                        .on_click(
                                            cx.listener(move |h, _, w, cx| h.act(&key, w, cx)),
                                        ),
                                );
                            }
                            let drop_id = id.to_owned();
                            card = card
                                .child(controls)
                                .on_drag(
                                    DraggedTask {
                                        id: id.to_owned(),
                                        title: txt(t, "title").to_owned(),
                                    },
                                    move |dragged, _, _, cx| {
                                        cx.new(|_| DragGhost {
                                            title: dragged.title.clone(),
                                            bg: pal.card_bg,
                                            fg: pal.ink,
                                            border: pal.accent,
                                        })
                                    },
                                )
                                .drag_over::<DraggedTask>(move |style, _, _, _| {
                                    style.border_t_2().border_color(rgb(pal.accent))
                                })
                                .on_drop(cx.listener(move |h, dragged: &DraggedTask, _, cx| {
                                    h.reorder_task_to(&dragged.id, &drop_id, cx)
                                }));
                        }
                        v = v.child(card);
                    }
                }
                v.when(ix + 1 == layout.ordered.len(), |d| d.pb(px(95.)))
                    .into_any_element()
            })
        })
        .flex_1()
        .w_full()
        .min_h_0();
        list.relative()
            .child(tasks)
            .vertical_scrollbar(&self.task_list)
    }
}

fn arrow(key: String, expanded: bool, pal: Palette, cx: &Context<Hina>) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("arrow:{key}")))
        .absolute()
        .left(px(-29.))
        .w(px(24.))
        .h(px(25.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .rounded(px(7.))
        .hover(move |d| d.bg(rgb(pal.card_hover)))
        .child(icons::icon(
            if expanded {
                "icons/chevron-down.svg"
            } else {
                "icons/chevron-right.svg"
            },
            16.,
            pal.muted,
        ))
        .on_click(cx.listener(move |h, _, w, cx| h.act(&key, w, cx)))
}

#[cfg(test)]
mod tests {
    use super::{family, group_key, json, txt};
    #[test]
    fn only_active_descendants_form_sections_in_display_order() {
        let state = json!({"projects":[{"id":"a"},{"id":"z","parent":"a","sortOrder":"2"},{"id":"b","parent":"a","sortOrder":"1"},{"id":"c","parent":"b"},{"id":"d","parent":"a","archived":true},{"id":"e","parent":"d"},{"id":"x"},{"id":"f","parent":"a","deleted":true}]});
        let ids = |view| {
            family(&state, view)
                .into_iter()
                .map(|p| txt(p, "id"))
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("a"), ["a", "b", "c", "z"]);
        assert_eq!(ids("b"), ["b", "c"]);
        assert!(ids("today").is_empty());
    }
    #[test]
    fn calendar_sections_use_the_displayed_day() {
        let task = json!({"project":"a","day":"2027-01-03","time":"00:00"});
        assert_eq!(group_key(&task, "today", "2027-01-03", false), "today");
        assert_eq!(group_key(&task, "today", "2027-01-04", false), "late");
        assert_eq!(group_key(&task, "next", "2027-01-01", false), "2027-01-03");
        assert_eq!(group_key(&task, "a", "2027-01-01", true), "a");
    }
}
