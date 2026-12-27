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
mod repeats;
mod store;
mod theme;
mod vault;

use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_component::{
    Root, Theme, ThemeMode,
    input::{Input, InputEvent, InputState},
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
            .font_family("Roboto")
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
    ("next", "📆", 5),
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

fn parse_monthly_days_input(raw: &str) -> Result<Vec<i8>, String> {
    let mut out = Vec::new();
    for tok in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let d: i8 = tok
            .parse()
            .map_err(|_| "HINA-DESK04 Invalid monthly day".to_owned())?;
        if d != -1 && !(1..=31).contains(&d) {
            return Err("HINA-DESK04 Monthly days must be 1..31 or -1".into());
        }
        if !out.contains(&d) {
            out.push(d);
        }
    }
    Ok(out)
}

fn parse_monthly_weekdays_input(raw: &str) -> Result<Vec<V>, String> {
    let mut out = Vec::new();
    for tok in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let up = tok.to_ascii_uppercase();
        if !up.is_ascii() || up.len() < 3 {
            return Err("HINA-DESK04 Use format like 1FR,3FR,-1MO".into());
        }
        let (n_str, wd) = up.split_at(up.len() - 2);
        let n: i8 = n_str
            .parse()
            .map_err(|_| "HINA-DESK04 Use format like 1FR,3FR,-1MO".to_owned())?;
        if n == 0 || !(-5..=5).contains(&n) || !WEEKDAYS.contains(&wd) {
            return Err("HINA-DESK04 Use format like 1FR,3FR,-1MO".into());
        }
        out.push(json!({"nth": n, "weekday": wd}));
    }
    Ok(out)
}

