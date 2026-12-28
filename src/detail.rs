#[path = "inline.rs"]
mod inline;

use super::*;
use chrono::Datelike;
use gpui_component::{Sizable as _, scroll::ScrollableElement as _};

fn card(pal: Palette) -> Div {
    div()
        .flex_shrink_0()
        .rounded(px(11.))
        .bg(rgb(pal.card_bg))
        .shadow_sm()
}

fn editor(input: &Entity<InputState>, pal: Palette) -> Div {
    card(pal).h(px(42.)).overflow_hidden().child(
        Input::new(input)
            .large()
            .appearance(false)
            .text_size(px(15.))
            .line_height(px(21.))
            .text_color(rgb(pal.ink)),
    )
}

fn textarea(input: &Entity<gpui_component::input::TextareaState>, size: f32, pal: Palette) -> Div {
    card(pal)
        .min_h(px(64.))
        .max_h(px(180.))
        .overflow_hidden()
        .child(
            gpui_component::input::Textarea::new(input)
                .mr(px(-8.))
                .appearance(false)
                .text_size(px(size))
                .line_height(px(21.))
                .text_color(rgb(pal.ink)),
        )
}

// Keep the values compared on navigation identical to those used to initialize the editor.
// In particular an inherited time zone must not become an explicit zone on the task.
fn detail_values(task: &V) -> [String; 19] {
    let mins = txt(task, "offset").parse::<u32>().ok();
    let rec = &task["recurrence"];
    [
        txt(task, "title").to_owned(),
        txt(task, "day").to_owned(),
        txt(task, "time").to_owned(),
        txt(task, "description").to_owned(),
        task_tags(task).join(", "),
        txt(task, "url").to_owned(),
        txt(task, "fileUrl").to_owned(),
        mins.map(|m| (m / 1440).to_string()).unwrap_or_default(),
        mins.map(|m| (m % 1440 / 60).to_string())
            .unwrap_or_default(),
        mins.map(|m| (m % 60).to_string()).unwrap_or_default(),
        String::new(), // New subtask
        String::new(), // Image URL
        String::new(), // New comment
        rec["interval"].as_u64().unwrap_or(1).to_string(),
        txt(rec, "endDate").to_owned(),
        rec["maxCount"]
            .as_u64()
            .map(|n| n.to_string())
            .unwrap_or_default(),
        rows(rec, "monthlyDays")
            .iter()
            .filter_map(V::as_i64)
            .map(|d| d.to_string())
            .collect::<Vec<_>>()
            .join(","),
        rows(rec, "monthlyWeekdays")
            .iter()
            .filter_map(|o| Some(format!("{}{}", o["nth"].as_i64()?, txt(o, "weekday"))))
            .collect::<Vec<_>>()
            .join(","),
        txt(task, "zone").to_owned(),
    ]
}

fn detail_changed(base: &V, draft: &V, mut field: impl FnMut(usize) -> String) -> bool {
    base != draft
        || detail_values(base)
            .iter()
            .enumerate()
            .any(|(i, value)| field(i) != *value)
}

