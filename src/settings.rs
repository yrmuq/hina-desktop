use super::*;
use gpui_component::scroll::ScrollableElement;

struct Preferences<'a, 'b> {
    app: &'a Hina,
    pal: Palette,
    cx: &'a Context<'b, Hina>,
}

impl Preferences<'_, '_> {
    fn group(&self, title: &str, rows: impl IntoIterator<Item = Div>) -> Div {
        let mut card = column()
            .gap_0()
            .flex_shrink_0()
            .px(px(12.))
            .rounded(px(11.))
            .bg(rgb(self.pal.card_bg))
            .shadow_sm()
            .border_1()
            .border_color(rgb(if self.app.dark {
                self.pal.border
            } else {
                0xe7e7e7
            }));
        for (index, item) in rows.into_iter().enumerate() {
            card = card.child(item.when(index > 0, |item| {
                item.border_t_1().border_color(rgb(self.pal.border))
            }));
        }
        column()
            .gap(px(12.))
            .flex_shrink_0()
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .line_height(px(21.))
                    .child(title.to_owned()),
            )
            .child(card)
    }

    fn line(&self, action: String, label: u32, icon: Option<&'static str>, control: Div) -> Div {
        let pal = self.pal;
        let item = row()
            .id(SharedString::from(action.clone()))
            .tab_index(0)
            .focus_visible(move |d| d.bg(rgb(pal.active_bg)))
            .gap(px(10.))
            .min_h(px(44.))
            .py(px(5.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(pal.card_hover)))
            .when_some(icon, |d, name| d.child(icons::icon(name, 16., pal.ink)))
            .child(div().min_w_0().flex_1().child(self.app.t(label).to_owned()))
            .child(control)
            .on_click(self.cx.listener(move |h, _, w, cx| h.act(&action, w, cx)));
        column().gap_0().flex_shrink_0().child(item)
    }

    fn toggle(&self, action: &str, label: u32, active: bool) -> Div {
        let track = if active {
            0x3584e4
        } else if self.app.dark {
            0x606060
        } else {
            0xcfcfcf
        };
        let switch = row()
            .flex_shrink_0()
            .w(px(42.))
            .h(px(24.))
            .px(px(3.))
            .rounded_full()
            .bg(rgb(track))
            .when(active, |d| d.justify_end())
            .child(
                div()
                    .size(px(18.))
                    .rounded_full()
                    .bg(rgb(0xffffff))
                    .shadow_sm(),
            );
        self.line(action.to_owned(), label, None, switch)
    }

    fn link(&self, section: &str, label: u32, icon: &'static str) -> Div {
        self.line(
            format!("settings_section:{section}"),
            label,
            Some(icon),
            div()
                .flex_shrink_0()
                .child(icons::icon("icons/chevron-right.svg", 16., self.pal.ink)),
        )
    }

    fn picker(&self, section: &str, label: u32, value: &str, width: f32) -> Div {
        let time = section == "time";
        let expanded = self.app.settings_section == section;
        let field = row()
            .w(px(width))
            .h(px(33.))
            .gap(px(4.))
            .pl(px(9.))
            .pr(px(if time { 9. } else { 3. }))
            .rounded(px(7.))
            .bg(rgb(if self.app.dark {
                self.pal.card_hover
            } else {
                0xf3f3f3
            }))
            .when(expanded, |d| {
                d.border_1().border_color(rgb(self.pal.accent))
            })
            .child(div().flex_1().min_w_0().truncate().child(value.to_owned()))
            .child(icons::icon(
                if time {
                    "icons/clock.svg"
                } else {
                    "icons/chevron-down.svg"
                },
                14.,
                self.pal.ink,
            ));
        self.line(format!("settings_section:{section}"), label, None, field)
    }

    fn select(
        &self,
        key: &str,
        label: u32,
        selected: &str,
        width: f32,
        opts: &[(&str, &str)],
    ) -> Div {
        let pal = self.pal;
        let selected = opts
            .iter()
            .find(|(id, _)| *id == selected)
            .unwrap_or(&opts[0]);
        let mut field = self.picker(key, label, selected.1, width);
        if self.app.settings_section == key {
            for &(id, title) in opts {
                let active = id == selected.0;
                let action = format!("{key}:{id}");
                let mut option = row()
                    .id(SharedString::from(action.clone()))
                    .tab_index(0)
                    .focus_visible(move |d| d.bg(rgb(pal.active_bg)))
                    .h(px(36.))
                    .px(px(10.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .when(active, |d| d.bg(rgb(pal.active_bg)))
                    .hover(move |d| d.bg(rgb(pal.card_hover)))
                    .on_click(self.cx.listener(move |h, _, w, cx| {
                        h.settings_section.clear();
                        h.act(&action, w, cx);
                    }));
                if key == "icon_style" {
                    let path = if id == "round" {
                        "icons/hina-round.png"
                    } else {
                        "icons/hina-square.png"
                    };
                    option = option.child(img(path).size(px(24.)).flex_shrink_0());
                }
                field = field.child(
                    option
                        .child(div().flex_1().child(title.to_owned()))
                        .when(active, |d| {
                            d.child(icons::icon("icons/check.svg", 16., pal.accent))
                        }),
                );
            }
            field = field.pb(px(6.));
        }
        field
    }

    fn overview(&self) -> Div {
        let h = self.app;
        let cfg = &h.local_cfg;
        let prefs = &h.state["preferences"];
        let sort = prefs["sortMode"].as_str().unwrap_or("manual");
        let time = prefs["defaultReminderTime"].as_str().unwrap_or("09:00");
        let zone = if cfg.timezone.is_empty() {
            h.t(94)
        } else {
            &cfg.timezone
        };
        column()
            .gap(px(22.))
            .flex_shrink_0()
            .child(self.group(
                h.t(250),
                [
                    self.select(
                        "theme",
                        89,
                        &cfg.theme,
                        112.,
                        &[("auto", h.t(90)), ("light", h.t(91)), ("dark", h.t(92))],
                    ),
                    self.toggle("compact", 251, cfg.compact),
                    self.toggle("show_completed", 252, cfg.show_completed),
                    self.select(
                        "sort",
                        253,
                        sort,
                        143.,
                        &[
                            ("manual", h.t(254)),
                            ("date", h.t(9)),
                            ("priority", h.t(255)),
                            ("title", h.t(256)),
                        ],
                    ),
                ],
            ))
            .child(self.group(
                h.t(218),
                [
                    self.toggle("notifications", 257, cfg.notifications),
                    self.toggle("hide_notification_text", 258, cfg.hide_notification_text),
                    self.picker("time", 259, time, 118.),
                    self.picker("zone", 217, zone, 148.),
                ],
            ))
            .child(self.group(
                APP_NAME,
                [
                    self.toggle("autostart", 260, h.autostart),
                    self.link("account", 71, "icons/circle-user-round.svg"),
                    self.link("imports", 261, "icons/file-down.svg"),
                    self.link("paths", 262, "icons/folder.svg"),
                    self.link("integration", 263, "icons/blocks.svg"),
                ],
            ))
            .child(self.group(
                h.t(264),
                [
                    self.select(
                        "lang",
                        93,
                        &cfg.language,
                        130.,
                        &[("auto", h.t(94)), ("en", "English"), ("ru", "Русский")],
                    ),
                    self.select(
                        "icon_style",
                        135,
                        &cfg.icon_style,
                        143.,
                        &[("square", h.t(136)), ("round", h.t(137))],
                    ),
                    self.link("bindings", 115, "icons/panel.svg"),
                ],
            ))
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(rgb(self.pal.muted))
                    .child(h.t(118).to_owned()),
            )
            .child(
                row().justify_end().child(
                    div()
                        .id("settings-done")
                        .px(px(15.))
                        .py(px(6.))
                        .rounded(px(7.))
                        .bg(rgb(self.pal.accent))
                        .text_color(rgb(0xffffff))
                        .font_weight(FontWeight::BOLD)
                        .cursor_pointer()
                        .child(h.t(112).to_owned())
                        .on_click(self.cx.listener(|h, _, w, cx| h.act("back", w, cx))),
                ),
            )
    }
}