fn format_reminder_mins(mins: u64) -> String {
    if mins == 0 {
        return "0m".into();
    }
    if mins % 1440 == 0 {
        return format!("{}d", mins / 1440);
    }
    if mins % 60 == 0 {
        return format!("{}h", mins / 60);
    }
    format!("{mins}m")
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
struct TaskLayout {
    ordered: Vec<(usize, usize, bool)>,
    title_by_id: std::collections::HashMap<String, usize>,
    child_counts: std::collections::HashMap<String, (usize, usize)>,
    hidden_sub_counts: std::collections::HashMap<String, usize>,
    has_children_set: HashSet<String>,
    member_colors: std::collections::HashMap<(String, String), u32>,
    is_flat_view: bool,
    is_date_view: bool,
    is_manual: bool,
}
struct Hina {
    dark: bool,
    navigation: Navigation,
    sidebar_hidden: bool,
    sidebar_menu: bool,
    resizing_detail: bool,
    detail_section: String,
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
    sort_menu_open: bool,
    project_menu_open: bool,
    resizing_sidebar: bool,
    // Persistent search input (shown only when search_open == true)
    search_input: Option<Entity<InputState>>,
    reparent_input: Option<Entity<InputState>>,
    reparent_query: String,
    focus_handle: FocusHandle,
    // Dynamic inputs for active detail / modal / settings forms
    inputs: Vec<Entity<InputState>>,
    message: String,
    info_banner: String,
    last_undo: Option<Undo>,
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
                        if notifications::reminders(std::sync::Arc::make_mut(&mut h.state)) {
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

        let search_ph = catalog.get(lang_pref, 1).to_owned();
        let search_input = cx.new(|cx| InputState::new(win, cx).placeholder(search_ph));

        cx.subscribe_in(&search_input, win, |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. }) {
                this.search = input.read(cx).value().trim().to_lowercase();
                cx.notify();
            }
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

        let initial_user_color = state["preferences"]["userColor"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let mut app = Self {
            dark,
            navigation: Navigation::default(),
            sidebar_hidden: false,
            sidebar_menu: false,
            resizing_detail: false,
            detail_section: String::new(),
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
            local_cfg,
            catalog,
            state: std::sync::Arc::new(state),
            screen: "list".into(),
            view: "today".into(),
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
            sort_menu_open: false,
            project_menu_open: false,
            resizing_sidebar: false,
            search_input: Some(search_input),
            reparent_input: Some(reparent_input),
            reparent_query: String::new(),
            focus_handle,
            inputs: vec![],
            message: String::new(),
            info_banner: String::new(),
            last_undo: None,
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
        let theme = Theme::global_mut(cx);
        theme.font_family = "Roboto".into();
        theme.font_size = px(17.);
        dark
    }

    fn pal(&self) -> Palette {
        if self.dark { theme::DARK } else { theme::LIGHT }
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
        self.draft = V::Null;
        self.preview = None;
        self.selected_task_id = None;
        self.token_project_ids.clear();
        self.wh_project_ids.clear();
        self.search.clear();
        self.search_open = false;
        self.reparent_query.clear();
        self.collapsed_projects.clear();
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
        self.inputs
            .get(i)
            .map(|inp| inp.read(cx).value().to_string())
            .unwrap_or_default()
    }

    fn save(&mut self, s: V) -> bool {
        if !self.store.save_edit(&self.state, &s) {
            self.message = "HINA-DESK01 SQLite write failed".into();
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
        let d = match self.view.as_str() {
            "today" => day(0),
            "tomorrow" | "next" => day(1),
            _ => String::new(),
        };
        let project = if rows(&self.state, "projects")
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
                            notifications::events(&mut updated, &reply, ru);
                            if let Some(c) = updated["preferences"]["userColor"].as_str() {
                                h.user_color = c.to_owned();
                            }
                            if unchanged {
                                if !h.store.save_blob(&profile, bytes) {
                                    h.message = "HINA-DESK01 SQLite write failed".into();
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
        let total = txt(&b, "offset").parse::<u32>().ok();
        let r_days = total.map(|m| (m / 1440).to_string()).unwrap_or_default();
        let r_hours = total
            .map(|m| ((m % 1440) / 60).to_string())
            .unwrap_or_default();
        let r_mins = total.map(|m| (m % 60).to_string()).unwrap_or_default();
        let rec_interval = b["recurrence"]["interval"]
            .as_u64()
            .map(|n| n.to_string())
            .unwrap_or_else(|| "1".into());
        let rec_end = b["recurrence"]["endDate"].as_str().unwrap_or("").to_owned();
        let rec_max = b["recurrence"]["maxCount"]
            .as_u64()
            .map(|n| n.to_string())
            .unwrap_or_default();
        let tags_str = task_tags(&b).join(", ");
        let title_ph = self.t(223).to_owned();
        let day_ph = self.t(30).to_owned();
        let time_ph = self.t(31).to_owned();
        let desc_ph = self.t(52).to_owned();
        let tags_ph = self.t(57).to_owned();
        let url_ph = self.t(58).to_owned();
        let file_ph = self.t(59).to_owned();
        let d_ph = self.t(36).to_owned();
        let h_ph = self.t(37).to_owned();
        let m_ph = self.t(38).to_owned();
        let sub_ph = self.t(56).to_owned();
        let img_ph = self.t(64).to_owned();
        let cmt_ph = self.t(66).to_owned();
        let int_ph = self.t(47).to_owned();
        let end_ph = self.t(50).to_owned();
        let max_ph = self.t(51).to_owned();
        let mdays_ph = self.t(148).to_owned();
        let mwds_ph = self.t(149).to_owned();
        let zone_ph = self.t(178).to_owned();
        let mdays_val = b["recurrence"]["monthlyDays"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(V::as_i64)
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        let mwds_val = b["recurrence"]["monthlyWeekdays"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|o| Some(format!("{}{}", o["nth"].as_i64()?, txt(o, "weekday"))))
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();

        self.fields(
            &[
                (&title_ph, txt(&b, "title"), false),      // 0
                (&day_ph, txt(&b, "day"), false),          // 1
                (&time_ph, txt(&b, "time"), false),        // 2
                (&desc_ph, txt(&b, "description"), false), // 3
                (&tags_ph, &tags_str, false),              // 4
                (&url_ph, txt(&b, "url"), false),          // 5
                (&file_ph, txt(&b, "fileUrl"), false),     // 6
                (&d_ph, &r_days, false),                   // 7
                (&h_ph, &r_hours, false),                  // 8
                (&m_ph, &r_mins, false),                   // 9
                (&sub_ph, "", false),                      // 10
                (&img_ph, "", false),                      // 11
                (&cmt_ph, "", false),                      // 12
                (&int_ph, &rec_interval, false),           // 13
                (&end_ph, &rec_end, false),                // 14
                (&max_ph, &rec_max, false),                // 15
                (&mdays_ph, &mdays_val, false),            // 16
                (&mwds_ph, &mwds_val, false),              // 17
                (&zone_ph, txt(&b, "zone"), false),        // 18
            ],
            win,
            cx,
        );
        self.draft = b;
    }

    fn open_settings(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.screen = "settings".into();
        self.selected_task_id = None;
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
        self.cancel_caldav();
        self.preview = None;
        self.screen = "list".into();
        self.selected_task_id = None;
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
            .filter(|p| p["shared"] == true || p["showCompleted"] == true)
            .map(|p| txt(p, "id"))
            .collect();
        let mut visible: Vec<&V> = rows(&self.state, "tasks")
            .iter()
            .filter(|t| {
                matches_view_indexed(
                    t,
                    &self.view,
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
                self.message = "HINA-DESK04 Reminder exceeds 10 years".into();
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
            if zone_str.len() > 64
                || !zone_str
                    .bytes()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'/' | b'_' | b'+' | b'-'))
            {
                self.message = "HINA-DESK04 Invalid timezone name".into();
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
                    Err(e) => {
                        self.message = e;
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
                    Err(e) => {
                        self.message = e;
                        cx.notify();
                        return;
                    }
                }
            }
            if !end_date.is_empty() {
                if end_date.parse::<chrono::NaiveDate>().is_err() {
                    self.message = "HINA-DESK04 Invalid recurrence end date".into();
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

        if b["day"] != self.draft["day"] {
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
            self.message = "HINA-DESK04 Check title, date (YYYY-MM-DD), and time (HH:mm)".into();
            cx.notify();
            return;
        }
        if !sub_title.is_empty() && sub_title.len() <= 2000 {
            let mut s = (*self.state).clone();
            let mut child = json!({
                "id": uid(),
                "project": b["project"],
                "parent": parent_for_new_sub,
                "title": sub_title,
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
            apply(&mut s, b, false);
            apply(&mut s, child, false);
            if !self.save(s) {
                cx.notify();
                return;
            }
            self.back();
            self.sync(cx);
        } else if !self.apply_and_sync(b, false, true, cx) {
            return;
        }
        if let Some(record) = move_undo {
            self.last_undo = Some(record);
        }
        if self.quick_add_mode {
            let wait_online = self.session.is_some();
            if wait_online {
                cx.spawn(async move |_, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(1200))
                        .await;
                    let _ = cx.update(|cx| cx.quit());
                })
                .detach();
            } else {
                cx.quit();
            }
        }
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

    fn act(&mut self, a: &str, win: &mut Window, cx: &mut Context<Self>) {
        if a != "sidebar_menu" {
            self.sidebar_menu = false;
        }
        let (op, id) = a.split_once(':').unwrap_or((a, ""));
        if !matches!(op, "toggle_sort_menu" | "toggle_project_menu") {
            self.sort_menu_open = false;
            self.project_menu_open = false;
        }
        match op {
            "menu_settings" => self.act("settings", win, cx),
            "menu_project" => self.act("project", win, cx),
            "menu_trash" => self.act("nav:trash", win, cx),
            "sidebar_menu" => {
                self.sidebar_menu = !self.sidebar_menu;
            }
            "labels" => {
                self.back();
                self.view = "tags".to_owned();
                self.search.clear();
                self.search_open = false;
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
                self.view = id.to_owned();
                self.screen = "list".into();
                self.selected_task_id = None;
                self.search_open = false;
                self.search.clear();
                if let Some(si) = &self.search_input {
                    si.update(cx, |s, cx| s.set_value("", win, cx));
                }
                self.inputs.clear();
                self.message.clear();
            }
            "open_search" => {
                if self.screen != "list" {
                    self.back();
                }
                self.search_open = true;
            }
            "close_search" => {
                self.search_open = false;
                self.search.clear();
                if let Some(si) = &self.search_input {
                    si.update(cx, |s, cx| s.set_value("", win, cx));
                }
            }
            "toggle_sort_menu" => {
                self.sort_menu_open = !self.sort_menu_open;
                self.project_menu_open = false;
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
            "back" => self.back(),
            "close_detail" => {
                self.selected_task_id = None;
                self.preview = None;
                self.inputs.clear();
            }
            "sync" => self.sync(cx),
            "settings" => {
                self.search_open = false;
                self.search.clear();
                self.open_settings(win, cx);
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
                    } else {
                        let ids = descendant_ids(&s, id);
                        s["tasks"].as_array_mut().unwrap().retain(|t| {
                            t["deleted"] != true
                                || (t["id"] != id && !ids.iter().any(|d| t["id"] == *d))
                        });
                    }
                    let surviving: HashSet<_> = rows(&s, "tasks")
                        .iter()
                        .map(|t| txt(t, "id").to_owned())
                        .collect();
                    for t in s["tasks"].as_array_mut().unwrap() {
                        if !surviving.contains(txt(t, "parent")) {
                            t.as_object_mut().unwrap().remove("parent");
                        }
                    }
                    self.save(s);
                }
            }
            "move_proj_up" | "move_proj_down" => {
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
                        self.message = "HINA-DESK04 Enter 6-digit TOTP code".into();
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
            "undo_last" => {
                if self.last_undo.as_ref().is_some_and(|u| u.remote_repeat)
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
                if let Some(undo) = self.last_undo.take() {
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
                    self.message = "HINA-DESK04 Time must be HH:mm".into();
                    cx.notify();
                    return;
                }
                let mut s = (*self.state).clone();
                if !s["preferences"].is_object() {
                    s["preferences"] = json!({});
                }
                s["preferences"]["defaultReminderTime"] = json!(def_time);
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
            "bind_inbox" | "bind_date" => {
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
                        if profile != h.state["id"] {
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
                                    h.info_banner = "Saved.".into();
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
                            h.session = Some(session);
                            if let Err(e) = r {
                                h.message = e;
                            } else {
                                h.back();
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
                self.draft = json!({"icon": "📂", "color": "", "description": ""});
                self.emoji_query.clear();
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
                    let cur_name = txt(&p, "name").to_owned();
                    let cur_desc = txt(&p, "description").to_owned();
                    self.draft = p;
                    self.emoji_query.clear();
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
            }
            "proj_color" => {
                self.draft["color"] = json!(id);
            }
            "create_project" => {
                let name = self.field(0, cx).trim().to_owned();
                if !matches!(name.as_str(), "" | "date" | "inbox") {
                    let icon = {
                        let raw = txt(&self.draft, "icon");
                        if raw.is_empty() {
                            "📂".to_owned()
                        } else {
                            raw.to_owned()
                        }
                    };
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
                        self.apply_and_sync(p, true, true, cx);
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
                        self.last_undo = Some(undo);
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
                if let Some(child_orig) = rows(&self.state, "tasks")
                    .iter()
                    .find(|t| txt(t, "id") == id)
                    .cloned()
                {
                    self.open_task_detail(child_orig, win, cx);
                }
            }
            "save" | "save_footer" => self.save_detail(cx),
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
            .w(px(36.))
            .h(px(36.))
            .rounded_full()
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |x| x.bg(rgb(pal.card_hover)))
            .child(icons::icon(icon_path, size_px, color))
            .on_click(cx.listener(move |h, _, w, cx| h.act(&k, w, cx)))
    }

    fn drawer_row(
        &self,
        key: &str,
        selected: bool,
        badge: Option<usize>,
        indent: bool,
        pal: Palette,
        cx: &Context<Self>,
        content: Div,
    ) -> impl IntoElement {
        let k = key.to_string();
        let mut el = div()
            .id(SharedString::from(k.clone()))
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .rounded(px(10.))
            .cursor_pointer()
            .pl(px(if indent { 23. } else { 5. }))
            .pr(px(10.))
            .py(px(6.))
            .flex_shrink_0()
            .text_size(px(16.))
            .when(selected, |d| {
                d.bg(rgb(pal.active_bg))
                    .text_color(rgb(pal.accent))
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .when(!selected, |d| {
                d.text_color(rgb(pal.ink))
                    .font_weight(FontWeight::NORMAL)
                    .hover(move |x| x.bg(rgb(pal.card_hover)))
            })
            .child(content.flex_1().min_w_0())
            .on_click(cx.listener(move |h, _, w, cx| h.act(&k, w, cx)));
        if let Some(cnt) = badge.filter(|n| *n > 0) {
            el = el.child(
                div()
                    .ml_2()
                    .text_size(px(12.))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(rgb(if selected { pal.accent } else { pal.muted }))
                    .child(cnt.to_string()),
            );
        }
        el
    }

    fn render_sidebar(&self, pal: Palette, width: f32, cx: &Context<Self>) -> Div {
        let online = self.session.is_some();
        let pending_count = rows(&self.state, "pending").len();
        let nav_cnt_for = |k: &str| self.navigation.counts.get(k).copied().unwrap_or_default();
        let header = row()
            .h(px(48.))
            .flex_shrink_0()
            .justify_end()
            .gap_1()
            .child(self.icon_btn("open_search", "icons/search.svg", 18., pal.ink, pal, cx))
            .child(self.icon_btn("sidebar_menu", "icons/menu.svg", 18., pal.ink, pal, cx));
        let mut menu = column()
            .id("navigation")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_0()
            .pb_4();
        let tiles = [
            ("inbox", 2, "icons/inbox.svg", 0x287bdc, 0xd6e2f0, 0x222e3c),
            ("today", 3, "icons/star.svg", 0x119653, 0xd6ede0, 0x22392c),
            (
                "next",
                5,
                "icons/calendar.svg",
                0xa13bc5,
                0xe4d8e8,
                0x302434,
            ),
            (
                "recurring",
                209,
                "icons/repeat.svg",
                0xe33039,
                0xf2d6d7,
                0x3e2223,
            ),
            ("tags", 214, "icons/tag.svg", 0x9b6239, 0xe7ded8, 0x332b27),
            (
                "completed",
                7,
                "icons/done.svg",
                0xd96d00,
                0xf4e0ce,
                0x402c1a,
            ),
        ];
        for pair in tiles.chunks(2) {
            let mut line = row().w_full().mb(px(9.)).flex_shrink_0().gap(px(9.));
            for &(k, label, icon, color, light, dark) in pair {
                let active = self.screen == "list"
                    && (self.view == k || (k == "tags" && self.view.starts_with("tag:")));
                let count = if k == "tags" {
                    self.navigation.tags.len()
                } else {
                    nav_cnt_for(k)
                };
                let color = if self.dark {
                    match k {
                        "today" => 0x34db83,
                        "tags" => 0xdaa371,
                        "completed" => 0xff9838,
                        "next" => 0xcd82ef,
                        "recurring" => 0xff6266,
                        _ => 0x58a1f4,
                    }
                } else {
                    color
                };
                let action = if k == "tags" {
                    "labels".to_owned()
                } else {
                    format!("nav:{k}")
                };
                let bg = if self.dark { dark } else { light };
                line = line.child(
                    column()
                        .id(SharedString::from(format!("tile:{k}")))
                        .flex_1()
                        .min_w_0()
                        .h(px(61.))
                        .justify_center()
                        .gap_0()
                        .rounded(px(10.))
                        .px(px(if width < 280. { 6. } else { 10. }))
                        .cursor_pointer()
                        .bg(rgb(bg))
                        .border_2()
                        .border_color(rgb(if active { color } else { bg }))
                        .hover(move |d| d.border_color(rgb(color)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(color))
                        .child(
                            row()
                                .justify_between()
                                .text_size(px(15.))
                                .child(icons::icon(icon, 17., color))
                                .when(count > 0, |r| r.child(count.to_string())),
                        )
                        .child(
                            row()
                                .text_size(px(16.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .child(self.t(label).to_owned()),
                                )
                                .when(k == "today" && self.navigation.late, |r| {
                                    r.child(div().size(px(9.)).rounded_full().bg(rgb(0xff6357)))
                                }),
                        )
                        .on_click(cx.listener(move |h, _, w, cx| h.act(&action, w, cx))),
                );
            }
            menu = menu.child(line);
        }
        menu = menu.child(
            div()
                .text_size(px(16.))
                .font_weight(FontWeight::BOLD)
                .my_1()
                .pl_1()
                .child(self.t(212).to_owned()),
        );
        for (k, label, ic) in [
            ("nav:tomorrow", 4, "icons/calendar.svg"),
            ("settings", 13, "icons/settings.svg"),
        ] {
            let sel = if k == "settings" {
                self.screen == "settings"
            } else {
                self.screen == "list" && self.view == "tomorrow"
            };
            menu = menu.child(
                self.drawer_row(
                    k,
                    sel,
                    (label == 4).then(|| nav_cnt_for("tomorrow")),
                    false,
                    pal,
                    cx,
                    row()
                        .child(icons::icon(ic, 17., pal.ink))
                        .child(self.t(label).to_owned()),
                ),
            );
        }

        // Projects section (collapsible, persisted; refresh + pending badge + '+' right-aligned in header color)
        let mut proj_hdr = row()
            .flex_shrink_0()
            .w_full()
            .pl(px(6.))
            .pr(px(2.))
            .py(px(2.))
            .gap(px(4.))
            .child(
                div()
                    .id("toggle-projects-section")
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .flex_1()
                    .min_w_0()
                    .cursor_pointer()
                    .text_size(px(16.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(pal.ink))
                    .child(if self.local_cfg.projects_open {
                        "▾"
                    } else {
                        "▸"
                    })
                    .child(self.t(213).to_owned())
                    .on_click(cx.listener(|h, _, w, cx| h.act("toggle_projects_section", w, cx))),
            );
        if online && pending_count > 0 {
            proj_hdr = proj_hdr.child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(pal.ink))
                    .child(pending_count.to_string()),
            );
        }
        proj_hdr = proj_hdr
            .child(self.icon_btn("sync", "icons/refresh.svg", 18., pal.ink, pal, cx))
            .child(self.icon_btn("project", "icons/plus.svg", 18., pal.ink, pal, cx));

        menu = menu
            .child(div().my(px(6.)).h(px(1.)).w_full().bg(rgb(pal.border)))
            .child(proj_hdr);

        let all_projects: Vec<&V> = rows(&self.state, "projects")
            .iter()
            .filter(|p| {
                !is_hidden_project(&self.state, p) && p["deleted"] != true && p["archived"] != true
            })
            .collect();
        let archived_projects: Vec<&V> = rows(&self.state, "projects")
            .iter()
            .filter(|p| {
                !is_hidden_project(&self.state, p) && p["deleted"] != true && p["archived"] == true
            })
            .collect();
        if self.local_cfg.projects_open {
            for (p, depth, has_children) in
                navigation::project_tree(&all_projects, &self.collapsed_projects)
            {
                let pid = txt(p, "id");
                let collapsed = self.collapsed_projects.contains(pid);
                let cnt = nav_cnt_for(pid);
                let is_sel = self.screen == "list" && self.view == pid;

                let mut label_row = row().gap(px(6.)).pl(px(depth.min(4) as f32 * 15.));
                if has_children {
                    let ck = format!("toggle_collapse:{pid}");
                    label_row = label_row.child(
                        div()
                            .id(SharedString::from(ck.clone()))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .text_color(rgb(pal.muted))
                            .child(if collapsed { "▸" } else { "▾" })
                            .on_click(cx.listener(move |h, _, w, cx| h.act(&ck, w, cx))),
                    );
                }
                if let Some(c) = theme::parse_hex_color(txt(p, "color")) {
                    label_row = label_row.child(
                        div()
                            .size(px(15.))
                            .rounded_full()
                            .border_2()
                            .border_color(rgb(c))
                            .p(px(2.))
                            .child(div().size_full().rounded_full().bg(rgb(c))),
                    );
                }
                let picon = txt(p, "icon");
                if !picon.is_empty() {
                    label_row = label_row.child(emoji_span(picon.to_owned(), 15.));
                }
                let pup = format!("move_proj_up:{pid}");
                let pdn = format!("move_proj_down:{pid}");
                label_row = label_row
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(txt(p, "name").to_owned()),
                    )
                    .child(
                        div()
                            .id(SharedString::from(pup.clone()))
                            .cursor_pointer()
                            .text_xs()
                            .text_color(rgb(pal.muted))
                            .child("↑")
                            .on_click(cx.listener(move |h, _, w, cx| h.act(&pup, w, cx))),
                    )
                    .child(
                        div()
                            .id(SharedString::from(pdn.clone()))
                            .cursor_pointer()
                            .text_xs()
                            .text_color(rgb(pal.muted))
                            .child("↓")
                            .on_click(cx.listener(move |h, _, w, cx| h.act(&pdn, w, cx))),
                    );

                menu = menu.child(self.drawer_row(
                    &format!("nav:{pid}"),
                    is_sel,
                    Some(cnt),
                    false,
                    pal,
                    cx,
                    label_row,
                ));
            }

            if !archived_projects.is_empty() {
                menu = menu.child(
                    self.drawer_row(
                        "toggle_archived_section",
                        false,
                        Some(archived_projects.len()),
                        false,
                        pal,
                        cx,
                        row()
                            .gap(px(6.))
                            .text_size(px(11.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(pal.muted))
                            .child(if self.archived_open { "▾" } else { "▸" })
                            .child(self.t(140).to_owned()),
                    ),
                );
                if self.archived_open {
                    for ap in archived_projects {
                        let aid = txt(ap, "id");
                        let acnt = nav_cnt_for(aid);
                        let a_sel = self.screen == "list" && self.view == aid;
                        let mut a_row = row().gap(px(6.));
                        let aicon = txt(ap, "icon");
                        if !aicon.is_empty() {
                            a_row = a_row.child(emoji_span(aicon.to_owned(), 14.));
                        }
                        a_row = a_row.child(txt(ap, "name").to_owned());
                        menu = menu.child(self.drawer_row(
                            &format!("nav:{aid}"),
                            a_sel,
                            Some(acnt),
                            true,
                            pal,
                            cx,
                            a_row,
                        ));
                    }
                }
            }
        }

        // Tags section (collapsible, default collapsed, persisted)
        let tag_counts = &self.navigation.tags;
        if !tag_counts.is_empty() {
            menu = menu
                .child(div().my(px(6.)).h(px(1.)).w_full().bg(rgb(pal.border)))
                .child(
                    div()
                        .id("toggle-tags-section")
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .px(px(6.))
                        .py(px(4.))
                        .cursor_pointer()
                        .text_size(px(12.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(pal.ink))
                        .child(if self.local_cfg.tags_open {
                            "▾"
                        } else {
                            "▸"
                        })
                        .child(self.t(11).to_owned())
                        .on_click(cx.listener(|h, _, w, cx| h.act("toggle_tags_section", w, cx))),
                );
            if self.local_cfg.tags_open {
                for (tg, cnt) in tag_counts {
                    let key = format!("tag:{tg}");
                    let is_sel = self.screen == "list" && self.view == key;
                    menu = menu.child(self.drawer_row(
                        &format!("nav:{key}"),
                        is_sel,
                        Some(*cnt),
                        false,
                        pal,
                        cx,
                        div().truncate().child(format!("#{tg}")),
                    ));
                }
            }
        }

        menu = menu
            .child(div().my_2().h(px(1.)).bg(rgb(pal.border)))
            .child(
                self.drawer_row(
                    "nav:trash",
                    self.view == "trash",
                    Some(nav_cnt_for("trash")),
                    false,
                    pal,
                    cx,
                    row()
                        .child(icons::icon("icons/trash.svg", 17., pal.muted))
                        .child(self.t(8).to_owned()),
                ),
            );
        column()
            .relative()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .px(px(13.))
            .gap_1()
            .bg(rgb(pal.sidebar_bg))
            .child(header)
            .child(menu)
            .when(self.sidebar_menu, |el| {
                el.child(
                    column()
                        .absolute()
                        .top(px(43.))
                        .right_2()
                        .p_2()
                        .gap_1()
                        .rounded_xl()
                        .bg(rgb(pal.card_bg))
                        .shadow_lg()
                        .border_1()
                        .border_color(rgb(pal.border))
                        .child(self.btn("menu_settings", self.t(13).to_owned(), false, pal, cx))
                        .child(self.btn("menu_project", self.t(12).to_owned(), false, pal, cx))
                        .child(self.btn("menu_trash", self.t(8).to_owned(), false, pal, cx)),
                )
            })
    }

    fn property(
        &self,
        key: &'static str,
        label: u32,
        value: String,
        icon: &'static str,
        pal: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let active = self.detail_section == key;
        row()
            .id(SharedString::from(format!("property:{key}")))
            .flex_1()
            .min_w_0()
            .h(px(52.))
            .px_2()
            .rounded(px(11.))
            .gap(px(7.))
            .bg(rgb(if active { pal.active_bg } else { pal.card_bg }))
            .border_1()
            .border_color(rgb(if active { pal.accent } else { pal.border }))
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(pal.card_hover)))
            .child(icons::icon(
                icon,
                17.,
                if active { pal.accent } else { pal.ink },
            ))
            .child(
                column()
                    .gap_0()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .truncate()
                            .text_color(rgb(pal.muted))
                            .text_size(px(13.))
                            .child(self.t(label).to_owned()),
                    )
                    .child(div().truncate().text_size(px(15.)).child(value)),
            )
            .on_click(
                cx.listener(move |h, _, w, cx| h.act(&format!("detail_section:{key}"), w, cx)),
            )
    }
    fn render_detail_pane(&self, pal: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let mut pane = column()
            .id("detail-pane")
            .min_h_0()
            .h_full()
            .flex_shrink_0()
            .overflow_y_scroll()
            .p_4()
            .gap_3()
            .border_l_1()
            .border_color(rgb(pal.border))
            .bg(rgb(pal.detail_bg));

        let section = self.detail_section.as_str();
        let prop = |key, label, value, icon| self.property(key, label, value, icon, pal, cx);
        let or_default = |v: String, id| {
            if v.trim().is_empty() {
                self.t(id).to_owned()
            } else {
                v
            }
        };
        let project_name = self.nav_parts(txt(&self.draft, "project")).1;
        let frequency = match txt(&self.draft["recurrence"], "freq") {
            "" => txt(&self.draft, "repeat"),
            v => v,
        };
        let freq_label = if self.draft["daily"] != true {
            40
        } else {
            match frequency {
                "weekly" => 42,
                "monthly" => 43,
                "yearly" => 44,
                _ => 41,
            }
        };
        let mut reminders = rows(&self.draft, "reminders")
            .iter()
            .filter_map(V::as_u64)
            .map(format_reminder_mins)
            .collect::<Vec<_>>();
        if reminders.is_empty()
            && let Ok(v) = txt(&self.draft, "offset").parse()
        {
            reminders.push(format_reminder_mins(v))
        }
        pane = pane
            .child(
                row()
                    .flex_shrink_0()
                    .child(self.icon_btn("close_detail", "icons/back.svg", 18., pal.ink, pal, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(16.))
                            .child(or_default(project_name.clone(), 27)),
                    )
                    .child(self.btn("save", self.t(67).to_owned(), true, pal, cx)),
            )
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(16.))
                    .child(self.t(28).to_owned()),
            );
        if let Some(inp) = self.inputs.first() {
            pane = pane.child(Input::new(inp));
        }
        pane = pane
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(16.))
                    .child(self.t(215).to_owned()),
            )
            .child(
                row()
                    .flex_shrink_0()
                    .child(prop(
                        "project",
                        29,
                        or_default(project_name, 2),
                        "icons/folder.svg",
                    ))
                    .child(prop(
                        "priority",
                        33,
                        format!("P{}", self.draft["priority"].as_u64().unwrap_or(4)),
                        "icons/flag.svg",
                    )),
            )
            .child(
                row()
                    .flex_shrink_0()
                    .child(prop(
                        "date",
                        216,
                        or_default(format!("{} {}", self.field(1, cx), self.field(2, cx)), 220),
                        "icons/calendar.svg",
                    ))
                    .child(prop(
                        "remind",
                        218,
                        or_default(reminders.join(", "), 221),
                        "icons/clock.svg",
                    )),
            )
            .child(
                row()
                    .flex_shrink_0()
                    .child(prop(
                        "tags",
                        214,
                        or_default(self.field(4, cx), 221),
                        "icons/tag.svg",
                    ))
                    .child(prop(
                        "repeat",
                        39,
                        self.t(freq_label).to_owned(),
                        "icons/repeat.svg",
                    )),
            )
            .child(
                row()
                    .flex_shrink_0()
                    .child(prop(
                        "zone",
                        217,
                        or_default(self.field(18, cx), 221),
                        "icons/globe.svg",
                    ))
                    .child(prop(
                        "links",
                        58,
                        or_default(
                            [self.field(5, cx), self.field(6, cx)]
                                .join(" ")
                                .trim()
                                .to_owned(),
                            221,
                        ),
                        "icons/panel.svg",
                    )),
            );
        if section == "project" {
            // Project picker
            let mut proj_row = row().flex_wrap().gap_1();
            for p in rows(&self.state, "projects") {
                let pid = txt(p, "id");
                let name = txt(p, "name");
                let active = self.draft["project"] == pid;
                let k = format!("pick:{pid}");
                let (icon_opt, text_lbl) = if matches!(name, "date" | "inbox") {
                    self.nav_parts(name)
                } else {
                    let ic = txt(p, "icon");
                    ((!ic.is_empty()).then(|| ic.to_owned()), name.to_owned())
                };
                let mut chip = row()
                    .max_w_full()
                    .id(SharedString::from(k.clone()))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .rounded_lg()
                    .px_2p5()
                    .py_1()
                    .gap(px(5.))
                    .text_sm()
                    .border_1()
                    .border_color(rgb(if active { pal.accent } else { pal.border }))
                    .bg(rgb(if active { pal.active_bg } else { pal.card_bg }))
                    .text_color(rgb(if active { pal.accent } else { pal.ink }))
                    .hover(move |x| x.bg(rgb(pal.card_hover)))
                    .on_click(cx.listener(move |h, _, w, cx| h.act(&k, w, cx)));
                if let Some(ic) = icon_opt {
                    chip = chip.child(emoji_span(ic, 14.));
                }
                chip = chip.child(div().truncate().min_w_0().child(text_lbl));
                proj_row = proj_row.child(chip);
            }
            pane = pane.child(proj_row);
        }
        if section == "date" {
            // Date + Time + Quick dates
            if self.inputs.len() > 2 {
                pane = pane
                    .child(
                        row()
                            .child(div().flex_1().child(Input::new(&self.inputs[1])))
                            .child(div().w(px(144.)).child(Input::new(&self.inputs[2]))),
                    )
                    .child(
                        row()
                            .gap_1()
                            .flex_wrap()
                            .child(self.btn(
                                "quick_day:today",
                                self.t(3).to_owned(),
                                false,
                                pal,
                                cx,
                            ))
                            .child(self.btn(
                                "quick_day:tomorrow",
                                self.t(4).to_owned(),
                                false,
                                pal,
                                cx,
                            ))
                            .child(self.btn(
                                "quick_day:clear",
                                self.t(32).to_owned(),
                                false,
                                pal,
                                cx,
                            )),
                    );
            }
        }
        if section == "priority" {
            // Priority P1-P4 + Task color swatches
            let mut prios = row().gap_1();
            for i in 1..=4 {
                prios = prios.child(self.btn(
                    &format!("priority:{i}"),
                    format!("P{i}"),
                    self.draft["priority"].as_i64().unwrap_or(4) == i,
                    pal,
                    cx,
                ));
            }
            let mut swatches = row().flex_wrap().gap_1();
            for hex in theme::COLOR_SWATCHES {
                let active = txt(&self.draft, "color") == *hex;
                let k = format!("task_color:{hex}");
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
                swatches = swatches.child(dot);
            }
            pane = pane.child(prios).child(swatches);
        }
        if section == "zone" && self.inputs.len() > 18 {
            pane = pane.child(Input::new(&self.inputs[18]));
        }
        let comp_at = txt(&self.draft, "completedAt");
        let comp_cnt = self.draft["completedCount"].as_u64().unwrap_or(0);
        if !comp_at.is_empty() || comp_cnt > 0 {
            let mut info_parts = Vec::new();
            if !comp_at.is_empty() {
                info_parts.push(format!("{}: {}", self.t(179), comp_at));
            }
            if comp_cnt > 0 {
                info_parts.push(format!("{}: {comp_cnt}", self.t(180)));
            }
            pane = pane.child(
                div()
                    .text_xs()
                    .text_color(rgb(pal.muted))
                    .child(info_parts.join(" · ")),
            );
        }

        if section == "remind" {
            // Reminders: list chips + Days / Hours / Minutes + Add button (up to 20)
            if self.inputs.len() > 9 {
                let rems: Vec<u64> = self.draft["reminders"]
                    .as_array()
                    .map(|a| a.iter().filter_map(V::as_u64).collect())
                    .unwrap_or_else(|| {
                        txt(&self.draft, "offset")
                            .parse::<u64>()
                            .ok()
                            .into_iter()
                            .collect()
                    });
                let mut rem_chips = row().flex_wrap().gap_1();
                for m in rems {
                    rem_chips = rem_chips.child(self.btn(
                        &format!("del_reminder:{m}"),
                        format!("{} ×", format_reminder_mins(m)),
                        true,
                        pal,
                        cx,
                    ));
                }
                pane = pane
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(pal.muted))
                            .child(self.t(35).to_owned()),
                    )
                    .child(rem_chips)
                    .child(
                        row()
                            .child(div().flex_1().child(Input::new(&self.inputs[7])))
                            .child(div().flex_1().child(Input::new(&self.inputs[8])))
                            .child(div().flex_1().child(Input::new(&self.inputs[9])))
                            .child(self.btn("add_reminder", "+", false, pal, cx)),
                    );
            }
        }
        if section == "repeat" {
            // Full Recurrence editor
            let active_freq = if self.draft["daily"] == true {
                self.draft["recurrence"]["freq"]
                    .as_str()
                    .or_else(|| self.draft["repeat"].as_str())
                    .filter(|v| !v.is_empty())
                    .unwrap_or("daily")
            } else {
                ""
            };
            let mut freqs = row().flex_wrap().gap_1();
            for (period, lid) in [
                ("", 40),
                ("daily", 41),
                ("weekly", 42),
                ("monthly", 43),
                ("yearly", 44),
            ] {
                freqs = freqs.child(self.btn(
                    &format!("repeat:{period}"),
                    self.t(lid).to_owned(),
                    active_freq == period,
                    pal,
                    cx,
                ));
            }
            pane = pane
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(pal.muted))
                        .child(self.t(39).to_owned()),
                )
                .child(freqs);

            if !active_freq.is_empty() {
                let rec_mode = self.draft["recurrence"]["mode"]
                    .as_str()
                    .unwrap_or("scheduled");
                pane = pane.child(
                    row()
                        .gap_1()
                        .child(self.btn(
                            "rec_mode:scheduled",
                            self.t(45).to_owned(),
                            rec_mode == "scheduled",
                            pal,
                            cx,
                        ))
                        .child(self.btn(
                            "rec_mode:after_completion",
                            self.t(46).to_owned(),
                            rec_mode == "after_completion",
                            pal,
                            cx,
                        )),
                );
                if active_freq == "weekly" {
                    let selected_wds: Vec<&str> = self.draft["recurrence"]["byWeekday"]
                        .as_array()
                        .map(|a| a.iter().filter_map(V::as_str).collect())
                        .unwrap_or_default();
                    let mut wrow = row().flex_wrap().gap_1();
                    for wd in WEEKDAYS {
                        wrow = wrow.child(self.btn(
                            &format!("rec_wd:{wd}"),
                            *wd,
                            selected_wds.contains(wd),
                            pal,
                            cx,
                        ));
                    }
                    pane = pane.child(wrow);
                }
                if active_freq == "monthly" {
                    let mm = self.draft["recurrence"]["monthlyMode"]
                        .as_str()
                        .unwrap_or("day_of_month");
                    pane = pane.child(
                        row()
                            .flex_wrap()
                            .gap_1()
                            .child(self.btn(
                                "rec_monthly:day_of_month",
                                self.t(49).to_owned(),
                                mm == "day_of_month",
                                pal,
                                cx,
                            ))
                            .child(self.btn(
                                "rec_monthly:last_day",
                                self.t(48).to_owned(),
                                mm == "last_day",
                                pal,
                                cx,
                            ))
                            .child(self.btn(
                                "rec_monthly:nth_weekday",
                                self.t(147).to_owned(),
                                mm == "nth_weekday",
                                pal,
                                cx,
                            )),
                    );
                    if mm == "nth_weekday" {
                        let cur_nth = self.draft["recurrence"]["nth"].as_i64().unwrap_or(1);
                        let cur_wd = self.draft["recurrence"]["weekday"].as_str().unwrap_or("MO");
                        let mut n_row = row().flex_wrap().gap_1();
                        for (n, lbl) in [(1, "1"), (2, "2"), (3, "3"), (4, "4"), (-1, self.t(169))]
                        {
                            n_row = n_row.child(self.btn(
                                &format!("rec_nth:{n}"),
                                lbl.to_owned(),
                                cur_nth == n,
                                pal,
                                cx,
                            ));
                        }
                        let mut w_row = row().flex_wrap().gap_1();
                        for wd in WEEKDAYS {
                            w_row = w_row.child(self.btn(
                                &format!("rec_nth_wd:{wd}"),
                                *wd,
                                cur_wd == *wd,
                                pal,
                                cx,
                            ));
                        }
                        pane = pane.child(n_row).child(w_row);
                    }
                }
                if active_freq == "yearly" {
                    let months: Vec<u64> = self.draft["recurrence"]["byMonth"]
                        .as_array()
                        .map(|a| a.iter().filter_map(V::as_u64).collect())
                        .unwrap_or_default();
                    let labels = if self.is_ru() {
                        MONTH_SHORT_RU
                    } else {
                        MONTH_SHORT_EN
                    };
                    let mut m_row = row().flex_wrap().gap_1();
                    for (idx, lbl) in labels.iter().enumerate() {
                        let m_num = (idx + 1) as u64;
                        m_row = m_row.child(self.btn(
                            &format!("rec_bymonth:{m_num}"),
                            (*lbl).to_owned(),
                            months.contains(&m_num),
                            pal,
                            cx,
                        ));
                    }
                    pane = pane
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(pal.muted))
                                .child(self.t(150).to_owned()),
                        )
                        .child(m_row);
                }
                if matches!(active_freq, "monthly" | "yearly") && self.inputs.len() > 17 {
                    pane = pane.child(
                        row()
                            .child(div().flex_1().child(Input::new(&self.inputs[16])))
                            .child(div().flex_1().child(Input::new(&self.inputs[17]))),
                    );
                }
                if self.inputs.len() > 15 {
                    pane = pane.child(
                        row()
                            .child(div().w(px(80.)).child(Input::new(&self.inputs[13])))
                            .child(div().flex_1().child(Input::new(&self.inputs[14])))
                            .child(div().w(px(80.)).child(Input::new(&self.inputs[15]))),
                    );
                }
            }
        }
        if section == "tags" && self.inputs.len() > 4 {
            pane = pane.child(Input::new(&self.inputs[4]));
        }
        // Markdown description with Edit / Preview toggle
        if self.inputs.len() > 3 {
            pane = pane.child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(pal.muted))
                            .child(self.t(52).to_owned()),
                    )
                    .child(self.btn(
                        "md_toggle",
                        if self.md_preview {
                            self.t(54).to_owned()
                        } else {
                            self.t(53).to_owned()
                        },
                        self.md_preview,
                        pal,
                        cx,
                    )),
            );
            if self.md_preview {
                let md_text = self.field(3, cx);
                pane = pane.child(
                    div()
                        .p_2()
                        .rounded_md()
                        .bg(rgb(pal.card_bg))
                        .child(markdown::render_markdown(&md_text, pal)),
                );
            } else {
                pane = pane.child(Input::new(&self.inputs[3]));
            }
        }

        // Tags + Web URL (clickable) + File/SMB/NFS link (clickable with path mapping)
        if section == "links" && self.inputs.len() > 6 {
            pane = pane
                .child(
                    row()
                        .child(div().flex_1().child(Input::new(&self.inputs[5])))
                        .child(self.btn("open_url", self.t(60).to_owned(), false, pal, cx)),
                )
                .child(
                    row()
                        .child(div().flex_1().child(Input::new(&self.inputs[6])))
                        .child(self.btn("open_file", self.t(60).to_owned(), false, pal, cx)),
                );
        }

        // Parent / reparent selector + Subtasks
        let parent_id_str = txt(&self.draft, "parent").to_owned();
        let my_id = txt(&self.draft, "id");
        let my_proj = txt(&self.draft, "project");
        let all_detail_tasks = rows(&self.state, "tasks");
        let detail_children_map = &self.navigation.children;
        if !parent_id_str.is_empty() {
            if let Some(&idx) = self.navigation.positions.get(&parent_id_str) {
                let par_title = txt(&all_detail_tasks[idx], "title");
                pane = pane.child(self.btn(
                    &format!("openchild:{parent_id_str}"),
                    format!("← {par_title}"),
                    false,
                    pal,
                    cx,
                ));
            }
        }
        let rq = &self.reparent_query;
        let show_parent_picker = self.detail_parent_picker_open || !rq.is_empty();
        pane = pane.child(self.btn(
            "toggle_detail_parent_picker",
            self.t(207).to_owned(),
            show_parent_picker,
            pal,
            cx,
        ));
        if show_parent_picker {
            let mut my_descs: HashSet<&str> = HashSet::new();
            if !my_id.is_empty() {
                let mut stack = vec![my_id];
                while let Some(cur) = stack.pop() {
                    if let Some(ch) = detail_children_map.get(cur) {
                        for &i in ch {
                            let cid = txt(&all_detail_tasks[i], "id");
                            if my_descs.insert(cid) {
                                stack.push(cid);
                            }
                        }
                    }
                }
            }
            let reparent_candidates: Vec<&V> = all_detail_tasks
                .iter()
                .filter(|t| {
                    let cid = txt(t, "id");
                    t["deleted"] != true
                        && cid != my_id
                        && !my_descs.contains(cid)
                        && (rq.is_empty() || txt(t, "title").to_lowercase().contains(rq))
                })
                .take(30)
                .collect();
            let mut pr = row().flex_wrap().gap_1().child(self.btn(
                "reparent:",
                self.t(146).to_owned(),
                parent_id_str.is_empty(),
                pal,
                cx,
            ));
            for cand in reparent_candidates {
                let cid = txt(cand, "id");
                let cproj = txt(cand, "project");
                let ctitle: String = txt(cand, "title").chars().take(18).collect();
                let label = if cproj != my_proj {
                    let (_, pn) = self.nav_parts(cproj);
                    format!("{ctitle} · {}", pn.chars().take(10).collect::<String>())
                } else {
                    ctitle
                };
                pr = pr.child(self.btn(
                    &format!("reparent:{cid}"),
                    label,
                    parent_id_str == cid,
                    pal,
                    cx,
                ));
            }
            if let Some(ri) = &self.reparent_input {
                pane = pane.child(Input::new(ri));
            }
            pane = pane.child(pr);
        }
        let mut detail_kids: Vec<_> = detail_children_map
            .get(my_id)
            .into_iter()
            .flatten()
            .map(|&i| &all_detail_tasks[i])
            .collect();
        detail_kids.sort_by(|a, b| {
            txt(a, "sortOrder")
                .cmp(txt(b, "sortOrder"))
                .then_with(|| txt(a, "day").cmp(txt(b, "day")))
                .then_with(|| txt(a, "title").cmp(txt(b, "title")))
        });
        pane = pane.child(self.btn(
            "toggle_detail_subtasks",
            format!(
                "{} ({})",
                if self.detail_subtasks_open {
                    self.t(208)
                } else {
                    self.t(204)
                },
                detail_kids.len()
            ),
            self.detail_subtasks_open,
            pal,
            cx,
        ));
        if self.detail_subtasks_open {
            for item in detail_kids {
                let sid = txt(item, "id");
                let done = item["done"] == true;
                let day_badge = if txt(item, "day").is_empty() {
                    String::new()
                } else {
                    format!(" · {}", txt(item, "day"))
                };
                pane = pane.child(
                    row()
                        .child(self.btn(
                            &format!("child:{sid}"),
                            if done { "☑" } else { "☐" },
                            done,
                            pal,
                            cx,
                        ))
                        .child(div().flex_1().child(self.btn(
                            &format!("openchild:{sid}"),
                            format!("{}{day_badge}", txt(item, "title")),
                            false,
                            pal,
                            cx,
                        )))
                        .child(self.btn(&format!("dropchild:{sid}"), "×", false, pal, cx)),
                );
            }
            if self.inputs.len() > 10 {
                pane = pane.child(Input::new(&self.inputs[10]));
            }
        }

        // Images (+ File, Paste from clipboard, HTTPS URL, preview)
        pane = pane
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(pal.muted))
                    .child(self.t(61).to_owned()),
            )
            .child(
                row()
                    .child(self.btn("photos", self.t(62).to_owned(), false, pal, cx))
                    .child(self.btn("paste_photo", self.t(63).to_owned(), false, pal, cx)),
            );
        if self.inputs.len() > 11 {
            pane = pane.child(Input::new(&self.inputs[11]));
        }
        for (n, item) in rows(&self.draft, "images").iter().enumerate() {
            let mut line = row();
            if let Some(url) = item["url"].as_str() {
                line = line.child(div().flex_1().text_xs().child(url.to_owned()));
            } else {
                line = line.child(self.btn(
                    &format!("viewphoto:{n}"),
                    format!("{} #{}", self.t(53), n + 1),
                    false,
                    pal,
                    cx,
                ));
            }
            pane =
                pane.child(line.child(self.btn(&format!("removephoto:{n}"), "×", false, pal, cx)));
        }
        if let Some(image) = &self.preview {
            pane = pane.child(
                img(image.clone())
                    .w(px(340.))
                    .h(px(220.))
                    .object_fit(ObjectFit::Contain),
            );
        }

        // Comments thread
        pane = pane.child(
            div()
                .text_xs()
                .text_color(rgb(pal.muted))
                .child(self.t(65).to_owned()),
        );
        for c in rows(&self.draft, "comments") {
            pane = pane.child(
                column()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(pal.card_bg))
                    .gap_0p5()
                    .child(div().text_xs().text_color(rgb(pal.muted)).child(format!(
                        "{} · {}",
                        txt(c, "author"),
                        txt(c, "created")
                    )))
                    .child(div().text_sm().child(txt(c, "text").to_owned())),
            );
        }
        if self.inputs.len() > 12 {
            pane = pane.child(Input::new(&self.inputs[12]));
        }

        // Actions
        let tid = txt(&self.draft, "id").to_owned();
        let trashed = self.draft["deleted"] == true;
        pane.child(
            row()
                .mt_2()
                .child(self.btn("save_footer", self.t(67).to_owned(), true, pal, cx))
                .child(self.btn(
                    &format!("trash:{tid}"),
                    if trashed {
                        self.t(68).to_owned()
                    } else {
                        self.t(69).to_owned()
                    },
                    false,
                    pal,
                    cx,
                )),
        )
    }

    fn render_settings(&self, pal: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let mut view = column()
            .max_w(px(760.))
            .w_full()
            .mx_auto()
            .min_h_0()
            .id("settings")
            .flex_1()
            .overflow_y_scroll()
            .gap_3()
            .pb_6();

        // Appearance & Language
        view = view.child(
            column()
                .p_4()
                .rounded_xl()
                .bg(rgb(pal.card_bg))
                .border_1()
                .border_color(rgb(pal.border))
                .gap_3()
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .child(self.t(88).to_owned()),
                )
                .child(
                    row()
                        .flex_wrap()
                        .child(div().w(px(120.)).text_sm().child(self.t(89).to_owned()))
                        .child(self.btn(
                            "theme:auto",
                            self.t(90).to_owned(),
                            self.local_cfg.theme == "auto",
                            pal,
                            cx,
                        ))
                        .child(self.btn(
                            "theme:light",
                            self.t(91).to_owned(),
                            self.local_cfg.theme == "light",
                            pal,
                            cx,
                        ))
                        .child(self.btn(
                            "theme:dark",
                            self.t(92).to_owned(),
                            self.local_cfg.theme == "dark",
                            pal,
                            cx,
                        )),
                )
                .child(
                    row()
                        .flex_wrap()
                        .child(div().w(px(120.)).text_sm().child(self.t(93).to_owned()))
                        .child(self.btn(
                            "lang:auto",
                            self.t(94).to_owned(),
                            self.local_cfg.language == "auto",
                            pal,
                            cx,
                        ))
                        .child(self.btn(
                            "lang:en",
                            "English",
                            self.local_cfg.language == "en",
                            pal,
                            cx,
                        ))
                        .child(self.btn(
                            "lang:ru",
                            "Русский",
                            self.local_cfg.language == "ru",
                            pal,
                            cx,
                        )),
                )
                .child(
                    row()
                        .flex_wrap()
                        .child(div().w(px(120.)).text_sm().child(self.t(135).to_owned()))
                        .child(
                            img("icons/hina-square.png")
                                .size(px(24.))
                                .rounded(px(6.))
                                .flex_shrink_0(),
                        )
                        .child(self.btn(
                            "icon_style:square",
                            self.t(136).to_owned(),
                            self.local_cfg.icon_style != "round",
                            pal,
                            cx,
                        ))
                        .child(
                            img("icons/hina-round.png")
                                .size(px(24.))
                                .rounded(px(12.))
                                .flex_shrink_0(),
                        )
                        .child(self.btn(
                            "icon_style:round",
                            self.t(137).to_owned(),
                            self.local_cfg.icon_style == "round",
                            pal,
                            cx,
                        )),
                ),
        );

        // Account & Server + Domain Change
        view = view.child(
            div()
                .font_weight(FontWeight::BOLD)
                .mt_2()
                .child(self.t(71).to_owned()),
        );
        if self.inputs.len() >= 6 {
            for idx in 0..6 {
                view = view.child(Input::new(&self.inputs[idx]));
            }
            view = view
                .child(self.btn(
                    "toggle_seed",
                    self.t(if self.show_seed { 228 } else { 227 }).to_owned(),
                    false,
                    pal,
                    cx,
                ))
                .when(self.show_seed, |v| {
                    v.child(div().text_sm().child(self.seed.clone()))
                })
                .child(
                    row()
                        .flex_wrap()
                        .child(self.btn("login", self.t(78).to_owned(), true, pal, cx))
                        .when(self.session.is_some(), |r| {
                            r.child(self.btn(
                                "change_domain",
                                self.t(79).to_owned(),
                                false,
                                pal,
                                cx,
                            ))
                            .child(self.btn(
                                "logout",
                                self.t(80).to_owned(),
                                false,
                                pal,
                                cx,
                            ))
                        })
                        .child(self.btn("local", self.t(81).to_owned(), false, pal, cx)),
                );
        }

        // Active sessions & recovery codes
        if self.session.is_some() {
            if !self.server_info.is_empty() {
                view = view.child(div().text_xs().text_color(rgb(pal.muted)).child(format!(
                    "{}: {}",
                    self.t(183),
                    self.server_info
                )));
            }
            let mut ucol_row = row().flex_wrap().gap_1().child(
                div()
                    .text_xs()
                    .text_color(rgb(pal.muted))
                    .child(self.t(176).to_owned()),
            );
            for hex in theme::COLOR_SWATCHES {
                let active = self.user_color == *hex;
                let k = format!("user_color:{hex}");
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
                ucol_row = ucol_row.child(dot);
            }
            view = view.child(ucol_row);
            view = view.child(div().font_weight(FontWeight::BOLD).mt_2().child(format!(
                "{} ({}: {})",
                self.t(82),
                self.t(119),
                self.recovery_remaining
            )));
            if self.inputs.len() > 13 {
                view = view.child(
                    row()
                        .child(div().w(px(160.)).child(Input::new(&self.inputs[13])))
                        .child(self.btn(
                            "regen_recovery_codes",
                            self.t(175).to_owned(),
                            false,
                            pal,
                            cx,
                        )),
                );
            }
            for s in &self.sessions_list {
                let sid = txt(s, "id");
                view = view.child(
                    row()
                        .justify_between()
                        .child(div().text_sm().child(format!(
                            "{} {} · {}",
                            txt(s, "label"),
                            if s["current"] == true {
                                "(current)"
                            } else {
                                ""
                            },
                            txt(s, "issued")
                        )))
                        .child(self.btn(
                            &format!("revoke_session:{sid}"),
                            self.t(83).to_owned(),
                            false,
                            pal,
                            cx,
                        )),
                );
            }

            // Integration tokens (n8n / MCP)
            view = view.child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .mt_2()
                    .child(self.t(84).to_owned()),
            );
            let mut scope_row = row().flex_wrap().gap_1().child(self.btn(
                "toggle_token_all",
                format!(
                    "{} {}",
                    if self.token_all_projects {
                        "☑"
                    } else {
                        "☐"
                    },
                    self.t(120)
                ),
                self.token_all_projects,
                pal,
                cx,
            ));
            if !self.token_all_projects {
                for p in rows(&self.state, "projects") {
                    if p["deleted"] == true || p["parent"].as_str().is_some_and(|s| !s.is_empty()) {
                        continue;
                    }
                    let pid = txt(p, "id");
                    let checked = self.token_project_ids.contains(pid);
                    scope_row = scope_row.child(self.btn(
                        &format!("toggle_token_proj:{pid}"),
                        format!("{} {}", if checked { "☑" } else { "☐" }, txt(p, "name")),
                        checked,
                        pal,
                        cx,
                    ));
                }
            }
            let mut perm_row = row().flex_wrap().gap_1();
            for perm in ALL_TOKEN_PERMS {
                let checked = self.token_permissions.contains(*perm);
                perm_row = perm_row.child(self.btn(
                    &format!("toggle_token_perm:{perm}"),
                    format!("{} {perm}", if checked { "☑" } else { "☐" }),
                    checked,
                    pal,
                    cx,
                ));
            }
            if self.inputs.len() > 6 {
                view = view
                    .child(Input::new(&self.inputs[6]))
                    .child(scope_row)
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(pal.muted))
                            .child(self.t(156).to_owned()),
                    )
                    .child(perm_row)
                    .child(
                        row()
                            .flex_wrap()
                            .child(self.btn(
                                "toggle_token_never",
                                format!(
                                    "{} {}",
                                    if self.token_never_expires {
                                        "☑"
                                    } else {
                                        "☐"
                                    },
                                    self.t(121)
                                ),
                                self.token_never_expires,
                                pal,
                                cx,
                            ))
                            .child(self.btn(
                                "create_token:api",
                                self.t(86).to_owned(),
                                true,
                                pal,
                                cx,
                            ))
                            .child(self.btn(
                                "create_token:mcp",
                                self.t(87).to_owned(),
                                false,
                                pal,
                                cx,
                            )),
                    );
            }
            if !self.token_never_expires && self.inputs.len() > 12 {
                view =
                    view.child(row().child(div().w(px(140.)).child(Input::new(&self.inputs[12]))));
            }
            if !self.grants_list.is_empty() {
                view = view.child(self.btn(
                    "revoke_all_grants",
                    self.t(174).to_owned(),
                    false,
                    pal,
                    cx,
                ));
            }
            for g in &self.grants_list {
                let gid = txt(g, "id");
                let exp = if txt(g, "expires").is_empty() {
                    self.t(121).to_owned()
                } else {
                    txt(g, "expires").to_owned()
                };
                let scope_lbl = if g["allProjects"] == true {
                    self.t(120).to_owned()
                } else {
                    let names: Vec<String> = g["scopes"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(V::as_str)
                                .map(|sid| {
                                    rows(&self.state, "projects")
                                        .iter()
                                        .find(|p| txt(p, "id") == sid)
                                        .map(|p| txt(p, "name").to_owned())
                                        .unwrap_or_else(|| sid.chars().take(8).collect())
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    names.join(", ")
                };
                let perms_lbl = g["permissions"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(V::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                let used_lbl = txt(g, "lastUsedAt");
                let mut detail = format!(
                    "{} [{}] · {} · {}",
                    txt(g, "name"),
                    txt(g, "kind"),
                    scope_lbl,
                    exp
                );
                if !perms_lbl.is_empty() {
                    detail.push_str(&format!(" · {perms_lbl}"));
                }
                if !used_lbl.is_empty() {
                    detail.push_str(&format!(" · {}: {}", self.t(184), used_lbl));
                }
                view = view.child(
                    row()
                        .justify_between()
                        .child(div().flex_1().min_w_0().text_xs().child(detail))
                        .child(self.btn(
                            &format!("revoke_grant:{gid}"),
                            self.t(83).to_owned(),
                            false,
                            pal,
                            cx,
                        )),
                );
            }

            // Outgoing webhooks CRUD
            view = view.child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .mt_2()
                    .child(self.t(151).to_owned()),
            );
            let mut wh_scope = row().flex_wrap().gap_1().child(self.btn(
                "toggle_wh_all",
                format!(
                    "{} {}",
                    if self.wh_all_projects { "☑" } else { "☐" },
                    self.t(120)
                ),
                self.wh_all_projects,
                pal,
                cx,
            ));
            if !self.wh_all_projects {
                for p in rows(&self.state, "projects") {
                    if p["deleted"] == true || p["parent"].as_str().is_some_and(|s| !s.is_empty()) {
                        continue;
                    }
                    let pid = txt(p, "id");
                    let checked = self.wh_project_ids.contains(pid);
                    wh_scope = wh_scope.child(self.btn(
                        &format!("toggle_wh_proj:{pid}"),
                        format!("{} {}", if checked { "☑" } else { "☐" }, txt(p, "name")),
                        checked,
                        pal,
                        cx,
                    ));
                }
            }
            let mut wh_ev = row().flex_wrap().gap_1();
            for ev in ALL_WEBHOOK_EVENTS {
                let checked = self.wh_events.contains(*ev);
                wh_ev = wh_ev.child(self.btn(
                    &format!("toggle_wh_event:{ev}"),
                    format!("{} {ev}", if checked { "☑" } else { "☐" }),
                    checked,
                    pal,
                    cx,
                ));
            }
            if self.inputs.len() > 11 {
                view = view
                    .child(wh_scope)
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(pal.muted))
                            .child(self.t(172).to_owned()),
                    )
                    .child(wh_ev)
                    .child(
                        row()
                            .child(div().w(px(150.)).child(Input::new(&self.inputs[10])))
                            .child(div().flex_1().child(Input::new(&self.inputs[11])))
                            .child(self.btn(
                                "create_webhook",
                                self.t(154).to_owned(),
                                false,
                                pal,
                                cx,
                            )),
                    );
            }
            for w in &self.webhooks_list {
                let wid = txt(w, "id");
                let mut line = format!("{} · {}", txt(w, "name"), txt(w, "url"));
                if let Some(st) = w["lastStatus"].as_i64() {
                    line.push_str(&format!(" · HTTP {st}"));
                }
                if !txt(w, "lastError").is_empty() {
                    line.push_str(&format!(" · {}", txt(w, "lastError")));
                }
                if !txt(w, "lastTriggeredAt").is_empty() {
                    line.push_str(&format!(" · {}", txt(w, "lastTriggeredAt")));
                }
                view = view.child(
                    row()
                        .justify_between()
                        .child(div().flex_1().min_w_0().text_xs().child(line))
                        .child(self.btn(
                            &format!("delete_webhook:{wid}"),
                            self.t(155).to_owned(),
                            false,
                            pal,
                            cx,
                        )),
                );
            }

            if self.local_count > 0 {
                view = view.child(row().mt_2().child(self.btn(
                    "migrate_local",
                    format!("{} ({})", self.t(157), self.local_count),
                    false,
                    pal,
                    cx,
                )));
            }
        }

        // Project bindings & defaults
        view = view.child(
            div()
                .font_weight(FontWeight::BOLD)
                .mt_2()
                .child(self.t(115).to_owned()),
        );
        let cur_inbox = bound(&self.state, "inbox");
        let cur_date = bound(&self.state, "date");
        let mut inb_row = row().flex_wrap().child(div().text_xs().child("Inbox →"));
        let mut dt_row = row().flex_wrap().child(div().text_xs().child("Date →"));
        for p in rows(&self.state, "projects") {
            let pid = txt(p, "id");
            let nm = txt(p, "name");
            inb_row = inb_row.child(self.btn(
                &format!("bind_inbox:{pid}"),
                nm.to_owned(),
                cur_inbox == pid,
                pal,
                cx,
            ));
            dt_row = dt_row.child(self.btn(
                &format!("bind_date:{pid}"),
                nm.to_owned(),
                cur_date == pid,
                pal,
                cx,
            ));
        }
        view = view.child(inb_row).child(dt_row);
        if self.inputs.len() > 9 {
            view = view.child(
                row()
                    .child(div().w(px(160.)).child(Input::new(&self.inputs[9])))
                    .child(self.btn("save_bindings", self.t(117).to_owned(), false, pal, cx)),
            );
        }

        // Path prefix mappings (SMB / NFS)
        view = view.child(
            div()
                .font_weight(FontWeight::BOLD)
                .mt_2()
                .child(self.t(95).to_owned()),
        );
        for (idx, m) in self.local_cfg.path_mappings.iter().enumerate() {
            view = view.child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .child(format!("{}  →  {}", m.remote, m.local)),
                    )
                    .child(self.btn(&format!("del_mapping:{idx}"), "×", false, pal, cx)),
            );
        }
        if self.inputs.len() > 8 {
            view = view.child(
                row()
                    .child(div().flex_1().child(Input::new(&self.inputs[7])))
                    .child(div().flex_1().child(Input::new(&self.inputs[8])))
                    .child(self.btn("add_mapping", self.t(98).to_owned(), false, pal, cx)),
            );
        }

        // Desktop integration & ICS import
        view = view
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .mt_2()
                    .child(self.t(99).to_owned()),
            )
            .child(
                row()
                    .child(self.btn(
                        "autostart",
                        format!("{} {}", if self.autostart { "☑" } else { "☐" }, self.t(100)),
                        self.autostart,
                        pal,
                        cx,
                    ))
                    .child(self.btn("ics", self.t(101).to_owned(), false, pal, cx))
                    .child(self.btn("caldav", self.t(122).to_owned(), false, pal, cx)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(pal.muted))
                    .child(self.t(118).to_owned()),
            );

        view
    }
}

