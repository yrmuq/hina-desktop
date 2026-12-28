use super::*;
use gpui_component::{
    button::{Button, ButtonVariants as _},
    input::{Enter, IndentInline, OutdentInline, Textarea},
    tooltip::Tooltip,
};

impl Hina {
    // Both presentations use the same draft, text entities and validation.
    // Switching to the sidebar must never commit a half-written field.
    pub(crate) fn inline_editor(&self, pal: Palette, cx: &Context<Self>) -> Div {
        let Some([title, description]) = &self.detail_text else {
            return div();
        };
        let tid = txt(&self.draft, "id");
        let done = self.draft["done"] == true;
        let creating = txt(&self.original_task, "title").is_empty();
        let priority = self.draft["priority"].as_i64().unwrap_or(4);
        let color = theme::priority_color(&pal, priority);
        let check = format!("check:{tid}");
        let mut card = column()
            .gap_0()
            .flex_shrink_0()
            .min_w_0()
            .when(!creating, |d| d.my(px(12.)).mr(px(3.)))
            .pl(px(6.))
            .pr(px(6.))
            .pt(px(6.))
            .pb(px(9.))
            .rounded(px(12.))
            .bg(rgb(pal.card_bg))
            .when(self.dark, |d| d.border_1().border_color(rgb(pal.border)))
            .shadow_sm()
            .child(
                row()
                    .gap_0()
                    .min_h(px(34.))
                    .when(creating, |d| {
                        d.pb(px(7.)).border_b_1().border_color(rgb(pal.border))
                    })
                    .when(!creating, |d| {
                        d.child(
                            row()
                                .id("editor-complete")
                                .size(px(18.))
                                .flex_shrink_0()
                                .justify_center()
                                .rounded(px(5.))
                                .border_2()
                                .border_color(rgb(color))
                                .cursor_pointer()
                                .hover(move |d| d.border_color(rgb(pal.accent)))
                                .when(done, |d| {
                                    d.bg(rgb(pal.accent))
                                        .border_color(rgb(pal.accent))
                                        .child(icons::icon("icons/check.svg", 13., 0xffffff))
                                })
                                .on_click(cx.listener(move |h, _, w, cx| {
                                    if h.leave_detail(cx) {
                                        h.act(&check, w, cx);
                                    }
                                })),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .capture_action(cx.listener(|h, _: &IndentInline, w, cx| {
                                if let Some(fields) = &h.detail_text {
                                    cx.stop_propagation();
                                    fields[1].read(cx).focus_handle(cx).focus(w, cx);
                                    if h.md_preview {
                                        h.md_preview = false;
                                        cx.notify();
                                    }
                                }
                            }))
                            .capture_action(cx.listener(|h, ev: &Enter, w, cx| {
                                if !ev.shift {
                                    cx.stop_propagation();
                                    h.act("save", w, cx);
                                }
                            }))
                            .child(
                                Textarea::new(title)
                                    .appearance(false)
                                    .aria_label(self.t(28).to_owned())
                                    .text_size(px(16.))
                                    .when(!creating, |d| d.font_weight(FontWeight::BOLD))
                                    .line_height(px(21.))
                                    .text_color(rgb(pal.ink)),
                            ),
                    )
                    .child(self.inline_button(
                        "expand_task",
                        "icons/maximize-2.svg",
                        409,
                        pal.ink,
                        pal,
                        cx,
                    ))
                    .when(!creating, |d| {
                        d.child(self.inline_button(
                            "close_detail",
                            "icons/chevron-up.svg",
                            410,
                            pal.ink,
                            pal,
                            cx,
                        ))
                    }),
            );
        let body = div()
            .capture_action(cx.listener(|h, _: &OutdentInline, w, cx| {
                if let Some(fields) = &h.detail_text {
                    cx.stop_propagation();
                    fields[0].read(cx).focus_handle(cx).focus(w, cx);
                }
            }))
            .capture_action(cx.listener(|h, ev: &Enter, w, cx| {
                if ev.secondary {
                    cx.stop_propagation();
                    h.act("save", w, cx);
                }
            }))
            .min_h(px(if creating { 100. } else { 64. }))
            .when(!creating, |d| d.ml(px(18.)))
            .mt(px(3.))
            .mb(px(12.))
            .when(self.md_preview, |v| {
                v.child(markdown::render_markdown(&self.field(3, cx), pal))
            })
            .when(!self.md_preview, |v| {
                v.child(
                    Textarea::new(description)
                        .appearance(false)
                        .aria_label(self.t(299).to_owned())
                        .text_size(px(15.5))
                        .line_height(px(21.))
                        .text_color(rgb(pal.ink)),
                )
            });
        card = card.child(body);
        let tags = self.field(4, cx);
        if !tags.trim().is_empty() {
            card = card.child(
                row()
                    .id("inline-labels")
                    .ml(px(24.))
                    .gap(px(5.))
                    .text_size(px(13.))
                    .text_color(rgb(pal.muted))
                    .cursor_pointer()
                    .child(icons::icon("icons/tag-outline.svg", 13., pal.muted))
                    .child(div().truncate().child(tags))
                    .on_click(cx.listener(|h, _, w, cx| h.act("detail_section:tags", w, cx))),
            );
        }
        let section = self.detail_section.as_str();
        let icon =
            |action, glyph, label, tint| self.inline_button(action, glyph, label, tint, pal, cx);
        let flag = if priority == 4 { pal.ink } else { color };
        let active = |yes| if yes { pal.accent } else { pal.ink };
        let has_reminder =
            !rows(&self.draft, "reminders").is_empty() || !txt(&self.draft, "offset").is_empty();
        let files = rows(&self.draft, "images").len();
        let toolbar = row()
            .when(!creating, |d| d.ml(px(16.)))
            .mt(px(6.))
            .gap_0()
            .flex_wrap()
            .justify_between()
            .child(self.task_date_picker(pal, cx))
            .child(
                row()
                    .gap_0()
                    .flex_wrap()
                    .child(
                        icon("photos", "icons/paperclip.svg", 301, active(files > 0))
                            .relative()
                            .when(files > 0, |v| {
                                v.child(
                                    div()
                                        .absolute()
                                        .right_0()
                                        .top_0()
                                        .px(px(3.))
                                        .rounded_full()
                                        .bg(rgb(pal.accent))
                                        .text_color(rgb(0xffffff))
                                        .text_size(px(10.))
                                        .line_height(px(13.))
                                        .child(files.to_string()),
                                )
                            }),
                    )
                    .child(icon(
                        "detail_section:tags",
                        "icons/tag-outline.svg",
                        214,
                        pal.ink,
                    ))
                    .child(icon("detail_section:priority", "icons/flag.svg", 33, flag))
                    .child(icon(
                        "detail_section:remind",
                        "icons/alarm-clock.svg",
                        218,
                        active(has_reminder),
                    ))
                    .child(icon(
                        "detail_section:repeat",
                        "icons/repeat-2.svg",
                        39,
                        active(self.draft["daily"] == true),
                    ))
                    .child(icon("detail_section:date", "icons/clock.svg", 415, pal.ink))
                    .child(icon(
                        "detail_section:actions",
                        "icons/more.svg",
                        411,
                        pal.ink,
                    )),
            );
        card = card.child(toolbar);
        if section == "actions" {
            let trash = format!("trash:{tid}");
            let trash_label = if self.draft["deleted"] == true {
                68
            } else {
                69
            };
            card = card.child(
                row()
                    .mt(px(8.))
                    .ml(px(16.))
                    .flex_wrap()
                    .gap(px(6.))
                    .child(self.btn(
                        "detail_section:project",
                        self.t(29).to_owned(),
                        false,
                        pal,
                        cx,
                    ))
                    .child(self.btn(
                        "md_toggle",
                        self.t(if self.md_preview { 54 } else { 53 }).to_owned(),
                        self.md_preview,
                        pal,
                        cx,
                    ))
                    .child(self.btn("discard_detail", self.t(345).to_owned(), false, pal, cx))
                    .when(!creating, |d| {
                        d.child(
                            div()
                                .id("inline-trash")
                                .px(px(10.))
                                .py(px(6.))
                                .cursor_pointer()
                                .text_color(rgb(pal.danger))
                                .child(self.t(trash_label).to_owned())
                                .on_click(cx.listener(move |h, _, w, cx| {
                                    if h.leave_detail(cx) {
                                        h.act(&trash, w, cx);
                                    }
                                })),
                        )
                    })
                    .child(self.btn("save", self.t(67).to_owned(), true, pal, cx)),
            );
        } else if !section.is_empty() {
            card = card.child(self.detail_editor(section, pal, cx).mx(px(16.)));
        }
        let mut out = column()
            .on_drop(
                cx.listener(|h, paths: &ExternalPaths, _, cx| h.stage_dropped_photos(paths, cx)),
            )
            .gap_0()
            .min_w_0()
            .flex_shrink_0()
            .child(card);
        if creating {
            return out.child(self.quick_add_footer(pal, cx));
        }
        if !done {
            let button = self.subtask_action(
                "toggle_detail_subtasks".into(),
                "icons/plus-large.svg",
                self.t(408).to_owned(),
                pal,
                cx,
            );
            out = out.child(button);
            if self.detail_subtasks_open
                && let Some(input) = self.inputs.get(10)
            {
                out = out.child(
                    row()
                        .ml(px(24.))
                        .mb(px(6.))
                        .capture_action(cx.listener(|h, _: &Enter, w, cx| {
                            cx.stop_propagation();
                            if !h.field(10, cx).trim().is_empty() {
                                h.act("save", w, cx);
                            }
                        }))
                        .child(div().flex_1().min_w_0().child(editor(input, pal)))
                        .child(icon("save", "icons/check.svg", 67, pal.accent)),
                );
            }
        }
        if let Some(children) = self.navigation.children.get(tid).filter(|c| !c.is_empty()) {
            let glyph = if self.task_expanded(tid) {
                "icons/chevron-down.svg"
            } else {
                "icons/chevron-right.svg"
            };
            out = out.child(self.subtask_action(
                format!("toggle_task_collapse:{tid}"),
                glyph,
                format!("{} · {}", self.t(55), children.len()),
                pal,
                cx,
            ));
        }
        out
    }

    fn quick_add_footer(&self, pal: Palette, cx: &Context<Self>) -> Div {
        let project = self.nav_parts(txt(&self.draft, "project")).1;
        let add_tip = self.t(417).to_owned();
        let repeat_tip = self.t(416).to_owned();
        row()
            .flex_shrink_0()
            .min_w_0()
            .gap(px(6.))
            .mt(px(12.))
            .child(
                row()
                    .id("quick-project")
                    .tab_index(0)
                    .h(px(34.))
                    .min_w_0()
                    .px(px(8.))
                    .gap(px(6.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(pal.card_hover)))
                    .child(icons::icon("icons/folder.svg", 16., pal.ink))
                    .child(div().truncate().child(project))
                    .child(icons::icon("icons/chevron-down.svg", 13., pal.ink))
                    .on_click(cx.listener(|h, _, w, cx| h.act("detail_section:project", w, cx))),
            )
            .child(div().flex_1())
            .child(
                row()
                    .id("quick-keep-adding")
                    .tab_index(0)
                    .size(px(34.))
                    .flex_shrink_0()
                    .justify_center()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(self.keep_adding, |d| d.bg(rgb(pal.active_bg)))
                    .hover(move |d| d.bg(rgb(pal.card_hover)))
                    .child(icons::icon(
                        "icons/arrow-turn-down-right.svg",
                        16.,
                        if self.keep_adding {
                            pal.accent
                        } else {
                            pal.ink
                        },
                    ))
                    .tooltip(move |w, cx| Tooltip::new(repeat_tip.clone()).build(w, cx))
                    .on_click(cx.listener(|h, _, w, cx| h.act("keep_adding", w, cx))),
            )
            .child(
                row()
                    .id("quick-save")
                    .tab_index(0)
                    .size(px(34.))
                    .flex_shrink_0()
                    .justify_center()
                    .rounded(px(8.))
                    .bg(rgb(pal.accent))
                    .cursor_pointer()
                    .hover(|d| d.opacity(0.9))
                    .child(icons::icon("icons/send.svg", 16., 0xffffff))
                    .tooltip(move |w, cx| Tooltip::new(add_tip.clone()).build(w, cx))
                    .on_click(cx.listener(|h, _, w, cx| h.act("save_footer", w, cx))),
            )
    }

    fn inline_button(
        &self,
        action: &'static str,
        glyph: &'static str,
        label: u32,
        tint: u32,
        pal: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let tip = self.t(label).to_owned();
        row()
            .id(action)
            .tab_index(0)
            .size(px(34.))
            .flex_shrink_0()
            .justify_center()
            .rounded(px(8.))
            .cursor_pointer()
            .when(
                action.strip_prefix("detail_section:") == Some(self.detail_section.as_str()),
                |d| d.bg(rgb(pal.active_bg)),
            )
            .hover(move |d| d.bg(rgb(pal.card_hover)))
            .child(icons::icon(glyph, 16., tint))
            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
            .on_click(cx.listener(move |h, _, w, cx| h.act(action, w, cx)))
    }

    fn subtask_action(
        &self,
        action: String,
        glyph: &'static str,
        label: String,
        pal: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        row()
            .id(SharedString::from(format!("editor-{action}")))
            .tab_index(0)
            .self_start()
            .ml(px(16.))
            .mb(px(3.))
            .h(px(30.))
            .px(px(12.))
            .gap(px(6.))
            .rounded(px(8.))
            .text_size(px(14.))
            .cursor_pointer()
            .hover(move |v| v.bg(rgb(pal.card_hover)))
            .child(icons::icon(glyph, 12., pal.ink))
            .child(label)
            .on_click(cx.listener(move |h, _, w, cx| h.act(&action, w, cx)))
    }

    pub(super) fn task_date_picker(&self, pal: Palette, cx: &Context<Self>) -> impl IntoElement {
        let raw = self.field(1, cx);
        let selected = raw.trim().parse::<chrono::NaiveDate>().ok();
        let today = chrono::Local::now().date_naive();
        let tint = match selected {
            Some(d) if d < today => pal.danger,
            Some(d) if d == today => {
                if self.dark {
                    0x33c57b
                } else {
                    0x14794c
                }
            }
            Some(_) => pal.accent,
            None => pal.ink,
        };
        let label = if raw.trim().is_empty() {
            self.t(414).to_owned()
        } else {
            self.detail_date(cx)
        };
        let trigger = Button::new("pick-date")
            .ghost()
            .rounded(px(8.))
            .h(px(34.))
            .max_w(px(184.))
            .child(
                row()
                    .gap(px(6.))
                    .min_w_0()
                    .child(icons::icon("icons/month.svg", 16., tint))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15.))
                            .text_color(rgb(tint))
                            .child(label),
                    ),
            );
        let editing = self.selected_task_id.clone();
        reschedule::date_picker(
            self,
            pal,
            cx,
            "task-date",
            trigger,
            selected,
            move |h, date, w, cx| {
                if editing.is_some()
                    && h.selected_task_id == editing
                    && let Some(field) = h.inputs.get(1)
                {
                    let value = date.to_string();
                    h.draft["day"] = json!(value);
                    field.update(cx, |s, cx| s.set_value(value, w, cx));
                }
            },
        )
        .anchor(Anchor::TopLeft)
    }
}
