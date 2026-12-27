use super::*;

const TILES: [(&str, u32, &str, u32, u32); 6] = [
    ("inbox", 2, "icons/inbox.svg", 0x3186ef, 0xd6e2f0),
    ("today", 3, "icons/star.svg", 0x18b96a, 0xd6ede0),
    ("next", 5, "icons/calendar.svg", 0x9d3dc3, 0xe4d8e8),
    ("recurring", 209, "icons/repeat.svg", 0xed383c, 0xf2d6d7),
    ("tags", 214, "icons/tag.svg", 0xa0683c, 0xe7ded8),
    ("completed", 7, "icons/done.svg", 0xef7900, 0xf4e0ce),
];

fn mix(base: u32, tint: u32, percent: u32) -> u32 {
    let component = |shift: u32| {
        let a = (base >> shift) & 255;
        let b = (tint >> shift) & 255;
        ((a * (100 - percent) + b * percent + 50) / 100) << shift
    };
    component(16) | component(8) | component(0)
}

fn symbol(icon: &'static str, color: u32) -> Div {
    div()
        .size(px(20.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .child(icons::icon(icon, 16., color))
}

impl Hina {
    pub(super) fn project_is_shared(&self, p: &V) -> bool {
        let projects = rows(&self.state, "projects");
        let mut current = p;
        for _ in 0..=projects.len() {
            if current["shared"] == true || !rows(current, "members").is_empty() {
                return true;
            }
            // Only locally queued subprojects lack an inherited server flag.
            let parent = txt(current, "parent");
            if parent.is_empty() || current["shared"].is_boolean() || self.state["id"] == "local" {
                break;
            }
            let Some(ancestor) = projects.iter().find(|ancestor| ancestor["id"] == parent) else {
                break;
            };
            current = ancestor;
        }
        false
    }

    fn rail_button(
        &self,
        key: &'static str,
        icon: &'static str,
        color: u32,
        width: f32,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let hover = if self.dark { 0x2c2c2c } else { 0xe7e7e7 };
        div()
            .id(key)
            .flex_shrink_0()
            .w(px(width))
            .h(px(34.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(7.))
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(hover)))
            .child(icons::icon(icon, 16., color))
            .on_click(cx.listener(move |h, _, w, cx| h.act(key, w, cx)))
    }

    pub(super) fn drawer_row(
        &self,
        key: &str,
        selected: bool,
        badge: Option<usize>,
        content: Div,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let action = key.to_owned();
        let hover = if self.dark { 0x2c2c2c } else { 0xe7e7e7 };
        let active = if self.dark { 0x353535 } else { 0xe0e0e0 };
        row()
            .id(SharedString::from(action.clone()))
            .relative()
            .w_full()
            .h(px(30.))
            .flex_shrink_0()
            .rounded(px(7.))
            .pl(px(3.))
            .pr(px(12.))
            .gap(px(9.))
            .cursor_pointer()
            .text_size(px(16.))
            .line_height(px(21.))
            .font_weight(FontWeight::NORMAL)
            .when(selected, |d| d.bg(rgb(active)))
            .when(!selected, |d| d.hover(move |s| s.bg(rgb(hover))))
            .child(content.flex_1().min_w_0().gap(px(9.)))
            .when_some(badge.filter(|count| *count > 0), |d, count| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(13.))
                        .line_height(px(17.))
                        .text_color(rgb(if self.dark { 0xaaaaaa } else { 0x888888 }))
                        .child(count.to_string()),
                )
            })
            .on_click(cx.listener(move |h, _, w, cx| h.act(&action, w, cx)))
    }

    fn rail_project(
        &self,
        p: &V,
        depth: usize,
        has_children: bool,
        moves: (bool, bool),
        pal: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let id = txt(p, "id");
        let selected = matches!(self.screen.as_str(), "list" | "settings") && self.view == id;
        let collapsed = self.collapsed_projects.contains(id);
        let color = theme::parse_hex_color(txt(p, "color"));
        let emoji = txt(p, "icon");
        let mut mark = div()
            .relative()
            .flex_shrink_0()
            .size(px(20.))
            .flex()
            .items_center()
            .justify_center();
        if !emoji.is_empty() {
            mark = mark.child(emoji_span(emoji.to_owned(), 16.));
            if let Some(tint) = color {
                mark = mark.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .right_0()
                        .size(px(7.))
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(pal.sidebar_bg))
                        .bg(rgb(tint)),
                );
            }
        } else if let Some(tint) = color {
            mark = mark.child(
                div()
                    .size_full()
                    .rounded_full()
                    .p(px(2.))
                    .bg(rgb(tint))
                    .child(
                        div()
                            .size_full()
                            .rounded_full()
                            .p(px(2.))
                            .bg(rgb(pal.sidebar_bg))
                            .child(div().size_full().rounded_full().bg(rgb(tint))),
                    ),
            );
        } else {
            mark = mark.child(icons::icon("icons/folder.svg", 16., pal.muted));
        }
        let bg = match (self.dark, selected) {
            (true, true) => 0x353535,
            (false, true) => 0xe0e0e0,
            (true, false) => 0x2c2c2c,
            (false, false) => 0xe7e7e7,
        };
        if has_children {
            let toggle = format!("toggle_collapse:{id}");
            mark = mark.child(
                div()
                    .id(SharedString::from(toggle.clone()))
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .bg(rgb(bg))
                    .cursor_pointer()
                    .when(!collapsed, |d| {
                        d.invisible().group_hover("rail-project", |s| s.visible())
                    })
                    .child(icons::icon(
                        if collapsed {
                            "icons/chevron-right.svg"
                        } else {
                            "icons/chevron-down.svg"
                        },
                        16.,
                        pal.ink,
                    ))
                    .on_click(cx.listener(move |h, _, w, cx| {
                        cx.stop_propagation();
                        h.act(&toggle, w, cx);
                    })),
            );
        }
        let content = row().pl(px(depth.min(5) as f32 * 18.)).child(mark).child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(txt(p, "name").to_owned()),
        );
        let count = self
            .navigation
            .totals
            .get(id)
            .or_else(|| self.navigation.counts.get(id))
            .copied();
        let entry = self
            .drawer_row(&format!("nav:{id}"), selected, count, content, cx)
            .group("rail-project");
        if !moves.0 && !moves.1 {
            return entry;
        }
        let mut reorder = row()
            .absolute()
            .right(px(4.))
            .top(px(2.))
            .h(px(26.))
            .gap_0()
            .rounded(px(6.))
            .bg(rgb(bg))
            .invisible()
            .group_hover("rail-project", |d| d.visible());
        for (op, label, enabled) in [
            ("move_proj_up", "↑", moves.0),
            ("move_proj_down", "↓", moves.1),
        ] {
            if !enabled {
                continue;
            }
            let key = format!("{op}:{id}");
            reorder = reorder.child(
                div()
                    .id(SharedString::from(key.clone()))
                    .w(px(23.))
                    .h_full()
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(pal.ink))
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(pal.card_bg)))
                    .child(label)
                    .on_click(cx.listener(move |h, _, w, cx| {
                        cx.stop_propagation();
                        h.act(&key, w, cx);
                    })),
            );
        }
        entry.child(reorder)
    }

    pub(super) fn render_sidebar(&self, pal: Palette, width: f32, cx: &Context<Self>) -> Div {
        let online = self.session.is_some();
        let ink = if self.dark { 0xeeeeee } else { 0x333333 };
        let faint = if self.dark { 0xaaaaaa } else { 0x888888 };
        let line = if self.dark { 0x3e3e3e } else { 0xd2d2d2 };
        let compact = width <= 276.;
        let gap = if compact { 7. } else { 9. };
        let count = |key: &str| self.navigation.counts.get(key).copied().unwrap_or_default();
        let header = row()
            .h(px(46.))
            .flex_shrink_0()
            .justify_end()
            .gap(px(8.))
            .pr(px(5.))
            .child(self.rail_button("open_search", "icons/search.svg", ink, 34., cx))
            .child(self.rail_button("sidebar_menu", "icons/menu.svg", ink, 34., cx));
        let mut menu = column()
            .id("navigation")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(6.))
            .pb(px(8.))
            .pl(px(15.))
            .pr(px(15.))
            .gap_0();
        for (index, pair) in TILES.chunks(2).enumerate() {
            let mut strip = row()
                .w_full()
                .h(px(58.))
                .flex_shrink_0()
                .gap(px(gap))
                .when(index != 0, |d| d.mt(px(gap)));
            for &(key, label, icon, tint, light) in pair {
                let active = matches!(self.screen.as_str(), "list" | "settings")
                    && (self.view == key || (key == "tags" && self.view.starts_with("tag:")));
                let n = if key == "tags" {
                    self.navigation.tags.len()
                } else {
                    count(key)
                };
                let color = if self.dark {
                    mix(tint, 0xffffff, 14)
                } else {
                    tint
                };
                let bg = if self.dark {
                    mix(pal.sidebar_bg, tint, 15)
                } else {
                    light
                };
                let over = mix(bg, tint, 10);
                let action = if key == "tags" {
                    "labels".to_owned()
                } else {
                    format!("nav:{key}")
                };
                strip = strip.child(
                    column()
                        .id(SharedString::from(format!("tile:{key}")))
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .gap(px(1.))
                        .rounded(px(9.))
                        .pt(px(8.))
                        .px(px(if compact { 8. } else { 11. }))
                        .cursor_pointer()
                        .bg(rgb(bg))
                        .hover(move |d| d.bg(rgb(over)))
                        .text_color(rgb(color))
                        .text_size(px(if compact { 15. } else { 16. }))
                        .font_weight(FontWeight::BOLD)
                        .child(
                            row()
                                .w_full()
                                .h(px(18.))
                                .line_height(px(18.))
                                .gap_0()
                                .justify_between()
                                .child(icons::icon(icon, 16., color))
                                .when(n > 0 || key == "tags", |r| r.child(n.to_string())),
                        )
                        .child(
                            div()
                                .h(px(21.))
                                .line_height(px(21.))
                                .min_w_0()
                                .truncate()
                                .when(key == "today" && self.navigation.late, |d| d.pr(px(10.)))
                                .child(self.t(label).to_owned()),
                        )
                        .when(key == "today" && self.navigation.late, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .bottom(px(9.))
                                    .right(px(12.))
                                    .size(px(9.))
                                    .rounded_full()
                                    .bg(rgb(0xff6357)),
                            )
                        })
                        .when(active, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top(px(-2.))
                                    .bottom(px(-2.))
                                    .left(px(-2.))
                                    .right(px(-2.))
                                    .rounded(px(11.))
                                    .border_2()
                                    .border_color(rgb(mix(pal.sidebar_bg, tint, 64))),
                            )
                        })
                        .on_click(cx.listener(move |h, _, w, cx| h.act(&action, w, cx))),
                );
            }
            menu = menu.child(strip);
        }
        let heading = || {
            row()
                .w_full()
                .flex_shrink_0()
                .gap_0()
                .pl(px(3.))
                .pr(px(2.))
                .text_size(px(16.))
                .line_height(px(21.))
                .font_weight(FontWeight::BOLD)
        };
        let link =
            |key: &str, label: u32, icon: &'static str, selected: bool, badge: Option<usize>| {
                self.drawer_row(
                    key,
                    selected,
                    badge,
                    row().child(symbol(icon, ink)).child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(self.t(label).to_owned()),
                    ),
                    cx,
                )
            };
        menu = menu
            .child(
                heading()
                    .mt(px(8.))
                    .h(px(34.))
                    .child(self.t(212).to_owned()),
            )
            .child(link(
                "nav:tomorrow",
                4,
                "icons/sunrise.svg",
                matches!(self.screen.as_str(), "list" | "settings") && self.view == "tomorrow",
                Some(count("tomorrow")),
            ))
            .child(link("settings", 13, "icons/settings.svg", false, None));
        if self.local_cfg.tags_open {
            for (tag, n) in &self.navigation.tags {
                let key = format!("tag:{tag}");
                menu = menu.child(
                    self.drawer_row(
                        &format!("nav:{key}"),
                        matches!(self.screen.as_str(), "list" | "settings") && self.view == key,
                        Some(*n),
                        row()
                            .child(symbol("icons/tag.svg", faint))
                            .child(div().flex_1().min_w_0().truncate().child(tag.clone())),
                        cx,
                    ),
                );
            }
        }

        let open = self.local_cfg.projects_open;
        menu = menu.child(
            heading()
                .mt(px(8.))
                .mb(px(6.))
                .h(px(35.))
                .border_b_1()
                .border_color(rgb(line))
                .child(
                    row()
                        .id("toggle-projects-section")
                        .group("rail-section")
                        .flex_1()
                        .h_full()
                        .min_w_0()
                        .cursor_pointer()
                        .gap(px(4.))
                        .child(div().min_w_0().truncate().child(self.t(320).to_owned()))
                        .child(
                            div()
                                .when(open, |d| {
                                    d.invisible().group_hover("rail-section", |s| s.visible())
                                })
                                .child(icons::icon(
                                    if open {
                                        "icons/chevron-down.svg"
                                    } else {
                                        "icons/chevron-right.svg"
                                    },
                                    14.,
                                    faint,
                                )),
                        )
                        .on_click(
                            cx.listener(|h, _, w, cx| h.act("toggle_projects_section", w, cx)),
                        ),
                )
                .child(self.rail_button("project", "icons/plus.svg", faint, 28., cx)),
        );
        let mut active = Vec::new();
        let mut archived = Vec::new();
        let inbox = bound(&self.state, "inbox");
        let date = bound(&self.state, "date");
        for p in rows(&self.state, "projects") {
            let id = txt(p, "id");
            if p["deleted"] == true
                || matches!(txt(p, "name"), "date" | "inbox")
                || id == inbox
                || id == date
            {
                continue;
            }
            if p["archived"] == true {
                archived.push(p);
            } else {
                active.push(p);
            }
        }
        let mut personal = Vec::new();
        let mut shared = Vec::new();
        let mut in_shared = false;
        let mut ends = std::collections::HashMap::new();
        for (p, depth, kids) in navigation::project_tree(&active, &self.collapsed_projects) {
            if depth == 0 {
                in_shared = self.project_is_shared(p);
            }
            let target = if in_shared {
                &mut shared
            } else {
                &mut personal
            };
            let id = txt(p, "id");
            ends.entry((in_shared, txt(p, "parent")))
                .or_insert((id, id))
                .1 = id;
            target.push((p, depth, kids));
        }
        let project_entry = |(p, depth, kids): (&V, usize, bool), is_shared: bool| {
            let (first, last) = ends[&(is_shared, txt(p, "parent"))];
            let id = txt(p, "id");
            self.rail_project(p, depth, kids, (id != first, id != last), pal, cx)
        };
        if open {
            for item in personal {
                menu = menu.child(project_entry(item, false));
            }
        }
        if online || !shared.is_empty() {
            let login = txt(&self.state, "login");
            let pending = rows(&self.state, "pending").len() + rows(&self.state, "create").len();
            let account = column()
                .id("rail-account")
                .flex_1()
                .min_w_0()
                .gap_0()
                .cursor_pointer()
                .child(
                    div()
                        .line_height(px(20.))
                        .truncate()
                        .child(if login.is_empty() { self.t(71) } else { login }.to_owned()),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(17.))
                        .text_color(rgb(faint))
                        .font_weight(FontWeight::NORMAL)
                        .truncate()
                        .child(format!("{APP_NAME} · {}", self.t(321))),
                )
                .on_click(cx.listener(|h, _, w, cx| h.act("settings", w, cx)));
            menu = menu.child(
                heading()
                    .mt(px(10.))
                    .mb(px(6.))
                    .h(px(43.))
                    .pb(px(5.))
                    .border_b_1()
                    .border_color(rgb(line))
                    .child(account)
                    .when(online && pending > 0, |d| {
                        d.child(
                            div()
                                .text_size(px(13.))
                                .text_color(rgb(faint))
                                .child(pending.to_string()),
                        )
                    })
                    .when(online, |d| {
                        d.child(self.rail_button(
                            "sync",
                            "icons/refresh-cw.svg",
                            if self.busy { pal.accent } else { faint },
                            28.,
                            cx,
                        ))
                        .child(self.rail_button(
                            "shared_project",
                            "icons/plus.svg",
                            faint,
                            28.,
                            cx,
                        ))
                    }),
            );
            for item in shared {
                menu = menu.child(project_entry(item, true));
            }
        }
        menu = menu
            .child(div().h(px(1.)).flex_shrink_0().my(px(10.)).bg(rgb(line)))
            .child(link(
                "toggle_archived_section",
                322,
                "icons/archive.svg",
                self.archived_open,
                Some(archived.len()),
            ));
        if self.archived_open {
            if archived.is_empty() {
                menu = menu.child(
                    div()
                        .pl(px(32.))
                        .text_size(px(13.))
                        .text_color(rgb(faint))
                        .child(self.t(323).to_owned()),
                );
            }
            for p in archived {
                menu = menu.child(self.rail_project(p, 1, false, (false, false), pal, cx));
            }
        }
        menu = menu.child(link(
            "nav:trash",
            8,
            "icons/trash.svg",
            matches!(self.screen.as_str(), "list" | "settings") && self.view == "trash",
            Some(count("trash")),
        ));
        let mut panel = column()
            .relative()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .gap_0()
            .bg(rgb(pal.sidebar_bg))
            .text_color(rgb(ink))
            .text_size(px(16.))
            .line_height(px(21.))
            .child(header)
            .child(menu);
        if self.sidebar_menu {
            let mut popup = column()
                .id("sidebar-popup")
                .absolute()
                .top(px(43.))
                .right(px(5.))
                .w(px((width - 10.).min(255.)))
                .gap_0()
                .p(px(6.))
                .rounded(px(12.))
                .bg(rgb(pal.card_bg))
                .shadow_lg()
                .border_1()
                .border_color(rgb(pal.border))
                .occlude();
            for (action, label, icon) in [
                ("menu_settings", 13, "icons/settings.svg"),
                ("open_search", 1, "icons/search.svg"),
                ("menu_project", 326, "icons/plus.svg"),
                ("ics", 101, "icons/calendar.svg"),
                (
                    "toggle_tags_section",
                    if self.local_cfg.tags_open { 325 } else { 324 },
                    "icons/tag.svg",
                ),
                ("sync", 102, "icons/refresh-cw.svg"),
                ("menu_trash", 8, "icons/trash.svg"),
            ] {
                if (action == "sync" && !online)
                    || (action == "ics" && (self.busy || bound(&self.state, "inbox").is_empty()))
                {
                    continue;
                }
                popup = popup.child(link(action, label, icon, false, None));
            }
            panel = panel.child(popup);
        }
        panel
    }
}