impl Render for Hina {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = self.pal();
        let now = day(0);
        let next = day(1);
        let has_detail = self.screen == "list" && self.selected_task_id.is_some();
        let viewport = f32::from(window.viewport_size().width);
        let width = self
            .local_cfg
            .sidebar_width
            .clamp(246., 420.)
            .min((viewport - 300.).max(246.));
        let show_sidebar = !self.sidebar_hidden && (!has_detail || viewport - width >= 735.);
        let available = viewport - if show_sidebar { width + 5. } else { 0. };
        let detail_width = self
            .local_cfg
            .detail_width
            .clamp(350., (available - 304.).clamp(350., 660.))
            .min(available);
        if self.screen == "list" || show_sidebar {
            self.navigation.refresh(&self.state, &now, &next);
        }
        let sidebar = show_sidebar.then(|| self.render_sidebar(pal, width, cx));

        let cur_project = rows(&self.state, "projects")
            .iter()
            .find(|p| p["id"] == self.view)
            .cloned();
        let sort_mode = self.state["preferences"]["sortMode"]
            .as_str()
            .unwrap_or("manual")
            .to_owned();

        let (_title_icon, screen_title) = match self.screen.as_str() {
            "settings" => (None, self.t(13).to_owned()),
            "project" => (None, self.t(12).trim_start_matches("+ ").to_owned()),
            "subproject" => (None, self.t(19).trim_start_matches("+ ").to_owned()),
            "edit_project" => (None, self.t(21).to_owned()),
            "share" => (None, self.t(20).to_owned()),
            "preview" => (
                None,
                if txt(&self.draft, "source") == "caldav" {
                    "CalDAV".into()
                } else {
                    "ICS".into()
                },
            ),
            "caldav" => (None, self.t(122).to_owned()),
            _ => self.nav_parts(&self.view),
        };

