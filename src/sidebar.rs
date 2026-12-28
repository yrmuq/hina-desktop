use super::*;
use gpui_component::{
    menu::{ContextMenuExt, PopupMenuItem},
    scroll::ScrollableElement,
};
use navigation::ProjectEntry;
use std::f32::consts::{FRAC_PI_6, TAU};

const FILTERS: [(&str, u32); 6] = [
    ("inbox", 2),
    ("today", 3),
    ("next", 351),
    ("completed", 7),
    ("all", 350),
    ("tags", 214),
];

pub(super) fn filter_icon(key: &str, dark: bool) -> Div {
    filter_symbol(key, dark, false)
}

fn filter_symbol(key: &str, dark: bool, selected: bool) -> Div {
    let (path, night, day) = match key {
        "inbox" => ("icons/mailbox.svg", 0x99c1f1, 0x3584e4),
        "today" => ("icons/star-outline.svg", 0x33d17a, 0x33d17a),
        "next" => ("icons/month.svg", 0xdc8add, 0x9141ac),
        "completed" => ("icons/check-round.svg", 0xffbe6f, 0xff7800),
        "all" => ("icons/check-round.svg", 0x99c1f1, 0x3584e4),
        "tomorrow" => ("icons/sunrise.svg", 0xf6d32d, 0xe5a50a),
        "recurring" => ("icons/repeat.svg", 0xff7b63, 0xe01b24),
        "trash" => ("icons/trash.svg", 0xc0bfbc, 0x77767b),
        _ => ("icons/tag-outline.svg", 0xcdab8f, 0x986a44),
    };
    let tint = if dark { night } else { day };
    let icon = icons::icon(path, 16., tint);
    let tile = div()
        .size(px(22.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .bg(rgba((tint << 8) | 38));
    if selected {
        tile.child(icon.with_animation(
            "filter-turn",
            Animation::new(Duration::from_millis(700)).with_max_fps(60.),
            |icon, phase| {
                let angle = -FRAC_PI_6 * (TAU * phase).sin();
                icon.with_transformation(Transformation::rotate(radians(angle)))
            },
        ))
    } else {
        tile.child(icon)
    }
}

fn project_ring(color: u32, fraction: f32) -> Div {
    let ring = div()
        .size(px(20.))
        .rounded_full()
        .border_2()
        .border_color(rgb(color))
        .flex()
        .items_center()
        .justify_center();
    if fraction <= 0. {
        return ring;
    }
    if fraction >= 1. {
        return ring.child(div().size(px(12.)).rounded_full().bg(rgb(color)));
    }
    ring.child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let center = bounds.center();
                let radius = px(6.);
                let angle = TAU * fraction;
                let mut pie = PathBuilder::fill();
                pie.move_to(center);
                pie.line_to(center - point(px(0.), radius));
                pie.arc_to(
                    point(radius, radius),
                    px(0.),
                    fraction > 0.5,
                    true,
                    center + point(radius * angle.sin(), -radius * angle.cos()),
                );
                pie.close();
                if let Ok(path) = pie.build() {
                    window.paint_path(path, rgb(color));
                }
            },
        )
        .size(px(12.)),
    )
}

fn label(text: &str) -> Div {
    div().flex_1().min_w_0().truncate().child(text.to_owned())
}

