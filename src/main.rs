mod ics;
mod notifications;
mod photos;
mod repeats;
mod vault;
use gpui::prelude::FluentBuilder;
mod store;
use gpui::*;
use gpui_component::{
    Root,
    input::{Input, InputState},
};
use serde_json::{Value as V, json};
use std::time::Duration;
use store::*;

const PURPLE: u32 = 0x5947ba;
const INK: u32 = 0x27263b;
const MUTED: u32 = 0x747387;
const NAV: &[(&str, &str, &str)] = &[
    ("inbox", "Inbox", "Входящие"),
    ("today", "Today", "Сегодня"),
    ("tomorrow", "Tomorrow", "Завтра"),
    ("next", "Next", "Далее"),
    ("recurring", "Recurring", "Повторяющиеся"),
    ("completed", "Completed", "Выполнено"),
    ("trash", "Trash", "Корзина"),
];

struct Hina {
    store: Store,
    state: V,
    screen: String,
    view: String,
    inputs: Vec<Entity<InputState>>,
    draft: V,
    ru: bool,
    message: String,
    busy: bool,
    session: Option<Session>,
    seed: String,
    search: String,
    preview: Option<std::sync::Arc<gpui::Image>>,
}
fn row() -> Div {
    div().flex().flex_row().items_center().gap_2()
}
fn column() -> Div {
    div().flex().flex_col().gap_2()
}
impl Hina {
    fn new(cx: &mut Context<Self>) -> Self {
        let store = Store::open();
        let ru = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(|k| std::env::var(k).ok())
            .find(|s| !s.is_empty())
            .is_some_and(|s| s.starts_with("ru"));
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                if this
                    .update(cx, |h, cx| {
                        if notifications::reminders(&mut h.state) {
                            h.store.save(&h.state);
                        }
                        if h.screen == "list" {
                            h.sync(cx)
                        }
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        // The compositor may expose a new X11 surface after the initial render.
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
                            h.sync(cx)
                        } else {
                            h.message = h.tr("Sign in to sync", "Войди для синхронизации").into()
                        }
                        cx.notify()
                    }
                });
            })
            .detach();
        }
        Self {
            state,
            store,
            screen: "list".into(),
            view: "today".into(),
            inputs: vec![],
            draft: V::Null,
            ru,
            message: String::new(),
            busy: false,
            session: None,
            seed: String::new(),
            search: String::new(),
            preview: None,
        }
    }
    fn tr(&self, en: &'static str, ru: &'static str) -> &'static str {
        if self.ru { ru } else { en }
    }
    fn label(&self, k: &str) -> String {
        if k == "date" {
            return self.tr("By date", "По дате").into();
        }
        if let Some((_, en, ru)) = NAV.iter().find(|x| x.0 == k) {
            return self.tr(en, ru).into();
        }
        rows(&self.state, "projects")
            .iter()
            .find(|p| p["id"] == k)
            .map(|p| format!("{} {}", txt(p, "icon"), txt(p, "name")))
            .unwrap_or_default()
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
            .collect()
    }
    fn field(&self, i: usize, cx: &App) -> String {
        self.inputs[i].read(cx).value().to_string()
    }
    fn save(&mut self, s: V) -> bool {
        if !self.store.save(&s) {
            self.message = "SQLite · write failed".into();
            return false;
        }
        self.state = s;
        true
    }
    fn sync(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(mut session) = self.session.clone() else {
            return;
        };
        self.busy = true;
        let state = self.state.clone();
        let photos = self.store.1.clone();
        let n = batch(&state).len();
        let p = rows(&state, "create").len();
        cx.spawn(async move |this, cx| {
            let profile = txt(&state, "id").to_owned();
            let (result, session) = cx
                .background_executor()
                .spawn(async move {
                    let result = session
                        .renew(txt(&state, "id"))
                        .and_then(|_| session.sync(&state, &photos));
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
                    Ok(reply) => {
                        h.message.clear();
                        let mut updated = reconcile(h.state.clone(), &reply, n, p);
                        notifications::events(&mut updated, &reply, h.ru);
                        h.save(updated);
                    }
                    Err(e) if e == "HTTP 401" => {
                        h.message = h
                            .tr(
                                "Session expired. Sign in again.",
                                "Сессия истекла. Войди снова.",
                            )
                            .into()
                    }
                    Err(e) => h.message = e,
                }
                cx.notify()
            });
        })
        .detach()
    }
    fn connect(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let session = Session {
            host: self.field(0, cx),
            token: String::new(),
            refresh: String::new(),
            renew_at: 0,
        };
        let mut data = json!({"device":"Linux","login":self.field(1,cx),"password":self.field(2,cx),"code":self.field(3,cx)});
        if !self.field(4, cx).is_empty() {
            data["invite"] = json!(self.field(4, cx));
            data["secret"] = json!(self.seed)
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
                            h.message = "Invalid response".into();
                            cx.notify();
                            return;
                        }
                        let profile = format!("{}|{}", session.host.trim_end_matches('/'), id);
                        let mut local = h.store.load(&profile);
                        local["host"] = json!(session.host);
                        local["login"] = r["login"].clone();
                        if !h.save(local) {
                            cx.notify();
                            return;
                        }
                        h.store.select(&profile);
                        let copy = session.clone();
                        cx.background_executor()
                            .spawn(async move {
                                let _ = copy.remember(&profile);
                            })
                            .detach();
                        h.session = Some(session);
                        h.back();
                        h.view = "today".into();
                        h.sync(cx);
                    }
                    Err(e) => h.message = e,
                }
                cx.notify()
            });
        })
        .detach();
    }
    fn back(&mut self) {
        self.preview = None;
        self.screen = "list".into();
        self.inputs.clear();
        self.seed.clear();
        self.message.clear()
    }
    fn apply(&mut self, b: V, project: bool, cx: &mut Context<Self>) {
        let mut s = self.state.clone();
        apply(&mut s, b, project);
        if self.save(s) {
            self.back();
            self.sync(cx)
        }
    }
    fn edit(&mut self, b: V, win: &mut Window, cx: &mut Context<Self>) {
        self.screen = "edit".into();
        self.fields(
            &[
                (self.tr("Title", "Название"), txt(&b, "title"), false),
                (
                    self.tr("Date YYYY-MM-DD", "Дата ГГГГ-ММ-ДД"),
                    txt(&b, "day"),
                    false,
                ),
                (self.tr("Time HH:mm", "Время ЧЧ:ММ"), txt(&b, "time"), false),
                (
                    self.tr("Description", "Описание"),
                    txt(&b, "description"),
                    false,
                ),
                (self.tr("Tags", "Теги"), txt(&b, "tags"), false),
                ("URL", txt(&b, "url"), false),
                (
                    self.tr("File or folder", "Файл или папка"),
                    txt(&b, "fileUrl"),
                    false,
                ),
                (
                    self.tr("Reminder in minutes before", "Напомнить за минут"),
                    txt(&b, "offset"),
                    false,
                ),
                (self.tr("New subtask", "Новая подзадача"), "", false),
                (
                    self.tr("Image URL (HTTPS)", "Ссылка на изображение (HTTPS)"),
                    "",
                    false,
                ),
            ],
            win,
            cx,
        );
        self.draft = b;
    }
    fn act(&mut self, a: &str, win: &mut Window, cx: &mut Context<Self>) {
        let (op, id) = a.split_once(':').unwrap_or((a, ""));
        match op {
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
                self.busy = true;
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
                        h.busy = false;
                        if h.screen == "edit" && h.draft["id"] == task {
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
                        cx.notify()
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
                                        s.renew(&profile)?
                                    }
                                }
                                photos.preview(session.as_ref(), &profile, &item)
                            })();
                            (result, session)
                        })
                        .await;
                    let _ = this.update(cx, |h, cx| {
                        h.busy = false;
                        h.session = session;
                        if h.screen == "edit" && h.draft["id"] == task {
                            match result {
                                Ok(image) => {
                                    h.preview = Some(image);
                                    h.message.clear()
                                }
                                Err(e) => h.message = e,
                            }
                        }
                        cx.notify()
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
                                h.screen = "preview".into()
                            }
                            Err(e) => h.message = e,
                        }
                        cx.notify()
                    });
                })
                .detach();
            }
            "import" => {
                let mut s = self.state.clone();
                ics::include(&mut s, &self.draft);
                if self.save(s) {
                    self.back();
                    self.view = "inbox".into();
                    self.sync(cx)
                }
            }
            "copy" if !rows(&self.state, "drafts").is_empty() => {
                let mut s = self.state.clone();
                keep_copy(&mut s);
                if self.save(s) {
                    self.sync(cx)
                }
            }
            "nav" => {
                self.view = id.to_owned();
                self.search.clear();
                self.back()
            }
            "back" => self.back(),
            "sync" => self.sync(cx),
            "local" if !self.busy => {
                self.session = None;
                self.store.select("local");
                self.state = self.store.load("local");
                self.view = "today".into();
                self.back()
            }
            "lang" => self.ru = !self.ru,
            "find" => {
                self.screen = "search".into();
                let text = self.search.clone();
                self.fields(&[(self.tr("Search", "Поиск"), &text, false)], win, cx)
            }
            "filter" => {
                self.search = self.field(0, cx).to_lowercase();
                self.back()
            }
            "server" => {
                self.screen = "connect".into();
                self.seed = seed();
                let host = self.state["host"].as_str().unwrap_or("https://").to_owned();
                let login = txt(&self.state, "login").to_owned();
                self.fields(
                    &[
                        ("https://", &host, false),
                        (self.tr("Login", "Логин"), &login, false),
                        (self.tr("Password", "Пароль"), "", true),
                        ("TOTP", "", false),
                        (
                            self.tr(
                                "Invitation · registration only",
                                "Приглашение · для регистрации",
                            ),
                            "",
                            true,
                        ),
                    ],
                    win,
                    cx,
                )
            }
            "login" => self.connect(cx),
            "share" => {
                self.screen = "share".into();
                self.fields(
                    &[(self.tr("Member login", "Логин участника"), "", false)],
                    win,
                    cx,
                )
            }
            "invite" if !self.busy => {
                if let Some(mut session) = self.session.clone() {
                    let request = json!({"project":self.view,"share":self.field(0,cx),"account":self.state["id"]});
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
                                h.message = e
                            } else {
                                h.back();
                                h.sync(cx)
                            }
                            cx.notify()
                        });
                    })
                    .detach();
                }
            }
            "project" | "subproject" => {
                self.screen = op.into();
                self.fields(
                    &[
                        (self.tr("Name", "Название"), "", false),
                        ("Emoji", "📂", false),
                    ],
                    win,
                    cx,
                )
            }
            "create" => {
                let name = self.field(0, cx);
                if !matches!(name.trim(), "" | "date" | "inbox") {
                    let mut p = json!({"id":uid(),"name":name.trim(),"icon":self.field(1,cx)});
                    if self.screen == "subproject" {
                        p["parent"] = json!(self.view)
                    }
                    self.apply(p, true, cx)
                }
            }
            "new" => {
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
                if !project.is_empty() {
                    self.edit(
                        json!({"id":uid(),"project":project,"priority":4,"day":d}),
                        win,
                        cx,
                    )
                }
            }
            "edit" | "check" | "trash" => {
                if let Some(mut t) = rows(&self.state, "tasks")
                    .iter()
                    .find(|t| t["id"] == id)
                    .cloned()
                {
                    if op == "edit" {
                        self.edit(t, win, cx)
                    } else {
                        if op == "check" && t["daily"] == true && t["done"] == true {
                            return;
                        }
                        let key = if op == "check" { "done" } else { "deleted" };
                        t[key] = json!(t[key] != true);
                        self.apply(t, false, cx)
                    }
                }
            }
            "pick" => self.draft["project"] = json!(id),
            "priority" => self.draft["priority"] = json!(id.parse::<u8>().unwrap_or(4)),
            "repeat" => {
                self.draft["daily"] = json!(!id.is_empty());
                self.draft["repeat"] = json!(id);
            }
            "child" | "dropchild" => {
                if let Some(items) = self.draft["subtasks"].as_array_mut() {
                    if op == "dropchild" {
                        items.retain(|i| i["id"] != id)
                    } else if let Some(item) = items.iter_mut().find(|i| i["id"] == id) {
                        item["done"] = json!(item["done"] != true)
                    }
                }
            }
            "save" if !self.busy => {
                let mut b = self.draft.clone();
                let link = self.field(9, cx);
                let link = link.trim();
                if !link.is_empty() {
                    let mut images = rows(&b, "images").to_vec();
                    if images.len() >= 100
                        || !url::Url::parse(link).is_ok_and(|u| {
                            u.scheme() == "https"
                                && u.username().is_empty()
                                && u.password().is_none()
                        })
                    {
                        self.message = self
                            .tr(
                                "Check image URL or limit",
                                "Проверь ссылку и число изображений",
                            )
                            .into();
                        cx.notify();
                        return;
                    }
                    images.push(json!({"url":link}));
                    b["images"] = json!(images);
                }
                for (i, k) in [
                    "title",
                    "day",
                    "time",
                    "description",
                    "tags",
                    "url",
                    "fileUrl",
                    "offset",
                ]
                .iter()
                .enumerate()
                {
                    b[*k] = json!(self.field(i, cx).trim())
                }
                let child = self.field(8, cx);
                if !child.trim().is_empty() {
                    let mut children = rows(&b, "subtasks").to_vec();
                    if children.len() >= 100 || child.len() > 1024 {
                        self.message = self.tr("Subtask limit", "Превышен лимит подзадач").into();
                        return;
                    }
                    children.push(json!({"id":uid(),"title":child.trim(),"done":false}));
                    b["subtasks"] = json!(children);
                }
                if b["day"] != self.draft["day"] {
                    b["anchorDay"] = V::Null
                }
                let d = txt(&b, "day");
                if txt(&b, "title").is_empty()
                    || (!txt(&b, "offset").is_empty()
                        && !matches!(txt(&b, "offset").parse::<u32>(), Ok(0..=5256000)))
                    || ((!d.is_empty() || b["daily"] == true)
                        && d.parse::<chrono::NaiveDate>().is_err())
                    || (!txt(&b, "time").is_empty()
                        && chrono::NaiveTime::parse_from_str(txt(&b, "time"), "%H:%M").is_err())
                {
                    self.message = self
                        .tr(
                            "Check title, date and time",
                            "Проверь название, дату и время",
                        )
                        .into()
                } else {
                    self.apply(b, false, cx)
                }
            }
            _ => (),
        }
        cx.notify()
    }
    fn button(
        &self,
        key: &str,
        label: impl Into<SharedString>,
        active: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let k = key.to_string();
        div()
            .id(SharedString::from(k.clone()))
            .flex_shrink_0()
            .cursor_pointer()
            .rounded_md()
            .px_3()
            .py_2()
            .text_sm()
            .bg(rgb(if active { 0xebe8ff } else { 0xf6f6fb }))
            .text_color(rgb(if active { PURPLE } else { INK }))
            .hover(|x| x.bg(rgb(0xe4e1f9)))
            .child(label.into())
            .on_click(cx.listener(move |h, _, w, cx| h.act(&k, w, cx)))
    }
}
impl Render for Hina {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut sidebar = column()
            .w(px(226.))
            .h_full()
            .flex_shrink_0()
            .p_4()
            .bg(rgb(0xf6f6fb))
            .child(
                div()
                    .px_3()
                    .py_4()
                    .text_2xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(PURPLE))
                    .child("Hina"),
            )
            .child(self.button(
                "find",
                self.tr("Search", "Поиск"),
                !self.search.is_empty(),
                cx,
            ));
        let mut menu = column().id("navigation").flex_1().overflow_y_scroll();
        for (k, en, ru) in NAV {
            menu =
                menu.child(self.button(&format!("nav:{k}"), self.tr(en, ru), self.view == *k, cx))
        }
        menu = menu.child(
            div()
                .mt_4()
                .px_3()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(self.tr("PROJECTS", "ПРОЕКТЫ")),
        );
        for p in rows(&self.state, "projects") {
            if matches!(txt(p, "name"), "date" | "inbox") {
                continue;
            }
            let id = txt(p, "id");
            menu = menu.child(self.button(
                &format!("nav:{id}"),
                format!(
                    "{}{} {}",
                    if p["parent"].is_string() { "    " } else { "" },
                    txt(p, "icon"),
                    txt(p, "name")
                ),
                self.view == id,
                cx,
            ))
        }
        sidebar = sidebar
            .child(menu.child(self.button(
                "project",
                self.tr("+  Project", "+  Проект"),
                false,
                cx,
            )))
            .child(self.button("ics", self.tr("Import ICS", "Импорт ICS"), false, cx))
            .child(self.button("server", self.tr("Account", "Аккаунт"), false, cx))
            .child(
                row()
                    .child(self.button("lang", self.tr("RU", "EN"), false, cx))
                    .child(self.button("sync", if self.busy { "…" } else { "↻  Sync" }, false, cx)),
            );
        let mut pane = column()
            .flex_1()
            .min_w_0()
            .h_full()
            .p_6()
            .gap_4()
            .bg(rgb(0xffffff));
        if let Some(task) = rows(&self.state, "drafts").first() {
            pane = pane.child(
                row()
                    .child(div().flex_1().child(format!(
                        "{} · {}",
                        self.tr("Conflict, local draft", "Конфликт, локальная версия"),
                        txt(task, "title")
                    )))
                    .child(self.button(
                        "copy",
                        self.tr("Save private copy", "Сохранить личную копию"),
                        true,
                        cx,
                    )),
            );
        }
        if !self.message.is_empty() {
            pane = pane.child(div().text_color(rgb(0xb53842)).child(self.message.clone()))
        }
        if self.screen == "list" {
            let now = day(0);
            let next = day(1);
            let mut tasks: Vec<_> = rows(&self.state, "tasks")
                .iter()
                .filter(|t| {
                    if self.search.is_empty() {
                        matches_view(&self.state, t, &self.view, &now, &next)
                    } else {
                        t["deleted"] != true
                            && ["title", "description", "tags"]
                                .iter()
                                .any(|k| txt(t, k).to_lowercase().contains(&self.search))
                    }
                })
                .collect();
            tasks.sort_by_key(|t| (txt(t, "day"), t["priority"].as_i64().unwrap_or(4)));
            let header = if self.search.is_empty() {
                self.label(&self.view)
            } else {
                format!("{}", self.search)
            };
            let mut title = row()
                .child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::BOLD)
                        .text_2xl()
                        .child(header),
                )
                .child(self.button("new", self.tr("+  New task", "+  Задача"), true, cx));
            if self.view.parse::<uuid::Uuid>().is_ok() {
                title = title.child(self.button(
                    "subproject",
                    self.tr("Subproject", "Подпроект"),
                    false,
                    cx,
                ));
                if self.session.is_some() {
                    title =
                        title.child(self.button("share", self.tr("Share", "Поделиться"), false, cx))
                }
            }
            pane = pane
                .child(title)
                .child(div().text_sm().text_color(rgb(MUTED)).child(format!(
                    "{}    ·    {}    ·    {} {}",
                    now,
                    tasks.len(),
                    self.tr("Pending", "В очереди"),
                    rows(&self.state, "pending").len()
                )));
            let mut list = column().flex_1().id("tasks").overflow_y_scroll();
            if tasks.is_empty() {
                list = list.child(
                    div()
                        .py_8()
                        .text_color(rgb(MUTED))
                        .child(self.tr("No tasks here", "Здесь пока нет задач")),
                )
            }
            let mut group = None;
            for t in tasks {
                let id = txt(t, "id");
                let late =
                    !txt(t, "day").is_empty() && txt(t, "day") < now.as_str() && t["done"] != true;
                if self.view == "today" && self.search.is_empty() && group != Some(late) {
                    list = list.child(
                        div()
                            .mt_3()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(if late { 0xb53842 } else { INK }))
                            .child(if late {
                                self.tr("Overdue", "Просроченные")
                            } else {
                                self.tr("Today", "Сегодня")
                            }),
                    );
                    group = Some(late)
                }
                let target = format!("edit:{id}");
                let subtitle = format!(
                    "{} {}{}   {}",
                    txt(t, "day"),
                    txt(t, "time"),
                    count(t, &now),
                    self.label(txt(t, "project"))
                );
                let done = t["done"] == true;
                let by = txt(t, "byName");
                let subtitle = if done && !by.is_empty() {
                    format!("{subtitle} · {by}")
                } else {
                    subtitle
                };
                let strike = if by.is_empty() {
                    MUTED
                } else {
                    [0x9567b8, 0xbf603f, 0x33766a, 0x4177bc]
                        [by.bytes().map(usize::from).sum::<usize>() % 4]
                };
                let task = column()
                    .flex_1()
                    .id(SharedString::from(target.clone()))
                    .cursor_pointer()
                    .child(
                        div()
                            .when(done, |x| x.line_through().text_color(rgb(strike)))
                            .child(txt(t, "title").to_string()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(if late { 0xb53842 } else { MUTED }))
                            .child(subtitle),
                    )
                    .on_click(cx.listener(move |h, _, w, cx| h.act(&target, w, cx)));
                list = list.child(
                    row()
                        .border_b_1()
                        .border_color(rgb(0xeeeef4))
                        .py_2()
                        .child(self.button(
                            &format!("check:{id}"),
                            if done { "✓" } else { "○" },
                            done,
                            cx,
                        ))
                        .child(task)
                        .child(self.button(
                            &format!("trash:{id}"),
                            if t["deleted"] == true { "↶" } else { "×" },
                            false,
                            cx,
                        )),
                );
            }
            pane = pane.child(list)
        } else {
            let mut form = column()
                .id("form")
                .overflow_y_scroll()
                .flex_1()
                .gap_3()
                .child(row().child(self.button("back", self.tr("‹  Back", "‹  Назад"), false, cx)));
            for f in &self.inputs {
                form = form.child(Input::new(f))
            }
            let submit = match self.screen.as_str() {
                "preview" => {
                    form = form
                        .child(format!(
                            "ICS · {}   {} {}",
                            rows(&self.draft, "tasks").len(),
                            self.tr("Skipped", "Пропущено"),
                            self.draft["skipped"]
                        ))
                        .child(self.tr(
                            "Time and alarms will not be imported. Existing UIDs are skipped.",
                            "Время и напоминания не переносятся. Повторные UID пропускаются.",
                        ));
                    for task in rows(&self.draft, "tasks").iter().take(12) {
                        form = form.child(format!("{}    {}", txt(task, "day"), txt(task, "title")))
                    }
                    "import"
                }
                "connect" => {
                    form = form
                        .child(div().text_sm().child(self.tr(
                            "Only when registering, add this key to your authenticator",
                            "Только при регистрации добавь этот ключ в приложение 2FA",
                        )))
                        .child(self.seed.clone())
                        .child(self.button(
                            "local",
                            self.tr("Local profile", "Локальный профиль"),
                            false,
                            cx,
                        ));
                    "login"
                }
                "edit" => {
                    let mut choices = row().flex_wrap();
                    for p in rows(&self.state, "projects") {
                        let id = txt(p, "id");
                        let name = txt(p, "name");
                        choices = choices.child(self.button(
                            &format!("pick:{id}"),
                            if matches!(name, "date" | "inbox") {
                                self.label(name)
                            } else {
                                name.to_string()
                            },
                            self.draft["project"] == id,
                            cx,
                        ))
                    }
                    let mut options = row();
                    for i in 1..=4 {
                        options = options.child(self.button(
                            &format!("priority:{i}"),
                            format!("P{i}"),
                            self.draft["priority"] == i,
                            cx,
                        ))
                    }
                    let mut periods = row().flex_wrap();
                    let active = if self.draft["daily"] == true {
                        self.draft["repeat"]
                            .as_str()
                            .filter(|v| !v.is_empty())
                            .unwrap_or("daily")
                    } else {
                        ""
                    };
                    for (period, en, ru) in [
                        ("", "Once", "Один раз"),
                        ("daily", "Daily", "Ежедневно"),
                        ("weekly", "Weekly", "Еженедельно"),
                        ("monthly", "Monthly", "Ежемесячно"),
                        ("yearly", "Yearly", "Ежегодно"),
                    ] {
                        periods = periods.child(self.button(
                            &format!("repeat:{period}"),
                            self.tr(en, ru),
                            active == period,
                            cx,
                        ));
                    }
                    form = form.child(choices).child(options).child(periods);
                    form = form.child(self.button(
                        "photos",
                        self.tr("+ Photos", "+ Изображения"),
                        false,
                        cx,
                    ));
                    for (n, item) in rows(&self.draft, "images").iter().enumerate() {
                        let mut line = row();
                        if let Some(url) = item["url"].as_str() {
                            line = line.child(url.to_owned());
                        } else {
                            line = line.child(self.button(
                                &format!("viewphoto:{n}"),
                                format!("{} {}", self.tr("Preview", "Просмотр"), n + 1),
                                false,
                                cx,
                            ));
                        }
                        form = form.child(line.child(self.button(
                            &format!("removephoto:{n}"),
                            "×",
                            false,
                            cx,
                        )));
                    }
                    if let Some(image) = &self.preview {
                        form = form.child(
                            img(image.clone())
                                .w(px(440.))
                                .h(px(290.))
                                .object_fit(ObjectFit::Contain),
                        );
                    }
                    for item in rows(&self.draft, "subtasks") {
                        let id = txt(item, "id");
                        form = form.child(
                            row()
                                .child(self.button(
                                    &format!("child:{id}"),
                                    txt(item, "title").to_owned(),
                                    item["done"] == true,
                                    cx,
                                ))
                                .child(self.button(&format!("dropchild:{id}"), "×", false, cx)),
                        );
                    }
                    "save"
                }
                "share" => "invite",
                "search" => "filter",
                _ => "create",
            };
            pane =
                pane.child(form.child(self.button(submit, self.tr("Confirm", "Готово"), true, cx)))
        }
        row()
            .size_full()
            .gap_0()
            .text_color(rgb(INK))
            .child(sidebar)
            .child(pane)
    }
}
fn main() {
    Application::new().run(|cx| {
        gpui_component::init(cx);
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(970.), px(720.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Hina".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |win, cx| {
                let view = cx.new(Hina::new);
                cx.new(|cx| Root::new(view, win, cx))
            },
        )
        .unwrap();
        cx.activate(true)
    })
}