        // Task toolbar
        let top_bar = if self.screen == "list" && self.search_open {
            let mut bar = row()
                .w_full()
                .px_3()
                .py_1()
                .rounded_xl()
                .bg(rgb(pal.card_bg))
                .border_1()
                .border_color(rgb(pal.border))
                .gap_2()
                .child(icons::icon("icons/search.svg", 22., pal.muted));
            if let Some(si) = &self.search_input {
                bar = bar.child(div().flex_1().child(Input::new(si)));
            }
            bar.child(self.icon_btn("close_search", "icons/close.svg", 22., pal.muted, pal, cx))
        } else {
            let mut bar = row().w_full().h(px(48.)).flex_shrink_0().gap_1();
            if self.screen != "list" {
                bar = bar.child(self.icon_btn("back", "icons/back.svg", 22., pal.ink, pal, cx));
            }
            if self.screen == "list" {
                bar = bar.child(self.icon_btn(
                    "toggle_sidebar",
                    "icons/panel.svg",
                    18.,
                    pal.ink,
                    pal,
                    cx,
                ));
            }
            let mut heading = row()
                .flex_1()
                .min_w_0()
                .text_size(px(17.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(pal.ink));
            heading = heading.child(div().flex_1().min_w_0().truncate().child(screen_title));
            bar = bar.child(heading);
            if self.screen == "list" {
                let is_date_view_bar = self.search.is_empty()
                    && matches!(self.view.as_str(), "today" | "tomorrow" | "next");
                let toggle_lbl = if is_date_view_bar {
                    if self.expanded_date_tasks.is_empty() {
                        "▸"
                    } else {
                        "▾"
                    }
                } else if self.collapsed_tasks.is_empty() {
                    "▾"
                } else {
                    "▸"
                };
                bar = bar
                    .child(self.btn("toggle_all_subtasks", toggle_lbl.to_owned(), false, pal, cx))
                    .when(!show_sidebar, |b| {
                        b.child(self.icon_btn(
                            "open_search",
                            "icons/search.svg",
                            18.,
                            pal.ink,
                            pal,
                            cx,
                        ))
                    })
                    .child(self.icon_btn(
                        "toggle_sort_menu",
                        "icons/sort.svg",
                        22.,
                        if self.sort_menu_open {
                            pal.accent
                        } else {
                            pal.ink
                        },
                        pal,
                        cx,
                    ));
                if cur_project.is_some() {
                    bar = bar.child(self.icon_btn(
                        "toggle_project_menu",
                        "icons/more.svg",
                        22.,
                        if self.project_menu_open {
                            pal.accent
                        } else {
                            pal.ink
                        },
                        pal,
                        cx,
                    ));
                }
            }
            bar
        };

        let mut center = column()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(px(if self.screen == "list" { 10. } else { 20. }))
            .pb_2()
            .gap_1()
            .bg(rgb(pal.main_bg))
            .child(top_bar);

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
        if let Some(undo) = &self.last_undo {
            let undo_title = txt(&undo.previous, "title").to_owned();
            center = center.child(
                row()
                    .p_2()
                    .rounded_xl()
                    .bg(rgb(pal.card_bg))
                    .border_1()
                    .border_color(rgb(pal.border))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .child(undo_title),
                    )
                    .child(self.btn("undo_last", self.t(142).to_owned(), true, pal, cx)),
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
        if !self.message.is_empty() {
            center = center.child(
                div()
                    .text_sm()
                    .text_color(rgb(pal.danger))
                    .child(self.message.clone()),
            );
        }

        if self.screen == "settings" {
            center = center.child(self.render_settings(pal, cx));
        } else if self.screen == "list" && self.view == "tags" && self.search.is_empty() {
            let mut tags = column().id("labels").flex_1().overflow_y_scroll();
            if self.navigation.tags.is_empty() {
                tags = tags.child(self.t(222).to_owned());
            }
            for (tag, n) in &self.navigation.tags {
                tags = tags.child(
                    self.drawer_row(
                        &format!("nav:tag:{tag}"),
                        false,
                        Some(*n),
                        false,
                        pal,
                        cx,
                        row()
                            .child(icons::icon("icons/tag.svg", 16., pal.muted))
                            .child(div().flex_1().truncate().child(tag.clone())),
                    ),
                );
            }
            center = center.child(tags);
        } else if self.screen == "list" {
            let key = format!(
                "{:p}|{:?}",
                std::sync::Arc::as_ptr(&self.state),
                (
                    &self.view,
                    &self.search,
                    &now,
                    &sort_mode,
                    &self.expanded_date_tasks,
                    &self.collapsed_tasks,
                    &self.show_all_subtasks_tasks
                )
            );
            let layout = self
                .layout
                .as_ref()
                .filter(|(k, _)| *k == key)
                .map(|(_, layout)| layout.clone())
                .unwrap_or_else(|| {
                    let all_task_rows = rows(&self.state, "tasks");
                    let del_anc = deleted_ancestor_ids(&self.state);
                    let inbox_id = bound(&self.state, "inbox");
                    let date_id = bound(&self.state, "date");
                    let visible_done_projs: HashSet<&str> = rows(&self.state, "projects")
                        .iter()
                        .filter(|p| p["shared"] == true || p["showCompleted"] == true)
                        .map(|p| txt(p, "id"))
                        .collect();
                    let mut title_by_id: std::collections::HashMap<String, usize> =
                        std::collections::HashMap::with_capacity(all_task_rows.len());
                    let mut child_counts: std::collections::HashMap<String, (usize, usize)> =
                        std::collections::HashMap::new();
                    for (i, row) in all_task_rows.iter().enumerate() {
                        title_by_id.insert(txt(row, "id").to_owned(), i);
                        if row["deleted"] != true {
                            let par = txt(row, "parent");
                            if !par.is_empty() {
                                let entry = child_counts.entry(par.to_owned()).or_default();
                                entry.1 += 1;
                                if row["done"] == true {
                                    entry.0 += 1;
                                }
                            }
                        }
                    }
                    let mut tasks: Vec<&V> = all_task_rows
                        .iter()
                        .filter(|t| {
                            if self.search.is_empty() {
                                matches_view_indexed(
                                    t,
                                    &self.view,
                                    &now,
                                    &next,
                                    &del_anc,
                                    &inbox_id,
                                    &date_id,
                                    &visible_done_projs,
                                )
                            } else {
                                t["deleted"] != true
                                    && !del_anc.contains(txt(t, "id"))
                                    && (["title", "description"]
                                        .iter()
                                        .any(|k| txt(t, k).to_lowercase().contains(&self.search))
                                        || task_tags(t)
                                            .iter()
                                            .any(|tg| tg.to_lowercase().contains(&self.search)))
                            }
                        })
                        .collect();
                    match sort_mode.as_str() {
                        "priority" => tasks
                            .sort_by_key(|t| (t["priority"].as_i64().unwrap_or(4), txt(t, "day"))),
                        "title" => tasks.sort_by_key(|t| txt(t, "title").to_lowercase()),
                        "date" => tasks
                            .sort_by_key(|t| (txt(t, "day"), t["priority"].as_i64().unwrap_or(4))),
                        _ => tasks.sort_by(|a, b| {
                            txt(a, "sortOrder")
                                .cmp(txt(b, "sortOrder"))
                                .then_with(|| txt(a, "day").cmp(txt(b, "day")))
                        }),
                    }
                    if self.view == "today" && self.search.is_empty() {
                        tasks.sort_by_key(|t| {
                            let late = t["done"] != true && is_overdue(t, &now);
                            !late
                        });
                    }

                    let is_date_view = self.search.is_empty()
                        && matches!(self.view.as_str(), "today" | "tomorrow" | "next");
                    let mut live_children_map: std::collections::HashMap<&str, Vec<&V>> =
                        std::collections::HashMap::new();
                    for row in all_task_rows {
                        let include = if self.view == "trash" && self.search.is_empty() {
                            row["deleted"] == true
                        } else {
                            row["deleted"] != true && !del_anc.contains(txt(row, "id"))
                        };
                        if include {
                            let par = txt(row, "parent");
                            if !par.is_empty() {
                                live_children_map.entry(par).or_default().push(row);
                            }
                        }
                    }
                    for ch in live_children_map.values_mut() {
                        ch.sort_by(|a, b| {
                            txt(a, "sortOrder")
                                .cmp(txt(b, "sortOrder"))
                                .then_with(|| txt(a, "day").cmp(txt(b, "day")))
                                .then_with(|| txt(a, "title").cmp(txt(b, "title")))
                        });
                    }
                    let has_children_set: HashSet<String> =
                        live_children_map.keys().map(|k| (*k).to_owned()).collect();
                    let mut hidden_sub_counts: std::collections::HashMap<String, usize> =
                        std::collections::HashMap::new();
                    let is_expanded_for = |tid: &str| -> bool {
                        if is_date_view {
                            self.expanded_date_tasks.contains(tid)
                        } else {
                            !self.collapsed_tasks.contains(tid)
                        }
                    };
                    let visible_ids: HashSet<&str> = tasks.iter().map(|t| txt(t, "id")).collect();
                    let mut roots: Vec<&V> = Vec::new();
                    for t in &tasks {
                        let par = txt(t, "parent");
                        if !par.is_empty() && visible_ids.contains(par) {
                            continue;
                        }
                        roots.push(*t);
                    }
                    let mut ordered_tasks: Vec<(&V, usize)> = Vec::new();
                    let mut visited: HashSet<&str> = HashSet::new();
                    let mut stack: Vec<(&V, usize, &str, bool)> = roots
                        .into_iter()
                        .rev()
                        .map(|t| {
                            let tid = txt(t, "id");
                            (
                                t,
                                0,
                                txt(t, "day"),
                                self.show_all_subtasks_tasks.contains(tid),
                            )
                        })
                        .collect();
                    while let Some((cur, depth, eff_parent_day, show_all_branch)) = stack.pop() {
                        let cid = txt(cur, "id");
                        if !visited.insert(cid) {
                            continue;
                        }
                        ordered_tasks.push((cur, depth.min(6)));
                        if is_expanded_for(cid) {
                            if let Some(ch) = live_children_map.get(cid) {
                                let effective_day = if txt(cur, "day").is_empty() {
                                    eff_parent_day
                                } else {
                                    txt(cur, "day")
                                };
                                let branch_show_all =
                                    show_all_branch || self.show_all_subtasks_tasks.contains(cid);
                                let mut hidden = 0usize;
                                let mut push_list = Vec::new();
                                for c in ch {
                                    let cday = txt(c, "day");
                                    let ok = !is_date_view
                                        || branch_show_all
                                        || effective_day.is_empty()
                                        || cday.is_empty()
                                        || cday == effective_day;
                                    if ok {
                                        push_list.push(*c);
                                    } else {
                                        hidden += 1;
                                    }
                                }
                                if hidden > 0 {
                                    hidden_sub_counts.insert(cid.to_owned(), hidden);
                                }
                                for c in push_list.into_iter().rev() {
                                    stack.push((c, depth + 1, effective_day, branch_show_all));
                                }
                            }
                        }
                    }
                    let is_flat_view = !self.search.is_empty()
                        || matches!(
                            self.view.as_str(),
                            "today" | "tomorrow" | "next" | "recurring" | "completed" | "trash"
                        )
                        || self.view.starts_with("tag:");

                    let is_manual = sort_mode == "manual" && self.search.is_empty();

                    let mut member_colors: std::collections::HashMap<(String, String), u32> =
                        std::collections::HashMap::new();
                    for p in rows(&self.state, "projects") {
                        let pid = txt(p, "id");
                        if let Some(ms) = p["members"].as_array() {
                            for m in ms {
                                if let Some(c) = theme::parse_hex_color(txt(m, "color")) {
                                    member_colors
                                        .insert((pid.to_owned(), txt(m, "login").to_owned()), c);
                                }
                            }
                        }
                    }
                    let mut group = None;
                    let ordered = ordered_tasks
                        .into_iter()
                        .map(|(t, depth)| {
                            let late = t["done"] != true && is_overdue(t, &now);
                            let header = depth == 0 && group != Some(late);
                            if header {
                                group = Some(late);
                            }
                            (title_by_id[txt(t, "id")], depth, header)
                        })
                        .collect();
                    std::rc::Rc::new(TaskLayout {
                        ordered,
                        title_by_id,
                        child_counts,
                        hidden_sub_counts,
                        has_children_set,
                        member_colors,
                        is_flat_view,
                        is_date_view,
                        is_manual,
                    })
                });
            self.layout = Some((key, layout.clone()));
            let mut list = column().flex_1().id("tasks").min_h_0().gap(px(5.)).pr_2();
            if let Some(p) = cur_project.as_ref().filter(|_| self.search.is_empty()) {
                let note = txt(p, "description");
                if !note.is_empty() {
                    list = list.child(
                        div()
                            .pl(px(24.))
                            .text_size(px(16.))
                            .text_color(rgb(pal.muted))
                            .truncate()
                            .child(note.to_owned()),
                    );
                }
                list = list.child(
                    row()
                        .ml(px(24.))
                        .border_b_1()
                        .border_color(rgb(pal.border))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(16.))
                                .child(self.t(226).to_owned()),
                        )
                        .child(
                            div()
                                .text_color(rgb(pal.muted))
                                .text_size(px(13.))
                                .child(layout.ordered.len().to_string()),
                        )
                        .child(div().flex_1())
                        .child(self.icon_btn("new_task", "icons/plus.svg", 19., pal.ink, pal, cx)),
                );
            }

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
            let now = now.clone();
            let next = next.clone();
            let state = self.state.clone();
            if self.task_list.item_count() != layout.ordered.len() {
                self.task_list.reset(layout.ordered.len());
            }
            let tasks = gpui::list(self.task_list.clone(), move |ix, _, app| {
                entity.update(app, |h, cx| {
                    let (index, depth, header) = layout.ordered[ix];
                    let (is_flat_view, is_date_view, is_manual) =
                        (layout.is_flat_view, layout.is_date_view, layout.is_manual);
                    let t = &rows(&state, "tasks")[index];
                    let mut list =
                        column()
                            .w_full()
                            .gap_0()
                            .pb(if ix + 1 == layout.ordered.len() {
                                px(84.)
                            } else {
                                px(0.)
                            });
                    let id = txt(t, "id").to_owned();
                    let title_str = txt(t, "title").to_owned();
                    let late = t["done"] != true && is_overdue(t, &now);
                    if depth == 0 && h.view == "today" && h.search.is_empty() && header {
                        list = list.child(
                            div()
                                .mt_2()
                                .ml(px(24.))
                                .pb_2()
                                .mb_1()
                                .border_b_1()
                                .border_color(rgb(pal.border))
                                .text_size(px(16.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(if late { pal.danger } else { pal.ink }))
                                .child(if late {
                                    h.t(15).to_owned()
                                } else {
                                    h.t(3).to_owned()
                                }),
                        );
                    }
                    let done = t["done"] == true;
                    let by = txt(t, "byName");
                    let prio_col = theme::priority_color(&pal, t["priority"].as_i64().unwrap_or(4));
                    let member_col = if done && !by.is_empty() {
                        layout
                            .member_colors
                            .get(&(txt(t, "project").to_owned(), by.to_owned()))
                            .copied()
                    } else {
                        None
                    };
                    let strike = if by.is_empty() {
                        pal.muted
                    } else {
                        member_col.unwrap_or_else(|| {
                            [0x9567b8, 0xbf603f, 0x33766a, 0x4177bc]
                                [by.bytes().map(usize::from).sum::<usize>() % 4]
                        })
                    };

                    let mut meta_items: Vec<Div> = Vec::new();
                    let due = display_day(t);
                    let badge = (!due.is_empty()).then(|| {
                        let day_label = if due.as_ref() == now {
                            h.t(3).to_owned()
                        } else if due.as_ref() == next {
                            h.t(4).to_owned()
                        } else {
                            due.to_string()
                        };
                        let time = display_time(t);
                        let label = format!(
                            "{day_label}{}{}{}",
                            count(t, &now),
                            if time.is_empty() { "" } else { " " },
                            time
                        );
                        let (bg, fg) = if late {
                            (if h.dark { 0x402328 } else { 0xffdddd }, pal.danger)
                        } else if due.as_ref() == now {
                            if h.dark {
                                (0x193b29, 0x47d88d)
                            } else {
                                (0xd8f0e2, 0x137543)
                            }
                        } else {
                            (pal.sidebar_bg, pal.ink)
                        };
                        div()
                            .rounded_md()
                            .px_1p5()
                            .py_0p5()
                            .text_size(px(13.))
                            .whitespace_nowrap()
                            .text_color(rgb(fg))
                            .bg(rgb(bg))
                            .child(label)
                    });
                    let c_at = txt(t, "completedAt");
                    if done && !c_at.is_empty() {
                        meta_items.push(div().child(format!(
                            "✓ {}",
                            c_at.chars().take(16).collect::<String>().replace('T', " ")
                        )));
                    }
                    let c_cnt = t["completedCount"].as_u64().unwrap_or(0);
                    if c_cnt > 0 {
                        meta_items.push(div().child(format!("↻{c_cnt}")));
                    }
                    let proj_id = txt(t, "project");
                    let b_inbox = bound(&h.state, "inbox");
                    let b_date = bound(&h.state, "date");
                    if proj_id != b_inbox && proj_id != b_date && proj_id != h.view {
                        let (p_icon, p_name) = h.nav_parts(proj_id);
                        if !p_name.trim().is_empty() {
                            let mut pr = row().gap(px(4.));
                            if let Some(ic) = p_icon {
                                pr = pr.child(emoji_span(ic, 12.));
                            }
                            meta_items.push(pr.child(p_name));
                        }
                    }
                    for tg in task_tags(t) {
                        meta_items.push(div().child(format!("#{tg}")));
                    }
                    if !txt(t, "url").is_empty() {
                        meta_items.push(emoji_span("🔗", 12.));
                    }
                    if !txt(t, "fileUrl").is_empty() {
                        meta_items.push(emoji_span("📁", 12.));
                    }
                    if !rows(t, "images").is_empty() {
                        meta_items.push(
                            row()
                                .gap(px(2.))
                                .child(emoji_span("🖼️", 12.))
                                .child(rows(t, "images").len().to_string()),
                        );
                    }
                    if let Some(&(done_subs, total_subs)) = layout.child_counts.get(id.as_str()) {
                        if total_subs > 0 {
                            meta_items.push(div().child(format!("{done_subs}/{total_subs}")));
                        }
                    }
                    if is_flat_view {
                        let par_id = txt(t, "parent");
                        if !par_id.is_empty() {
                            if let Some(&index) = layout.title_by_id.get(par_id) {
                                let par_title = txt(&rows(&state, "tasks")[index], "title");
                                meta_items.push(div().child(format!("↳ {par_title}")));
                            }
                        }
                    }
                    if !rows(t, "comments").is_empty() {
                        meta_items.push(
                            row()
                                .gap(px(2.))
                                .child(emoji_span("💬", 12.))
                                .child(rows(t, "comments").len().to_string()),
                        );
                    }

                    let target = format!("edit:{id}");
                    let is_selected = h.selected_task_id.as_deref() == Some(id.as_str());
                    let check_key = format!("check:{id}");
                    let check_btn = div()
                        .id(SharedString::from(check_key.clone()))
                        .size(px(19.))
                        .flex_shrink_0()
                        .rounded(px(6.))
                        .border_2()
                        .border_color(rgb(if done { strike } else { prio_col }))
                        .when(done, |d| d.bg(rgb(strike)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(done, |d| {
                            d.child(icons::icon("icons/check.svg", 14., 0xffffff))
                        })
                        .on_click(cx.listener(move |h, _, w, cx| h.act(&check_key, w, cx)));

                    let mut title_line = row().w_full().min_w_0().gap_2();
                    if let Some(tc) = theme::parse_hex_color(txt(t, "color")) {
                        title_line =
                            title_line.child(div().w(px(8.)).h(px(8.)).rounded_full().bg(rgb(tc)));
                    }
                    title_line = title_line.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(17.))
                            .font_weight(FontWeight::NORMAL)
                            .when(done, |x| x.line_through().text_color(rgb(strike)))
                            .child(title_str.clone()),
                    );
                    if done && !by.is_empty() {
                        title_line = title_line.child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_full()
                                .bg(rgb(strike))
                                .text_color(rgb(0xffffff))
                                .text_size(px(10.))
                                .child(initials(by)),
                        );
                    }

                    let task_body = column()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .id(SharedString::from(target.clone()))
                        .cursor_pointer()
                        .child(title_line)
                        .when(!meta_items.is_empty(), |col| {
                            let mut meta_row = row()
                                .flex_wrap()
                                .gap(px(6.))
                                .text_size(px(12.))
                                .text_color(rgb(if late { pal.danger } else { pal.muted }));
                            for (i, item) in meta_items.into_iter().enumerate() {
                                if i > 0 {
                                    meta_row = meta_row.child("·");
                                }
                                meta_row = meta_row.child(item);
                            }
                            col.child(meta_row)
                        })
                        .on_click(cx.listener(move |h, _, w, cx| h.act(&target, w, cx)));

                    let card_id = format!("task-card:{id}");
                    let drag_id = id.clone();
                    let drop_id = id.clone();
                    let ghost_title = title_str.clone();
                    let mut card = row()
                        .id(SharedString::from(card_id))
                        .w_full()
                        .pl(px(depth.min(5) as f32 * 23.))
                        .pr(px(6.))
                        .py(px(3.))
                        .min_h(px(35.))
                        .gap(px(7.))
                        .rounded_md()
                        .when(is_selected, |d| d.bg(rgb(pal.active_bg)))
                        .hover(move |s| {
                            if is_selected {
                                s
                            } else {
                                s.bg(rgb(pal.card_hover))
                            }
                        });
                    let has_children = layout.has_children_set.contains(&id);
                    let expanded = if is_date_view {
                        h.expanded_date_tasks.contains(&id)
                    } else {
                        !h.collapsed_tasks.contains(&id)
                    };
                    let toggle = format!("toggle_task_collapse:{id}");
                    card = card
                        .child(div().w(px(17.)).flex_shrink_0().when(has_children, |d| {
                            d.child(
                                div()
                                    .id(SharedString::from(toggle.clone()))
                                    .cursor_pointer()
                                    .text_color(rgb(pal.muted))
                                    .child(if expanded { "▾" } else { "▸" })
                                    .on_click(
                                        cx.listener(move |h, _, w, cx| h.act(&toggle, w, cx)),
                                    ),
                            )
                        }))
                        .child(check_btn)
                        .when_some(badge, |d, b| d.child(b))
                        .child(task_body);

                    if layout.has_children_set.contains(&id) {
                        let is_exp = expanded;
                        if is_date_view && is_exp {
                            let sk = format!("toggle_task_show_all_subs:{id}");
                            let show_all_on = h.show_all_subtasks_tasks.contains(&id);
                            let hidden_cnt =
                                layout.hidden_sub_counts.get(&id).copied().unwrap_or(0);
                            if show_all_on && !txt(t, "day").is_empty() {
                                card = card.child(h.btn(&sk, h.t(206).to_owned(), true, pal, cx));
                            } else if hidden_cnt > 0 {
                                card = card.child(h.btn(
                                    &sk,
                                    format!("{} (+{hidden_cnt})", h.t(205)),
                                    false,
                                    pal,
                                    cx,
                                ));
                            }
                        }
                    }

                    if h.view == "trash" && h.search.is_empty() {
                        let pk = format!("purge_task:{id}");
                        card = card.child(
                            div()
                                .id(SharedString::from(pk.clone()))
                                .cursor_pointer()
                                .text_xs()
                                .text_color(rgb(pal.danger))
                                .child("×")
                                .on_click(cx.listener(move |h, _, w, cx| h.act(&pk, w, cx))),
                        );
                    }

                    if is_manual {
                        let up_key = format!("move_task_up:{id}");
                        let dn_key = format!("move_task_down:{id}");
                        card = card
                            .child(
                                div()
                                    .id(SharedString::from(up_key.clone()))
                                    .cursor_pointer()
                                    .text_xs()
                                    .text_color(rgb(pal.muted))
                                    .child("↑")
                                    .on_click(
                                        cx.listener(move |h, _, w, cx| h.act(&up_key, w, cx)),
                                    ),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(dn_key.clone()))
                                    .cursor_pointer()
                                    .text_xs()
                                    .text_color(rgb(pal.muted))
                                    .child("↓")
                                    .on_click(
                                        cx.listener(move |h, _, w, cx| h.act(&dn_key, w, cx)),
                                    ),
                            )
                            .on_drag(
                                DraggedTask {
                                    id: drag_id,
                                    title: ghost_title,
                                },
                                move |dragged, _, _, cx| {
                                    let t = dragged.title.clone();
                                    cx.new(|_| DragGhost {
                                        title: t,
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
                                h.reorder_task_to(&dragged.id, &drop_id, cx);
                            }));
                    }

                    list.child(card).into_any_element()
                })
            })
            .flex_1()
            .w_full()
            .min_h_0();
            list = list.child(tasks);
            center = center.child(list);

            // Floating task capture
            if !bound(&self.state, "inbox").is_empty() && !has_detail {
                center = center.child(
                    div()
                        .id("fab-new-task")
                        .absolute()
                        .bottom(px(30.))
                        .right(px(30.))
                        .size(px(50.))
                        .rounded_full()
                        .bg(rgb(pal.accent))
                        .shadow_lg()
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icons::icon("icons/plus.svg", 24., 0xffffff))
                        .on_click(cx.listener(|h, _, w, cx| h.act("new_task", w, cx))),
                );
            }