impl Hina {
    pub(super) fn init_detail_fields(
        &mut self,
        task: &V,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let values = detail_values(task);
        let mut labels = [
            223, 30, 31, 52, 57, 58, 59, 36, 37, 38, 56, 64, 66, 47, 50, 51, 148, 149, 178,
        ]
        .map(|id| self.t(id).to_owned());
        if !self.local_cfg.timezone.is_empty() {
            labels[18] = self.local_cfg.timezone.clone();
        }
        let fields =
            std::array::from_fn::<_, 19, _>(|i| (labels[i].as_str(), values[i].as_str(), false));
        self.fields(&fields, win, cx);
        // Refresh summaries when an editor is committed, without redrawing the list on each key.
        for index in [1, 2, 4, 18] {
            cx.subscribe_in(&self.inputs[index], win, |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    cx.notify();
                }
            })
            .detach();
        }
        self.detail_text = Some([0usize, 3].map(|i| {
            cx.new(|cx| {
                TextareaState::new(win, cx)
                    .auto_grow(if i == 0 { 1 } else { 3 }, 7)
                    .placeholder(if i == 3 {
                        self.t(299).to_owned()
                    } else {
                        labels[i].clone()
                    })
                    .default_value(values[i].clone())
            })
        }));
    }

    pub(super) fn stage_dropped_photos(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        let Some(task) = self.selected_task_id.clone() else {
            return;
        };
        let space = 100usize.saturating_sub(rows(&self.draft, "images").len());
        if self.draft["id"] != task || paths.paths().is_empty() {
            return;
        }
        if paths.paths().len() > space {
            self.message = self.t(418).to_owned();
            cx.notify();
            return;
        }
        let paths = paths.paths().to_vec();
        let photos = self.store.1.clone();
        let profile = txt(&self.state, "id").to_owned();
        self.staging_photos += 1;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { photos.stage(&profile, paths, space) })
                .await;
            let _ = this.update(cx, |h, cx| {
                h.staging_photos -= 1;
                if h.selected_task_id.as_ref() == Some(&task) && h.draft["id"] == task {
                    match result {
                        // Recheck because a file chooser or a second drop may have finished first.
                        Ok(files) if rows(&h.draft, "images").len() + files.len() <= 100 => {
                            let mut images = rows(&h.draft, "images").to_vec();
                            images.extend(files);
                            h.draft["images"] = V::Array(images);
                            h.message.clear();
                        }
                        Ok(_) => h.message = h.t(418).to_owned(),
                        Err(error) => h.message = error,
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn leave_detail(&mut self, cx: &mut Context<Self>) -> bool {
        if self.selected_task_id.is_none() || self.detail_text.is_none() {
            return true;
        }
        if self.staging_photos == 0
            && !detail_changed(&self.original_task, &self.draft, |i| self.field(i, cx))
        {
            return true;
        }
        // save_detail closes only after validation, conflict checks and local persistence succeed.
        self.save_detail(cx);
        self.selected_task_id.is_none()
    }

    fn detail_icon(
        &self,
        action: &str,
        icon: &'static str,
        pal: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let key = action.to_owned();
        row()
            .id(SharedString::from(format!("detail:{key}:{icon}")))
            .size(px(34.))
            .flex_shrink_0()
            .justify_center()
            .rounded(px(8.))
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(pal.card_hover)))
            .child(icons::icon(icon, 16., pal.ink))
            .on_click(cx.listener(move |h, _, w, cx| h.act(&key, w, cx)))
    }

    fn detail_heading(&self, label: u32) -> Div {
        row()
            .flex_shrink_0()
            .min_h(px(21.))
            .mt(px(if label == 28 { 5. } else { 18. }))
            .mb(px(12.))
            .font_weight(FontWeight::BOLD)
            .text_size(px(16.))
            .line_height(px(21.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.t(label).to_owned()),
            )
    }

    fn detail_empty(
        &self,
        action: &'static str,
        label: u32,
        pal: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        card(pal)
            .id(SharedString::from(format!("detail-empty:{action}")))
            .flex()
            .items_center()
            .justify_center()
            .h(px(66.))
            .text_size(px(15.))
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(pal.card_hover)))
            .child(self.t(label).to_owned())
            .on_click(cx.listener(move |h, _, w, cx| h.act(action, w, cx)))
    }

    fn detail_date(&self, cx: &Context<Self>) -> String {
        let raw = self.field(1, cx);
        let date = if let Ok(d) = raw.trim().parse::<chrono::NaiveDate>() {
            let today = chrono::Local::now().date_naive();
            match d.signed_duration_since(today).num_days() {
                0 => self.t(3).to_owned(),
                1 => self.t(4).to_owned(),
                -1 => self.t(305).to_owned(),
                _ if self.is_ru() => format!(
                    "{} {}",
                    d.day(),
                    MONTH_SHORT_RU[d.month0() as usize].to_lowercase()
                ),
                _ => format!("{} {}", MONTH_SHORT_EN[d.month0() as usize], d.day()),
            }
        } else if raw.trim().is_empty() {
            self.t(220).to_owned()
        } else {
            raw
        };
        format!("{} {}", date, self.field(2, cx))
            .trim_end()
            .to_owned()
    }

    fn detail_reminder(&self, mins: u64) -> String {
        match mins {
            0 => self.t(307).to_owned(),
            60 => self.t(306).to_owned(),
            1440 => self.t(308).to_owned(),
            _ if mins.is_multiple_of(1440) => {
                self.t(310).replace("{n}", &(mins / 1440).to_string())
            }
            _ if mins.is_multiple_of(60) => self.t(311).replace("{n}", &(mins / 60).to_string()),
            _ => self.t(312).replace("{n}", &mins.to_string()),
        }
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
            .h(px(46.))
            .px(px(10.))
            .rounded(px(11.))
            .gap(px(8.))
            .bg(rgb(if active { pal.active_bg } else { pal.card_bg }))
            .shadow_sm()
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(pal.card_hover)))
            .child(icons::icon(icon, 16., pal.ink).flex_shrink_0())
            .child(
                column()
                    .gap_0()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .line_height(px(14.))
                            .child(self.t(label).to_owned()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15.))
                            .line_height(px(17.))
                            .child(value),
                    ),
            )
            .on_click(cx.listener(move |h, _, w, cx| {
                if key == "status" {
                    // Submit status together with other edits through save_detail and merge_editor.
                    if h.original_task["daily"] == true && h.original_task["done"] == true {
                        h.message = h.t(309).to_owned();
                    } else if h.draft["done"] == true && h.original_task.get("done").is_none() {
                        if let Some(task) = h.draft.as_object_mut() {
                            task.remove("done");
                        }
                    } else {
                        h.draft["done"] = json!(h.draft["done"] != true);
                    }
                    cx.notify();
                } else {
                    h.act(&format!("detail_section:{key}"), w, cx);
                }
            }))
    }

    pub(super) fn render_detail_pane(&self, pal: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let section = self.detail_section.as_str();
        let prop = |key, label, value, icon| self.property(key, label, value, icon, pal, cx);
        let or_default = |v: String, id| {
            if v.trim().is_empty() {
                self.t(id).to_owned()
            } else {
                v
            }
        };
        let zone = self.field(18, cx);
        let zone = if zone.trim().is_empty() {
            self.local_cfg.timezone.clone()
        } else {
            zone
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
            .map(|n| self.detail_reminder(n))
            .collect::<Vec<_>>();
        if reminders.is_empty()
            && let Ok(v) = txt(&self.draft, "offset").parse()
        {
            reminders.push(self.detail_reminder(v))
        }
        let icon = |action: &str, glyph| self.detail_icon(action, glyph, pal, cx);
        let parent = txt(&self.draft, "parent");
        let parent_title = self
            .navigation
            .positions
            .get(parent)
            .and_then(|&idx| rows(&self.state, "tasks").get(idx))
            .map(|task| txt(task, "title"));
        let back = if parent_title.is_some() {
            format!("openchild:{parent}")
        } else {
            "close_detail".into()
        };
        let header = row()
            .h(px(46.))
            .px(px(6.))
            .gap(px(3.))
            .flex_shrink_0()
            .child(icon(&back, "icons/chevron-left.svg"))
            .child(
                self.window_drag("detail-drag", cx)
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(16.))
                    .child(div().min_w_0().truncate().child(or_default(
                        parent_title.unwrap_or(&project_name).to_owned(),
                        27,
                    ))),
            )
            .child(icon(
                "detail_section:actions",
                "icons/ellipsis-vertical.svg",
            ))
            .child(icon(
                "detail_expand",
                if self.detail_expanded {
                    "icons/minimize-2.svg"
                } else {
                    "icons/maximize-2.svg"
                },
            ))
            .child(icon("close_detail", "icons/chevron-right.svg"));
        let padding = 18.;
        let gap = px(12.);
        let mut pane = column()
            .gap_0()
            .flex_shrink_0()
            .pl(px(padding))
            .pr(px(padding))
            .pb(px(24.));
        let mut actions = column()
            .id("detail-actions")
            .flex_shrink_0()
            .px(px(padding))
            .pb(px(6.));
        if section == "actions" {
            actions = actions.child(
                row()
                    .flex_wrap()
                    .gap_1()
                    .py_2()
                    .child(self.btn("save", self.t(67).to_owned(), true, pal, cx))
                    .child(self.btn("discard_detail", self.t(345).to_owned(), false, pal, cx))
                    .child(self.btn(
                        "md_toggle",
                        self.t(if self.md_preview { 54 } else { 53 }).to_owned(),
                        self.md_preview,
                        pal,
                        cx,
                    ))
                    .child(self.btn(
                        "toggle_detail_parent_picker",
                        self.t(207).to_owned(),
                        self.detail_parent_picker_open,
                        pal,
                        cx,
                    ))
                    .child(self.btn("paste_photo", self.t(63).to_owned(), false, pal, cx)),
            );
            if let Some(input) = self.inputs.get(11) {
                actions = actions.child(editor(input, pal));
            }
        }
        pane = pane.child(self.detail_heading(28));
        if let Some(text) = &self.detail_text {
            pane = pane.child(textarea(&text[0], 17., pal));
        }

        let priority = self.draft["priority"].as_u64().unwrap_or(4).clamp(1, 4) as u32;
        let pair = || row().gap(gap).flex_shrink_0();
        pane = pane.child(self.detail_heading(215)).child(
            column()
                .gap(gap)
                .flex_shrink_0()
                .child(
                    pair()
                        .child(prop(
                            "status",
                            290,
                            self.t(if self.draft["done"] == true { 7 } else { 291 })
                                .to_owned(),
                            "icons/check-round.svg",
                        ))
                        .child(prop(
                            "project",
                            29,
                            or_default(project_name, 2),
                            "icons/circle-arrow-right.svg",
                        )),
                )
                .child(
                    pair()
                        .child(prop(
                            "date",
                            292,
                            self.detail_date(cx),
                            "icons/star-outline.svg",
                        ))
                        .child(prop(
                            "priority",
                            33,
                            format!("P{priority} · {}", self.t(292 + priority)),
                            "icons/flag.svg",
                        )),
                )
                .child(
                    pair()
                        .child(prop(
                            "tags",
                            214,
                            or_default(self.field(4, cx), 297),
                            "icons/tag-outline.svg",
                        ))
                        .child(prop(
                            "remind",
                            218,
                            or_default(reminders.join(", "), 297),
                            "icons/alarm-clock.svg",
                        )),
                )
                .child(
                    pair()
                        .child(prop(
                            "repeat",
                            39,
                            self.t(freq_label).to_owned(),
                            "icons/repeat-2.svg",
                        ))
                        .child(prop("zone", 217, or_default(zone, 298), "icons/globe.svg")),
                ),
        );
        if !matches!(section, "" | "actions") {
            pane = pane.child(self.detail_editor(section, pal, cx));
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
        pane = pane.child(self.detail_heading(299).child(icon(
            "md_toggle",
            if self.md_preview {
                "icons/pencil.svg"
            } else {
                "icons/text.svg"
            },
        )));
        if self.md_preview {
            pane = pane.child(
                card(pal)
                    .p(px(12.))
                    .child(markdown::render_markdown(&self.field(3, cx), pal)),
            );
        } else if let Some(text) = &self.detail_text {
            pane = pane.child(textarea(&text[1], 15.5, pal));
        }
        pane = pane
            .child(
                self.detail_heading(55)
                    .child(icon("toggle_detail_subtasks", "icons/plus-large.svg")),
            )
            .child(self.detail_subtasks(pal, cx));
        pane = pane.child(
            self.detail_heading(301)
                .child(icon("photos", "icons/plus-large.svg")),
        );
        if rows(&self.draft, "images").is_empty() {
            pane = pane.child(self.detail_empty("photos", 302, pal, cx));
        }
        for (n, item) in rows(&self.draft, "images").iter().enumerate() {
            let mut line = row();
            if let Some(url) = item["url"].as_str() {
                line = line.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .child(url.to_owned()),
                );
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
                    .w_full()
                    .h(px(220.))
                    .object_fit(ObjectFit::Contain),
            );
        }
        pane = pane.child(self.detail_heading(303));
        for (i, action) in [(5, "open_url"), (6, "open_file")] {
            if let Some(input) = self.inputs.get(i) {
                let line = row()
                    .flex_shrink_0()
                    .mb(px(6.))
                    .child(div().min_w_0().flex_1().child(editor(input, pal)));
                pane =
                    pane.child(line.child(self.btn(action, self.t(60).to_owned(), false, pal, cx)));
            }
        }

        pane = pane.child(self.detail_heading(65));
        for c in rows(&self.draft, "comments") {
            pane = pane.child(
                column()
                    .p(px(12.))
                    .mb(px(8.))
                    .rounded(px(11.))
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
        if let Some(input) = self.inputs.get(12) {
            let send = row()
                .id("detail-send")
                .size(px(34.))
                .flex_shrink_0()
                .justify_center()
                .rounded(px(8.))
                .cursor_pointer()
                .hover(move |d| d.bg(rgb(pal.card_hover)))
                .child(icons::icon("icons/send.svg", 16., pal.ink))
                .on_click(cx.listener(|h, _, _, cx| {
                    if !h.field(12, cx).trim().is_empty() {
                        h.save_detail(cx);
                    }
                }));
            pane = pane.child(
                row()
                    .flex_shrink_0()
                    .child(div().flex_1().min_w_0().child(editor(input, pal)))
                    .child(send),
            );
        }

        let tid = txt(&self.draft, "id");
        let mut footer = row()
            .flex_shrink_0()
            .flex_wrap()
            .justify_end()
            .mt(px(18.))
            .gap(px(8.));
        if self.navigation.positions.contains_key(tid) {
            let action = format!("trash:{tid}");
            footer = footer.child(
                row()
                    .id("detail-trash")
                    .h(px(34.))
                    .px(px(12.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .text_size(px(15.))
                    .text_color(rgb(pal.danger))
                    .hover(move |d| d.bg(rgb(pal.card_hover)))
                    .child(icons::icon("icons/trash-2.svg", 16., pal.danger))
                    .child(
                        self.t(if self.draft["deleted"] == true {
                            68
                        } else {
                            69
                        })
                        .to_owned(),
                    )
                    .on_click(cx.listener(move |h, _, w, cx| {
                        if h.leave_detail(cx) {
                            h.act(&action, w, cx)
                        }
                    })),
            );
        }
        pane = pane.child(
            footer.child(
                row()
                    .id("detail-save")
                    .h(px(34.))
                    .px(px(14.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .bg(rgb(pal.accent))
                    .text_color(rgb(0xffffff))
                    .text_size(px(15.))
                    .font_weight(FontWeight::BOLD)
                    .hover(|d| d.opacity(0.9))
                    .child(self.t(304).to_owned())
                    .on_click(cx.listener(|h, _, w, cx| h.act("save_footer", w, cx))),
            ),
        );

        column()
            .id("detail-pane")
            .min_h_0()
            .h_full()
            .gap_0()
            .flex_shrink_0()
            .overflow_hidden()
            .bg(rgb(pal.detail_bg))
            .text_color(rgb(pal.ink))
            .child(header)
            .when(section == "actions", |d| d.child(actions))
            .child(
                column()
                    .flex_1()
                    .min_h_0()
                    .child(pane)
                    .overflow_y_scrollbar()
                    .id(SharedString::from(format!("detail-scroll:{tid}"))),
            )
    }

    fn detail_subtasks(&self, pal: Palette, cx: &Context<Self>) -> Div {
        let mut pane = column().flex_shrink_0();
        let parent_id_str = txt(&self.draft, "parent").to_owned();
        let my_id = txt(&self.draft, "id");
        let my_proj = txt(&self.draft, "project");
        let all_detail_tasks = rows(&self.state, "tasks");
        let detail_children_map = &self.navigation.children;
        let rq = &self.reparent_query;
        if self.detail_parent_picker_open {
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
        if !detail_kids.is_empty() {
            let (now, next) = (day(0), day(1));
            let mut stack = column()
                .gap_0()
                .px(px(12.))
                .rounded(px(11.))
                .bg(rgb(pal.card_bg))
                .shadow_sm();
            for (index, item) in detail_kids.into_iter().enumerate() {
                let sid = txt(item, "id");
                let done = item["done"] == true;
                let check = format!("child:{sid}");
                let open = format!("openchild:{sid}");
                let priority = theme::priority_color(&pal, item["priority"].as_i64().unwrap_or(4));
                let toggle = row()
                    .id(SharedString::from(check.clone()))
                    .size(px(18.))
                    .flex_shrink_0()
                    .justify_center()
                    .rounded(px(6.))
                    .border_2()
                    .border_color(rgb(if done { pal.accent } else { priority }))
                    .cursor_pointer()
                    .hover(move |d| d.border_color(rgb(pal.accent)))
                    .when(done, |d| {
                        d.bg(rgb(pal.accent))
                            .child(icons::icon("icons/check.svg", 14., 0xffffff))
                    })
                    .on_click(cx.listener(move |h, _, w, cx| h.act(&check, w, cx)));
                let badge = self
                    .navigation
                    .positions
                    .get(sid)
                    .and_then(|&idx| self.schedule_badge(item, &now, &next, pal, idx));
                let label = row()
                    .id(SharedString::from(open.clone()))
                    .flex_1()
                    .min_w_0()
                    .gap(px(6.))
                    .cursor_pointer()
                    .text_size(px(16.))
                    .when_some(badge, |r, badge| r.child(badge))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .child(txt(item, "title").to_owned()),
                    )
                    .on_click(cx.listener(move |h, _, w, cx| h.act(&open, w, cx)));
                stack = stack.child(
                    row()
                        .gap(px(10.))
                        .min_h(px(48.))
                        .when(index > 0, |d| d.border_t_1().border_color(rgb(pal.border)))
                        .child(toggle)
                        .child(label)
                        .child(self.detail_icon(
                            &format!("dropchild:{sid}"),
                            "icons/x.svg",
                            pal,
                            cx,
                        )),
                );
            }
            pane = pane.child(stack);
        } else if !self.detail_subtasks_open {
            pane = pane.child(self.detail_empty("toggle_detail_subtasks", 300, pal, cx));
        }
        if self.detail_subtasks_open
            && let Some(input) = self.inputs.get(10)
        {
            pane = pane.child(editor(input, pal));
        }
        pane
    }

    fn detail_editor(&self, section: &str, pal: Palette, cx: &Context<Self>) -> Div {
        let mut pane = column().mt(px(12.)).flex_shrink_0().min_w_0();
        if section == "project" {
            // Project picker
            let mut proj_row = row().flex_wrap().gap_1();
            for p in rows(&self.state, "projects") {
                let pid = txt(p, "id");
                let name = txt(p, "name");
                let active = self.draft["project"] == pid;
                if !active && (self.navigation.inactive.contains(pid) || p["hidden"] == true) {
                    continue;
                }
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
                    .when(
                        self.force_pane
                            || (!self.inline_active()
                                && !txt(&self.original_task, "title").is_empty()),
                        |d| d.child(self.task_date_picker(pal, cx)),
                    )
                    .child(
                        row()
                            .child(div().flex_1().child(Input::new(&self.inputs[1])))
                            .child(div().w(px(114.)).child(Input::new(&self.inputs[2]))),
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
                        format!("{} ×", self.detail_reminder(m)),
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
                        .flex_wrap()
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
        pane
    }
}

#[cfg(test)]
mod tests {
    use super::{detail_changed, detail_values, json};

    #[test]
    fn navigation_detects_each_changed_field_and_draft_edits() {
        let base = json!({
            "title": "Hina",
            "tags":["a","b"],
            "offset":"1505",
            "description":"first\nsecond",
            "recurrence":{"monthlyDays":[1,-1],"monthlyWeekdays":[{"nth":2,"weekday":"MO"}]}
        });
        let mut values = detail_values(&base);
        assert_eq!(&values[7..10], ["1", "1", "5"]);
        assert_eq!(&values[16..], ["1,-1", "2MO", ""]);
        assert!(!detail_changed(&base, &base, |i| values[i].clone()));
        for index in 0..values.len() {
            values[index].push('x');
            assert!(
                detail_changed(&base, &base, |i| values[i].clone()),
                "field {index}"
            );
            values[index].pop();
        }
        let mut edited = base.clone();
        edited["done"] = json!(true);
        assert!(detail_changed(&base, &edited, |i| values[i].clone()));
        edited["zone"] = json!("Europe/Moscow");
        assert_eq!(detail_values(&edited)[18], "Europe/Moscow");
    }
}
