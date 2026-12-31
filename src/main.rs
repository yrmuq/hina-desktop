mod caldav;
mod navigation;
use navigation::Navigation;
const DATA_DIR: &str = if cfg!(feature = "stable") {
    "hina"
} else {
    "hina-dev"
};
const APP_NAME: &str = if cfg!(feature = "stable") {
    "Hina"
} else {
    "Hina dev"
};
const APP_ID: &str = if cfg!(feature = "stable") {
    "io.github.yrmuq.hina"
} else {
    "io.github.yrmuq.hina.dev"
};
mod desktop_env;
mod emoji;
mod fonts;
mod i18n;
mod icons;
mod ics;
mod links;
mod markdown;
mod notifications;
mod photos;
mod project_dialog;
mod quick_find;
mod repeats;
mod reschedule;
mod store;
mod theme;
mod vault;
mod view_options;
mod window;
use window::{NARROW, content_width, home_view, pinned_width};

use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_component::{
    Root, Theme, ThemeMode,
    input::{Input, InputEvent, InputState, TextareaState},
};
use i18n::{Catalog, LangPref};
use links::PathMapping;
use serde_json::{Value as V, json};
use std::collections::HashSet;
use std::time::Duration;
use store::*;
use theme::{Palette, ThemePref};

#[derive(Clone)]
struct DraggedTask {
    id: String,
    title: String,
}

struct DragGhost {
    title: String,
    bg: u32,
    fg: u32,
    border: u32,
}

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .font_family("Cantarell")
            .px_3()
            .py_2()
            .rounded_xl()
            .bg(rgb(self.bg))
            .text_color(rgb(self.fg))
            .border_1()
            .border_color(rgb(self.border))
            .shadow_md()
            .text_size(px(15.))
            .font_weight(FontWeight::MEDIUM)
            .child(self.title.clone())
    }
}

const NAV: &[(&str, &str, u32)] = &[
    ("inbox", "📥", 2),
    ("today", "☀️", 3),
    ("tomorrow", "🌙", 4),
    ("next", "📆", 351),
    ("all", "☑", 350),
    ("recurring", "🔁", 6),
    ("completed", "✅", 7),
    ("trash", "🗑️", 8),
];

fn emoji_span(em: impl Into<SharedString>, size_px: f32) -> Div {
    let text: SharedString = em.into();
    if let Some(render_img) = fonts::emoji_image(text.as_ref()) {
        return div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                img(render_img)
                    .size(px(size_px))
                    .object_fit(ObjectFit::Contain),
            );
    }
    if text.as_ref() == "☀️" || text.as_ref() == "☀" {
        return div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(img("icons/sun.png").size(px(size_px)));
    }
    div()
        .text_size(px(size_px))
        .line_height(px(size_px * 1.25))
        .flex_shrink_0()
        .child(text)
}

const WEEKDAYS: &[&str] = &["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
const ALL_TOKEN_PERMS: &[&str] = &[
    "tasks:read",
    "tasks:create",
    "tasks:update",
    "tasks:delete",
    "projects:read",
    "projects:write",
    "comments:write",
    "attachments:write",
    "webhooks:manage",
];
const ALL_WEBHOOK_EVENTS: &[&str] = &[
    "task.created",
    "task.updated",
    "task.completed",
    "task.deleted",
    "task.restored",
    "comment.added",
    "project.created",
    "project.updated",
    "project.shared",
];
const MONTH_SHORT_EN: &[&str] = &[
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MONTH_SHORT_RU: &[&str] = &[
    "Янв", "Фев", "Мар", "Апр", "Май", "Июн", "Июл", "Авг", "Сен", "Окт", "Ноя", "Дек",
];

fn parse_monthly_days_input(raw: &str) -> Result<Vec<i8>, ()> {
    let mut out = Vec::new();
    for tok in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let d: i8 = tok.parse().map_err(|_| ())?;
        if d != -1 && !(1..=31).contains(&d) {
            return Err(());
        }
        if !out.contains(&d) {
            out.push(d);
        }
    }
    Ok(out)
}

fn parse_monthly_weekdays_input(raw: &str) -> Result<Vec<V>, ()> {
    let mut out = Vec::new();
    for tok in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let up = tok.to_ascii_uppercase();
        if !up.is_ascii() || up.len() < 3 {
            return Err(());
        }
        let (n_str, wd) = up.split_at(up.len() - 2);
        let n: i8 = n_str.parse().map_err(|_| ())?;
        if n == 0 || !(-5..=5).contains(&n) || !WEEKDAYS.contains(&wd) {
            return Err(());
        }
        out.push(json!({"nth": n, "weekday": wd}));
    }
    Ok(out)
}

enum LastUndo {
    Single(Undo),
    Today(reschedule::Batch),
}

impl LastUndo {
    fn title(&self) -> &str {
        match self {
            Self::Single(undo) => txt(&undo.previous, "title"),
            Self::Today(batch) => &batch.title,
        }
    }
}

struct Undo {
    previous: V,
    field: &'static str,
    expected: V,
    remote_repeat: bool,
}
impl Undo {
    fn restore(&self, current: &V) -> Option<V> {
        if current["id"] != self.previous["id"] || current[self.field] != self.expected {
            return None;
        }
        if self.field != "deleted" && current["deleted"] == true {
            return None;
        }
        let mut result = current.clone();
        result[self.field] = self
            .previous
            .get(self.field)
            .cloned()
            .unwrap_or(V::Bool(false));
        Some(result)
    }
}
mod detail;
mod planner;
mod settings;
mod sidebar;
use planner::TaskLayout;

fn save_with_subtask(s: &mut V, mut b: V, title: &str) {
    // The parent may change its date binding during this edit. Children bypass routing.
    route(s, &mut b);
    let mut child = json!({
        "id": uid(),
        "project": b["project"],
        "parent": b["id"],
        "title": title,
        "done": false,
        "priority": 4,
        "sortOrder": "n"
    });
    for k in [
        "day",
        "time",
        "zone",
        "daily",
        "repeat",
        "anchorDay",
        "priority",
        "color",
    ] {
        if let Some(v) = b.get(k).filter(|x| !x.is_null()) {
            child[k] = v.clone();
        }
    }
    if let Some(mut rec) = b.get("recurrence").and_then(V::as_object).cloned() {
        rec.remove("completedCount");
        rec.remove("consumedCount");
        child["recurrence"] = V::Object(rec);
    }
    apply(s, b, false);
    apply(s, child, false);
}

struct Hina {
    dark: bool,
    navigation: Navigation,
    dragging_window: bool,
    force_pane: bool,
    project_emoji_open: bool,
    sidebar_hidden: bool,
    narrow: bool,
    sidebar_menu: bool,
    resizing_detail: bool,
    detail_section: String,
    detail_text: Option<[Entity<TextareaState>; 2]>,
    detail_expanded: bool,
    settings_section: String,
    collapsed_groups: HashSet<String>,
    window_save: Option<Task<()>>,
    layout: Option<(String, std::rc::Rc<TaskLayout>)>,
    store: Store,
    local_cfg: LocalSettings,
    catalog: Catalog,
    state: std::sync::Arc<V>,
    original_task: V,
    task_list: gpui::ListState,
    local_count: usize,
    sync_again: bool,
    staging_photos: usize,
    screen: String, // "list" | "settings" | "project" | "edit_project" | "subproject" | "share" | "preview"
    view: String,
    selected_task_id: Option<String>,
    draft: V,
    md_preview: bool,
    collapsed_projects: HashSet<String>,
    collapsed_tasks: HashSet<String>,
    expanded_date_tasks: HashSet<String>,
    show_all_subtasks_tasks: HashSet<String>,
    detail_subtasks_open: bool,
    detail_parent_picker_open: bool,
    archived_open: bool,
    emoji_group: usize,
    emoji_query: String,
    search_open: bool,
    find: quick_find::QuickFind,
    view_options: view_options::ViewOptions,
    sort_menu_open: bool,
    project_menu_open: bool,
    resizing_sidebar: bool,
    search_input: Option<Entity<InputState>>,
    reparent_input: Option<Entity<InputState>>,
    reparent_query: String,
    focus_handle: FocusHandle,
    // Dynamic inputs for active detail / modal / settings forms
    inputs: Vec<Entity<InputState>>,
    message: String,
    info_banner: String,
    last_undo: Option<LastUndo>,
    undo_toast: Option<Task<()>>,
    local_migration_dismissed: bool,
    busy: bool,
    caldav_busy: bool,
    caldav_stage: String,
    caldav_progress: Option<(usize, usize)>,
    caldav_tick: usize,
    caldav_started: Option<std::time::Instant>,
    caldav_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    session: Option<Session>,
    seed: String,
    show_seed: bool,
    search: String,
    preview: Option<std::sync::Arc<gpui::Image>>,
    sessions_list: Vec<V>,
    grants_list: Vec<V>,
    webhooks_list: Vec<V>,
    token_never_expires: bool,
    token_all_projects: bool,
    token_project_ids: HashSet<String>,
    token_permissions: HashSet<String>,
    wh_all_projects: bool,
    wh_project_ids: HashSet<String>,
    wh_events: HashSet<String>,
    member_prefs_draft: V,
    member_target_actor: Option<String>,
    invite_color: String,
    server_info: String,
    user_color: String,
    last_cursor: i64,
    recovery_remaining: i64,
    autostart: bool,
    keep_adding: bool,
    quick_add_mode: bool,
}

fn row() -> Div {
    div().flex().flex_row().items_center().gap_2()
}
fn column() -> Div {
    div().flex().flex_col().gap_2()
}

fn initials(name: &str) -> String {
    let chars: Vec<char> = name
        .chars()
        .filter(|c| !c.is_whitespace())
        .take(2)
        .collect();
    if chars.is_empty() {
        "?".into()
    } else {
        chars.into_iter().collect::<String>().to_uppercase()
    }
}

fn quick_add_finished(
    quick_add: bool,
    keep_adding: bool,
    screen: &str,
    editing: bool,
    search: bool,
) -> bool {
    quick_add && !keep_adding && screen == "list" && !editing && !search
}

impl Hina {
    fn new(quick_add_mode: bool, win: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = Store::open();
        let local_cfg = store.load_local_settings();
        let catalog = Catalog::load();
        let autostart = desktop_env::is_autostart_enabled();

        cx.spawn(async move |this, cx| {
            let mut last_minute = chrono::Local::now().timestamp() / 60;
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                if this
                    .update(cx, |h, cx| {
                        if notifications::reminders(
                            std::sync::Arc::make_mut(&mut h.state),
                            &h.local_cfg,
                        ) {
                            h.store.save(&h.state);
                        }
                        if h.screen == "list" {
                            h.sync(cx);
                        }
                        let minute = chrono::Local::now().timestamp() / 60;
                        if minute != last_minute {
                            last_minute = minute;
                            if h.navigation.timed {
                                h.layout = None;
                            }
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        // Live long-poll watch loop (falls back cleanly to 30s timer when offline or disconnected).
        cx.spawn(async move |this, cx| {
            loop {
                let pair = this
                    .update(cx, |h, _| {
                        if h.busy {
                            return None;
                        }
                        h.session
                            .clone()
                            .map(|s| (s, h.last_cursor, txt(&h.state, "id").to_owned()))
                    })
                    .ok()
                    .flatten();
                let Some((mut session, cursor, profile)) = pair else {
                    cx.background_executor().timer(Duration::from_secs(5)).await;
                    continue;
                };
                let changed = cx
                    .background_executor()
                    .spawn(async move {
                        if session.renew(&profile).is_err() {
                            return None;
                        }
                        session
                            .call("watch", &json!({"cursor": cursor}))
                            .ok()
                            .and_then(|v| v["changed"].as_bool())
                    })
                    .await;
                if changed == Some(true) {
                    let _ = this.update(cx, |h, cx| {
                        if h.last_cursor == cursor {
                            h.sync(cx);
                        }
                    });
                    cx.background_executor()
                        .timer(Duration::from_millis(500))
                        .await;
                } else if changed.is_none() {
                    cx.background_executor()
                        .timer(Duration::from_secs(10))
                        .await;
                }
            }
        })
        .detach();

        // Ensure first-frame exposure refresh on X11.
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();

        let state = store.selected();
        if let Some(host) = state["host"].as_str().map(str::to_owned) {
            let id = txt(&state, "id").to_owned();
            cx.spawn(async move |this, cx| {
                let copy = id.clone();
                let session = cx
                    .background_executor()
                    .spawn(async move { Session::restore(copy, host) })
                    .await;
                let _ = this.update(cx, |h, cx| {
                    if h.state["id"] == id && h.session.is_none() {
                        h.session = session;
                        if h.session.is_some() {
                            h.sync(cx);
                        } else {
                            h.message = h.t(107).to_owned();
                        }
                        cx.notify();
                    }
                });
            })
            .detach();
        }

        let lang_pref = LangPref::from_str(&local_cfg.language);
        let dark = Self::apply_theme(&local_cfg.theme, win, cx);
        cx.observe_window_appearance(win, |h, win, cx| {
            h.dark = Self::apply_theme(&h.local_cfg.theme, win, cx);
            cx.notify();
        })
        .detach();
        cx.observe_window_bounds(win, |h, win, cx| {
            if !matches!(win.window_bounds(), WindowBounds::Windowed(_)) || win.is_maximized() {
                return;
            }
            let size = win.viewport_size();
            let (w, hgt) = (f32::from(size.width), f32::from(size.height));
            if w < 1.
                || hgt < 1.
                || (h.local_cfg.window_width == w && h.local_cfg.window_height == hgt)
            {
                return;
            }
            h.local_cfg.window_width = w;
            h.local_cfg.window_height = hgt;
            h.window_save = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                let _ = this.update(cx, |h, _| h.store.save_local_settings(&h.local_cfg));
            }));
        })
        .detach();

        let reparent_ph = catalog.get(lang_pref, 170).to_owned();
        let reparent_input = cx.new(|cx| InputState::new(win, cx).placeholder(reparent_ph));
        cx.subscribe_in(
            &reparent_input,
            win,
            |this, input, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. }) {
                    this.reparent_query = input.read(cx).value().trim().to_lowercase();
                    cx.notify();
                }
            },
        )
        .detach();
        let focus_handle = cx.focus_handle();
        focus_handle.focus(win, cx);

        let initial_user_color = state["preferences"]["userColor"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let mut app = Self {
            dark,
            navigation: Navigation::default(),
            dragging_window: false,
            force_pane: false,
            project_emoji_open: false,
            sidebar_hidden: content_width(win) <= NARROW,
            narrow: content_width(win) <= NARROW,
            sidebar_menu: false,
            resizing_detail: false,
            detail_section: String::new(),
            detail_text: None,
            detail_expanded: false,
            settings_section: String::new(),
            collapsed_groups: HashSet::new(),
            window_save: None,
            layout: None,
            local_count: if state["id"] == "local" {
                rows(&state, "tasks")
                    .iter()
                    .filter(|t| t["deleted"] != true)
                    .count()
            } else {
                store.local_task_count()
            },
            original_task: V::Null,
            sync_again: false,
            staging_photos: 0,
            task_list: gpui::ListState::new(0, gpui::ListAlignment::Top, px(160.)),
            store,
            view: home_view(&local_cfg.home_view).into(),
            local_cfg,
            catalog,
            state: std::sync::Arc::new(state),
            screen: "list".into(),

            selected_task_id: None,
            draft: V::Null,
            md_preview: false,
            collapsed_projects: HashSet::new(),
            collapsed_tasks: HashSet::new(),
            expanded_date_tasks: HashSet::new(),
            show_all_subtasks_tasks: HashSet::new(),
            detail_subtasks_open: false,
            detail_parent_picker_open: false,
            archived_open: false,
            emoji_group: 6,
            emoji_query: String::new(),
            search_open: false,
            find: Default::default(),
            view_options: Default::default(),
            sort_menu_open: false,
            project_menu_open: false,
            resizing_sidebar: false,
            search_input: None,
            reparent_input: Some(reparent_input),
            reparent_query: String::new(),
            focus_handle,
            inputs: vec![],
            message: String::new(),
            info_banner: String::new(),
            last_undo: None,
            undo_toast: None,
            local_migration_dismissed: false,
            busy: false,
            caldav_busy: false,
            caldav_stage: String::new(),
            caldav_progress: None,
            caldav_tick: 0,
            caldav_started: None,
            caldav_cancel: None,
            session: None,
            seed: String::new(),
            show_seed: false,
            search: String::new(),
            preview: None,
            sessions_list: Vec::new(),
            grants_list: Vec::new(),
            webhooks_list: Vec::new(),
            token_never_expires: false,
            token_all_projects: true,
            token_project_ids: HashSet::new(),
            token_permissions: ALL_TOKEN_PERMS
                .iter()
                .filter(|p| **p != "webhooks:manage")
                .map(|p| (*p).to_owned())
                .collect(),
            wh_all_projects: true,
            wh_project_ids: HashSet::new(),
            wh_events: ALL_WEBHOOK_EVENTS.iter().map(|s| (*s).to_owned()).collect(),
            member_prefs_draft: json!({}),
            member_target_actor: None,
            invite_color: String::new(),
            server_info: String::new(),
            user_color: initial_user_color,
            last_cursor: -1,
            recovery_remaining: 0,
            autostart,
            keep_adding: false,
            quick_add_mode,
        };
        if quick_add_mode {
            app.open_new_task(win, cx);
        }
        app
    }

    fn lang(&self) -> LangPref {
        LangPref::from_str(&self.local_cfg.language)
    }

    fn apply_theme(pref: &str, win: &mut Window, cx: &mut Context<Self>) -> bool {
        let dark = theme::is_dark(ThemePref::from_str(pref), win.appearance());
        Theme::change(
            if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            Some(win),
            cx,
        );
        Theme::set_scrollbar_mode(gpui_component::scroll::ScrollbarMode::Always, cx);
        let theme = Theme::global_mut(cx);
        theme.font_family = "Cantarell".into();
        theme.font_size = px(16.);
        theme.window_radius = px(14.);
        dark
    }

    fn pal(&self) -> Palette {
        if self.dark { theme::DARK } else { theme::LIGHT }
    }

    fn inline_active(&self) -> bool {
        self.screen == "list"
            && !self.force_pane
            && !self.local_cfg.open_task_sidebar
            && self.selected_task_id.as_ref().is_some_and(|id| {
                self.navigation.positions.get(id).is_some_and(|index| {
                    self.layout
                        .as_ref()
                        .is_some_and(|(_, layout)| layout.contains_task(*index))
                })
            })
    }

    fn t(&self, id: u32) -> &str {
        self.catalog.get(self.lang(), id)
    }

    fn is_ru(&self) -> bool {
        self.catalog.is_ru(self.lang())
    }