            // Floating Sort dropdown menu
            if self.sort_menu_open {
                let mut menu = column()
                    .id("sort-menu")
                    .absolute()
                    .top(px(52.))
                    .right(px(if cur_project.is_some() { 54. } else { 20. }))
                    .w(px(196.))
                    .p_1p5()
                    .gap(px(2.))
                    .rounded_xl()
                    .bg(rgb(pal.card_bg))
                    .border_1()
                    .border_color(rgb(pal.border))
                    .shadow_lg();
                for (mode, label_id) in [
                    ("manual", 23),
                    ("date", 24),
                    ("priority", 25),
                    ("title", 26),
                ] {
                    let active = sort_mode == mode;
                    let k = format!("sort:{mode}");
                    let mut item = row()
                        .id(SharedString::from(format!("sort-opt:{mode}")))
                        .w_full()
                        .px_2p5()
                        .py_1p5()
                        .rounded_lg()
                        .cursor_pointer()
                        .text_sm()
                        .text_color(rgb(if active { pal.accent } else { pal.ink }))
                        .hover(move |s| s.bg(rgb(pal.card_hover)))
                        .child(div().flex_1().child(self.t(label_id).to_owned()))
                        .on_click(cx.listener(move |h, _, w, cx| h.act(&k, w, cx)));
                    if active {
                        item = item.child(icons::icon("icons/check.svg", 15., pal.accent));
                    }
                    menu = menu.child(item);
                }
                center = center.child(menu);
            }