fn badge(n: usize, color: u32) -> Div {
    div()
        .flex_shrink_0()
        .text_size(px(14.))
        .line_height(px(17.))
        .text_color(rgb(color))
        .child(n.to_string())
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
        let pal = self.pal();
        let size = match key {
            "sidebar_menu" => 20.,
            "open_search" | "sync" => 17.,
            _ => 16.,
        };
        let button = div()
            .id(key)
            .occlude()
            .flex_shrink_0()
            .w(px(width))
            .h(px(34.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(9.))
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(pal.card_hover)))
            .child(icons::icon(icon, size, color));
        if key == "sidebar_menu" {
            let open = self.sidebar_menu;
            return button
                .when(open, |d| d.bg(rgb(pal.card_hover)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |h, _, w, cx| {
                        if !open {
                            h.act(key, w, cx);
                        }
                    }),
                );
        }
        button.on_click(cx.listener(move |h, _, w, cx| h.act(key, w, cx)))
    }

    pub(super) fn drawer_row(
        &self,
        key: &str,
        selected: bool,
        count: Option<usize>,
        content: Div,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let action = key.to_owned();
        let pal = self.pal();
        row()
            .id(SharedString::from(action.clone()))
            .relative()
            .w_full()
            .h(px(28.))
            .flex_shrink_0()
            .rounded(px(9.))
            .pl(px(3.))
            .pr(px(15.))
            .gap(px(6.))
            .cursor_pointer()
            .text_size(px(17.))
            .line_height(px(21.))
            .font_weight(FontWeight::NORMAL)
            .when(selected, |d| d.bg(rgb(pal.active_bg)))
            .when(!selected, |d| {
                d.hover(move |s| s.bg(rgba((pal.active_bg << 8) | 166)))
            })
            .child(content.flex_1().min_w_0().gap(px(9.)))
            .when_some(count.filter(|count| *count > 0), |d, n| {
                d.child(badge(n, pal.muted))
            })
            .on_click(cx.listener(move |h, _, w, cx| h.act(&action, w, cx)))
    }

    fn rail_project(
        &self,
        p: &V,
        item: ProjectEntry,
        pal: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = txt(p, "id");
        let selected = self.view == id;
        let collapsed = self.collapsed_projects.contains(id);
        let color = theme::parse_hex_color(txt(p, "color"));
        let emoji = txt(p, "icon");
        let mut mark = div()
            .relative()
            .flex_shrink_0()
            .size(px(22.))
            .flex()
            .items_center()
            .justify_center();
        if emoji.is_empty() {
            mark = mark.child(project_ring(
                color.unwrap_or(pal.muted),
                self.navigation.fraction_done(id),
            ));
        } else {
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
        }
        let count = self.navigation.totals.get(id).copied();
        let content = row()
            .pl(px(item.depth.min(6) as f32 * 12.))
            .child(mark)
            .child(label(txt(p, "name")).ml(px(-3.)));
        let mut entry = self
            .drawer_row(&format!("nav:{id}"), selected, count, content, cx)
            .group("rail-project")
            .h(px(30.))
            .pr(px(12.));
        if item.has_children {
            let toggle = format!("toggle_collapse:{id}");
            entry = entry.child(
                div()
                    .id(SharedString::from(toggle.clone()))
                    .size(px(18.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.))
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(pal.card_hover)))
                    .child(icons::icon(
                        if collapsed {
                            "icons/chevron-right.svg"
                        } else {
                            "icons/chevron-down.svg"
                        },
                        13.,
                        pal.muted,
                    ))
                    .on_click(cx.listener(move |h, _, w, cx| {
                        cx.stop_propagation();
                        h.act(&toggle, w, cx);
                    })),
            );
        }
        if item.can_move_up || item.can_move_down {
            let mut reorder = row()
                .absolute()
                .right(px(if item.has_children { 36. } else { 6. }))
                .top(px(2.))
                .h(px(26.))
                .gap_0()
                .rounded(px(6.))
                .bg(rgb(pal.active_bg))
                .invisible()
                .group_hover("rail-project", |d| d.visible());
            for (op, icon, enabled) in [
                ("move_proj_up", "icons/chevron-up.svg", item.can_move_up),
                (
                    "move_proj_down",
                    "icons/chevron-down.svg",
                    item.can_move_down,
                ),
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
                        .cursor_pointer()
                        .hover(move |d| d.bg(rgb(pal.card_bg)))
                        .child(icons::icon(icon, 14., pal.ink))
                        .on_click(cx.listener(move |h, _, w, cx| {
                            cx.stop_propagation();
                            h.act(&key, w, cx);
                        })),
                );
            }
            entry = entry.child(reorder);
        }
        let owner = cx.weak_entity();
        let id = id.to_owned();
        entry.context_menu(move |mut menu, _, cx| {
            let Some(view) = owner.upgrade() else {
                return menu;
            };
            let app = view.read(cx);
            let Some(project) = rows(&app.state, "projects").iter().find(|p| p["id"] == id) else {
                return menu;
            };
            for (op, title) in [
                ("edit_project", 21),
                ("subproject", 19),
                ("share", 20),
                (
                    "archive_project",
                    if project["archived"] == true {
                        139
                    } else {
                        138
                    },
                ),
            ] {
                if op == "share" && app.session.is_none() {
                    continue;
                }
                let handle = owner.clone();
                let target = id.clone();
                menu = menu.item(PopupMenuItem::new(app.t(title).to_owned()).on_click(
                    move |_, window, cx| {
                        let _ = handle.update(cx, |h, cx| {
                            h.act(&format!("nav:{target}"), window, cx);
                            if h.view == target && h.selected_task_id.is_none() {
                                h.act(op, window, cx);
                            }
                        });
                    },
                ));
            }
            menu
        })
    }

    fn source_header(&self, shared: bool, pal: Palette, cx: &Context<Self>) -> Div {
        let online = self.session.is_some();
        let login = txt(&self.state, "login");
        let title = if shared {
            self.t(353)
        } else if login.is_empty() {
            self.t(320)
        } else {
            login
        };
        let open = shared || self.local_cfg.projects_open;
        let mut line = row()
            .id(if shared {
                "shared-section-settings"
            } else {
                "toggle-projects-section"
            })
            .group("rail-section")
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .h_full()
            .cursor_pointer()
            .child(
                column()
                    .gap_0()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .child(title.to_owned()),
                    )
                    .when(!shared, |d| {
                        d.child(
                            div()
                                .truncate()
                                .text_size(px(14.))
                                .line_height(px(19.))
                                .text_color(rgb(pal.muted))
                                .child(if online { APP_NAME } else { self.t(354) }.to_owned()),
                        )
                    }),
            );
        if !shared {
            line = line.child(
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
                        pal.muted,
                    )),
            );
        }
        let pending = rows(&self.state, "pending").len() + rows(&self.state, "create").len();
        let action = if shared {
            "settings"
        } else {
            "toggle_projects_section"
        };
        row()
            .flex_shrink_0()
            .gap_0()
            .ml(px(3.))
            .pl(px(3.))
            .pr(px(3.))
            .mt(px(18.))
            .mb(px(9.))
            .h(px(if shared { 37. } else { 51. }))
            .pb(px(5.))
            .border_b_1()
            .border_color(rgb(pal.border))
            .child(line.on_click(cx.listener(move |h, _, w, cx| h.act(action, w, cx))))
            .when(online && !shared, |d| {
                d.when(pending > 0, |d| d.child(badge(pending, pal.muted)))
                    .child(self.rail_button(
                        "sync",
                        "icons/refresh-cw.svg",
                        if self.busy { pal.accent } else { pal.ink },
                        28.,
                        cx,
                    ))
            })
            .when(!shared || online, |d| {
                d.child(self.rail_button(
                    if shared { "shared_project" } else { "project" },
                    "icons/plus-large.svg",
                    pal.ink,
                    28.,
                    cx,
                ))
            })
    }

    fn sidebar_popup(&self, width: f32, pal: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let online = self.session.is_some();
        let mut popup = column()
            .id("sidebar-popup")
            .absolute()
            .top(px(42.))
            .right(px(6.))
            .w(px((width - 12.).min(262.)))
            .max_h(relative(0.84))
            .overflow_y_scroll()
            .gap_0()
            .p(px(6.))
            .rounded(px(12.))
            .bg(rgb(pal.card_bg))
            .shadow_lg()
            .border_1()
            .border_color(rgb(pal.border))
            .occlude()
            .on_mouse_down_out(cx.listener(|h, _, _, cx| {
                h.sidebar_menu = false;
                cx.notify();
            }));
        for (action, title, icon) in [
            ("menu_settings", 13, "icons/settings.svg"),
            ("nav:tomorrow", 4, "icons/sunrise.svg"),
            ("nav:recurring", 209, "icons/repeat.svg"),
            ("menu_project", 326, "icons/plus-large.svg"),
            ("shared_project", 352, "icons/users.svg"),
            ("ics", 101, "icons/calendar.svg"),
            (
                "toggle_tags_section",
                if self.local_cfg.tags_open { 325 } else { 324 },
                "icons/tag-outline.svg",
            ),
            ("sync", 102, "icons/refresh-cw.svg"),
            ("toggle_archived_section", 322, "icons/archive.svg"),
            ("menu_trash", 8, "icons/trash.svg"),
        ] {
            if (matches!(action, "sync" | "shared_project") && !online)
                || (action == "ics" && (self.busy || bound(&self.state, "inbox").is_empty()))
            {
                continue;
            }
            if matches!(
                action,
                "nav:tomorrow" | "menu_project" | "toggle_archived_section"
            ) {
                popup = popup.child(
                    div()
                        .h(px(1.))
                        .flex_shrink_0()
                        .my(px(5.))
                        .mx(px(5.))
                        .bg(rgb(pal.border)),
                );
            }
            let n = match action {
                "nav:tomorrow" => self.navigation.counts.get("tomorrow").copied(),
                "nav:recurring" => self.navigation.counts.get("recurring").copied(),
                "toggle_archived_section" => Some(self.navigation.archived.len()),
                "menu_trash" => self.navigation.counts.get("trash").copied(),
                _ => None,
            };
            popup = popup.child(
                self.drawer_row(
                    action,
                    false,
                    n,
                    row()
                        .child(icons::icon(icon, 16., pal.ink))
                        .child(label(self.t(title))),
                    cx,
                )
                .h(px(32.))
                .pl(px(7.))
                .pr(px(7.))
                .text_size(px(16.)),
            );
        }
        popup
    }

    pub(super) fn render_sidebar(&self, pal: Palette, width: f32, cx: &Context<Self>) -> Div {
        let search_x = if width < 236. { 35. } else { 47. };
        let header = row()
            .relative()
            .h(px(46.))
            .flex_shrink_0()
            .gap_0()
            .child(
                self.window_drag("sidebar-drag", cx)
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().font_weight(FontWeight::BOLD).child(APP_NAME)),
            )
            .child(
                div().absolute().left(px(15.)).top(px(15.)).child(
                    img(if self.local_cfg.icon_style == "round" {
                        "icons/hina-round.png"
                    } else {
                        "icons/hina-square.png"
                    })
                    .size(px(16.)),
                ),
            )
            .child(
                self.rail_button("open_search", "icons/search.svg", pal.ink, 34., cx)
                    .absolute()
                    .left(px(search_x))
                    .top(px(6.)),
            )
            .child(
                self.rail_button("sidebar_menu", "icons/more.svg", pal.ink, 34., cx)
                    .absolute()
                    .right(px(6.))
                    .top(px(6.)),
            );
        let mut menu = column()
            .id("navigation")
            .flex_1()
            .min_h_0()
            .pt(px(12.))
            .pb(px(12.))
            .px(px(12.))
            .gap_0();
        for (key, title) in FILTERS.into_iter().chain(
            [("tomorrow", 4), ("recurring", 209), ("trash", 8)]
                .into_iter()
                .filter(|(key, _)| self.view == *key),
        ) {
            let selected = self.view == key || (key == "tags" && self.view.starts_with("tag:"));
            let count = self.navigation.counts.get(key).copied();
            let action = format!("nav:{key}");
            let content = row()
                .child(filter_symbol(key, self.dark, selected))
                .child(label(self.t(title)));
            menu = menu.child(
                self.drawer_row(&action, selected, count, content, cx)
                    .mb(px(3.)),
            );
        }
        if self.local_cfg.tags_open {
            for (tag, count) in &self.navigation.tags {
                let key = format!("tag:{tag}");
                let content = row()
                    .pl(px(14.))
                    .child(icons::icon("icons/tag-outline.svg", 16., pal.muted))
                    .child(label(tag));
                menu = menu.child(
                    self.drawer_row(
                        &format!("nav:{key}"),
                        self.view == key,
                        Some(*count),
                        content,
                        cx,
                    )
                    .mb(px(3.)),
                );
            }
        }
        let projects = rows(&self.state, "projects");
        if self.archived_open {
            menu = menu.child(
                self.drawer_row(
                    "toggle_archived_section",
                    false,
                    Some(self.navigation.archived.len()),
                    row()
                        .child(icons::icon("icons/archive.svg", 16., pal.ink))
                        .child(label(self.t(322))),
                    cx,
                )
                .mt(px(10.))
                .font_weight(FontWeight::BOLD)
                .child(icons::icon("icons/chevron-down.svg", 14., pal.muted)),
            );
            if self.navigation.archived.is_empty() {
                menu = menu.child(
                    div()
                        .pl(px(28.))
                        .text_size(px(14.))
                        .text_color(rgb(pal.muted))
                        .child(self.t(323).to_owned()),
                );
            }
            for item in &self.navigation.archived {
                if let Some(p) = projects.get(item.index) {
                    menu = menu.child(self.rail_project(p, *item, pal, cx));
                }
            }
        }
        for (shared, items) in [
            (false, &self.navigation.personal),
            (true, &self.navigation.shared),
        ] {
            if shared && items.is_empty() {
                continue;
            }
            menu = menu.child(self.source_header(shared, pal, cx));
            if !shared && !self.local_cfg.projects_open {
                continue;
            }
            let mut hidden_below = usize::MAX;
            for item in items {
                if item.depth > hidden_below {
                    continue;
                }
                let Some(p) = projects.get(item.index) else {
                    continue;
                };
                hidden_below = if self.collapsed_projects.contains(txt(p, "id")) {
                    item.depth
                } else {
                    usize::MAX
                };
                menu = menu.child(self.rail_project(p, *item, pal, cx));
            }
        }
        let owner = cx.weak_entity();
        let menu = menu
            .overflow_y_scrollbar()
            .context_menu(move |mut menu, _, cx| {
                let Some(view) = owner.upgrade() else {
                    return menu;
                };
                let app = view.read(cx);
                for (action, title) in [
                    ("menu_project", 326),
                    ("settings_section:account", 392),
                    ("settings_section:sidebar", 399),
                ] {
                    if title == 399 {
                        menu = menu.separator();
                    }
                    let handle = owner.clone();
                    menu = menu.item(PopupMenuItem::new(app.t(title).to_owned()).on_click(
                        move |_, window, cx| {
                            let _ = handle.update(cx, |h, cx| {
                                if action.starts_with("settings_section:") {
                                    h.act("settings", window, cx);
                                    if h.screen != "settings" {
                                        return;
                                    }
                                }
                                h.act(action, window, cx);
                            });
                        },
                    ));
                }
                menu
            });
        column()
            .relative()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .gap_0()
            .bg(rgb(pal.sidebar_bg))
            .text_color(rgb(pal.ink))
            .text_size(px(17.))
            .line_height(px(21.))
            .child(header)
            .child(menu)
            .when(self.sidebar_menu, |panel| {
                panel.child(self.sidebar_popup(width, pal, cx))
            })
    }
}