    fn reset_account_ui_state(&mut self) {
        self.cancel_caldav();
        self.last_cursor = -1;
        self.server_info.clear();
        self.user_color.clear();
        self.sessions_list.clear();
        self.grants_list.clear();
        self.webhooks_list.clear();
        self.recovery_remaining = 0;
        self.member_target_actor = None;
        self.member_prefs_draft = json!({});
        self.invite_color.clear();
        self.info_banner.clear();
        self.last_undo = None;
        self.undo_toast = None;
        self.draft = V::Null;
        self.preview = None;
        self.selected_task_id = None;
        self.detail_text = None;
        self.token_project_ids.clear();
        self.wh_project_ids.clear();
        self.search.clear();
        self.search_open = false;
        self.search_input = None;
        self.find = Default::default();
        self.view_options = Default::default();
        self.task_list.scroll_to(ListOffset::default());
        self.reparent_query.clear();
        self.collapsed_projects.clear();
        self.collapsed_groups.clear();
        self.collapsed_tasks.clear();
        self.expanded_date_tasks.clear();
        self.show_all_subtasks_tasks.clear();
        self.detail_subtasks_open = false;
        self.detail_parent_picker_open = false;
        self.archived_open = false;
        self.local_migration_dismissed = false;
    }

    fn nav_parts(&self, k: &str) -> (Option<String>, String) {
        if k == "tags" {
            return (None, self.t(214).to_owned());
        }
        if k == "date" {
            return (None, self.t(9).into());
        }
        if let Some(tag) = k.strip_prefix("tag:") {
            return (None, format!("#{tag}"));
        }
        if let Some((_, icon, id)) = NAV.iter().find(|x| x.0 == k) {
            return (Some((*icon).to_owned()), self.t(*id).to_owned());
        }
        rows(&self.state, "projects")
            .iter()
            .find(|p| p["id"] == k)
            .map(|p| {
                let ic = txt(p, "icon");
                let icon = if ic.is_empty() {
                    None
                } else {
                    Some(ic.to_owned())
                };
                (icon, txt(p, "name").to_owned())
            })
            .unwrap_or_else(|| (None, String::new()))
    }

    fn fields(&mut self, values: &[(&str, &str, bool)], win: &mut Window, cx: &mut Context<Self>) {
        self.detail_text = None;
        self.inputs = values
            .iter()
            .map(|(name, value, secret)| {
                cx.new(|cx| {
                    InputState::new(win, cx)
                        .placeholder(name.to_string())
                        .default_value(value.to_string())
                        .masked(*secret)
                })
            })
            .collect();
    }

    fn field(&self, i: usize, cx: &App) -> String {
        if let Some(fields) = &self.detail_text
            && matches!(i, 0 | 3)
        {
            return fields[usize::from(i == 3)].read(cx).value().to_string();
        }
        self.inputs
            .get(i)
            .map(|inp| inp.read(cx).value().to_string())
            .unwrap_or_default()
    }

    fn save(&mut self, s: V) -> bool {
        if !self.store.save_edit(&self.state, &s) {
            self.message = format!("HINA-DESK01 {}", self.t(237));
            return false;
        }
        if s["id"] == "local" {
            self.local_count = rows(&s, "tasks")
                .iter()
                .filter(|t| t["deleted"] != true)
                .count();
        }
        self.layout = None;
        self.navigation = Navigation::default();
        self.state = std::sync::Arc::new(s);
        true
    }

    fn open_new_task(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.open_task_in(None, win, cx)
    }