            // Floating Project overflow (⋮) dropdown menu
            if self.project_menu_open {
                if let Some(proj) = &cur_project {
                    let mut menu = column()
                        .id("project-menu")
                        .absolute()
                        .top(px(52.))
                        .right(px(20.))
                        .w(px(210.))
                        .p_1p5()
                        .gap(px(2.))
                        .rounded_xl()
                        .bg(rgb(pal.card_bg))
                        .border_1()
                        .border_color(rgb(pal.border))
                        .shadow_lg();

                    if proj["shared"] != true {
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
                    center = center.child(menu);
                }
            }
        } else {
            // Modal screens: project / edit_project / subproject / share / preview
            let mut form = column()
                .id("modal-form")
                .overflow_y_scroll()
                .flex_1()
                .p_4()
                .rounded_xl()
                .bg(rgb(pal.card_bg))
                .border_1()
                .border_color(rgb(pal.border))
                .gap_3();
            for f in &self.inputs {
                form = form.child(Input::new(f));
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
                    // Project / Subproject / Edit project with full Unicode Emoji Picker & color swatches
                    let cur_icon = txt(&self.draft, "icon");
                    form = form.child(
                        row()
                            .child(emoji_span(
                                if cur_icon.is_empty() {
                                    "📂".to_owned()
                                } else {
                                    cur_icon.to_owned()
                                },
                                28.,
                            ))
                            .child(self.btn("emoji_search", self.t(1).to_owned(), false, pal, cx)),
                    );
                    let mut group_row = row().flex_wrap().gap_1();
                    for (idx, (_, icon, _)) in emoji::GROUPS.iter().enumerate() {
                        group_row = group_row.child(self.emoji_btn(
                            &format!("emoji_group:{idx}"),
                            icon,
                            18.,
                            self.emoji_query.is_empty() && self.emoji_group == idx,
                            pal,
                            cx,
                        ));
                    }
                    let mut emoji_grid = row().flex_wrap().gap_1();
                    for em in emoji::list_emojis(self.emoji_group, &self.emoji_query, 64) {
                        emoji_grid = emoji_grid.child(self.emoji_btn(
                            &format!("pick_emoji:{em}"),
                            em,
                            20.,
                            cur_icon == em,
                            pal,
                            cx,
                        ));
                    }
                    let mut swatches = row().flex_wrap().gap_1();
                    for hex in theme::COLOR_SWATCHES {
                        let active = txt(&self.draft, "color") == *hex;
                        let k = format!("proj_color:{hex}");
                        let mut dot = div()
                            .id(SharedString::from(k.clone()))
                            .w(px(22.))
                            .h(px(22.))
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
                        swatches = swatches.child(dot);
                    }
                    form = form.child(swatches).child(group_row).child(emoji_grid);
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
                center = center.child(form);
            } else {
                let submit_label = if submit == "caldav_fetch" {
                    self.t(126).to_owned()
                } else {
                    self.t(112).to_owned()
                };
                center = center.child(form.child(self.btn(submit, submit_label, true, pal, cx)));
            }
        }

