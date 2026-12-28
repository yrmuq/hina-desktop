use super::*;
use chrono::Datelike;
use gpui_component::{
    Icon,
    button::{Button, ButtonVariants},
    menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement,
    tooltip::Tooltip,
};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};

enum Item {
    Note(String),
    Title,
    Empty,
    TrashProjects,
    TrashProject(usize),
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
    today_start: Option<usize>,
    view: String,
    search: String,
    task_rows: HashMap<usize, usize>,
    editor_row: Cell<Option<usize>>,
    reveal_editor: Cell<bool>,
}

impl TaskLayout {
    pub(super) fn contains_task(&self, task_index: usize) -> bool {
        self.task_rows.contains_key(&task_index)
    }

    fn project_caption(
        &self,
        task: &V,
        tasks: &[V],
        positions: &HashMap<String, usize>,
    ) -> Option<String> {
        let name = self.project_names.get(txt(task, "project"))?;
        let Some(parent) = positions
            .get(txt(task, "parent"))
            .and_then(|i| tasks.get(*i))
            .filter(|p| p["project"] == task["project"] && p["deleted"] != true)
        else {
            return Some(name.clone());
        };
        let separator = if txt(parent, "parent").is_empty() {
            " / "
        } else {
            " /…/ "
        };
        Some(format!("{name}{separator}{}", txt(parent, "title")))
    }
}