    fn open_task_in(&mut self, target: Option<&str>, win: &mut Window, cx: &mut Context<Self>) {
        let d = match self.view.as_str() {
            "today" => day(0),
            "tomorrow" | "next" => day(1),
            _ => String::new(),
        };
        let project = if let Some(id) = target {
            id.to_owned()
        } else if rows(&self.state, "projects")
            .iter()
            .any(|p| p["id"] == self.view)
        {
            self.view.clone()
        } else {
            bound(&self.state, if d.is_empty() { "inbox" } else { "date" })
        };
        if project.is_empty() {
            return;
        }
        let mut task = json!({
            "id": uid(),
            "project": project,
            "title": "",
            "priority": 4,
            "day": d,
            "sortOrder": format!("{:016x}", chrono::Utc::now().timestamp_millis())
        });
        if !self.local_cfg.timezone.is_empty() {
            task["zone"] = json!(self.local_cfg.timezone);
        }
        if let Some(tag) = self.view.strip_prefix("tag:") {
            task["tags"] = json!(tag);
        }
        self.open_task_detail(task, win, cx);
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            self.sync_again = true;
            return;
        }
        let Some(mut session) = self.session.clone() else {
            return;
        };
        self.busy = true;
        self.sync_again = false;
        let snapshot = self.state.clone();
        let photos = self.store.1.clone();
        let ru = self.is_ru();
        cx.spawn(async move |this, cx| {
            let profile = txt(&snapshot, "id").to_owned();
            let state = snapshot.clone();
            let (result, session) = cx
                .background_executor()
                .spawn(async move {
                    let result = session
                        .renew(txt(&state, "id"))
                        .and_then(|_| session.sync(&state, &photos))
                        .map(|reply| {
                            let same = reply["delta"] == true
                                && (reply["supportsPrivateOnly"] == true)
                                    == (state["supportsPrivateOnly"] == true)
                                && ["tasks", "removed", "events", "sent", "created"]
                                    .iter()
                                    .all(|k| rows(&reply, k).is_empty())
                                && ["versions", "preferences", "projects", "serverId"]
                                    .iter()
                                    .all(|k| reply[*k] == state[*k])
                                && state["lastEvent"].is_number();
                            let prepared = (!same).then(|| {
                                let mut updated = reconcile((*state).clone(), &reply, 0, 0);
                                let last = rows(&reply, "events")
                                    .iter()
                                    .filter_map(|e| e["id"].as_i64())
                                    .max()
                                    .unwrap_or(0)
                                    .max(state["lastEvent"].as_i64().unwrap_or(0));
                                updated["lastEvent"] = json!(last);
                                let bytes = photos.0.encrypt_profile(&updated);
                                (updated, bytes)
                            });
                            (reply, prepared)
                        });
                    (result, session)
                })
                .await;
            let _ = this.update(cx, |h, cx| {
                h.busy = false;
                if h.state["id"] != profile {
                    return;
                }
                h.session = Some(session);
                match result {
                    Ok((reply, prepared)) => {
                        let mut dirty = !h.message.is_empty();
                        h.message.clear();
                        if reply["protocolVersion"].as_u64().is_some_and(|v| v > 2) {
                            h.info_banner = h.t(171).to_owned();
                            dirty = true;
                        }
                        if let Some((mut updated, bytes)) = prepared {
                            let unchanged = std::sync::Arc::ptr_eq(&snapshot, &h.state);
                            if !unchanged {
                                updated = reconcile((*h.state).clone(), &reply, 0, 0);
                            }
                            updated["lastEvent"] = h.state["lastEvent"].clone();
                            notifications::events(&mut updated, &reply, ru, &h.local_cfg);
                            if let Some(c) = updated["preferences"]["userColor"].as_str() {
                                h.user_color = c.to_owned();
                            }
                            if unchanged {
                                if !h.store.save_blob(&profile, bytes) {
                                    h.message = format!("HINA-DESK01 {}", h.t(237));
                                    cx.notify();
                                    return;
                                }
                                h.layout = None;
                                h.navigation = Navigation::default();
                                h.state = std::sync::Arc::new(updated);
                            } else if !h.save(updated) {
                                cx.notify();
                                return;
                            }
                            if !rows(&reply, "failedProjects").is_empty() {
                                h.message = if ru {
                                    "Проект не принят. Копия сохранена."
                                } else {
                                    "Project rejected. Copy retained."
                                }
                                .into();
                            }
                            dirty = true;
                        }
                        if let Some(c) = reply["cursor"].as_i64() {
                            h.last_cursor = c;
                        }
                        if h.sync_again
                            || !rows(&h.state, "pending").is_empty()
                            || !rows(&h.state, "create").is_empty()
                        {
                            h.sync(cx);
                        }
                        if dirty {
                            cx.notify();
                        }
                    }
                    Err(e) => {
                        h.message = if e == "HTTP 401" {
                            h.t(106).to_owned()
                        } else {
                            e
                        };
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn load_account_extras(&mut self, cx: &mut Context<Self>) {
        let Some(mut session) = self.session.clone() else {
            return;
        };
        let profile = txt(&self.state, "id").to_owned();
        let profile_check = profile.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let _ = session.renew(&profile);
                    let sessions = session.call_method("GET", "sessions", None).ok();
                    let grants = session.call_method("GET", "grants", None).ok();
                    let webhooks = session.call_method("GET", "webhooks", None).ok();
                    let info = session.call_method("GET", "info", None).ok();
                    (sessions, grants, webhooks, info)
                })
                .await;
            let _ = this.update(cx, |h, cx| {
                if h.state["id"] != profile_check {
                    return;
                }
                if let Some(s) = res.0 {
                    h.sessions_list = rows(&s, "sessions").to_vec();
                    h.recovery_remaining = s["recoveryCodesRemaining"].as_i64().unwrap_or(0);
                    if h.recovery_remaining <= 2 && h.info_banner.is_empty() {
                        h.info_banner = format!("{} ({})", h.t(189), h.recovery_remaining);
                    }
                }
                if let Some(g) = res.1 {
                    h.grants_list = rows(&g, "grants").to_vec();
                }
                if let Some(w) = res.2 {
                    h.webhooks_list = rows(&w, "webhooks").to_vec();
                }
                if let Some(inf) = res.3 {
                    h.server_info =
                        format!("v{} · ID {}", txt(&inf, "version"), txt(&inf, "serverId"));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_task_detail(&mut self, b: V, win: &mut Window, cx: &mut Context<Self>) {
        self.force_pane = false;
        self.message.clear();
        self.detail_section.clear();
        self.original_task = b.clone();
        self.selected_task_id = Some(txt(&b, "id").to_owned());
        self.preview = None;
        self.md_preview = false;
        self.detail_subtasks_open = false;
        self.detail_parent_picker_open = false;
        self.reparent_query.clear();
        if let Some(ri) = &self.reparent_input {
            ri.update(cx, |s, cx| s.set_value("", win, cx));
        }
        self.init_detail_fields(&b, win, cx);
        if let Some(fields) = &self.detail_text {
            fields[0].read(cx).focus_handle(cx).focus(win, cx);
        } else {
            self.focus_handle.focus(win, cx);
        }
        self.detail_expanded = false;
        self.draft = b;
    }

    fn open_settings(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.settings_section.clear();
        self.screen = "settings".into();
        self.selected_task_id = None;
        self.detail_text = None;
        self.seed = seed();
        self.show_seed = false;
        let host = self.state["host"].as_str().unwrap_or("https://").to_owned();
        let login = txt(&self.state, "login").to_owned();
        let rem_time = self.state["preferences"]["defaultReminderTime"]
            .as_str()
            .unwrap_or("09:00")
            .to_owned();
        let s_url = self.t(72).to_owned();
        let s_login = self.t(73).to_owned();
        let s_pw = self.t(74).to_owned();
        let s_totp = self.t(75).to_owned();
        let s_rc = self.t(76).to_owned();
        let s_inv = self.t(77).to_owned();
        let s_tok = self.t(85).to_owned();
        let s_rem = self.t(96).to_owned();
        let s_loc = self.t(97).to_owned();
        let s_def_time = self.t(116).to_owned();
        let s_wh_name = self.t(152).to_owned();
        let s_wh_url = self.t(153).to_owned();
        let s_tok_days = self.t(173).to_owned();
        let s_regen_totp = self.t(75).to_owned();
        let s_zone = self.t(217).to_owned();
        let timezone = self.local_cfg.timezone.clone();

        self.fields(
            &[
                (&s_url, &host, false),          // 0 server URL
                (&s_login, &login, false),       // 1 login
                (&s_pw, "", true),               // 2 password
                (&s_totp, "", false),            // 3 TOTP
                (&s_rc, "", false),              // 4 recovery code
                (&s_inv, "", true),              // 5 invite
                (&s_tok, "n8n", false),          // 6 token name
                (&s_rem, "", false),             // 7 path map remote
                (&s_loc, "", false),             // 8 path map local
                (&s_def_time, &rem_time, false), // 9 default reminder time
                (&s_wh_name, "", false),         // 10 webhook name
                (&s_wh_url, "https://", false),  // 11 webhook url
                (&s_tok_days, "90", false),      // 12 token TTL days
                (&s_regen_totp, "", false),      // 13 TOTP for recovery code regen
                (&s_zone, &timezone, false),
            ],
            win,
            cx,
        );
        self.load_account_extras(cx);
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let host = self.field(0, cx).trim().trim_end_matches('/').to_owned();
        let session = Session::new(host.clone());
        let mut data = json!({
            "device": "Linux",
            "login": self.field(1, cx),
            "password": self.field(2, cx),
            "code": self.field(3, cx),
        });
        let rc = self.field(4, cx).trim().to_owned();
        if !rc.is_empty() {
            data["recoveryCode"] = json!(rc);
        }
        let inv = self.field(5, cx).trim().to_owned();
        if !inv.is_empty() {
            data["invite"] = json!(inv);
            data["secret"] = json!(self.seed);
        }
        self.busy = true;
        cx.spawn(async move |this, cx| {
            let (result, mut session) = cx
                .background_executor()
                .spawn(async move { (session.call("login", &data), session) })
                .await;
            let _ = this.update(cx, |h, cx| {
                h.busy = false;
                match result {
                    Ok(r) => {
                        if !h.leave_detail(cx) {
                            cx.notify();
                            return;
                        }
                        let id = txt(&r, "id").to_owned();
                        if id.parse::<uuid::Uuid>().is_err() || session.credentials(&r).is_err() {
                            h.message = "HINA-DESK04 Invalid response".into();
                            cx.notify();
                            return;
                        }
                        // Key profile by permanent serverId|userId so future domain changes keep all local data.
                        let profile = if !session.server_id.is_empty() {
                            format!("{}|{id}", session.server_id)
                        } else {
                            format!("{}|{id}", session.host)
                        };
                        let mut local = h.store.load(&profile);
                        local["host"] = json!(session.host);
                        local["serverId"] = json!(session.server_id);
                        local["login"] = r["login"].clone();
                        if !h.save(local) {
                            cx.notify();
                            return;
                        }
                        h.store.select(&profile);
                        h.reset_account_ui_state();
                        let copy = session.clone();
                        cx.background_executor()
                            .spawn(async move {
                                let _ = copy.remember(&profile);
                            })
                            .detach();
                        h.session = Some(session);
                        if let Some(codes) = r["recoveryCodes"].as_array() {
                            let joined: Vec<&str> = codes.iter().filter_map(V::as_str).collect();
                            h.info_banner = format!("{} {}", h.t(114), joined.join("  "));
                        }
                        h.screen = "list".into();
                        h.inputs.clear();
                        h.view = "today".into();
                        h.sync(cx);
                    }
                    Err(e) => h.message = e,
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn change_server_domain(&mut self, cx: &mut Context<Self>) {
        let Some(mut session) = self.session.clone() else {
            return;
        };
        let new_host = self.field(0, cx).trim().trim_end_matches('/').to_owned();
        if new_host.is_empty() || new_host == session.host {
            return;
        }
        let profile = txt(&self.state, "id").to_owned();
        self.busy = true;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    session.verify_new_domain(&new_host)?;
                    session.host = new_host;
                    let _ = session.remember(&profile);
                    Ok::<_, String>(session)
                })
                .await;
            let _ = this.update(cx, |h, cx| {
                h.busy = false;
                match res {
                    Ok(updated) => {
                        let mut st = (*h.state).clone();
                        st["host"] = json!(updated.host);
                        h.save(st);
                        h.session = Some(updated);
                        h.message.clear();
                        h.info_banner = "Server domain verified and updated.".into();
                        h.sync(cx);
                    }
                    Err(e) => h.message = e,
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn cancel_caldav(&mut self) {
        if let Some(flag) = self.caldav_cancel.take() {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.caldav_busy = false;
        self.caldav_stage.clear();
        self.caldav_progress = None;
        self.caldav_started = None;
    }

    fn format_dav_progress(&self, p: caldav::DavProgress) -> (String, Option<(usize, usize)>) {
        match p {
            caldav::DavProgress::Connecting { endpoint } => {
                (format!("{} ({endpoint})", self.t(191)), None)
            }
            caldav::DavProgress::FindingHome => (self.t(192).to_owned(), None),
            caldav::DavProgress::ListingCollections => (self.t(193).to_owned(), None),
            caldav::DavProgress::FetchingList { index, total, name } => (
                format!("{} {index} {} {total}: {name}", self.t(194), self.t(199)),
                Some((index, total.max(1))),
            ),
            caldav::DavProgress::ParsingList { index, total, name } => (
                format!("{} {index} {} {total}: {name}", self.t(195), self.t(199)),
                Some((index, total.max(1))),
            ),
            caldav::DavProgress::LinkingSubtasks { total_lists } => (
                format!("{} ({total_lists})", self.t(196)),
                Some((total_lists.max(1), total_lists.max(1))),
            ),
        }
    }

    fn back(&mut self) {
        self.project_emoji_open = false;
        self.resizing_detail = false;
        self.cancel_caldav();
        self.preview = None;
        self.screen = "list".into();
        self.selected_task_id = None;
        self.detail_text = None;
        self.inputs.clear();
        self.seed.clear();
        self.message.clear();
    }

    fn apply_and_sync(
        &mut self,
        b: V,
        project: bool,
        close_detail: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut s = (*self.state).clone();
        apply(&mut s, b, project);
        if self.save(s) {
            if close_detail {
                self.back();
            }
            self.sync(cx);
            true
        } else {
            cx.notify();
            false
        }
    }

    fn reorder_task_to(&mut self, dragged_id: &str, target_id: &str, cx: &mut Context<Self>) {
        if !self.search.is_empty() || dragged_id == target_id {
            return;
        }
        let now = day(0);
        let next = day(1);
        let del_anc = deleted_ancestor_ids(&self.state);
        let inbox_id = bound(&self.state, "inbox");
        let date_id = bound(&self.state, "date");
        let visible_done_projs: HashSet<&str> = rows(&self.state, "projects")
            .iter()
            .filter(|p| {
                self.local_cfg.show_completed || p["shared"] == true || p["showCompleted"] == true
            })
            .map(|p| txt(p, "id"))
            .collect();
        let project_view = rows(&self.state, "projects")
            .iter()
            .any(|p| p["id"] == self.view && !is_hidden_project(&self.state, p));
        let scope = if project_view {
            let Some(t) = rows(&self.state, "tasks")
                .iter()
                .find(|t| t["id"] == dragged_id)
            else {
                return;
            };
            txt(t, "project")
        } else {
            &self.view
        };
        let mut visible: Vec<&V> = rows(&self.state, "tasks")
            .iter()
            .filter(|t| {
                (!self.navigation.inactive.contains(txt(t, "project")) || project_view)
                    && self.view_options.matches(t)
                    && matches_view_indexed(
                        t,
                        scope,
                        &now,
                        &next,
                        &del_anc,
                        &inbox_id,
                        &date_id,
                        &visible_done_projs,
                    )
            })
            .collect();
        visible.sort_by(|a, b| {
            txt(a, "sortOrder")
                .cmp(txt(b, "sortOrder"))
                .then_with(|| txt(a, "day").cmp(txt(b, "day")))
        });
        let Some(from) = visible.iter().position(|t| t["id"] == dragged_id) else {
            return;
        };
        let Some(to) = (match target_id {
            "move_task_up" => from.checked_sub(1),
            "move_task_down" => (from + 1 < visible.len()).then_some(from + 1),
            _ => visible.iter().position(|t| t["id"] == target_id),
        }) else {
            return;
        };
        let moved = visible.remove(from);
        visible.insert(to, moved);
        let mut s = (*self.state).clone();
        let ranks: std::collections::HashMap<&str, String> = visible
            .iter()
            .enumerate()
            .map(|(i, t)| (txt(t, "id"), format!("{i:06}")))
            .collect();
        let online = s["id"] != "local";
        let mut commands = Vec::new();
        for row in s["tasks"].as_array_mut().unwrap() {
            if let Some(rank) = ranks
                .get(txt(row, "id"))
                .filter(|v| row["sortOrder"] != **v)
            {
                let base = online.then(|| row.clone());
                row["sortOrder"] = json!(rank);
                if online {
                    commands.push(json!({"mutation":uid(),"base":base,"body":row}));
                }
            }
        }
        s["pending"].as_array_mut().unwrap().extend(commands);
        if self.save(s) {
            self.sync(cx);
        }
        cx.notify();
    }

    fn save_detail(&mut self, cx: &mut Context<Self>) {
        if self.staging_photos > 0 {
            self.message = if self.is_ru() {
                "Фото ещё загружаются. Сохрани задачу после загрузки."
            } else {
                "Photos are loading. Save when they finish."
            }
            .into();
            cx.notify();
            return;
        }
        if !self.draft.is_object() {
            return;
        }
        let mut b = self.draft.clone();
        let title = self.field(0, cx).trim().to_owned();
        let d = self.field(1, cx).trim().to_owned();
        let tm = self.field(2, cx).trim().to_owned();
        let desc = self.field(3, cx);
        let tags_raw = self.field(4, cx).trim().to_owned();
        let url_str = self.field(5, cx).trim().to_owned();
        let file_url = self.field(6, cx).trim().to_owned();
        let d_val = self.field(7, cx).trim().parse::<u64>().ok();
        let h_val = self.field(8, cx).trim().parse::<u64>().ok();
        let m_val = self.field(9, cx).trim().parse::<u64>().ok();
        let offset_str = if d_val.is_none() && h_val.is_none() && m_val.is_none() {
            String::new()
        } else {
            let mins = d_val
                .unwrap_or(0)
                .saturating_mul(1440)
                .saturating_add(h_val.unwrap_or(0).saturating_mul(60))
                .saturating_add(m_val.unwrap_or(0));
            if mins > 5_256_000 {
                self.message = format!("HINA-DESK14 {}", self.t(230));
                cx.notify();
                return;
            }
            mins.to_string()
        };

        let link = self.field(11, cx).trim().to_owned();
        if !link.is_empty() {
            let mut images = rows(&b, "images").to_vec();
            if images.len() >= 100
                || !url::Url::parse(&link).is_ok_and(|u| {
                    u.scheme() == "https" && u.username().is_empty() && u.password().is_none()
                })
            {
                self.message = "HINA-DESK05 HTTPS image URL required".into();
                cx.notify();
                return;
            }
            images.push(json!({"url": link}));
            b["images"] = json!(images);
        }

        let sub_title = self.field(10, cx).trim().to_owned();
        let parent_for_new_sub = txt(&b, "id").to_owned();

        let cmt = self.field(12, cx).trim().to_owned();
        if !cmt.is_empty() {
            let mut comments = rows(&b, "comments").to_vec();
            if comments.len() >= 100 || cmt.len() > 4096 {
                self.message = if self.is_ru() {
                    "До 100 комментариев по 4096 байт"
                } else {
                    "Limit 100 comments, 4096 bytes each"
                }
                .into();
                cx.notify();
                return;
            } else {
                comments.push(json!({
                    "id": uid(),
                    "author": txt(&self.state, "login"),
                    "text": cmt,
                    "created": chrono::Utc::now().to_rfc3339()
                }));
                b["comments"] = json!(comments);
            }
        }

        b["title"] = json!(title);
        b["day"] = json!(d);
        b["time"] = json!(tm);
        b["description"] = json!(desc);
        b["tags"] = json!(tags_raw);
        b["url"] = json!(url_str);
        b["fileUrl"] = json!(file_url);
        let zone_str = self.field(18, cx).trim().to_owned();
        if !zone_str.is_empty() {
            if zone_str != txt(&self.original_task, "zone") && !notifications::valid_zone(&zone_str)
            {
                self.message = format!("HINA-DESK13 {}", self.t(229));
                cx.notify();
                return;
            }
            b["zone"] = json!(zone_str);
        } else if let Some(o) = b.as_object_mut() {
            o.remove("zone");
        }
        let mut rems: Vec<u64> = b["reminders"]
            .as_array()
            .map(|a| a.iter().filter_map(V::as_u64).collect())
            .unwrap_or_default();
        if !rems.is_empty() {
            rems.sort_unstable();
            rems.dedup();
            b["reminders"] = json!(rems);
            b["offset"] = json!(rems[0].to_string());
        } else {
            b["offset"] = json!(offset_str);
            if !offset_str.is_empty() {
                if let Ok(m) = offset_str.parse::<u64>() {
                    b["reminders"] = json!([m]);
                }
            } else if let Some(o) = b.as_object_mut() {
                o.remove("reminders");
            }
        }

        if b["daily"] == true {
            let interval = self
                .field(13, cx)
                .trim()
                .parse::<u32>()
                .unwrap_or(1)
                .clamp(1, 365);
            let end_date = self.field(14, cx).trim().to_owned();
            let max_count = self
                .field(15, cx)
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|&n| n > 0);
            let mut rec = b["recurrence"].as_object().cloned().unwrap_or_default();
            rec.entry("mode").or_insert_with(|| json!("scheduled"));
            rec.entry("freq").or_insert_with(|| {
                json!(
                    b["repeat"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("daily")
                )
            });
            rec.insert("interval".into(), json!(interval));
            let freq_now = rec
                .get("freq")
                .and_then(V::as_str)
                .unwrap_or("daily")
                .to_owned();
            if matches!(freq_now.as_str(), "monthly" | "yearly") {
                match parse_monthly_days_input(&self.field(16, cx)) {
                    Ok(days) if !days.is_empty() => {
                        rec.insert("monthlyDays".into(), json!(days));
                    }
                    Ok(_) => {
                        rec.remove("monthlyDays");
                    }
                    Err(()) => {
                        self.message = format!("HINA-DESK15 {}", self.t(231));
                        cx.notify();
                        return;
                    }
                }
                match parse_monthly_weekdays_input(&self.field(17, cx)) {
                    Ok(wds) if !wds.is_empty() => {
                        rec.insert("monthlyWeekdays".into(), json!(wds));
                    }
                    Ok(_) => {
                        rec.remove("monthlyWeekdays");
                    }
                    Err(()) => {
                        self.message = format!("HINA-DESK15 {}", self.t(232));
                        cx.notify();
                        return;
                    }
                }
            }
            if !end_date.is_empty() {
                if end_date.parse::<chrono::NaiveDate>().is_err() {
                    self.message = format!("HINA-DESK15 {}", self.t(233));
                    cx.notify();
                    return;
                }
                rec.insert("endDate".into(), json!(end_date));
            } else {
                rec.remove("endDate");
            }
            if let Some(mc) = max_count {
                rec.insert("maxCount".into(), json!(mc));
            } else {
                rec.remove("maxCount");
            }
            b["recurrence"] = V::Object(rec);
        } else {
            b.as_object_mut().unwrap().remove("recurrence");
        }

        if txt(&b, "day") != txt(&self.original_task, "day") {
            b["anchorDay"] = V::Null;
        }
        let mut move_undo = None;
        if !txt(&self.original_task, "title").is_empty() {
            let current = rows(&self.state, "tasks")
                .iter()
                .find(|t| t["id"] == b["id"]);
            let Some((merged, latest)) =
                current.and_then(|t| merge_editor(&self.original_task, &b, t).map(|v| (v, t)))
            else {
                self.message = if self.is_ru() {
                    "Задача изменилась. Черновик оставлен открытым."
                } else {
                    "Task changed. Draft kept open."
                }
                .into();
                cx.notify();
                return;
            };
            b = merged;
            if latest["project"] != b["project"] {
                move_undo = Some(Undo {
                    previous: latest.clone(),
                    field: "project",
                    expected: b["project"].clone(),
                    remote_repeat: false,
                });
            }
        }
        let d_check = txt(&b, "day");
        if txt(&b, "title").is_empty()
            || txt(&b, "title").len() > 2000
            || sub_title.len() > 2000
            || ((!d_check.is_empty() || b["daily"] == true)
                && d_check.parse::<chrono::NaiveDate>().is_err())
            || (!txt(&b, "time").is_empty()
                && chrono::NaiveTime::parse_from_str(txt(&b, "time"), "%H:%M").is_err())
        {
            self.message = format!("HINA-DESK16 {}", self.t(234));
            cx.notify();
            return;
        }
        if !sub_title.is_empty() && sub_title.len() <= 2000 {
            let mut s = (*self.state).clone();
            save_with_subtask(&mut s, b, &sub_title);
            if !self.save(s) {
                cx.notify();
                return;
            }
            self.expanded_date_tasks.insert(parent_for_new_sub.clone());
            self.collapsed_tasks.remove(&parent_for_new_sub);
            self.back();
            self.sync(cx);
        } else if !self.apply_and_sync(b, false, true, cx) {
            return;
        }
        if let Some(record) = move_undo {
            self.show_undo(LastUndo::Single(record), cx);
        }
    }

    fn should_exit_quick_add(&self) -> bool {
        quick_add_finished(
            self.quick_add_mode,
            self.keep_adding,
            &self.screen,
            self.selected_task_id.is_some(),
            self.search_open,
        )
    }

    fn finish_quick_add(&self, cx: &mut Context<Self>) {
        if !self.should_exit_quick_add() {
            return;
        }
        if self.session.is_none() {
            cx.quit();
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1200))
                .await;
            let _ = this.update(cx, |h, cx| {
                if h.should_exit_quick_add() {
                    cx.quit();
                }
            });
        })
        .detach();
    }

    // Online destructive actions and project preferences are committed only by the server.
    fn confirmed(&mut self, ops: Vec<(&'static str, String, Option<V>)>, cx: &mut Context<Self>) {
        let Some(mut session) = self.session.clone() else {
            self.message = self.t(106).to_owned();
            cx.notify();
            return;
        };
        if self.busy
            || !rows(&self.state, "pending").is_empty()
            || !rows(&self.state, "create").is_empty()
        {
            self.message = if self.is_ru() {
                "Дождись синхронизации и повтори"
            } else {
                "Wait for sync and try again"
            }
            .into();
            if !self.busy {
                self.sync(cx);
            }
            cx.notify();
            return;
        }
        let profile = txt(&self.state, "id").to_owned();
        let check = profile.clone();
        let editing = (self.screen == "edit_project").then(|| {
            (
                self.inputs.first().cloned(),
                self.draft.clone(),
                self.field(0, cx),
                self.field(2, cx),
            )
        });
        let time_editor = (self.screen == "settings" && self.settings_section == "time")
            .then(|| self.inputs.get(9).cloned())
            .flatten();
        self.busy = true;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    session.renew(&profile)?;
                    let mut answer = V::Null;
                    for (method, path, data) in ops {
                        answer = session.call_method(method, &path, data.as_ref())?;
                    }
                    Ok::<V, String>(answer)
                })
                .await;
            let _ = this.update(cx, |h, cx| {
                h.busy = false;
                if h.state["id"] != check {
                    return;
                }
                match res {
                    Err(e) => h.message = e,
                    Ok(reply) => {
                        if time_editor.is_some()
                            && h.screen == "settings"
                            && h.settings_section == "time"
                            && h.inputs.get(9) == time_editor.as_ref()
                        {
                            h.settings_section = "general".into();
                        }
                        if h.screen == "edit_project"
                            && editing
                                .as_ref()
                                .is_some_and(|(first, draft, name, description)| {
                                    h.inputs.first() == first.as_ref()
                                        && &h.draft == draft
                                        && &h.field(0, cx) == name
                                        && &h.field(2, cx) == description
                                })
                        {
                            h.back();
                        }
                        if reply["removedIds"].is_array() {
                            let mut s = (*h.state).clone();
                            let pending: HashSet<_> = rows(&h.state, "pending")
                                .iter()
                                .map(|c| txt(&c["body"], "id"))
                                .collect();
                            for (table, key) in
                                [("tasks", "removedIds"), ("projects", "removedProjects")]
                            {
                                let ids: HashSet<_> =
                                    rows(&reply, key).iter().filter_map(V::as_str).collect();
                                s[table].as_array_mut().unwrap().retain(|v| {
                                    !ids.contains(txt(v, "id"))
                                        || (table == "tasks" && pending.contains(txt(v, "id")))
                                });
                            }
                            h.save(s);
                        }
                        h.sync(cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn show_undo(&mut self, undo: LastUndo, cx: &mut Context<Self>) {
        self.last_undo = Some(undo);
        self.undo_toast = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = this.update(cx, |h, cx| {
                h.undo_toast = None;
                cx.notify();
            });
        }));
    }

    fn finish_resize(&mut self, cx: &mut Context<Self>) {
        self.resizing_detail = false;
        self.resizing_sidebar = false;
        self.store.save_local_settings(&self.local_cfg);
        cx.notify();
    }

    fn act(&mut self, a: &str, win: &mut Window, cx: &mut Context<Self>) {
        // A new interaction during the sync grace period cancels the pending exit.
        if self.selected_task_id.is_none() {
            self.quick_add_mode = false;
        }
        if a != "sidebar_menu" {
            self.sidebar_menu = false;
        }
        let (op, id) = a.split_once(':').unwrap_or((a, ""));
        if matches!(
            op,
            "toggle_all_subtasks" | "toggle_task_collapse" | "toggle_task_show_all_subs"
        ) {
            self.layout = None;
        }
        let own_branch =
            op == "toggle_task_collapse" && self.selected_task_id.as_deref() == Some(id);
        if !own_branch
            && self.selected_task_id.is_some()
            && self.screen == "list"
            && matches!(
                op,
                "nav"
                    | "edit"
                    | "new_task"
                    | "add_to"
                    | "settings"
                    | "project"
                    | "subproject"
                    | "edit_project"
                    | "share"
                    | "ics"
                    | "toggle_sort_menu"
                    | "open_search"
                    | "close_search"
                    | "toggle_group"
                    | "toggle_task_collapse"
                    | "toggle_all_subtasks"
                    | "delete_project"
                    | "archive_project"
                    | "section_menu"
                    | "shared_project"
                    | "sort"
            )
        {
            let close = op == "edit" && self.selected_task_id.as_deref() == Some(id);
            if !self.leave_detail(cx) {
                cx.notify();
                return;
            }
            self.back();
            self.focus_handle.focus(win, cx);
            if close {
                cx.notify();
                return;
            }
        }
        if !matches!(op, "toggle_sort_menu" | "toggle_project_menu") {
            self.sort_menu_open = false;
            self.project_menu_open = false;
        }
        match op {
            "expand_task" => self.force_pane = true,
            "home_view" => {
                self.local_cfg.home_view = home_view(id).to_owned();
                self.store.save_local_settings(&self.local_cfg);
            }
            "detail_expand" => self.detail_expanded = !self.detail_expanded,
            "settings_section" => {
                if self.settings_section == id {
                    self.settings_section.clear()
                } else {
                    self.settings_section = id.to_owned()
                }
            }
            "compact"
            | "show_completed"
            | "open_task_sidebar"
            | "pin_details"
            | "notifications"
            | "hide_notification_text" => {
                let setting = match op {
                    "compact" => &mut self.local_cfg.compact,
                    "open_task_sidebar" => &mut self.local_cfg.open_task_sidebar,
                    "pin_details" => &mut self.local_cfg.pin_details,
                    "show_completed" => &mut self.local_cfg.show_completed,
                    "notifications" => &mut self.local_cfg.notifications,
                    _ => &mut self.local_cfg.hide_notification_text,
                };
                *setting = !*setting;
                self.store.save_local_settings(&self.local_cfg);
                if matches!(op, "compact" | "show_completed") {
                    self.layout = None;
                }
            }
            "timezone" => {
                let zone = self.field(14, cx).trim().to_owned();
                if zone.is_empty() || notifications::valid_zone(&zone) {
                    self.local_cfg.timezone = zone;
                    self.store.save_local_settings(&self.local_cfg);
                    self.message.clear();
                    self.settings_section = "general".into();
                } else {
                    self.message = format!("HINA-DESK13 {}", self.t(229));
                }
            }
            "shared_project" if self.session.is_some() => {
                self.act("project", win, cx);
                self.draft["shareAfter"] = json!(true);
            }
            "section_menu" => {
                if id != self.view {
                    self.act(&format!("nav:{id}"), win, cx);
                }
                self.project_menu_open = true;
            }
            "toggle_group" => {
                if !self.collapsed_groups.remove(id) {
                    self.collapsed_groups.insert(id.to_owned());
                }
                self.layout = None;
            }
            "add_to" => self.open_task_in(Some(id), win, cx),
            "reschedule_today" => self.reschedule_today(cx),
            "menu_settings" => self.act("settings", win, cx),
            "menu_project" => self.act("project", win, cx),
            "menu_trash" => self.act("nav:trash", win, cx),
            "sidebar_menu" => {
                self.sidebar_menu = !self.sidebar_menu;
            }
            "toggle_sidebar" => self.sidebar_hidden = !self.sidebar_hidden,
            "detail_section" => {
                if self.detail_section == id {
                    self.detail_section.clear()
                } else {
                    self.detail_section = id.to_owned()
                }
            }
            "nav" => {
                self.quick_add_mode = false;
                self.focus_handle.focus(win, cx);
                if content_width(win) <= NARROW {
                    self.sidebar_hidden = true;
                }
                self.view = id.to_owned();
                self.screen = "list".into();
                self.selected_task_id = None;
                self.detail_text = None;
                self.find = Default::default();
                self.view_options = Default::default();
                self.search_open = false;
                self.search_input = None;
                self.search.clear();
                self.task_list.scroll_to(Default::default());
                self.layout = None;
                self.inputs.clear();
                self.message.clear();
            }
            "open_search" => {
                if self.screen != "list" {
                    self.back();
                }
                self.search_open = true;
                if content_width(win) <= NARROW {
                    self.sidebar_hidden = true;
                }
                let hint = self.t(430).to_owned();
                let input = cx.new(|cx| InputState::new(win, cx).placeholder(hint));
                cx.subscribe_in(&input, win, |h, input, ev: &InputEvent, _, cx| {
                    if h.search_open && matches!(ev, InputEvent::Change) {
                        h.find_changed(input.read(cx).value().as_ref(), cx);
                    }
                })
                .detach();
                input.read(cx).focus_handle(cx).focus(win, cx);
                self.search_input = Some(input);
                self.find_changed("", cx);
            }
            "search_results" => {
                self.act("close_search", win, cx);
                self.search = id.trim().to_lowercase();
                self.view_options = Default::default();
            }
            "close_search" => {
                self.search_open = false;
                self.find = Default::default();
                self.search_input = None;
                self.search.clear();
                self.focus_handle.focus(win, cx);
            }
            "toggle_sort_menu" => {
                self.sort_menu_open = !self.sort_menu_open;
                self.project_menu_open = false;
                if self.sort_menu_open {
                    self.view_options.open();
                }
            }
            "toggle_project_menu" => {
                self.project_menu_open = !self.project_menu_open;
                self.sort_menu_open = false;
            }
            "new_task" => self.open_new_task(win, cx),
            "toggle_collapse" => {
                if !self.collapsed_projects.remove(id) {
                    self.collapsed_projects.insert(id.to_owned());
                }
            }
            "back" => {
                if self.screen == "list" && !self.leave_detail(cx) {
                    cx.notify();
                    return;
                }
                self.back();
                self.focus_handle.focus(win, cx);
            }
            "discard_detail" => {
                self.quick_add_mode = false;
                self.back();
                self.focus_handle.focus(win, cx);
            }
            "close_detail" => {
                if !self.leave_detail(cx) {
                    return;
                }
                self.quick_add_mode = false;
                self.focus_handle.focus(win, cx);
                self.resizing_detail = false;
                self.selected_task_id = None;
                self.detail_text = None;
                self.preview = None;
                self.inputs.clear();
            }
            "sync" => self.sync(cx),
            "settings" => {
                self.open_settings(win, cx);
                self.focus_handle.focus(win, cx);
            }
            "toggle_seed" => self.show_seed = !self.show_seed,
            "theme" => {
                self.local_cfg.theme = id.to_owned();
                self.store.save_local_settings(&self.local_cfg);
                self.dark = Self::apply_theme(&self.local_cfg.theme, win, cx);
            }
            "lang" => {
                self.local_cfg.language = id.to_owned();
                self.store.save_local_settings(&self.local_cfg);
            }
            "icon_style" => {
                let style = if id == "round" { "round" } else { "square" };
                self.local_cfg.icon_style = style.to_owned();
                self.store.save_local_settings(&self.local_cfg);
                let bytes = if style == "round" {
                    icons::APP_ICON_ROUND
                } else {
                    icons::APP_ICON_SQUARE
                };
                desktop_env::install_user_icon(bytes);
            }
            "toggle_archived_section" => {
                self.archived_open = !self.archived_open;
            }
            "toggle_projects_section" => {
                self.local_cfg.projects_open = !self.local_cfg.projects_open;
                self.store.save_local_settings(&self.local_cfg);
            }
            "toggle_tags_section" => {
                self.local_cfg.tags_open = !self.local_cfg.tags_open;
                self.store.save_local_settings(&self.local_cfg);
            }
            "toggle_task_collapse" => {
                let is_date_view = self.search.is_empty()
                    && matches!(self.view.as_str(), "today" | "tomorrow" | "next");
                if is_date_view {
                    if !self.expanded_date_tasks.remove(id) {
                        self.expanded_date_tasks.insert(id.to_owned());
                    }
                } else if !self.collapsed_tasks.remove(id) {
                    self.collapsed_tasks.insert(id.to_owned());
                }
            }
            "toggle_all_subtasks" => {
                let is_date_view = self.search.is_empty()
                    && matches!(self.view.as_str(), "today" | "tomorrow" | "next");
                let parent_ids: Vec<String> = rows(&self.state, "tasks")
                    .iter()
                    .filter(|t| t["deleted"] != true && !txt(t, "parent").is_empty())
                    .map(|t| txt(t, "parent").to_owned())
                    .collect::<HashSet<_>>()
                    .into_iter()
                    .collect();
                if is_date_view {
                    let any_closed = parent_ids
                        .iter()
                        .any(|pid| !self.expanded_date_tasks.contains(pid));
                    if any_closed {
                        for pid in parent_ids {
                            self.expanded_date_tasks.insert(pid);
                        }
                    } else {
                        self.expanded_date_tasks.clear();
                    }
                } else {
                    let any_collapsed = parent_ids
                        .iter()
                        .any(|pid| self.collapsed_tasks.contains(pid));
                    if any_collapsed {
                        self.collapsed_tasks.clear();
                    } else {
                        for pid in parent_ids {
                            self.collapsed_tasks.insert(pid);
                        }
                    }
                }
            }
            "toggle_task_show_all_subs" => {
                if !self.show_all_subtasks_tasks.remove(id) {
                    self.show_all_subtasks_tasks.insert(id.to_owned());
                }
            }
            "toggle_detail_subtasks" => {
                self.detail_subtasks_open = !self.detail_subtasks_open;
                if self.detail_subtasks_open
                    && let Some(input) = self.inputs.get(10)
                {
                    input.read(cx).focus_handle(cx).focus(win, cx);
                }
            }
            "toggle_detail_parent_picker" => {
                self.detail_parent_picker_open = !self.detail_parent_picker_open;
            }
            "dismiss_local_migration" => {
                self.local_migration_dismissed = true;
            }
            "migrate_local" if !self.busy && self.session.is_some() => {
                let local = self.store.load("local");
                let mut s = (*self.state).clone();
                let (ap, at) = match migrate_local_to_account(&local, &mut s, Some(&self.store.1)) {
                    Ok(n) => n,
                    Err(e) => {
                        self.message = e;
                        cx.notify();
                        return;
                    }
                };
                if at > 0 || ap > 0 {
                    if self.save(s) {
                        self.local_migration_dismissed = true;
                        self.info_banner = format!("{}: {at} ({}: {ap})", self.t(134), self.t(132));
                        self.sync(cx);
                    }
                }
            }
            "retry_project" if !self.busy => {
                let mut s = (*self.state).clone();
                if let Some(drafts) = s["projectDrafts"].as_array_mut().filter(|v| !v.is_empty()) {
                    let item = drafts.remove(0);
                    apply(&mut s, item, true);
                    if self.save(s) {
                        self.sync(cx);
                    }
                }
            }
            "archive_project" => {
                let pid = self.view.clone();
                let mut s = (*self.state).clone();
                if let Some(p) = s["projects"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .find(|p| p["id"] == pid)
                {
                    let archived = p["archived"] != true;
                    if self.state["id"] == "local" {
                        p["archived"] = json!(archived);
                        if self.save(s) && archived {
                            self.view = "today".into();
                        }
                    } else {
                        self.confirmed(
                            vec![(
                                "PATCH",
                                format!("projects/{pid}"),
                                Some(json!({"archived":archived})),
                            )],
                            cx,
                        );
                    }
                }
            }
            "restore_project" => {
                if self.state["id"] != "local" {
                    self.confirmed(
                        vec![("POST", format!("projects/{id}/restore"), Some(json!({})))],
                        cx,
                    );
                } else {
                    let mut s = (*self.state).clone();
                    let group = rows(&s, "projects")
                        .iter()
                        .find(|p| p["id"] == id)
                        .and_then(|p| p["trashGroup"].as_str())
                        .map(str::to_owned);
                    for key in ["projects", "tasks"] {
                        for row in s[key].as_array_mut().unwrap() {
                            if (key == "projects" && row["id"] == id)
                                || group.as_ref().is_some_and(|g| row["trashGroup"] == *g)
                            {
                                row["deleted"] = json!(false);
                                row.as_object_mut().unwrap().remove("trashGroup");
                            }
                        }
                    }
                    self.save(s);
                }
            }
            "purge_trash" | "purge_task" => {
                if self.state["id"] != "local" {
                    self.confirmed(
                        vec![if op == "purge_task" {
                            ("DELETE", format!("trash/{id}"), None)
                        } else {
                            ("POST", "trash/purge".into(), Some(json!({})))
                        }],
                        cx,
                    );
                } else {
                    let mut s = (*self.state).clone();
                    if op == "purge_trash" {
                        purge_trash_local(&mut s);
                    } else if !purge_task_local(&mut s, id) {
                        return;
                    }
                    self.save(s);
                }
            }
            "move_proj_up" | "move_proj_down" => {
                let target_shared = rows(&self.state, "projects")
                    .iter()
                    .find(|p| p["id"] == id)
                    .is_some_and(|p| self.project_is_shared(p));
                let target_parent = rows(&self.state, "projects")
                    .iter()
                    .find(|p| txt(p, "id") == id)
                    .map(|p| txt(p, "parent").to_owned())
                    .unwrap_or_default();
                let mut siblings: Vec<V> = rows(&self.state, "projects")
                    .iter()
                    .filter(|p| {
                        !is_hidden_project(&self.state, p)
                            && p["deleted"] != true
                            && p["archived"] != true
                            && txt(p, "parent") == target_parent
                            && self.project_is_shared(p) == target_shared
                    })
                    .cloned()
                    .collect();
                siblings.sort_by(|a, b| {
                    txt(a, "sortOrder")
                        .cmp(txt(b, "sortOrder"))
                        .then_with(|| txt(a, "name").cmp(txt(b, "name")))
                });
                if let Some(pos) = siblings.iter().position(|p| txt(p, "id") == id) {
                    let to = if op == "move_proj_up" {
                        pos.saturating_sub(1)
                    } else {
                        (pos + 1).min(siblings.len().saturating_sub(1))
                    };
                    if to != pos {
                        let moved = siblings.remove(pos);
                        siblings.insert(to, moved);
                        let mut updates = Vec::new();
                        let mut s = (*self.state).clone();
                        for (idx, p) in siblings.iter().enumerate() {
                            let pid = txt(p, "id").to_owned();
                            let ord = format!("{idx:04}");
                            updates.push((pid.clone(), ord.clone()));
                            if let Some(arr) = s["projects"].as_array_mut() {
                                if let Some(slot) = arr.iter_mut().find(|x| txt(x, "id") == pid) {
                                    slot["sortOrder"] = json!(ord);
                                }
                            }
                        }
                        if self.state["id"] == "local" {
                            self.save(s);
                        } else {
                            self.confirmed(
                                updates
                                    .into_iter()
                                    .map(|(pid, ord)| {
                                        (
                                            "PATCH",
                                            format!("projects/{pid}"),
                                            Some(json!({"sortOrder":ord})),
                                        )
                                    })
                                    .collect(),
                                cx,
                            );
                        }
                    }
                }
            }
            "user_color" => {
                if self.state["id"] == "local" {
                    let mut s = (*self.state).clone();
                    s["preferences"]["userColor"] = json!(id);
                    if self.save(s) {
                        self.user_color = id.to_owned()
                    }
                } else {
                    self.confirmed(
                        vec![("PATCH", "preferences".into(), Some(json!({"userColor":id})))],
                        cx,
                    );
                }
            }
            "regen_recovery_codes" if !self.busy => {
                if let Some(mut session) = self.session.clone() {
                    let code = self.field(13, cx).trim().to_owned();
                    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
                        self.message = format!("HINA-DESK17 {}", self.t(235));
                        cx.notify();
                        return;
                    }
                    let profile = txt(&self.state, "id").to_owned();
                    self.busy = true;
                    cx.spawn(async move |this, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move {
                                session.renew(&profile)?;
                                session.call("account/recovery-codes", &json!({"code": code}))
                            })
                            .await;
                        let _ = this.update(cx, |h, cx| {
                            h.busy = false;
                            match res {
                                Ok(r) => {
                                    let codes: Vec<&str> = r["recoveryCodes"]
                                        .as_array()
                                        .map(|a| a.iter().filter_map(V::as_str).collect())
                                        .unwrap_or_default();
                                    h.info_banner = format!("{} {}", h.t(114), codes.join("  "));
                                    h.load_account_extras(cx);
                                }
                                Err(e) => h.message = e,
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            "revoke_all_grants" if !self.busy => {
                if let Some(mut session) = self.session.clone() {
                    let profile = txt(&self.state, "id").to_owned();
                    self.busy = true;
                    cx.spawn(async move |this, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move {
                                session.renew(&profile)?;
                                session.call("grants", &json!({"revoke": true}))
                            })
                            .await;
                        let _ = this.update(cx, |h, cx| {
                            h.busy = false;
                            if let Err(e) = res {
                                h.message = e;
                            } else {
                                h.load_account_extras(cx);
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            "dismiss_undo" => self.undo_toast = None,
            "undo_last" => {
                if matches!(&self.last_undo, Some(LastUndo::Single(u)) if u.remote_repeat)
                    && (self.busy || !rows(&self.state, "pending").is_empty())
                {
                    self.message = if self.is_ru() {
                        "Дождись отправки повтора и повтори отмену"
                    } else {
                        "Wait for sync before undoing the repeat"
                    }
                    .into();
                    if !self.busy {
                        self.sync(cx);
                    }
                    cx.notify();
                    return;
                }
                if let Some(action) = self.last_undo.take() {
                    self.undo_toast = None;
                    let undo = match action {
                        LastUndo::Single(undo) => undo,
                        LastUndo::Today(batch) => {
                            self.undo_reschedule(batch, cx);
                            cx.notify();
                            return;
                        }
                    };
                    let Some(prev) = rows(&self.state, "tasks")
                        .iter()
                        .find(|t| t["id"] == undo.previous["id"])
                        .and_then(|current| undo.restore(current))
                    else {
                        self.message = format!("HINA-DESK12 {}", self.t(219));
                        cx.notify();
                        return;
                    };
                    if undo.remote_repeat {
                        if let Some(mut session) = self.session.clone() {
                            let tid = txt(&prev, "id").to_owned();
                            let profile = txt(&self.state, "id").to_owned();
                            self.busy = true;
                            cx.spawn(async move |this, cx| {
                                let res = cx
                                    .background_executor()
                                    .spawn(async move {
                                        session.renew(&profile)?;
                                        session.call_method(
                                            "POST",
                                            &format!("tasks/{tid}/undo"),
                                            Some(&json!({})),
                                        )
                                    })
                                    .await;
                                let _ = this.update(cx, |h, cx| {
                                    h.busy = false;
                                    match res {
                                        Ok(_) => h.sync(cx),
                                        Err(e) => h.message = e,
                                    }
                                    cx.notify();
                                });
                            })
                            .detach();
                        }
                    } else {
                        if self.state["id"] == "local"
                            && undo.field == "done"
                            && undo.previous["daily"] == true
                            && undo.previous["done"] != true
                        {
                            let mut s = (*self.state).clone();
                            if !undo_repeat(&mut s, &undo.previous) {
                                self.message = "HTTP 409".into();
                                cx.notify();
                                return;
                            }
                            apply(&mut s, undo.previous, false);
                            self.save(s);
                        } else {
                            self.apply_and_sync(prev, false, false, cx);
                        }
                    }
                }
            }
            "move_task_up" | "move_task_down" => self.reorder_task_to(id, op, cx),
            "autostart" => {
                let target = !self.autostart;
                match desktop_env::set_autostart(target) {
                    Ok(()) => self.autostart = target,
                    Err(e) => self.message = e,
                }
            }
            "sort" => {
                if self.state["id"] == "local" {
                    let mut s = (*self.state).clone();
                    s["preferences"]["sortMode"] = json!(id);
                    self.save(s);
                } else {
                    self.confirmed(
                        vec![("PATCH", "preferences".into(), Some(json!({"sortMode":id})))],
                        cx,
                    );
                }
            }
            "toggle_show_completed" => {
                if let Some(mut proj) = rows(&self.state, "projects")
                    .iter()
                    .find(|p| p["id"] == self.view)
                    .cloned()
                {
                    let next_val = proj["showCompleted"] != true;
                    proj["showCompleted"] = json!(next_val);
                    let mut s = (*self.state).clone();
                    if let Some(arr) = s["projects"].as_array_mut() {
                        if let Some(slot) = arr.iter_mut().find(|p| p["id"] == self.view) {
                            *slot = proj;
                        }
                    }
                    if self.state["id"] == "local" {
                        self.save(s);
                    } else {
                        self.confirmed(
                            vec![(
                                "PATCH",
                                format!("projects/{}", self.view),
                                Some(json!({"showCompleted":next_val})),
                            )],
                            cx,
                        );
                    }
                }
            }
            "add_mapping" => {
                let remote = self.field(7, cx).trim().to_owned();
                let local = self.field(8, cx).trim().to_owned();
                if !remote.is_empty() && !local.is_empty() {
                    self.local_cfg
                        .path_mappings
                        .push(PathMapping { remote, local });
                    self.store.save_local_settings(&self.local_cfg);
                    if self.inputs.len() > 8 {
                        self.inputs[7].update(cx, |i, cx| i.set_value("", win, cx));
                        self.inputs[8].update(cx, |i, cx| i.set_value("", win, cx));
                    }
                }
            }
            "del_mapping" => {
                if let Ok(idx) = id.parse::<usize>() {
                    if idx < self.local_cfg.path_mappings.len() {
                        self.local_cfg.path_mappings.remove(idx);
                        self.store.save_local_settings(&self.local_cfg);
                    }
                }
            }
            "save_bindings" => {
                let def_time = self.field(9, cx).trim().to_owned();
                if chrono::NaiveTime::parse_from_str(&def_time, "%H:%M").is_err() {
                    self.message = format!("HINA-DESK18 {}", self.t(236));
                    cx.notify();
                    return;
                }
                let mut s = (*self.state).clone();
                if !s["preferences"].is_object() {
                    s["preferences"] = json!({});
                }
                s["preferences"]["defaultReminderTime"] = json!(def_time);
                self.message.clear();
                if self.state["id"] == "local" {
                    if self.save(s) {
                        self.settings_section = "general".into();
                    }
                } else {
                    self.confirmed(
                        vec![(
                            "PATCH",
                            "preferences".into(),
                            Some(s["preferences"].clone()),
                        )],
                        cx,
                    );
                }
            }
            "bind_inbox" | "bind_date" => {
                if !active_binding(&self.state, id) {
                    return;
                }
                let mut s = (*self.state).clone();
                if !s["preferences"].is_object() {
                    s["preferences"] = json!({});
                }
                let key = if op == "bind_inbox" {
                    "inboxProject"
                } else {
                    "dateProject"
                };
                s["preferences"][key] = json!(id);
                if self.state["id"] == "local" {
                    self.save(s);
                } else {
                    self.confirmed(
                        vec![(
                            "PATCH",
                            "preferences".into(),
                            Some(s["preferences"].clone()),
                        )],
                        cx,
                    );
                }
            }
            "toggle_token_never" => {
                self.token_never_expires = !self.token_never_expires;
            }
            "toggle_token_all" => {
                self.token_all_projects = !self.token_all_projects;
            }
            "toggle_token_proj" => {
                if !self.token_project_ids.remove(id) {
                    self.token_project_ids.insert(id.to_owned());
                }
            }
            "toggle_token_perm" => {
                if !self.token_permissions.remove(id) {
                    self.token_permissions.insert(id.to_owned());
                }
            }
            "create_token" if !self.busy => {
                if let Some(mut session) = self.session.clone() {
                    let kind = id.to_owned();
                    let name = self.field(6, cx).trim().to_owned();
                    let profile = txt(&self.state, "id").to_owned();
                    let never = self.token_never_expires;
                    let custom_days: i64 = self
                        .field(12, cx)
                        .trim()
                        .parse::<i64>()
                        .ok()
                        .filter(|&d| (1..=365).contains(&d))
                        .unwrap_or(90);
                    let all_p = self.token_all_projects;
                    let proj_ids: Vec<String> = self.token_project_ids.iter().cloned().collect();
                    let perms: Vec<String> = self.token_permissions.iter().cloned().collect();
                    if !all_p && proj_ids.is_empty() {
                        self.message = "Select at least one project or All projects".into();
                        cx.notify();
                        return;
                    }
                    if perms.is_empty() {
                        self.message = "Select at least one permission".into();
                        cx.notify();
                        return;
                    }
                    self.busy = true;
                    cx.spawn(async move |this, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move {
                                session.renew(&profile)?;
                                let mut payload = json!({
                                    "kind": kind,
                                    "name": if name.is_empty() { kind.clone() } else { name },
                                    "allProjects": all_p,
                                    "permissions": perms,
                                });
                                if !all_p {
                                    payload["projectIds"] = json!(proj_ids);
                                }
                                if never {
                                    payload["neverExpires"] = json!(true);
                                } else {
                                    payload["expiresInDays"] = json!(custom_days);
                                }
                                session.call("grants", &payload)
                            })
                            .await;
                        let _ = this.update(cx, |h, cx| {
                            h.busy = false;
                            match res {
                                Ok(tok) => {
                                    h.info_banner = format!(
                                        "New {} token (copy now): {}",
                                        txt(&tok, "kind"),
                                        txt(&tok, "token")
                                    );
                                    h.load_account_extras(cx);
                                }
                                Err(e) => h.message = e,
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            "toggle_wh_all" => {
                self.wh_all_projects = !self.wh_all_projects;
            }
            "toggle_wh_proj" => {
                if !self.wh_project_ids.remove(id) {
                    self.wh_project_ids.insert(id.to_owned());
                }
            }
            "toggle_wh_event" => {
                if !self.wh_events.remove(id) {
                    self.wh_events.insert(id.to_owned());
                }
            }
            "create_webhook" if !self.busy => {
                if let Some(mut session) = self.session.clone() {
                    let name = self.field(10, cx).trim().to_owned();
                    let url_str = self.field(11, cx).trim().to_owned();
                    let profile = txt(&self.state, "id").to_owned();
                    let all_p = self.wh_all_projects;
                    let proj_ids: Vec<String> = self.wh_project_ids.iter().cloned().collect();
                    let events: Vec<String> = self.wh_events.iter().cloned().collect();
                    if name.is_empty() || url_str.is_empty() {
                        self.message = "Webhook name and URL required".into();
                        cx.notify();
                        return;
                    }
                    if !all_p && proj_ids.is_empty() {
                        self.message = "Select at least one project or All projects".into();
                        cx.notify();
                        return;
                    }
                    if events.is_empty() {
                        self.message = "Select at least one event".into();
                        cx.notify();
                        return;
                    }
                    let mut payload = json!({
                        "name": name,
                        "url": url_str,
                        "allProjects": all_p,
                        "events": events,
                    });
                    if !all_p {
                        payload["projectIds"] = json!(proj_ids);
                    }
                    self.busy = true;
                    cx.spawn(async move |this, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move {
                                session.renew(&profile)?;
                                session.call("webhooks", &payload)
                            })
                            .await;
                        let _ = this.update(cx, |h, cx| {
                            h.busy = false;
                            match res {
                                Ok(wh) => {
                                    h.info_banner = format!(
                                        "Webhook secret (copy now): {}",
                                        txt(&wh, "secret")
                                    );
                                    h.load_account_extras(cx);
                                }
                                Err(e) => h.message = e,
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            "delete_webhook" if !self.busy => {
                if let Some(mut session) = self.session.clone() {
                    let wid = id.to_owned();
                    let profile = txt(&self.state, "id").to_owned();
                    cx.spawn(async move |this, cx| {
                        let _ = cx
                            .background_executor()
                            .spawn(async move {
                                let _ = session.renew(&profile);
                                session.call_method("DELETE", &format!("webhooks/{wid}"), None)
                            })
                            .await;
                        let _ = this.update(cx, |h, cx| h.load_account_extras(cx));
                    })
                    .detach();
                }
            }
            "revoke_grant" if !self.busy => {
                if let Some(mut session) = self.session.clone() {
                    let gid = id.to_owned();
                    let profile = txt(&self.state, "id").to_owned();
                    cx.spawn(async move |this, cx| {
                        let _ = cx
                            .background_executor()
                            .spawn(async move {
                                let _ = session.renew(&profile);
                                session.call_method("DELETE", &format!("grants/{gid}"), None)
                            })
                            .await;
                        let _ = this.update(cx, |h, cx| h.load_account_extras(cx));
                    })
                    .detach();
                }
            }
            "revoke_session" if !self.busy => {
                if let Some(mut session) = self.session.clone() {
                    let sid = id.to_owned();
                    let profile = txt(&self.state, "id").to_owned();
                    cx.spawn(async move |this, cx| {
                        let _ = cx
                            .background_executor()
                            .spawn(async move {
                                let _ = session.renew(&profile);
                                session.call_method("DELETE", &format!("sessions/{sid}"), None)
                            })
                            .await;
                        let _ = this.update(cx, |h, cx| h.load_account_extras(cx));
                    })
                    .detach();
                }
            }
            "change_domain" => self.change_server_domain(cx),
            "login" => self.connect(cx),
            "logout" if !self.busy => {
                if let Some(session) = self.session.take() {
                    cx.background_executor()
                        .spawn(async move {
                            let _ = session.call("logout", &json!({}));
                        })
                        .detach();
                }
                self.reset_account_ui_state();
                self.store.select("local");
                self.navigation = Navigation::default();
                self.layout = None;
                self.state = std::sync::Arc::new(self.store.load("local"));
                self.view = "today".into();
                self.back();
            }
            "local" if !self.busy => {
                self.session = None;
                self.reset_account_ui_state();
                self.store.select("local");
                self.navigation = Navigation::default();
                self.layout = None;
                self.state = std::sync::Arc::new(self.store.load("local"));
                self.view = "today".into();
                self.back();
            }
            "open_url" => {
                let u = self.field(5, cx);
                if let Err(e) = links::open_web_url(&u) {
                    self.message = e;
                }
            }
            "open_file" => {
                let f = self.field(6, cx);
                if let Err(e) = links::open_resource(&f, &self.local_cfg.path_mappings) {
                    self.message = e;
                }
            }
            "paste_photo" if !self.busy => {
                if rows(&self.draft, "images").len() >= 100 {
                    self.message = "HINA-DESK05 Image limit reached (100)".into();
                    return;
                }
                let photos = self.store.1.clone();
                let profile = txt(&self.state, "id").to_owned();
                let task = self.draft["id"].clone();
                self.staging_photos += 1;
                cx.spawn(async move |this, cx| {
                    let res = cx
                        .background_executor()
                        .spawn(async move {
                            let bytes = desktop_env::read_clipboard_image()?;
                            photos.stage_bytes(&profile, &bytes)
                        })
                        .await;
                    let _ = this.update(cx, |h, cx| {
                        h.staging_photos -= 1;
                        if h.draft["id"] == task {
                            match res {
                                Ok(entry) => {
                                    let mut images = rows(&h.draft, "images").to_vec();
                                    images.push(entry);
                                    h.draft["images"] = json!(images);
                                    h.message.clear();
                                }
                                Err(e) => h.message = e,
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            "photos" if !self.busy => {
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: true,
                    prompt: Some("JPEG / PNG / WebP".into()),
                });
                let photos = self.store.1.clone();
                let profile = txt(&self.state, "id").to_owned();
                let task = self.draft["id"].clone();
                let space = 100usize.saturating_sub(rows(&self.draft, "images").len());
                self.staging_photos += 1;
                cx.spawn(async move |this, cx| {
                    let paths = rx
                        .await
                        .ok()
                        .and_then(|v| v.ok())
                        .flatten()
                        .unwrap_or_default();
                    let result = cx
                        .background_executor()
                        .spawn(async move { photos.stage(&profile, paths, space) })
                        .await;
                    let _ = this.update(cx, |h, cx| {
                        h.staging_photos -= 1;
                        if h.draft["id"] == task {
                            match result {
                                Ok(files) => {
                                    let mut images = rows(&h.draft, "images").to_vec();
                                    images.extend(files);
                                    h.draft["images"] = json!(images);
                                    h.message.clear();
                                }
                                Err(e) => h.message = e,
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            "viewphoto" if !self.busy => {
                let Some(item) = id
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| rows(&self.draft, "images").get(n))
                    .cloned()
                else {
                    return;
                };
                let photos = self.store.1.clone();
                let profile = txt(&self.state, "id").to_owned();
                let task = self.draft["id"].clone();
                let mut session = self.session.clone();
                self.busy = true;
                cx.spawn(async move |this, cx| {
                    let (result, session) = cx
                        .background_executor()
                        .spawn(async move {
                            let result = (|| {
                                if item.get("uploadId").is_some() {
                                    if let Some(s) = session.as_mut() {
                                        s.renew(&profile)?;
                                    }
                                }
                                photos.preview(session.as_ref(), &profile, &item, false)
                            })();
                            (result, session)
                        })
                        .await;
                    let _ = this.update(cx, |h, cx| {
                        h.busy = false;
                        h.session = session;
                        if h.draft["id"] == task {
                            match result {
                                Ok(image) => {
                                    h.preview = Some(image);
                                    h.message.clear();
                                }
                                Err(e) => h.message = e,
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            "removephoto" if !self.busy => {
                if let Some(index) = id
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n < rows(&self.draft, "images").len())
                {
                    self.draft["images"].as_array_mut().unwrap().remove(index);
                    self.preview = None;
                }
            }
            "ics" if !self.busy && !bound(&self.state, "inbox").is_empty() => {
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some("ICS".into()),
                });
                let origin = (self.screen.clone(), self.inputs.first().cloned());
                let profile = self.state["id"].clone();
                cx.spawn(async move |this, cx| {
                    let Ok(Ok(Some(files))) = rx.await else {
                        return;
                    };
                    let Some(path) = files.into_iter().next() else {
                        return;
                    };
                    let preview = cx
                        .background_executor()
                        .spawn(async move { ics::read(&path) })
                        .await;
                    let _ = this.update(cx, |h, cx| {
                        if profile != h.state["id"]
                            || h.screen != origin.0
                            || h.inputs.first() != origin.1.as_ref()
                            || h.selected_task_id.is_some()
                            || h.search_open
                        {
                            return;
                        }
                        h.back();
                        match preview {
                            Ok(p) => {
                                h.draft = p;
                                h.screen = "preview".into();
                            }
                            Err(e) => h.message = e,
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            "caldav" => {
                self.cancel_caldav();
                self.screen = "caldav".into();
                self.selected_task_id = None;
                self.detail_text = None;
                self.message.clear();
                let u_ph = self.t(123).to_owned();
                let user_ph = self.t(124).to_owned();
                let pw_ph = self.t(74).to_owned();
                self.fields(
                    &[
                        (&u_ph, "", false),
                        (&user_ph, "", false),
                        (&pw_ph, "", true),
                    ],
                    win,
                    cx,
                );
            }
            "caldav_cancel" => {
                self.cancel_caldav();
                self.message.clear();
            }
            "caldav_fetch" if !self.caldav_busy => {
                let url = self.field(0, cx).trim().to_owned();
                let user = self.field(1, cx).trim().to_owned();
                let pass = self.field(2, cx);
                // Clear password field immediately so secrets do not remain visible in the UI.
                if let Some(pw_inp) = self.inputs.get(2) {
                    pw_inp.update(cx, |s, cx| s.set_value("", win, cx));
                }
                let profile = self.state["id"].clone();
                let (tx, rx) = std::sync::mpsc::channel::<caldav::DavProgress>();
                let (res_tx, res_rx) = std::sync::mpsc::channel::<Result<V, String>>();
                let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                let cancel_bg = cancel.clone();
                self.caldav_busy = true;
                self.caldav_stage = self.t(191).to_owned();
                self.caldav_progress = None;
                self.caldav_tick = 0;
                self.caldav_started = Some(std::time::Instant::now());
                self.caldav_cancel = Some(cancel.clone());
                self.message.clear();
                std::thread::spawn(move || {
                    let res = caldav::fetch_preview_with_progress(
                        &url,
                        &user,
                        &pass,
                        Some(cancel_bg.as_ref()),
                        move |p| {
                            let _ = tx.send(p);
                        },
                    );
                    drop(pass);
                    let _ = res_tx.send(res);
                });
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(160))
                            .await;
                        let mut drained = Vec::new();
                        while let Ok(p) = rx.try_recv() {
                            drained.push(p);
                        }
                        let finished = match res_rx.try_recv() {
                            Ok(r) => Some(r),
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                Some(Err("HINA-DESK09 CalDAV worker stopped unexpectedly".into()))
                            }
                            Err(std::sync::mpsc::TryRecvError::Empty) => None,
                        };
                        let keep_going = this
                            .update(cx, |h, cx| {
                                if !h.caldav_busy
                                    || !h
                                        .caldav_cancel
                                        .as_ref()
                                        .is_some_and(|c| std::sync::Arc::ptr_eq(c, &cancel))
                                {
                                    return false;
                                }
                                for p in drained {
                                    let (label, prog) = h.format_dav_progress(p);
                                    h.caldav_stage = label;
                                    h.caldav_progress = prog;
                                }
                                h.caldav_tick = h.caldav_tick.wrapping_add(1);
                                if let Some(preview) = finished {
                                    h.caldav_busy = false;
                                    h.caldav_cancel = None;
                                    h.caldav_started = None;
                                    h.caldav_progress = None;
                                    h.caldav_stage.clear();
                                    if profile == h.state["id"] && h.screen == "caldav" {
                                        match preview {
                                            Ok(p) => {
                                                h.inputs.clear();
                                                h.draft = p;
                                                h.screen = "preview".into();
                                            }
                                            Err(e) if e == "cancelled" => {
                                                h.message.clear();
                                            }
                                            Err(e) => h.message = e,
                                        }
                                    }
                                    cx.notify();
                                    return false;
                                }
                                cx.notify();
                                true
                            })
                            .unwrap_or(false);
                        if !keep_going {
                            break;
                        }
                    }
                })
                .detach();
            }
            "import" if !can_import(&self.state) => {
                self.message = format!("HINA-DESK11 {}", self.t(211));
            }
            "import" => {
                let mut s = (*self.state).clone();
                let preview_draft = std::mem::take(&mut self.draft);
                let banner = if txt(&preview_draft, "source") == "caldav" {
                    let (ap, at) = caldav::include_grouped(&mut s, &preview_draft);
                    format!("{}: {at} ({}: {ap})", self.t(134), self.t(132))
                } else {
                    ics::include(&mut s, &preview_draft);
                    self.t(134).to_owned()
                };
                if self.save(s) {
                    self.back();
                    self.info_banner = banner;
                    self.view = "inbox".into();
                    self.sync(cx);
                } else {
                    self.draft = preview_draft;
                }
            }
            "copy" if !rows(&self.state, "drafts").is_empty() => {
                let mut s = (*self.state).clone();
                keep_copy(&mut s);
                if self.save(s) {
                    self.sync(cx);
                }
            }
            "share" => {
                self.screen = "share".into();
                self.selected_task_id = None;
                self.detail_text = None;
                self.member_target_actor = None;
                self.invite_color.clear();
                let me = txt(&self.state, "login");
                let existing = rows(&self.state, "projects")
                    .iter()
                    .find(|p| p["id"] == self.view)
                    .and_then(|p| p["members"].as_array())
                    .and_then(|ms| ms.iter().find(|m| txt(m, "login") == me))
                    .cloned()
                    .unwrap_or_else(|| {
                        json!({
                            "color": "",
                            "notifyCreate": true,
                            "notifyEdit": true,
                            "notifyDelete": true,
                            "notifyComplete": true,
                            "notifyComment": true,
                            "notifyInvite": true
                        })
                    });
                self.member_prefs_draft = existing;
                let ph = self.t(110).to_owned();
                self.fields(&[(&ph, "", false)], win, cx);
            }
            "invite_color" => {
                self.invite_color = id.to_owned();
            }
            "select_member_target" => {
                if let Some(m) = rows(&self.state, "projects")
                    .iter()
                    .find(|p| p["id"] == self.view)
                    .and_then(|p| p["members"].as_array())
                    .and_then(|ms| ms.iter().find(|m| txt(m, "id") == id))
                    .cloned()
                {
                    self.member_target_actor = Some(id.to_owned());
                    self.member_prefs_draft = m;
                }
            }
            "remove_member" if !self.busy => {
                if let Some(mut session) = self.session.clone() {
                    let request = json!({
                        "project": self.view,
                        "share": id,
                        "remove": true
                    });
                    let profile = txt(&self.state, "id").to_owned();
                    self.busy = true;
                    cx.spawn(async move |this, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move {
                                session.renew(&profile)?;
                                session.call("projects", &request)
                            })
                            .await;
                        let _ = this.update(cx, |h, cx| {
                            h.busy = false;
                            if let Err(e) = res {
                                h.message = e;
                            } else {
                                h.sync(cx);
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            "toggle_member_notify" => {
                let cur = self.member_prefs_draft[id].as_bool().unwrap_or(true);
                self.member_prefs_draft[id] = json!(!cur);
            }
            "member_color" => {
                self.member_prefs_draft["color"] = json!(id);
            }
            "member_role" => {
                if matches!(id, "editor" | "viewer") {
                    self.member_prefs_draft["role"] = json!(id);
                }
            }
            "save_member_prefs" if !self.busy => {
                if let Some(mut session) = self.session.clone() {
                    let pid = self.view.clone();
                    let mut body = self.member_prefs_draft.clone();
                    if let Some(actor_id) = &self.member_target_actor {
                        body["actor"] = json!(actor_id);
                    }
                    let profile = txt(&self.state, "id").to_owned();
                    self.busy = true;
                    cx.spawn(async move |this, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move {
                                session.renew(&profile)?;
                                session.call_method(
                                    "PATCH",
                                    &format!("projects/{pid}/member"),
                                    Some(&body),
                                )
                            })
                            .await;
                        let _ = this.update(cx, |h, cx| {
                            h.busy = false;
                            match res {
                                Ok(_) => {
                                    h.info_banner = h.t(225).to_owned();
                                    h.sync(cx);
                                }
                                Err(e) => h.message = e,
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            "invite" if !self.busy => {
                if let Some(mut session) = self.session.clone() {
                    let form = self.inputs.first().cloned();
                    let account = self.state["id"].clone();
                    let mut request = json!({
                        "project": self.view,
                        "share": self.field(0, cx),
                        "account": self.state["id"]
                    });
                    if !self.invite_color.is_empty() {
                        request["color"] = json!(self.invite_color);
                    }
                    self.busy = true;
                    cx.spawn(async move |this, cx| {
                        let profile = txt(&request, "account").to_owned();
                        let (r, session) = cx
                            .background_executor()
                            .spawn(async move {
                                let result = session
                                    .renew(&profile)
                                    .and_then(|_| session.call("projects", &request));
                                (result, session)
                            })
                            .await;
                        let _ = this.update(cx, |h, cx| {
                            h.busy = false;
                            if h.state["id"] != account {
                                return;
                            }
                            h.session = Some(session);
                            if let Err(e) = r {
                                h.message = e;
                            } else {
                                if h.screen == "share" && h.inputs.first() == form.as_ref() {
                                    h.back();
                                }
                                h.sync(cx);
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            "project" | "subproject" => {
                self.screen = op.into();
                self.selected_task_id = None;
                self.detail_text = None;
                self.draft = json!({"icon": "", "color": "#3584e4", "description": ""});
                self.emoji_query.clear();
                self.project_emoji_open = false;
                let name_ph = self.t(28).to_owned();
                let eq_ph = self.t(109).to_owned();
                let desc_ph = self.t(177).to_owned();
                self.fields(
                    &[
                        (&name_ph, "", false),
                        (&eq_ph, "", false),
                        (&desc_ph, "", false),
                    ],
                    win,
                    cx,
                );
            }
            "edit_project" => {
                if let Some(p) = rows(&self.state, "projects")
                    .iter()
                    .find(|p| p["id"] == self.view)
                    .cloned()
                {
                    self.screen = "edit_project".into();
                    self.selected_task_id = None;
                    self.detail_text = None;
                    let cur_name = txt(&p, "name").to_owned();
                    let cur_desc = txt(&p, "description").to_owned();
                    self.draft = p;
                    self.emoji_query.clear();
                    self.project_emoji_open = false;
                    let name_ph = self.t(28).to_owned();
                    let eq_ph = self.t(109).to_owned();
                    let desc_ph = self.t(177).to_owned();
                    self.fields(
                        &[
                            (&name_ph, &cur_name, false),
                            (&eq_ph, "", false),
                            (&desc_ph, &cur_desc, false),
                        ],
                        win,
                        cx,
                    );
                }
            }
            "delete_project" => {
                let pid = self.view.clone();
                if self.state["id"] != "local" {
                    self.confirmed(vec![("DELETE", format!("projects/{pid}"), None)], cx);
                    return;
                }
                let group = uid();
                let mut s = (*self.state).clone();
                let mut drop_projs: std::collections::HashSet<String> =
                    std::collections::HashSet::new();
                drop_projs.insert(pid.clone());
                loop {
                    let before = drop_projs.len();
                    for p in rows(&s, "projects") {
                        if drop_projs.contains(txt(p, "parent")) {
                            drop_projs.insert(txt(p, "id").to_owned());
                        }
                    }
                    if drop_projs.len() == before {
                        break;
                    }
                }
                if let Some(arr) = s["projects"].as_array_mut() {
                    for p in arr.iter_mut() {
                        if p["deleted"] != true && drop_projs.contains(txt(p, "id")) {
                            p["trashGroup"] = json!(group);
                            p["deleted"] = json!(true);
                        }
                    }
                }
                if let Some(arr) = s["tasks"].as_array_mut() {
                    for t in arr.iter_mut() {
                        if t["deleted"] != true && drop_projs.contains(txt(t, "project")) {
                            t["trashGroup"] = json!(group);
                            t["deleted"] = json!(true);
                        }
                    }
                }
                self.save(s);
                self.view = "today".into();
                self.back();
            }
            "emoji_picker" => self.project_emoji_open = !self.project_emoji_open,
            "emoji_switch" => {
                if txt(&self.draft, "icon").is_empty() {
                    self.draft["icon"] = json!("🚀");
                } else {
                    self.draft["icon"] = json!("");
                    self.project_emoji_open = false;
                }
            }
            "emoji_group" => {
                if let Ok(g) = id.parse::<usize>() {
                    self.emoji_group = g;
                    self.emoji_query.clear();
                }
            }
            "emoji_search" => {
                self.emoji_query = self.field(1, cx);
            }
            "pick_emoji" => {
                self.draft["icon"] = json!(id);
                self.project_emoji_open = false;
            }
            "proj_color" => {
                self.draft["color"] = json!(id);
            }
            "create_project" => {
                let name = self.field(0, cx).trim().to_owned();
                if !matches!(name.as_str(), "" | "date" | "inbox") {
                    let icon = txt(&self.draft, "icon").to_owned();
                    let color = txt(&self.draft, "color").to_owned();
                    let description = self.field(2, cx).trim().to_owned();
                    if self.screen == "edit_project" {
                        let pid = txt(&self.draft, "id").to_owned();
                        if self.state["id"] != "local" {
                            let body = json!({"name":name,"icon":icon,"color":color,"description":description});
                            self.confirmed(
                                vec![("PATCH", format!("projects/{pid}"), Some(body))],
                                cx,
                            );
                            return;
                        }
                        let mut s = (*self.state).clone();
                        if let Some(arr) = s["projects"].as_array_mut() {
                            if let Some(slot) = arr.iter_mut().find(|p| p["id"] == pid) {
                                slot["name"] = json!(name);
                                slot["icon"] = json!(icon);
                                slot["color"] = json!(color);
                                slot["description"] = json!(description);
                            }
                        }
                        if self.save(s) {
                            self.back();
                        }
                    } else {
                        let mut p = json!({
                            "id": uid(),
                            "name": name,
                            "icon": icon,
                            "color": color,
                            "description": description
                        });
                        if self.screen == "subproject" {
                            p["parent"] = json!(self.view);
                        }
                        let share = self.draft["shareAfter"] == true;
                        let pid = txt(&p, "id").to_owned();
                        if self.apply_and_sync(p, true, true, cx) && share {
                            self.view = pid;
                            self.act("share", win, cx);
                        }
                    }
                }
            }
            "edit" => {
                if let Some(t) = rows(&self.state, "tasks")
                    .iter()
                    .find(|t| t["id"] == id)
                    .cloned()
                {
                    self.open_task_detail(t, win, cx);
                }
            }
            "check" | "trash" => {
                if self.selected_task_id.as_deref() == Some(id) && !self.leave_detail(cx) {
                    cx.notify();
                    return;
                }
                if let Some(mut t) = rows(&self.state, "tasks")
                    .iter()
                    .find(|t| t["id"] == id)
                    .cloned()
                {
                    if op == "check" && t["daily"] == true && t["done"] == true {
                        return;
                    }
                    let prev = t.clone();
                    let was_online_recurring = op == "check"
                        && t["daily"] == true
                        && t["done"] != true
                        && self.session.is_some();
                    let key = if op == "check" { "done" } else { "deleted" };
                    t[key] = json!(t[key] != true);
                    let undo = Undo {
                        previous: prev,
                        field: key,
                        expected: t[key].clone(),
                        remote_repeat: was_online_recurring,
                    };
                    let was_selected = self.selected_task_id.as_deref() == Some(id);
                    if self.apply_and_sync(t, false, was_selected, cx) {
                        self.show_undo(LastUndo::Single(undo), cx);
                    }
                }
            }
            "add_reminder" => {
                let d_val = self.field(7, cx).trim().parse::<u64>().unwrap_or(0);
                let h_val = self.field(8, cx).trim().parse::<u64>().unwrap_or(0);
                let m_val = self.field(9, cx).trim().parse::<u64>().unwrap_or(0);
                let mins = d_val
                    .saturating_mul(1440)
                    .saturating_add(h_val.saturating_mul(60))
                    .saturating_add(m_val);
                if mins <= 5_256_000 {
                    let mut list: Vec<u64> = self.draft["reminders"]
                        .as_array()
                        .map(|a| a.iter().filter_map(V::as_u64).collect())
                        .unwrap_or_default();
                    if list.len() < 20 && !list.contains(&mins) {
                        list.push(mins);
                        list.sort_unstable();
                        self.draft["reminders"] = json!(list);
                        self.draft["offset"] = json!(list[0].to_string());
                    }
                }
            }
            "del_reminder" => {
                if let Ok(target_m) = id.parse::<u64>() {
                    let mut list: Vec<u64> = self.draft["reminders"]
                        .as_array()
                        .map(|a| a.iter().filter_map(V::as_u64).collect())
                        .unwrap_or_default();
                    list.retain(|&m| m != target_m);
                    if list.is_empty() {
                        if let Some(o) = self.draft.as_object_mut() {
                            o.remove("reminders");
                        }
                        self.draft["offset"] = json!("");
                        for i in 7..=9 {
                            self.inputs[i].update(cx, |field, cx| field.set_value("", win, cx));
                        }
                    } else {
                        self.draft["reminders"] = json!(list);
                        self.draft["offset"] = json!(list[0].to_string());
                    }
                }
            }
            "reparent" => {
                if id.is_empty() {
                    if let Some(o) = self.draft.as_object_mut() {
                        o.remove("parent");
                    }
                } else {
                    self.draft["parent"] = json!(id);
                }
            }
            "rec_nth" => {
                let mut rec = self.draft["recurrence"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                rec.insert("monthlyMode".into(), json!("nth_weekday"));
                if let Ok(n) = id.parse::<i8>() {
                    rec.insert("nth".into(), json!(n));
                }
                rec.entry("weekday").or_insert_with(|| json!("MO"));
                self.draft["recurrence"] = V::Object(rec);
            }
            "rec_nth_wd" => {
                let mut rec = self.draft["recurrence"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                rec.insert("monthlyMode".into(), json!("nth_weekday"));
                rec.entry("nth").or_insert_with(|| json!(1));
                rec.insert("weekday".into(), json!(id));
                self.draft["recurrence"] = V::Object(rec);
            }
            "rec_bymonth" => {
                if let Ok(m) = id.parse::<u64>() {
                    let mut rec = self.draft["recurrence"]
                        .as_object()
                        .cloned()
                        .unwrap_or_default();
                    let mut list: Vec<u64> = rec
                        .get("byMonth")
                        .and_then(V::as_array)
                        .map(|a| a.iter().filter_map(V::as_u64).collect())
                        .unwrap_or_default();
                    if let Some(pos) = list.iter().position(|&x| x == m) {
                        list.remove(pos);
                    } else {
                        list.push(m);
                        list.sort_unstable();
                    }
                    if list.is_empty() {
                        rec.remove("byMonth");
                    } else {
                        rec.insert("byMonth".into(), json!(list));
                    }
                    self.draft["recurrence"] = V::Object(rec);
                }
            }
            "pick" => self.draft["project"] = json!(id),
            "priority" => self.draft["priority"] = json!(id.parse::<u8>().unwrap_or(4)),
            "task_color" => self.draft["color"] = json!(id),
            "quick_day" => {
                let val = match id {
                    "today" => day(0),
                    "tomorrow" => day(1),
                    _ => String::new(),
                };
                self.draft["day"] = json!(val.clone());
                if let Some(inp) = self.inputs.get(1) {
                    inp.update(cx, |s, cx| s.set_value(val, win, cx));
                }
            }
            "md_toggle" => self.md_preview = !self.md_preview,
            "repeat" => {
                self.draft["daily"] = json!(!id.is_empty());
                self.draft["repeat"] = json!(id);
                if id.is_empty() {
                    self.draft.as_object_mut().unwrap().remove("recurrence");
                } else {
                    let mut rec = self.draft["recurrence"]
                        .as_object()
                        .cloned()
                        .unwrap_or_default();
                    rec.entry("mode").or_insert_with(|| json!("scheduled"));
                    rec.insert("freq".into(), json!(id));
                    rec.entry("interval").or_insert_with(|| json!(1));
                    self.draft["recurrence"] = V::Object(rec);
                }
            }
            "rec_mode" => {
                let mut rec = self.draft["recurrence"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                rec.insert("mode".into(), json!(id));
                self.draft["recurrence"] = V::Object(rec);
            }
            "rec_monthly" => {
                let mut rec = self.draft["recurrence"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                rec.insert("monthlyMode".into(), json!(id));
                self.draft["recurrence"] = V::Object(rec);
            }
            "rec_wd" => {
                let mut rec = self.draft["recurrence"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                let mut list: Vec<String> = rec
                    .get("byWeekday")
                    .and_then(V::as_array)
                    .map(|a| a.iter().filter_map(V::as_str).map(str::to_owned).collect())
                    .unwrap_or_default();
                if let Some(pos) = list.iter().position(|w| w == id) {
                    list.remove(pos);
                } else {
                    list.push(id.to_owned());
                }
                rec.insert("byWeekday".into(), json!(list));
                self.draft["recurrence"] = V::Object(rec);
            }
            "child" | "dropchild" => {
                if let Some(child_orig) = rows(&self.state, "tasks")
                    .iter()
                    .find(|t| txt(t, "id") == id)
                    .cloned()
                {
                    let mut updated = child_orig;
                    if op == "dropchild" {
                        updated["deleted"] = json!(true);
                    } else if updated["daily"] == true && updated["done"] == true {
                        return;
                    } else {
                        updated["done"] = json!(updated["done"] != true);
                    }
                    self.apply_and_sync(updated, false, false, cx);
                }
            }
            "openchild" => {
                if !self.leave_detail(cx) {
                    return;
                }
                if let Some(child_orig) = rows(&self.state, "tasks")
                    .iter()
                    .find(|t| txt(t, "id") == id)
                    .cloned()
                {
                    self.open_task_detail(child_orig, win, cx);
                    self.force_pane = true;
                }
            }
            "keep_adding" => self.keep_adding = !self.keep_adding,
            "save" | "save_footer" => {
                if txt(&self.original_task, "title").is_empty() {
                    let project = txt(&self.draft, "project").to_owned();
                    self.save_detail(cx);
                    if self.keep_adding && self.selected_task_id.is_none() {
                        self.open_task_in(Some(&project), win, cx);
                    } else {
                        self.finish_quick_add(cx);
                    }
                } else if self.leave_detail(cx) {
                    self.back()
                }
            }
            _ => (),
        }
        cx.notify();
    }

    fn btn(
        &self,
        key: &str,
        label: impl Into<SharedString>,
        active: bool,
        pal: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let k = key.to_string();
        div()
            .id(SharedString::from(k.clone()))
            .flex_shrink_0()
            .cursor_pointer()
            .rounded_lg()
            .px_3()
            .py_1p5()
            .text_size(px(15.))
            .border_1()
            .border_color(rgb(if active { pal.accent } else { pal.border }))
            .bg(rgb(if active { pal.active_bg } else { pal.card_bg }))
            .text_color(rgb(if active { pal.accent } else { pal.ink }))
            .hover(move |x| x.bg(rgb(pal.card_hover)))
            .child(label.into())
            .on_click(cx.listener(move |h, _, w, cx| h.act(&k, w, cx)))
    }

    fn emoji_btn(
        &self,
        key: &str,
        em: &str,
        size_px: f32,
        active: bool,
        pal: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let k = key.to_string();
        div()
            .id(SharedString::from(k.clone()))
            .flex_shrink_0()
            .w(px(38.))
            .h(px(38.))
            .cursor_pointer()
            .rounded_lg()
            .border_1()
            .border_color(rgb(if active { pal.accent } else { pal.border }))
            .bg(rgb(if active { pal.active_bg } else { pal.card_bg }))
            .flex()
            .items_center()
            .justify_center()
            .hover(move |x| x.bg(rgb(pal.card_hover)))
            .child(emoji_span(em.to_owned(), size_px))
            .on_click(cx.listener(move |h, _, w, cx| h.act(&k, w, cx)))
    }

    fn icon_btn(
        &self,
        key: &str,
        icon_path: &'static str,
        size_px: f32,
        color: u32,
        pal: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let k = key.to_string();
        div()
            .id(SharedString::from(k.clone()))
            .flex_shrink_0()
            .size(px(34.))
            .rounded(px(7.))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |x| x.bg(rgb(pal.card_hover)))
            .child(icons::icon(icon_path, size_px, color))
            .on_click(cx.listener(move |h, _, w, cx| h.act(&k, w, cx)))
    }
}

impl Render for Hina {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = self.pal();
        let now = day(0);
        let next = day(1);
        let viewport = content_width(window);
        let narrow = viewport <= NARROW;
        if self.narrow != narrow {
            self.sidebar_hidden = narrow;
            self.narrow = narrow;
        }
        let show_sidebar = !self.sidebar_hidden;
        let width = window::sidebar_width(viewport, self.local_cfg.sidebar_width);
        let corners = gpui_component::window_corner_radii(window, cx);
        let side_space = if show_sidebar && !narrow { width } else { 0. };
        let pinned = if self.local_cfg.open_task_sidebar
            && self.local_cfg.pin_details
            && (!self.detail_expanded || self.selected_task_id.is_none())
        {
            pinned_width(viewport, side_space, self.local_cfg.detail_width)
        } else {
            None
        };
        let detail_width = pinned.unwrap_or_else(|| {
            if self.detail_expanded {
                viewport
            } else {
                self.local_cfg.detail_width.clamp(350., 660.).min(viewport)
            }
        });
        let center_width = viewport - side_space - pinned.unwrap_or_default();
        let dialog = !matches!(self.screen.as_str(), "list" | "settings");
        self.navigation
            .refresh(&self.state, &now, &next, self.local_cfg.show_completed);
        let sidebar = (show_sidebar && !narrow).then(|| {
            self.render_sidebar(pal, width, cx)
                .rounded_tl(corners.top_left)
                .rounded_bl(corners.bottom_left)
        });

        let cur_project = (self.project_menu_open || self.screen == "share")
            .then(|| {
                rows(&self.state, "projects")
                    .iter()
                    .find(|p| p["id"] == self.view)
                    .cloned()
            })
            .flatten();
        let sort_mode = self.state["preferences"]["sortMode"]
            .as_str()
            .unwrap_or("manual")
            .to_owned();

        let mut center = column()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_0()
            .bg(rgb(pal.main_bg))
            .when(!show_sidebar || narrow, |d| {
                d.rounded_tl(corners.top_left)
                    .rounded_bl(corners.bottom_left)
            })
            .when(pinned.is_none(), |d| {
                d.rounded_tr(corners.top_right)
                    .rounded_br(corners.bottom_right)
            })
            .child(self.toolbar(window, center_width, cx));

        if let Some(task) = rows(&self.state, "drafts").first() {
            center = center.child(
                row()
                    .p_2()
                    .rounded_xl()
                    .bg(rgb(pal.card_bg))
                    .border_1()
                    .border_color(rgb(pal.border))
                    .child(div().flex_1().text_sm().child(format!(
                        "{} · {}",
                        self.t(104),
                        txt(task, "title")
                    )))
                    .child(self.btn("copy", self.t(105).to_owned(), true, pal, cx)),
            );
        }
        if self.session.is_some()
            && !self.local_migration_dismissed
            && self.screen == "list"
            && self.local_count > 0
        {
            let cnt = self.local_count;
            center = center.child(
                row()
                    .p_2()
                    .rounded_xl()
                    .bg(rgb(pal.card_bg))
                    .border_1()
                    .border_color(rgb(pal.accent))
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .child(format!("{}: {cnt}", self.t(158))),
                    )
                    .child(self.btn("migrate_local", self.t(157).to_owned(), true, pal, cx))
                    .child(self.btn("dismiss_local_migration", "×", false, pal, cx)),
            );
        }
        if let Some(project) = rows(&self.state, "projectDrafts").first() {
            let label = if self.is_ru() {
                "Повторить создание проекта"
            } else {
                "Retry creating project"
            };
            center = center.child(self.btn(
                "retry_project",
                format!("{label} · {}", txt(project, "name")),
                true,
                pal,
                cx,
            ));
        }
        if !self.info_banner.is_empty() {
            center = center.child(
                div()
                    .p_2()
                    .rounded_xl()
                    .bg(rgb(pal.active_bg))
                    .text_sm()
                    .text_color(rgb(pal.accent))
                    .child(self.info_banner.clone()),
            );
        }
        if !self.message.is_empty()
            && (self.selected_task_id.is_none() || self.inline_active())
            && self.screen == "list"
        {
            center = center.child(
                div()
                    .text_sm()
                    .text_color(rgb(pal.danger))
                    .child(self.message.clone()),
            );
        }

        if self.view == "tags" && self.search.is_empty() {
            let mut tags = column()
                .id("labels")
                .flex_1()
                .px(px(24. + ((center_width - 864.) / 2.).max(0.)))
                .overflow_y_scroll()
                .child(
                    row()
                        .h(px(42.))
                        .pl(px(6.))
                        .gap(px(6.))
                        .child(sidebar::filter_icon("tags", self.dark))
                        .child(
                            div()
                                .text_size(px(23.))
                                .font_weight(FontWeight::BOLD)
                                .child(self.t(214).to_owned()),
                        ),
                );
            if self.navigation.tags.is_empty() {
                tags = tags.child(self.t(222).to_owned());
            }
            for (tag, n) in &self.navigation.tags {
                tags = tags.child(
                    self.drawer_row(
                        &format!("nav:tag:{tag}"),
                        false,
                        Some(*n),
                        row()
                            .child(icons::icon("icons/tag.svg", 16., pal.muted))
                            .child(div().flex_1().truncate().child(tag.clone())),
                        cx,
                    ),
                );
            }
            center = center.child(tags);
        } else {
            center = center.child(self.planner(pal, &now, &next, &sort_mode, center_width, cx));
            if self.undo_toast.is_some()
                && let Some(undo) = &self.last_undo
            {
                let w = (center_width - 106.).clamp(170., 420.);
                center = center.child(
                    row()
                        .absolute()
                        .occlude()
                        .left(px(((center_width - w) / 2.)
                            .min(center_width - w - 82.)
                            .max(8.)))
                        .bottom(px(18.))
                        .w(px(w))
                        .h(px(46.))
                        .pl_4()
                        .pr_2()
                        .rounded_full()
                        .shadow_lg()
                        .bg(rgb(pal.ink))
                        .text_color(rgb(pal.main_bg))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_sm()
                                .child(undo.title().to_owned()),
                        )
                        .child(
                            div()
                                .id("undo-last")
                                .px_2()
                                .py_1()
                                .cursor_pointer()
                                .rounded_full()
                                .hover(|v| v.bg(rgba(0x88888844)))
                                .font_weight(FontWeight::BOLD)
                                .child(self.t(142).to_owned())
                                .on_click(cx.listener(|h, _, w, cx| h.act("undo_last", w, cx))),
                        )
                        .child(
                            div()
                                .id("dismiss-undo")
                                .cursor_pointer()
                                .p_1()
                                .rounded_full()
                                .hover(|v| v.bg(rgba(0x88888844)))
                                .child(icons::icon("icons/x.svg", 14., pal.main_bg))
                                .on_click(cx.listener(|h, _, w, cx| h.act("dismiss_undo", w, cx))),
                        ),
                );
            }
            // Floating task capture
            if !bound(&self.state, "inbox").is_empty()
                && !matches!(self.view.as_str(), "trash" | "completed")
            {
                center = center.child(
                    div()
                        .id("fab-new-task")
                        .occlude()
                        .absolute()
                        .bottom(px(if narrow { 18. } else { 26. }))
                        .right(px(if narrow { 18. } else { 26. }))
                        .size(px(48.))
                        .rounded_full()
                        .bg(rgb(pal.accent))
                        .shadow_sm()
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|v| v.bg(rgb(0x4995ed)))
                        .child(icons::icon("icons/plus-large.svg", 16., 0xffffff))
                        .on_click(cx.listener(|h, _, w, cx| {
                            cx.stop_propagation();
                            h.act("new_task", w, cx)
                        })),
                );
            }

            if self.sort_menu_open {
                let menu = self.view_options_menu(pal, cx);
                center = center
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .id("close-actions")
                            .occlude()
                            .on_click(cx.listener(|h, _, _, cx| {
                                h.sort_menu_open = false;
                                h.project_menu_open = false;
                                cx.notify();
                            })),
                    )
                    .child(menu);
            }

            // Floating Project overflow (⋮) dropdown menu
            if self.project_menu_open {
                let mut menu = column()
                    .id("project-menu")
                    .occlude()
                    .max_h(px(
                        (f32::from(window.viewport_size().height) - 100.).max(156.)
                    ))
                    .overflow_y_scroll()
                    .absolute()
                    .top(px(43.))
                    .right(px(10.))
                    .w(px(210.))
                    .p_1p5()
                    .gap(px(2.))
                    .rounded_xl()
                    .bg(rgb(pal.card_bg))
                    .border_1()
                    .border_color(rgb(pal.border))
                    .shadow_lg();

                menu = menu.child(self.btn(
                    "toggle_all_subtasks",
                    self.t(340).to_owned(),
                    false,
                    pal,
                    cx,
                ));
                if let Some(proj) = &cur_project {
                    if proj["shared"] != true && !self.local_cfg.show_completed {
                        let showing = proj["showCompleted"] == true;
                        menu =
                            menu.child(
                                div()
                                    .id("pm-toggle-done")
                                    .w_full()
                                    .px_2p5()
                                    .py_1p5()
                                    .rounded_lg()
                                    .cursor_pointer()
                                    .text_sm()
                                    .hover(move |s| s.bg(rgb(pal.card_hover)))
                                    .child(if showing {
                                        self.t(18).to_owned()
                                    } else {
                                        self.t(17).to_owned()
                                    })
                                    .on_click(cx.listener(|h, _, w, cx| {
                                        h.act("toggle_show_completed", w, cx)
                                    })),
                            );
                    }
                    let is_arch = proj["archived"] == true;
                    menu = menu.child(
                        div()
                            .id("pm-archive-proj")
                            .w_full()
                            .px_2p5()
                            .py_1p5()
                            .rounded_lg()
                            .cursor_pointer()
                            .text_sm()
                            .hover(move |s| s.bg(rgb(pal.card_hover)))
                            .child(if is_arch {
                                self.t(139).to_owned()
                            } else {
                                self.t(138).to_owned()
                            })
                            .on_click(cx.listener(|h, _, w, cx| h.act("archive_project", w, cx))),
                    );
                    for (key, lbl_id, danger) in [
                        ("edit_project", 21, false),
                        ("subproject", 19, false),
                        ("share", 20, false),
                        ("delete_project", 22, true),
                    ] {
                        if key == "share" && self.session.is_none() {
                            continue;
                        }
                        let k = key.to_string();
                        menu = menu.child(
                            div()
                                .id(SharedString::from(format!("pm-{key}")))
                                .w_full()
                                .px_2p5()
                                .py_1p5()
                                .rounded_lg()
                                .cursor_pointer()
                                .text_sm()
                                .text_color(rgb(if danger { pal.danger } else { pal.ink }))
                                .hover(move |s| s.bg(rgb(pal.card_hover)))
                                .child(self.t(lbl_id).to_owned())
                                .on_click(cx.listener(move |h, _, w, cx| h.act(&k, w, cx))),
                        );
                    }
                }
                center = center
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .id("close-actions")
                            .occlude()
                            .on_click(cx.listener(|h, _, _, cx| {
                                h.sort_menu_open = false;
                                h.project_menu_open = false;
                                cx.notify();
                            })),
                    )
                    .child(menu);
            }
        }
        let has_selection = self.screen == "list" && self.selected_task_id.is_some();
        let quick =
            has_selection && !self.force_pane && txt(&self.original_task, "title").is_empty();
        let has_detail = has_selection && !quick && !self.inline_active();
        let mut modal = None;
        if dialog {
            let screen_title = match self.screen.as_str() {
                "project" => self.t(326),
                "subproject" => self.t(19),
                "edit_project" => self.t(21),
                "share" => self.t(111),
                "preview" if txt(&self.draft, "source") == "caldav" => "CalDAV",
                "preview" => "ICS",
                _ => self.t(122),
            }
            .to_owned();
            let is_project = matches!(
                self.screen.as_str(),
                "project" | "subproject" | "edit_project"
            );
            let mut form = column()
                .id("modal-form")
                .overflow_y_scroll()
                .min_h_0()
                .flex_1()
                .px_4()
                .pb_4()
                .gap_3();
            if !self.message.is_empty() {
                form = form.child(
                    div()
                        .text_sm()
                        .text_color(rgb(pal.danger))
                        .child(self.message.clone()),
                );
            }
            if !is_project {
                for f in &self.inputs {
                    form = form.child(Input::new(f));
                }
            }
            let submit = match self.screen.as_str() {
                "caldav" => {
                    form = form.child(
                        div()
                            .text_sm()
                            .text_color(rgb(pal.muted))
                            .child(self.t(125).to_owned()),
                    );
                    if self.caldav_busy {
                        let elapsed = self
                            .caldav_started
                            .map(|t| t.elapsed().as_secs())
                            .unwrap_or(0);
                        let active_dot = self.caldav_tick % 3;
                        let mut dots = row().gap_1().flex_shrink_0();
                        for i in 0..3 {
                            dots = dots.child(div().w(px(6.)).h(px(6.)).rounded_full().bg(rgb(
                                if i == active_dot {
                                    pal.accent
                                } else {
                                    pal.border
                                },
                            )));
                        }
                        let bar = if let Some((done, total)) = self.caldav_progress {
                            let frac = ((done as f32) / (total.max(1) as f32)).clamp(0.08, 1.0);
                            div()
                                .relative()
                                .w_full()
                                .h(px(6.))
                                .rounded_full()
                                .bg(rgb(pal.border))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(frac))
                                        .rounded_full()
                                        .bg(rgb(pal.accent)),
                                )
                        } else {
                            let phase = (self.caldav_tick % 24) as f32 / 12.0;
                            let pos = if phase <= 1.0 { phase } else { 2.0 - phase };
                            div()
                                .relative()
                                .w_full()
                                .h(px(6.))
                                .rounded_full()
                                .bg(rgb(pal.border))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .bottom_0()
                                        .left(relative(pos * 0.68))
                                        .w(relative(0.32))
                                        .rounded_full()
                                        .bg(rgb(pal.accent)),
                                )
                        };
                        form = form.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .p_3()
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(pal.border))
                                .bg(rgb(pal.sidebar_bg))
                                .child(
                                    row()
                                        .w_full()
                                        .gap_2()
                                        .child(dots)
                                        .child(
                                            div()
                                                .flex_1()
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .child(self.caldav_stage.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(pal.muted))
                                                .child(format!("{elapsed} {}", self.t(200))),
                                        ),
                                )
                                .child(bar),
                        );
                    }
                    "caldav_fetch"
                }
                "preview" => {
                    form = form.child(
                        div().text_color(rgb(pal.muted)).child(
                            self.t(if can_import(&self.state) { 210 } else { 211 })
                                .to_owned(),
                        ),
                    );
                    let is_dav = txt(&self.draft, "source") == "caldav";
                    let dups = caldav::count_duplicates(&self.state, &self.draft);
                    let total_tasks = rows(&self.draft, "tasks").len();
                    let new_tasks = total_tasks.saturating_sub(dups);
                    let total_subs = rows(&self.draft, "tasks")
                        .iter()
                        .filter(|t| !txt(t, "parent").is_empty())
                        .count();
                    let skipped = self.draft["skipped"].as_u64().unwrap_or(0);
                    form = form.child(div().font_weight(FontWeight::BOLD).child(format!(
                        "{} · {}: {new_tasks} · {}: {total_subs} · {}: {dups} · {}: {skipped}",
                        if is_dav { "CalDAV" } else { "ICS" },
                        self.t(127),
                        self.t(128),
                        self.t(129),
                        self.t(130),
                    )));
                    if is_dav {
                        let lists = rows(&self.draft, "lists");
                        if lists.is_empty() {
                            form = form.child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(pal.muted))
                                    .child(self.t(133).to_owned()),
                            );
                        } else {
                            form = form.child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.t(132).to_owned()),
                            );
                            for l in lists {
                                form = form.child(div().text_sm().child(format!(
                                    "• {} — {}: {} / {}: {} / {}: {}",
                                    txt(l, "name"),
                                    self.t(127),
                                    rows(l, "tasks").len(),
                                    self.t(128),
                                    l["subtasks"].as_u64().unwrap_or(0),
                                    self.t(7),
                                    l["done"].as_u64().unwrap_or(0),
                                )));
                            }
                        }
                    }
                    let warns = rows(&self.draft, "warnings");
                    if !warns.is_empty() {
                        form = form.child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(pal.accent))
                                .child(self.t(131).to_owned()),
                        );
                        for w in warns.iter().take(12) {
                            if let Some(ws) = w.as_str() {
                                form = form.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(pal.muted))
                                        .child(format!("⚠ {ws}")),
                                );
                            }
                        }
                    }
                    for task in rows(&self.draft, "tasks").iter().take(15) {
                        form = form.child(div().text_sm().child(format!(
                            "{} {}  {}",
                            txt(task, "day"),
                            txt(task, "time"),
                            txt(task, "title")
                        )));
                    }
                    "import"
                }
                "share" => {
                    let mut inv_sw = row().flex_wrap().gap_1().child(
                        div()
                            .text_xs()
                            .text_color(rgb(pal.muted))
                            .child(self.t(186).to_owned()),
                    );
                    for hex in theme::COLOR_SWATCHES {
                        let active = self.invite_color == *hex;
                        let k = format!("invite_color:{hex}");
                        let mut dot = div()
                            .id(SharedString::from(k.clone()))
                            .w(px(20.))
                            .h(px(20.))
                            .rounded_full()
                            .cursor_pointer()
                            .border_2()
                            .border_color(rgb(if active { pal.ink } else { pal.border }))
                            .on_click(cx.listener(move |h, _, w, cx| h.act(&k, w, cx)));
                        if let Some(c) = theme::parse_hex_color(hex) {
                            dot = dot.bg(rgb(c));
                        } else {
                            dot = dot.bg(rgb(pal.card_bg));
                        }
                        inv_sw = inv_sw.child(dot);
                    }
                    form = form.child(inv_sw);
                    if let Some(proj) = &cur_project {
                        let members = proj["members"].as_array().cloned().unwrap_or_default();
                        let me = txt(&self.state, "login");
                        let is_owner = txt(proj, "owner")
                            == self.state["id"]
                                .as_str()
                                .and_then(|s| s.split_once('|').map(|x| x.1))
                                .unwrap_or("");
                        if !members.is_empty() {
                            form = form.child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(pal.muted))
                                    .child(self.t(159).to_owned()),
                            );
                            for m in members {
                                let mlogin = txt(&m, "login").to_owned();
                                let mid = txt(&m, "id").to_owned();
                                let mut mrow = row().justify_between().child(
                                    div()
                                        .text_sm()
                                        .child(format!("• {mlogin} ({})", txt(&m, "role"))),
                                );
                                if is_owner {
                                    let is_editing =
                                        self.member_target_actor.as_deref() == Some(mid.as_str());
                                    mrow = mrow.child(self.btn(
                                        &format!("select_member_target:{mid}"),
                                        self.t(182).to_owned(),
                                        is_editing,
                                        pal,
                                        cx,
                                    ));
                                    if mlogin != me {
                                        mrow = mrow.child(self.btn(
                                            &format!("remove_member:{mlogin}"),
                                            self.t(181).to_owned(),
                                            false,
                                            pal,
                                            cx,
                                        ));
                                    }
                                }
                                form = form.child(mrow);
                            }
                            let mut nt = row().flex_wrap().gap_1();
                            if is_owner && self.member_target_actor.is_some() {
                                let cur_role = txt(&self.member_prefs_draft, "role");
                                form = form.child(
                                    row()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(pal.muted))
                                                .child(self.t(190).to_owned()),
                                        )
                                        .child(self.btn(
                                            "member_role:editor",
                                            self.t(187).to_owned(),
                                            cur_role != "viewer",
                                            pal,
                                            cx,
                                        ))
                                        .child(self.btn(
                                            "member_role:viewer",
                                            self.t(188).to_owned(),
                                            cur_role == "viewer",
                                            pal,
                                            cx,
                                        )),
                                );
                            }
                            for (k, lid) in [
                                ("notifyCreate", 160),
                                ("notifyEdit", 161),
                                ("notifyDelete", 155),
                                ("notifyComplete", 162),
                                ("notifyComment", 163),
                                ("notifyInvite", 164),
                            ] {
                                let on = self.member_prefs_draft[k].as_bool().unwrap_or(true);
                                nt = nt.child(self.btn(
                                    &format!("toggle_member_notify:{k}"),
                                    format!("{} {}", if on { "☑" } else { "☐" }, self.t(lid)),
                                    on,
                                    pal,
                                    cx,
                                ));
                            }
                            let mut ms = row().flex_wrap().gap_1();
                            for hex in theme::COLOR_SWATCHES {
                                let active = txt(&self.member_prefs_draft, "color") == *hex;
                                let k = format!("member_color:{hex}");
                                let mut dot = div()
                                    .id(SharedString::from(k.clone()))
                                    .w(px(20.))
                                    .h(px(20.))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .border_2()
                                    .border_color(rgb(if active { pal.ink } else { pal.border }))
                                    .on_click(cx.listener(move |h, _, w, cx| h.act(&k, w, cx)));
                                if let Some(c) = theme::parse_hex_color(hex) {
                                    dot = dot.bg(rgb(c));
                                } else {
                                    dot = dot.bg(rgb(pal.card_bg));
                                }
                                ms = ms.child(dot);
                            }
                            form = form
                                .child(nt)
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(pal.muted))
                                        .child(self.t(165).to_owned()),
                                )
                                .child(ms)
                                .child(self.btn(
                                    "save_member_prefs",
                                    self.t(166).to_owned(),
                                    false,
                                    pal,
                                    cx,
                                ));
                        }
                    }
                    "invite"
                }
                _ => {
                    form = form.child(self.project_form(pal, cx));
                    "create_project"
                }
            };
            if submit == "caldav_fetch" && self.caldav_busy {
                form = form.child(
                    row()
                        .gap_2()
                        .child(
                            div()
                                .px_3()
                                .py_1()
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(pal.border))
                                .bg(rgb(pal.sidebar_bg))
                                .text_sm()
                                .text_color(rgb(pal.muted))
                                .child(self.t(197).to_owned()),
                        )
                        .child(self.btn("caldav_cancel", self.t(198).to_owned(), false, pal, cx)),
                );
            } else {
                let submit_label = match submit {
                    "caldav_fetch" => 126,
                    "create_project" if self.screen == "edit_project" => 67,
                    "create_project" => 422,
                    _ => 112,
                };
                form = form.child(
                    div()
                        .id("submit-dialog")
                        .flex_shrink_0()
                        .flex()
                        .justify_center()
                        .items_center()
                        .rounded_full()
                        .bg(rgb(pal.accent))
                        .text_color(rgb(0xffffff))
                        .font_weight(FontWeight::BOLD)
                        .h(px(38.))
                        .cursor_pointer()
                        .hover(|d| d.bg(rgb(0x4995ed)))
                        .child(self.t(submit_label).to_owned())
                        .on_click(cx.listener(move |h, _, w, cx| h.act(submit, w, cx))),
                );
            }
            modal = Some(
                column()
                    .w(px(if is_project { 450. } else { 550. }))
                    .max_w_full()
                    .h(px(if is_project { 500. } else { 600. }))
                    .max_h_full()
                    .rounded(px(18.))
                    .overflow_hidden()
                    .occlude()
                    .shadow_lg()
                    .bg(rgb(pal.detail_bg))
                    .child(self.modal_bar(screen_title, cx))
                    .child(form),
            );
        }

        let resizing = self.resizing_sidebar;
        let resize_handle = div()
            .id("sidebar-resize")
            .absolute()
            .left(px(width - 3.))
            .w(px(5.))
            .h_full()
            .flex_shrink_0()
            .cursor_col_resize()
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|h, _, _, cx| {
                    h.resizing_sidebar = true;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px(if resizing { 2. } else { 1. }))
                    .h_full()
                    .bg(rgb(if resizing {
                        pal.accent
                    } else if self.dark {
                        0x141414
                    } else {
                        pal.border
                    })),
            );

        let mut layout = div()
            .id("root-layout")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|h, ev: &KeyDownEvent, win, cx| {
                if ev.keystroke.modifiers.control
                    && ev.keystroke.key == "z"
                    && h.screen == "list"
                    && h.selected_task_id.is_none()
                    && !h.search_open
                {
                    h.act("undo_last", win, cx);
                    return;
                }
                if ev.keystroke.modifiers.control
                    && ev.keystroke.key == "f"
                    && h.screen == "list"
                    && h.selected_task_id.is_none()
                {
                    h.act("open_search", win, cx);
                    return;
                }
                if ev.keystroke.modifiers.control
                    && ev.keystroke.key == "n"
                    && h.screen == "list"
                    && !h.search_open
                {
                    h.act("new_task", win, cx);
                    return;
                }
                if ev.keystroke.key == "escape" {
                    if h.project_emoji_open && h.screen != "list" {
                        h.project_emoji_open = false;
                        cx.notify();
                        return;
                    }
                    if h.sidebar_menu || h.sort_menu_open || h.project_menu_open {
                        h.sidebar_menu = false;
                        h.sort_menu_open = false;
                        h.project_menu_open = false;
                        cx.notify();
                        return;
                    }
                    if h.screen == "settings" && !h.settings_section.is_empty() {
                        h.act(h.settings_parent(), win, cx)
                    } else if h.screen != "list" {
                        h.act("back", win, cx)
                    } else if h.selected_task_id.is_some() {
                        h.act("close_detail", win, cx)
                    } else if h.search_open || !h.search.is_empty() {
                        h.act("close_search", win, cx)
                    } else if h.narrow && !h.sidebar_hidden {
                        h.act("toggle_sidebar", win, cx);
                    } else if h.undo_toast.is_some() {
                        h.act("dismiss_undo", win, cx);
                    }
                    return;
                }
                if ev.keystroke.modifiers.alt && h.screen == "list" {
                    let sort_mode = h.state["preferences"]["sortMode"]
                        .as_str()
                        .unwrap_or("manual");
                    if sort_mode == "manual" && h.search.is_empty() {
                        if let Some(tid) = h.selected_task_id.clone() {
                            match ev.keystroke.key.as_str() {
                                "up" => h.act(&format!("move_task_up:{tid}"), win, cx),
                                "down" => h.act(&format!("move_task_down:{tid}"), win, cx),
                                _ => {}
                            }
                        }
                    }
                }
            }))
            .font_family("Cantarell")
            .text_size(px(16.))
            .flex()
            .flex_row()
            .size_full()
            .gap_0()
            .text_color(rgb(pal.ink))
            .bg(rgb(pal.main_bg))
            .rounded_tl(corners.top_left)
            .rounded_bl(corners.bottom_left)
            .rounded_tr(corners.top_right)
            .rounded_br(corners.bottom_right)
            .when_some(sidebar, |layout, sidebar| layout.child(sidebar))
            .child(center)
            .when_some(pinned, |layout, w| {
                layout.child(
                    div()
                        .w(px(w))
                        .flex_shrink_0()
                        .h_full()
                        .border_l_1()
                        .border_color(rgb(pal.border))
                        .bg(rgb(pal.detail_bg))
                        .rounded_tr(corners.top_right)
                        .rounded_br(corners.bottom_right)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(rgb(pal.muted))
                        .child(self.t(420).to_owned()),
                )
            })
            .when(show_sidebar && !narrow, |layout| {
                layout.child(resize_handle)
            })
            .when(show_sidebar && narrow, |l| {
                l.child(
                    div()
                        .id("close-nav")
                        .rounded_tl(corners.top_left)
                        .rounded_bl(corners.bottom_left)
                        .rounded_tr(corners.top_right)
                        .rounded_br(corners.bottom_right)
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(rgba(0x00000055))
                        .on_click(cx.listener(|h, _, w, cx| h.act("toggle_sidebar", w, cx))),
                )
                .child(
                    div().absolute().left_0().h_full().occlude().child(
                        self.render_sidebar(pal, width, cx)
                            .rounded_tl(corners.top_left)
                            .rounded_bl(corners.bottom_left),
                    ),
                )
            });

        if has_detail {
            if pinned.is_none() {
                layout = layout.child(
                    div()
                        .id("editor-shade")
                        .rounded_tl(corners.top_left)
                        .rounded_bl(corners.bottom_left)
                        .rounded_tr(corners.top_right)
                        .rounded_br(corners.bottom_right)
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(linear_gradient(
                            270.,
                            linear_color_stop(rgba(0x00000088), 0.),
                            linear_color_stop(rgba(0x00000000), 0.8),
                        ))
                        .on_click(cx.listener(|h, _, w, cx| h.act("close_detail", w, cx))),
                );
            }
            layout = layout
                .child(
                    column()
                        .id("editor")
                        .absolute()
                        .right_0()
                        .top_0()
                        .h_full()
                        .w(px(detail_width))
                        .on_drop(cx.listener(|h, paths: &ExternalPaths, _, cx| {
                            h.stage_dropped_photos(paths, cx)
                        }))
                        .gap_0()
                        .occlude()
                        .when(pinned.is_none(), |v| v.shadow_lg())
                        .border_l_1()
                        .border_color(rgb(pal.border))
                        .bg(rgb(pal.detail_bg))
                        .rounded_tr(corners.top_right)
                        .rounded_br(corners.bottom_right)
                        .when(!self.message.is_empty(), |v| {
                            v.child(
                                div()
                                    .p_2()
                                    .text_color(rgb(pal.danger))
                                    .child(self.message.clone()),
                            )
                        })
                        .child(self.render_detail_pane(pal, cx).flex_1().min_h_0().w_full())
                        .with_animation(
                            "slide-editor",
                            Animation::new(Duration::from_millis(180))
                                .with_easing(ease_out_quint()),
                            move |d, t| d.right(px((t - 1.) * detail_width)),
                        ),
                )
                .when(!self.detail_expanded, |v| {
                    v.child(
                        div()
                            .id("detail-resize")
                            .absolute()
                            .right(px(detail_width - 3.))
                            .w(px(6.))
                            .h_full()
                            .cursor_col_resize()
                            .hover(move |d| d.bg(rgb(pal.accent)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|h, _, _, cx| {
                                    h.resizing_detail = true;
                                    cx.notify();
                                }),
                            ),
                    )
                });
        } else if self.search_open || quick || self.screen == "settings" || modal.is_some() {
            let mut shade = div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p(px(12.))
                .occlude()
                .child(
                    div()
                        .id("dialog-backdrop")
                        .rounded_tl(corners.top_left)
                        .rounded_bl(corners.bottom_left)
                        .rounded_tr(corners.top_right)
                        .rounded_br(corners.bottom_right)
                        .absolute()
                        .inset_0()
                        .bg(rgba(0x00000066))
                        .on_click(cx.listener(move |h, _, w, cx| {
                            h.act(
                                if quick {
                                    "close_detail"
                                } else if h.search_open {
                                    "close_search"
                                } else {
                                    "back"
                                },
                                w,
                                cx,
                            )
                        })),
                );
            if self.search_open {
                shade = shade.child(self.render_find(pal, cx));
            } else if quick {
                shade = shade.child(
                    column()
                        .id("quick-add")
                        .min_h(px(320.))
                        .px(px(12.))
                        .pb(px(12.))
                        .w(px(550.))
                        .max_w_full()
                        .max_h_full()
                        .overflow_y_scroll()
                        .rounded(px(18.))
                        .occlude()
                        .shadow_lg()
                        .bg(rgb(pal.detail_bg))
                        .gap_0()
                        .child(self.modal_bar(self.t(224).to_owned(), cx))
                        .when(!self.message.is_empty(), |v| {
                            v.child(
                                div()
                                    .p_2()
                                    .text_color(rgb(pal.danger))
                                    .child(self.message.clone()),
                            )
                        })
                        .child(self.inline_editor(pal, cx)),
                );
            } else if let Some(dialog) = modal {
                shade = shade.child(dialog);
            } else {
                shade = shade.child(self.render_settings(pal, cx));
            }
            layout = layout.child(shade.with_animation(
                "dialog-fade",
                Animation::new(Duration::from_millis(155)),
                |d, t| d.opacity(t),
            ));
        }
        if self.resizing_detail || self.resizing_sidebar {
            layout = layout.child(
                div()
                    .id("resizing")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .cursor_col_resize()
                    .on_mouse_move(cx.listener(|h, ev: &MouseMoveEvent, win, cx| {
                        if h.resizing_detail {
                            let padding = gpui_component::window_paddings(win);
                            h.local_cfg.detail_width = f32::from(
                                win.viewport_size().width - padding.right - ev.position.x,
                            )
                            .clamp(350., 660.);
                            cx.notify();
                        }
                        if h.resizing_sidebar {
                            let w = window::sidebar_width(
                                content_width(win),
                                f32::from(
                                    ev.position.x - gpui_component::window_paddings(win).left,
                                ),
                            );
                            if (w - h.local_cfg.sidebar_width).abs() > 0.5 {
                                h.local_cfg.sidebar_width = w;
                                cx.notify();
                            }
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|h, _, _, cx| h.finish_resize(cx)),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|h, _, _, cx| h.finish_resize(cx)),
                    ),
            );
        }
        layout
    }
}

fn main() {
    let quick_add = std::env::args().any(|a| a == "--quick-add");
    use std::os::unix::{fs::PermissionsExt, net::UnixDatagram};
    let root = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{}/.local/share", std::env::var("HOME").unwrap()));
    let dir = std::path::Path::new(&root).join(DATA_DIR);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let lock = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("instance.lock"))
        .unwrap();
    let socket = dir.join("instance.sock");
    if lock.try_lock().is_err() {
        let _ = UnixDatagram::unbound().and_then(|s| s.send_to(&[quick_add as u8], socket));
        return;
    }
    let _ = std::fs::remove_file(&socket);
    let listener = UnixDatagram::bind(socket)
        .and_then(|s| {
            s.set_nonblocking(true)?;
            Ok(s)
        })
        .ok();
    gpui_platform::application()
        .with_assets(icons::HinaAssets)
        .run(move |cx| {
            gpui_component::init(cx);
            fonts::load_bundled_fonts(cx);
            Theme::global_mut(cx).font_family = "Cantarell".into();
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let cfg = Store::open().load_local_settings();
            let bounds = Bounds::centered(
                None,
                size(
                    px(cfg.window_width.clamp(360., 3840.)),
                    px(cfg.window_height.clamp(360., 2160.)),
                ),
                cx,
            );
            cx.open_window(
                WindowOptions {
                    app_id: Some(APP_ID.into()),
                    window_decorations: Some(WindowDecorations::Client),
                    window_background: WindowBackgroundAppearance::Transparent,
                    window_min_size: Some(size(px(360.), px(360.))),
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some(APP_NAME.into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |win, cx| {
                    let view = cx.new(|cx| {
                        if let Some(socket) = listener {
                            cx.spawn_in(win, async move |this: WeakEntity<Hina>, cx| {
                                loop {
                                    cx.background_executor()
                                        .timer(Duration::from_millis(300))
                                        .await;
                                    let mut request = [0];
                                    if socket.recv(&mut request).is_ok()
                                        && cx
                                            .update(|win, app| {
                                                win.activate_window();
                                                let _ = this.update(app, |h, cx| {
                                                    h.quick_add_mode = false;
                                                    if request[0] == 1
                                                        && h.screen == "list"
                                                        && !h.search_open
                                                        && h.selected_task_id.is_none()
                                                    {
                                                        h.open_new_task(win, cx);
                                                    }
                                                    cx.notify();
                                                });
                                            })
                                            .is_err()
                                    {
                                        break;
                                    }
                                }
                            })
                            .detach();
                        }
                        Hina::new(quick_add, win, cx)
                    });
                    let weak = view.downgrade();
                    win.on_window_should_close(cx, move |_, cx| {
                        weak.update(cx, |h, cx| h.leave_detail(cx)).unwrap_or(true)
                    });
                    cx.new(|cx| Root::new(view, win, cx))
                },
            )
            .detach();
            cx.activate(true);
        });
}

#[cfg(test)]
mod ui_tests {
    use super::{Undo, json, quick_add_finished, save_with_subtask, store};
    #[test]
    fn quick_add_exits_only_while_the_saved_window_is_idle() {
        assert!(quick_add_finished(true, false, "list", false, false));
        assert!(!quick_add_finished(false, false, "list", false, false));
        assert!(!quick_add_finished(true, true, "list", false, false));
        assert!(!quick_add_finished(true, false, "list", true, false));
        assert!(!quick_add_finished(true, false, "list", false, true));
        assert!(!quick_add_finished(true, false, "settings", false, false));
    }

    #[test]
    fn new_subtask_inherits_the_final_bound_project() {
        for (project, day, expected) in [("inbox", "2026-01-02", "date"), ("date", "", "inbox")] {
            let mut s = store::empty();
            save_with_subtask(
                &mut s,
                json!({"id":"p","project":project,"title":"P","day":day,"priority":2}),
                "C",
            );
            let tasks = store::rows(&s, "tasks");
            assert_eq!(tasks.len(), 2);
            assert!(
                tasks
                    .iter()
                    .all(|t| t["project"] == expected && t["day"] == day && t["priority"] == 2)
            );
            assert_eq!(tasks[1]["parent"], "p");
        }
    }

    #[test]
    fn undo_completion_preserves_concurrent_changes() {
        let undo = Undo {
            previous: json!({"id":"a","title":"old"}),
            field: "done",
            expected: json!(true),
            remote_repeat: false,
        };
        let latest = json!({"id":"a","done":true,"title":"new","rev":12});
        let restored = undo.restore(&latest).unwrap();
        assert_eq!(
            restored,
            json!({"id":"a","done":false,"title":"new","rev":12})
        );
        assert!(undo.restore(&restored).is_none());
        assert!(
            undo.restore(&json!({"id":"a","done":true,"deleted":true}))
                .is_none()
        );
    }
    #[test]
    fn undo_move_requires_the_expected_project() {
        let undo = Undo {
            previous: json!({"id":"a","project":"p"}),
            field: "project",
            expected: json!("q"),
            remote_repeat: false,
        };
        assert!(undo.restore(&json!({"id":"a","project":"r"})).is_none());
        assert!(undo.restore(&json!({"id":"b","project":"q"})).is_none());
        assert_eq!(
            undo.restore(&json!({"id":"a","project":"q","tag":"x"}))
                .unwrap()["tag"],
            "x"
        );
    }
}