        let resizing = self.resizing_sidebar;
        let resize_handle = div()
            .id("sidebar-resize")
            .w(px(5.))
            .h_full()
            .flex_shrink_0()
            .cursor_col_resize()
            .bg(rgb(pal.main_bg))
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
                    .bg(rgb(if resizing { pal.accent } else { pal.border })),
            );

        let mut layout = div()
            .id("root-layout")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|h, ev: &KeyDownEvent, win, cx| {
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
            .font_family("Roboto")
            .text_size(px(17.))
            .flex()
            .flex_row()
            .size_full()
            .gap_0()
            .text_color(rgb(pal.ink))
            .bg(rgb(pal.main_bg))
            .on_mouse_move(cx.listener(|h, ev: &MouseMoveEvent, win, cx| {
                if h.resizing_detail {
                    h.local_cfg.detail_width = (f32::from(win.viewport_size().width)
                        - f32::from(ev.position.x))
                    .clamp(350., 660.);
                    cx.notify();
                }
                if h.resizing_sidebar {
                    let w = f32::from(ev.position.x).clamp(246., 420.);
                    if (w - h.local_cfg.sidebar_width).abs() > 0.5 {
                        h.local_cfg.sidebar_width = w;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|h, _, _, cx| {
                    if h.resizing_sidebar || h.resizing_detail {
                        h.resizing_detail = false;
                        h.resizing_sidebar = false;
                        h.store.save_local_settings(&h.local_cfg);
                        cx.notify();
                    }
                }),
            )
            .when_some(sidebar, |layout, sidebar| {
                layout.child(sidebar).child(resize_handle)
            })
            .child(center)
            .on_drop(cx.listener(|h, paths: &ExternalPaths, _, cx| {
                if h.selected_task_id.is_none() || !h.draft.is_object() {
                    return;
                }
                let space = 100usize.saturating_sub(rows(&h.draft, "images").len());
                let file_paths: Vec<std::path::PathBuf> = paths.paths().to_vec();
                if file_paths.is_empty() || space == 0 {
                    return;
                }
                let photos = h.store.1.clone();
                let profile = txt(&h.state, "id").to_owned();
                let task = h.draft["id"].clone();
                h.staging_photos += 1;
                cx.spawn(async move |this, cx| {
                    let res = cx
                        .background_executor()
                        .spawn(async move { photos.stage(&profile, file_paths, space) })
                        .await;
                    let _ = this.update(cx, |h, cx| {
                        h.staging_photos -= 1;
                        if h.draft["id"] == task {
                            match res {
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
            }));

        if has_detail {
            layout = layout
                .child(
                    div()
                        .id("detail-resize")
                        .cursor_col_resize()
                        .w(px(5.))
                        .h_full()
                        .flex_shrink_0()
                        .hover(move |d| d.bg(rgb(pal.accent)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|h, _, _, cx| {
                                h.resizing_detail = true;
                                cx.notify();
                            }),
                        ),
                )
                .child(self.render_detail_pane(pal, cx).w(px(detail_width)));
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
            Theme::global_mut(cx).font_family = "Roboto".into();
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
                    px(cfg.window_width.clamp(760., 2400.)),
                    px(cfg.window_height.clamp(520., 1600.)),
                ),
                cx,
            );
            cx.open_window(
                WindowOptions {
                    app_id: Some(APP_ID.into()),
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
                                                    if request[0] == 1
                                                        && h.screen == "list"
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
                    cx.new(|cx| Root::new(view, win, cx))
                },
            )
            .detach();
            cx.activate(true);
        });
}

#[cfg(test)]
mod ui_tests {
    use super::{Undo, json};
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