// Planlet uses Adw.Clamp with the 600 px tightening threshold and a maximum
// content width of 864 px. The cubic easing starts with unit slope.
fn clamp_inset(width: f32) -> f32 {
    let t = ((width - 600.) / (3. * 264.)).clamp(0., 1.);
    let content = 600. + 264. * (1. - (1. - t).powi(3));
    ((width - content) * 0.5).max(0.).round()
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
            let mut chars = wd.chars();
            let upper = chars
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_default();
            format!(
                "{upper}{} {} {}",
                chars.as_str(),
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

    pub(super) fn task_expanded(&self, id: &str) -> bool {
        if self.search.is_empty() && matches!(self.view.as_str(), "today" | "next" | "tomorrow") {
            self.expanded_date_tasks.contains(id)
        } else {
            !self.collapsed_tasks.contains(id)
        }
    }

    fn planner_title(&self, pal: Palette, narrow: bool) -> Div {
        let searching = !self.search.is_empty();
        let view = self.view.as_str();
        let (icon, title) = if searching {
            (None, format!("{} · {}", self.t(344), self.search))
        } else {
            self.nav_parts(view)
        };
        let icon = if searching {
            div().child(icons::icon("icons/search.svg", 20., pal.muted))
        } else if NAV.iter().any(|entry| entry.0 == view) || matches!(view, "all" | "tags") {
            sidebar::filter_icon(view, self.dark)
        } else if view.starts_with("tag:") {
            sidebar::filter_icon("tags", self.dark)
        } else if let Some(icon) = icon {
            emoji_span(icon, 22.)
        } else {
            div().child(icons::icon("icons/folder.svg", 20., pal.muted))
        };
        row()
            .ml(px(-3.))
            .w_full()
            .h(px(42.))
            .gap(px(6.))
            .child(icon.flex_shrink_0())
            .child(
                div()
                    .min_w_0()
                    .text_size(px(23.))
                    .line_height(px(29.))
                    .font_weight(FontWeight::BOLD)
                    .truncate()
                    .child(title),
            )
            .when(!searching && view == "today" && !narrow, |r| {
                r.child(div().text_size(px(14.)).child(self.today_label()))
            })
    }

    fn planner_placeholder(&self, pal: Palette, cx: &Context<Self>) -> Div {
        let can_add = !self.view_options.active()
            && self.search.is_empty()
            && !matches!(self.view.as_str(), "trash" | "completed")
            && !bound(&self.state, "inbox").is_empty();
        column()
            .w_full()
            .items_center()
            .pt(px(82.))
            .gap(px(9.))
            .child(icons::icon("icons/check-round.svg", 72., pal.muted))
            .child(
                div()
                    .text_center()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(20.))
                    .child(
                        self.t(if can_add {
                            372
                        } else if self.view_options.active() {
                            443
                        } else {
                            16
                        })
                        .to_owned(),
                    ),
            )
            .when(can_add, |d| {
                d.child(
                    div()
                        .id("empty-create")
                        .cursor_pointer()
                        .text_center()
                        .text_color(rgb(pal.muted))
                        .child(self.t(373).to_owned())
                        .on_click(cx.listener(|h, _, w, cx| h.act("new_task", w, cx))),
                )
            })
    }

    fn task_context_menu(
        &self,
        id: &str,
        task: &V,
        mut menu: PopupMenu,
        owner: &WeakEntity<Self>,
    ) -> PopupMenu {
        let done = task["done"] == true;
        let item = |label, icon: &'static str, action: &'static str| {
            let owner = owner.clone();
            let id = id.to_owned();
            PopupMenuItem::new(self.t(label).to_owned())
                .icon(Icon::default().path(icon))
                .on_click(move |_, w, cx| {
                    let _ = owner.update(cx, |h, cx| h.task_menu_action(&id, action, w, cx));
                })
        };
        if task["deleted"] == true {
            return menu.item(item(68, "icons/rotate-ccw.svg", "trash"));
        }
        menu = menu
            .item(
                item(
                    if done { 377 } else { 376 },
                    "icons/check-round.svg",
                    "check",
                )
                .disabled(done && task["daily"] == true),
            )
            .item(item(54, "icons/edit.svg", "edit"));
        if !done {
            menu = menu
                .separator()
                .item(item(3, "icons/star-outline.svg", "quick_day:today"))
                .item(item(4, "icons/month.svg", "quick_day:tomorrow"))
                .item(item(378, "icons/calendar.svg", "detail_section:date"));
            if !txt(task, "day").is_empty() && task["daily"] != true && txt(task, "time").is_empty()
            {
                menu = menu.item(item(220, "icons/x.svg", "quick_day:clear"));
            }
            menu = menu
                .separator()
                .item(item(379, "icons/arrow-right.svg", "detail_section:project"))
                .item(item(214, "icons/tag-outline.svg", "detail_section:tags"))
                .item(item(408, "icons/plus-large.svg", "toggle_detail_subtasks"));
        }
        menu.separator()
            .item(item(69, "icons/trash.svg", "trash").danger())
    }

    fn task_menu_action(&mut self, id: &str, action: &str, w: &mut Window, cx: &mut Context<Self>) {
        if action == "trash" || action == "check" {
            if self.selected_task_id.as_deref() == Some(id) && !self.leave_detail(cx) {
                return;
            }
            self.act(&format!("{action}:{id}"), w, cx);
            return;
        }
        if self.selected_task_id.as_deref() != Some(id) {
            self.act(&format!("edit:{id}"), w, cx);
        }
        if self.selected_task_id.as_deref() != Some(id) || action == "edit" {
            return;
        }
        if let Some(section) = action.strip_prefix("detail_section:")
            && self.detail_section == section
        {
            return;
        }
        if action == "toggle_detail_subtasks" && self.detail_subtasks_open {
            return;
        }
        self.act(action, w, cx);
        if action.starts_with("quick_day:") {
            self.act("save", w, cx);
        }
    }

    fn schedule_button(
        &self,
        pal: Palette,
        narrow: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let trigger = Button::new("schedule-overdue").ghost().child(
            row()
                .gap(px(3.))
                .text_size(px(17.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(pal.ink))
                .child(icons::icon("icons/month.svg", 16., pal.ink))
                .when(!narrow, |r| r.child(self.t(371).to_owned())),
        );
        reschedule::date_picker(
            self,
            pal,
            cx,
            "schedule-calendar",
            trigger,
            None,
            |h, date, _, cx| {
                h.reschedule_to(date, cx);
            },
        )
    }

    pub(super) fn schedule_badge(
        &self,
        t: &V,
        now: &str,
        next: &str,
        pal: Palette,
        index: usize,
    ) -> Option<Stateful<Div>> {
        let due = display_day(t);
        if due.is_empty() {
            return None;
        }
        let date = self.planner_day(&due, now, next);
        let time = display_time(t);
        let label = if time.is_empty() {
            date
        } else {
            format!("{date} {time}")
        };
        let (bg, fg) = if t["done"] == true {
            (0xff780026, if self.dark { 0xff9638 } else { 0xb65a04 })
        } else if due.as_ref() < now {
            (0xfa195520, if self.dark { 0xfa1955 } else { 0xc40f43 })
        } else if due.as_ref() == now {
            (0x16af5426, if self.dark { 0x16af54 } else { 0x117d3e })
        } else if self.dark {
            (0xffffff14, pal.ink)
        } else {
            (0xf0f1f3ff, 0x2d2e32)
        };
        let repeating = t["daily"] == true;
        let mut badge = row()
            .id(("task-date", index))
            .h(px(25.))
            .px(px(6.))
            .gap(px(6.))
            .flex_shrink_0()
            .rounded(px(6.))
            .text_size(px(14.))
            .text_color(rgb(fg))
            .bg(rgba(bg))
            .child(label);
        if repeating {
            // Computing missed occurrences can be expensive for long histories.
            // Keep the count in the date tooltip and calculate it only on demand.
            let snapshot = self.state.clone();
            let today = now.to_owned();
            let repeat = self.t(6).to_owned();
            badge = badge
                .child(icons::icon("icons/repeat.svg", 12., fg))
                .tooltip(move |w, cx| {
                    Tooltip::new(format!(
                        "{repeat}{}",
                        rows(&snapshot, "tasks")
                            .get(index)
                            .map(|t| count(t, &today))
                            .unwrap_or_default()
                    ))
                    .build(w, cx)
                });
        }
        Some(badge)
    }

    fn build_layout(&self, now: &str, next: &str, sort_mode: &str) -> TaskLayout {
        let mut layout = TaskLayout {
            view: self.view.clone(),
            search: self.search.clone(),
            ..TaskLayout::default()
        };
        layout.ordered.push(Item::Title);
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
            if family.is_empty() && id != view {
                let name = if id == inbox {
                    self.t(2)
                } else if id == date {
                    self.t(9)
                } else {
                    txt(p, "name")
                };
                layout.project_names.insert(id.to_owned(), name.to_owned());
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
            let completed_today = view == "today"
                && self.view_options.show_completed
                && t["done"] == true
                && t["daily"] != true
                && t["deleted"] != true
                && !removed.contains(txt(t, "id"))
                && display_day(t).as_ref() == now;
            if (!matches && !completed_today) || !self.view_options.matches(t) {
                continue;
            }
            let key = if completed_today {
                "completed".into()
            } else {
                group_key(t, view, now, !ids.is_empty())
            };
            groups.entry(key).or_default().push(i);
        }
        let has_overdue = view == "today" && groups.contains_key("late");
        if view == "trash" {
            for (index, project) in rows(&self.state, "projects").iter().enumerate() {
                if project["deleted"] == true {
                    if layout.ordered.len() == 1 {
                        layout.ordered.push(Item::TrashProjects);
                    }
                    layout.ordered.push(Item::TrashProject(index));
                }
            }
        }
        if groups.is_empty() && family.is_empty() {
            if layout.ordered.len() == 1 {
                layout.ordered.push(Item::Empty);
            }
            return layout;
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
            if has_overdue {
                layout.can_reschedule = reschedule::can_move(&self.state, now, &self.view_options);
                sections.push(("late".into(), self.t(370).to_owned(), String::new(), None))
            }
            if groups.contains_key("today") {
                sections.push(("today".into(), self.t(3).to_owned(), String::new(), None));
            }
            if groups.contains_key("completed") {
                sections.push((
                    "completed".into(),
                    self.t(7).to_owned(),
                    String::new(),
                    None,
                ));
            }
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
        for (key, title, icon, project) in sections {
            let mut members = groups.remove(key.as_str()).unwrap_or_default();
            let key = if key.is_empty() { view.to_owned() } else { key };
            if view == "today" && key == "today" {
                layout.today_start = Some(layout.ordered.len());
            }
            if has_overdue
                || view == "next"
                || project.is_some()
                || key == "completed" && view == "today"
            {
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
                if layout.task_rows.contains_key(&i) {
                    continue;
                }
                let id = txt(&tasks[i], "id");
                layout.task_rows.insert(i, layout.ordered.len());
                layout.ordered.push(Item::Task(i, depth.min(4)));
                let mut kids = children.remove(id).unwrap_or_default();
                let expanded = self.task_expanded(id);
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
                            || !self.view_options.matches(sub)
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
        layout
    }

    pub(super) fn planner(
        &mut self,
        pal: Palette,
        now: &str,
        next: &str,
        sort_mode: &str,
        center_width: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let narrow = center_width < 480.;
        let inset = clamp_inset(center_width);
        let left = inset + if narrow { 29. } else { 33. };
        let right = inset + if narrow { 12. } else { 24. };
        let item_height = if self.local_cfg.compact { 26. } else { 31. };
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
            // Keep the reader's place when a task changes or a branch opens.
            // Navigation and a new search always start at the title.
            let same_view = self
                .layout
                .as_ref()
                .is_none_or(|(_, old)| old.view == self.view && old.search == self.search);
            let top = self.task_list.logical_scroll_top();
            self.task_list
                .reset_with_uniform_height(new.ordered.len(), px(item_height));
            if same_view && top.item_ix < new.ordered.len() {
                self.task_list.scroll_to(top);
            }
            self.layout = Some((key, new.clone()));
            new
        };
        let active_row = self
            .selected_task_id
            .as_ref()
            .filter(|_| self.inline_active())
            .and_then(|id| self.navigation.positions.get(id))
            .and_then(|idx| layout.task_rows.get(idx))
            .copied();
        let previous = layout.editor_row.replace(active_row);
        if previous != active_row {
            for ix in [previous, active_row].into_iter().flatten() {
                self.task_list.remeasure_items(ix..ix + 1);
            }
            if let Some(ix) = active_row {
                self.task_list.scroll_to_reveal_item(ix);
                layout.reveal_editor.set(true);
            }
        }
        let list = column().flex_1().id("tasks").min_h_0().gap_0();
        let entity = cx.entity();
        let now = now.to_owned();
        let next = next.to_owned();
        let state = self.state.clone();
        let tasks = gpui::list(self.task_list.clone(), move |ix, window, app| {
            entity.update(app, |h, cx| {
                let mut v = column().gap_0().w_full().pl(px(left)).pr(px(right));
                let tasks = rows(&state, "tasks");
                match &layout.ordered[ix] {
                    Item::Title => {
                        let mut title = h.planner_title(pal, narrow);
                        if h.view == "trash"
                            && h.search.is_empty()
                            && !matches!(layout.ordered.get(1), Some(Item::Empty))
                        {
                            title = title.child(div().flex_1()).child(h.btn(
                                "purge_trash",
                                h.t(141).to_owned(),
                                false,
                                pal,
                                cx,
                            ));
                        }
                        if h.view_options.active() {
                            v = v.child(title).child(row().child(h.clear_filters(pal, cx)));
                        } else {
                            v = v.child(title);
                        }
                        if matches!(layout.ordered.get(ix + 1), Some(Item::Task(..))) {
                            v = v.pb(px(12.));
                        }
                    }
                    Item::Empty => v = v.child(h.planner_placeholder(pal, cx)),
                    Item::TrashProjects => {
                        v = v.child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .py(px(8.))
                                .border_b_1()
                                .border_color(rgb(pal.border))
                                .child(h.t(143).to_owned()),
                        );
                    }
                    Item::TrashProject(index) => {
                        let project = &rows(&state, "projects")[*index];
                        let restore = format!("restore_project:{}", txt(project, "id"));
                        v = v.child(
                            row()
                                .h(px(46.))
                                .child(icons::icon("icons/folder.svg", 16., pal.muted))
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .truncate()
                                        .child(txt(project, "name").to_owned()),
                                )
                                .child(h.btn(&restore, h.t(68).to_owned(), false, pal, cx)),
                        );
                    }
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
                    Item::Header {
                        key,
                        title,
                        icon,
                        count,
                        project,
                    } => {
                        let compact_heading =
                            matches!(key.as_str(), "late" | "today" | "completed");
                        let subsequent =
                            matches!(layout.ordered[ix - 1], Item::Task(..) | Item::Header { .. });
                        v = v.pt(px(if subsequent { 14. } else { 6. })).pb(px(6.));
                        let action = format!("toggle_group:{key}");
                        let open = !h.collapsed_groups.contains(key);
                        let mut header = row()
                            .relative()
                            .w_full()
                            .h(px(34.))
                            .text_size(px(17.))
                            .gap_0()
                            .border_b_1()
                            .border_color(rgb(pal.border))
                            .when(!compact_heading || !open, |r| {
                                r.child(arrow(action.clone(), open, pal, cx))
                            })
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
                                    .when(!compact_heading || !open, |r| {
                                        r.child(
                                            div()
                                                .text_size(px(14.))
                                                .text_color(rgb(pal.muted))
                                                .child(count.to_string()),
                                        )
                                    })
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
                            header = header.child(h.schedule_button(pal, narrow, cx));
                        }
                        v = v.child(header);
                    }
                    Item::Task(index, depth) => {
                        let t = &tasks[*index];
                        let id = txt(t, "id");
                        let align = if layout.today_start.is_some_and(|start| ix >= start) {
                            3.
                        } else {
                            0.
                        };
                        let indent = align + *depth as f32 * if narrow { 16. } else { 30. };
                        if active_row == Some(ix) {
                            if layout.reveal_editor.replace(false) {
                                cx.on_next_frame(window, move |h, _, cx| {
                                    if h.layout
                                        .as_ref()
                                        .is_some_and(|(_, l)| l.editor_row.get() == Some(ix))
                                    {
                                        // Keep editor actions above the floating add button.
                                        let viewport = h.task_list.viewport_bounds();
                                        if let Some(bounds) = h.task_list.bounds_for_item(ix) {
                                            let reserve = if ix + 1 == h.task_list.item_count() {
                                                px(0.)
                                            } else {
                                                px(74.)
                                            };
                                            let shift = (bounds.bottom() + reserve
                                                - viewport.bottom())
                                            .min(bounds.top() - viewport.top())
                                            .max(px(0.));
                                            h.task_list.scroll_by(shift);
                                        }
                                        cx.notify();
                                    }
                                });
                            }
                            return v
                                .child(h.inline_editor(pal, cx).ml(px(indent - 6.)))
                                .when(ix + 1 == layout.ordered.len(), |d| d.pb(px(74.)))
                                .into_any_element();
                        }
                        let done = t["done"] == true;
                        let by = txt(t, "byName");
                        let strike = if done && !by.is_empty() {
                            layout
                                .member_colors
                                .get(&(txt(t, "project").to_owned(), by.to_owned()))
                                .copied()
                                .unwrap_or(pal.accent)
                        } else {
                            pal.accent
                        };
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
                                    .border_color(rgb(if done { strike } else { prio }))
                                    .when(!done && prio != pal.p4, |d| {
                                        d.bg(rgba((prio << 8) | 0x1a))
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
                        let badge = h.schedule_badge(t, &now, &next, pal, *index);
                        let expanded = h.task_expanded(id);
                        let edit = format!("edit:{id}");
                        let reminder_count = rows(t, "reminders").len();
                        let tags = if !narrow { task_tags(t) } else { Vec::new() };
                        let mut card = row()
                            .relative()
                            .group("task-row")
                            .id(("task", *index))
                            .h(px(item_height))
                            .ml(px(indent))
                            .pr(px(3.))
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
                            .child(
                                row()
                                    .id(SharedString::from(edit.clone()))
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .gap(px(6.))
                                    .cursor_pointer()
                                    .overflow_hidden()
                                    .when_some(badge, |d, b| d.child(b))
                                    .when_some(theme::parse_hex_color(txt(t, "color")), |c, col| {
                                        c.child(div().size(px(8.)).rounded_full().bg(rgb(col)))
                                    })
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(17.))
                                            .line_height(px(22.))
                                            .when(done, |x| {
                                                x.line_through().text_color(rgb(pal.muted))
                                            })
                                            .child(txt(t, "title").to_owned()),
                                    )
                                    .when(!txt(t, "description").is_empty(), |r| {
                                        r.child(
                                            icons::icon("icons/paper.svg", 12., pal.muted)
                                                .flex_shrink_0(),
                                        )
                                    })
                                    .when(reminder_count != 0 && !narrow, |r| {
                                        r.child(
                                            row()
                                                .gap(px(3.))
                                                .text_size(px(14.))
                                                .text_color(rgb(pal.muted))
                                                .child(icons::icon(
                                                    "icons/clock.svg",
                                                    12.,
                                                    pal.muted,
                                                ))
                                                .child(reminder_count.to_string()),
                                        )
                                    })
                                    .when(t["daily"] == true && txt(t, "day").is_empty(), |d| {
                                        d.child(icons::icon("icons/repeat.svg", 12., pal.muted))
                                    })
                                    .children(tags.iter().take(2).map(|name| {
                                        div()
                                            .max_w(px(76.))
                                            .truncate()
                                            .rounded(px(5.))
                                            .px(px(5.))
                                            .text_size(px(12.))
                                            .bg(rgb(pal.card_bg))
                                            .text_color(rgb(pal.muted))
                                            .child(name.clone())
                                    }))
                                    .when(tags.len() > 2, |d| {
                                        d.child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(rgb(pal.muted))
                                                .child(format!("+{}", tags.len() - 2)),
                                        )
                                    })
                                    .child(div().flex_1())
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
                                    .when(!narrow, |d| {
                                        d.when_some(
                                            layout.project_caption(
                                                t,
                                                tasks,
                                                &h.navigation.positions,
                                            ),
                                            |d, name| {
                                                d.child(
                                                    div()
                                                        .id(("caption", *index))
                                                        .max_w(px(128.))
                                                        .when(layout.is_manual, |d| {
                                                            d.group_hover("task-row", |s| {
                                                                s.opacity(0.)
                                                            })
                                                        })
                                                        .flex_shrink_0()
                                                        .truncate()
                                                        .text_size(px(14.))
                                                        .text_color(rgb(pal.muted))
                                                        .child(name.clone())
                                                        .tooltip(move |w, cx| {
                                                            Tooltip::new(name.clone()).build(w, cx)
                                                        }),
                                                )
                                            },
                                        )
                                    })
                                    .on_click(cx.listener(move |h, _, w, cx| h.act(&edit, w, cx))),
                            );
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
                                        .text_size(px(14.))
                                        .text_color(rgb(pal.accent))
                                        .when(layout.is_manual, |d| d.mr(px(50.)))
                                        .flex_shrink_0()
                                        .child(match (show_all, narrow) {
                                            (true, true) => h.t(292).to_owned(),
                                            (true, false) => h.t(206).to_owned(),
                                            (false, true) => format!("+{hidden}"),
                                            (false, false) => format!("{} (+{hidden})", h.t(205)),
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
                        let owner = cx.weak_entity();
                        let target = id.to_owned();
                        v = v.child(card.context_menu(move |menu, _, cx| {
                            let Some(view) = owner.upgrade() else {
                                return menu;
                            };
                            let h = view.read(cx);
                            let Some(task) = h
                                .navigation
                                .positions
                                .get(&target)
                                .and_then(|i| rows(&h.state, "tasks").get(*i))
                            else {
                                return menu;
                            };
                            h.task_context_menu(&target, task, menu, &owner)
                        }));
                    }
                }
                v.when(ix + 1 == layout.ordered.len(), |d| d.pb(px(64.)))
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
        .left(px(-27.))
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
                "icons/arrow-down.svg"
            } else {
                "icons/arrow-right.svg"
            },
            9.,
            pal.muted,
        ))
        .on_click(cx.listener(move |h, _, w, cx| h.act(&key, w, cx)))
}

#[cfg(test)]
mod tests {
    use super::{TaskLayout, clamp_inset, family, group_key, json, txt};
    #[test]
    fn list_clamp_preserves_mobile_width_and_limits_wide_lines() {
        assert_eq!(clamp_inset(460.), 0.);
        assert_eq!(clamp_inset(600.), 0.);
        assert_eq!(clamp_inset(780.), 19.);
        assert_eq!(1600. - 2. * clamp_inset(1600.), 864.);
    }

    #[test]
    fn child_caption_names_only_its_immediate_parent() {
        let mut layout = TaskLayout::default();
        layout.project_names.insert("work".into(), "Project".into());
        let tasks = [
            json!({"id":"1","title":"Parent","project":"work"}),
            json!({"id":"2","title":"Child","parent":"1","project":"work"}),
            json!({"id":"3","parent":"2","project":"work"}),
        ];
        let positions = std::collections::HashMap::from([("1".into(), 0), ("2".into(), 1)]);
        let caption = |i: usize| {
            layout
                .project_caption(&tasks[i], &tasks, &positions)
                .unwrap()
        };
        assert_eq!(caption(0), "Project");
        assert_eq!(caption(1), "Project / Parent");
        assert_eq!(caption(2), "Project /…/ Child");
    }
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