impl Hina {
    pub(super) fn render_settings(&self, pal: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let section = self.settings_section.as_str();
        let title = match section {
            "account" => 71,
            "imports" => 261,
            "paths" => 262,
            "integration" => 263,
            "bindings" => 115,
            "time" => 259,
            "zone" => 217,
            _ => 13,
        };
        let heading_button = |key: &'static str, icon: &'static str| {
            div()
                .id(key)
                .tab_index(0)
                .focus_visible(move |d| d.bg(rgb(pal.active_bg)))
                .size(px(24.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(rgb(pal.card_hover))
                .hover(move |d| d.bg(rgb(pal.border)))
                .child(icons::icon(icon, 13., pal.ink))
                .on_click(cx.listener(move |h, _, w, cx| h.act(key, w, cx)))
        };
        let bar = row()
            .h(px(46.))
            .flex_shrink_0()
            .pl(px(11.))
            .pr(px(21.))
            .child(div().size(px(24.)).flex_shrink_0().when(title != 13, |d| {
                d.child(heading_button("settings_section:", "icons/back.svg"))
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_center()
                    .font_weight(FontWeight::BOLD)
                    .child(self.t(title).to_owned()),
            )
            .child(heading_button("back", "icons/close.svg"));
        let mut dialog = column()
            .id("settings")
            .tab_group()
            .gap_0()
            .occlude()
            .w_full()
            .max_w(px(540.))
            .h_full()
            .min_h_0()
            .rounded(px(16.))
            .shadow_xl()
            .overflow_hidden()
            .bg(rgb(pal.main_bg))
            .text_color(rgb(pal.ink))
            .text_size(px(16.))
            .line_height(px(21.))
            .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
            .child(bar);
        if !self.info_banner.is_empty() || !self.message.is_empty() {
            let notices = column()
                .mx(px(22.))
                .p_2()
                .rounded_lg()
                .bg(rgb(pal.active_bg))
                .text_size(px(14.))
                .max_h(px(136.))
                .when(!self.info_banner.is_empty(), |d| {
                    d.child(self.info_banner.clone()).child(
                        row().child(
                            div()
                                .id("copy-settings-info")
                                .cursor_pointer()
                                .text_color(rgb(pal.accent))
                                .child(self.t(267).to_owned())
                                .on_click(cx.listener(|h, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        h.info_banner.clone(),
                                    ));
                                })),
                        ),
                    )
                })
                .when(!self.message.is_empty(), |d| {
                    d.child(
                        div()
                            .text_color(rgb(pal.danger))
                            .child(self.message.clone()),
                    )
                });
            dialog = dialog.child(
                row()
                    .items_start()
                    .flex_shrink_0()
                    .gap_0()
                    .child(notices.flex_1().min_w_0().overflow_y_scrollbar())
                    .child(
                        div()
                            .id("clear-settings-info")
                            .mr(px(12.))
                            .p_1()
                            .cursor_pointer()
                            .child(icons::icon("icons/close.svg", 14., pal.muted))
                            .on_click(cx.listener(|h, _, _, cx| {
                                h.info_banner.clear();
                                h.message.clear();
                                cx.notify();
                            })),
                    ),
            );
        }
        let body = if title == 13 {
            Preferences { app: self, pal, cx }.overview()
        } else {
            self.settings_page(section, pal, cx)
        };
        dialog.child(
            column()
                .min_h_0()
                .flex_1()
                .pt(px(13.))
                .pl(px(22.))
                .pr(px(32.))
                .pb(px(22.))
                .child(body)
                .overflow_y_scrollbar()
                .id(SharedString::from(format!("settings-page-{title}"))),
        )
    }

    fn settings_page(&self, section: &str, pal: Palette, cx: &Context<Self>) -> Div {
        let mut view = column()
            .gap(px(12.))
            .flex_shrink_0()
            .p(px(12.))
            .rounded(px(11.))
            .bg(rgb(pal.card_bg))
            .shadow_sm()
            .border_1()
            .border_color(rgb(pal.border));
        match section {
            "account" => {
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
                        view =
                            view.child(div().text_xs().text_color(rgb(pal.muted)).child(format!(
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
                                .flex_wrap()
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
                                .child(div().flex_1().min_w_0().text_sm().child(format!(
                                    "{} {} · {}",
                                    txt(s, "label"),
                                    if s["current"] == true {
                                        self.t(265)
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
            }
            "integration" if self.session.is_some() => {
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
                        if p["deleted"] == true
                            || p["parent"].as_str().is_some_and(|s| !s.is_empty())
                        {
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
                    view = view
                        .child(row().child(div().w(px(140.)).child(Input::new(&self.inputs[12]))));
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
                        if p["deleted"] == true
                            || p["parent"].as_str().is_some_and(|s| !s.is_empty())
                        {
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
                            column()
                                .child(Input::new(&self.inputs[10]))
                                .child(Input::new(&self.inputs[11]))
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
            }
            "integration" => {
                view = view.child(self.t(107).to_owned()).child(self.btn(
                    "settings_section:account",
                    self.t(71).to_owned(),
                    true,
                    pal,
                    cx,
                ));
            }
            "bindings" => {
                let cur_inbox = bound(&self.state, "inbox");
                let cur_date = bound(&self.state, "date");
                let mut inb_row = row()
                    .flex_wrap()
                    .child(div().text_xs().child(self.t(2).to_owned()));
                let mut dt_row = row()
                    .flex_wrap()
                    .child(div().text_xs().child(self.t(9).to_owned()));
                for p in rows(&self.state, "projects") {
                    if p["deleted"] == true {
                        continue;
                    }
                    let pid = txt(p, "id");
                    let nm = match (pid, txt(p, "name")) {
                        ("inbox", "inbox") => self.t(2),
                        ("date", "date") => self.t(9),
                        (_, s) => s,
                    };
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
            }
            "paths" => {
                for (idx, m) in self.local_cfg.path_mappings.iter().enumerate() {
                    view = view.child(
                        row()
                            .justify_between()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .child(format!("{}  →  {}", m.remote, m.local)),
                            )
                            .child(self.btn(&format!("del_mapping:{idx}"), "×", false, pal, cx)),
                    );
                }
                if self.inputs.len() > 8 {
                    view = view.child(
                        column()
                            .child(Input::new(&self.inputs[7]))
                            .child(Input::new(&self.inputs[8]))
                            .child(self.btn("add_mapping", self.t(98).to_owned(), false, pal, cx)),
                    );
                }
            }
            "imports" => {
                view = view
                    .child(self.t(210).to_owned())
                    .child(self.btn("ics", self.t(101).to_owned(), false, pal, cx))
                    .child(self.btn("caldav", self.t(122).to_owned(), false, pal, cx))
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(rgb(pal.muted))
                            .child(self.t(125).to_owned()),
                    );
            }
            "time" | "zone" => {
                let (index, action, label) = if section == "time" {
                    (9, "save_bindings", 116)
                } else {
                    (14, "timezone", 178)
                };
                if let Some(input) = self.inputs.get(index) {
                    view = view
                        .child(self.t(label).to_owned())
                        .child(Input::new(input))
                        .when(section == "zone", |v| {
                            v.child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(rgb(pal.muted))
                                    .child(self.t(266).to_owned()),
                            )
                        })
                        .child(row().justify_end().child(self.btn(
                            action,
                            self.t(67).to_owned(),
                            true,
                            pal,
                            cx,
                        )));
                }
            }
            _ => {}
        }
        view
    }
}
