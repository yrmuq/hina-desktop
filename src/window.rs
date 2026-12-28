use super::*;
use gpui_component::{InteractiveElementExt as _, window_paddings};

pub(super) const NARROW: f32 = 675.;

pub(super) fn content_width(win: &Window) -> f32 {
    let frame = window_paddings(win);
    let border = |pad: Pixels| if pad > px(0.) { px(1.) } else { px(0.) };
    f32::from(
        win.viewport_size().width
            - frame.left
            - frame.right
            - border(frame.left)
            - border(frame.right),
    )
    .max(1.)
}

pub(super) fn home_view(key: &str) -> &str {
    match key {
        "inbox" | "today" | "tomorrow" | "next" | "recurring" | "completed" | "tags" | "all" => key,
        _ => "today",
    }
}

pub(super) fn sidebar_width(viewport: f32, requested: f32) -> f32 {
    let max = if viewport <= NARROW {
        (viewport - 42.).clamp(200., 500.)
    } else {
        (viewport / 2.).clamp(200., 500.)
    };
    requested.clamp(200., max)
}

pub(super) fn pinned_width(viewport: f32, sidebar: f32, requested: f32) -> Option<f32> {
    let available = viewport - sidebar - 300.;
    (viewport > 960. && available >= 350.).then(|| requested.clamp(350., available.min(660.)))
}

impl Hina {
    pub(super) fn window_drag(&self, id: &'static str, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id(id)
            .on_double_click(|_, win, _| {
                if win.window_controls().maximize && !win.is_fullscreen() {
                    win.zoom_window();
                }
            })
            .on_mouse_down(MouseButton::Right, |ev, win, _| {
                if win.window_controls().window_menu {
                    win.show_window_menu(ev.position);
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|h, _, win, _| {
                    h.dragging_window = !win.default_prevented() && !win.is_fullscreen();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|h, _, _, _| h.dragging_window = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|h, _, _, _| h.dragging_window = false),
            )
            .on_mouse_move(cx.listener(|h, ev: &MouseMoveEvent, win, cx| {
                if std::mem::take(&mut h.dragging_window)
                    && ev.pressed_button == Some(MouseButton::Left)
                {
                    cx.stop_active_drag(win);
                    win.start_window_move();
                }
            }))
    }

    fn caption_button(
        &self,
        id: &'static str,
        icon: &'static str,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .size(px(24.))
            .flex_shrink_0()
            .rounded_full()
            .flex()
            .justify_center()
            .items_center()
            .cursor_pointer()
            .bg(rgba(if self.dark { 0xffffff1a } else { 0x00000013 }))
            .hover(|v| v.bg(rgba(0x88888855)))
            .child(icons::icon(icon, 16., self.pal().ink))
            .on_click(cx.listener(move |h, _, win, cx| match id {
                "minimize" => win.minimize_window(),
                "maximize" => win.zoom_window(),
                "close" => {
                    if h.leave_detail(cx) {
                        win.remove_window();
                    } else {
                        cx.notify();
                    }
                }
                _ if h.selected_task_id.is_some() => h.act("close_detail", win, cx),
                _ => h.act("back", win, cx),
            }))
    }

    pub(super) fn toolbar(&self, win: &Window, width: f32, cx: &Context<Self>) -> Div {
        let pal = self.pal();
        let controls = win.window_controls();
        let client =
            matches!(win.window_decorations(), Decorations::Client { .. }) && !win.is_fullscreen();
        let project = rows(&self.state, "projects")
            .iter()
            .any(|p| p["id"] == self.view && !is_hidden_project(&self.state, p));
        let compact = width < 440.;
        let show_title =
            self.view != "tags" && self.task_list.scroll_px_offset_for_scrollbar().y <= px(-24.);
        let mut bar = row()
            .w_full()
            .h(px(46.))
            .pl(px(6.))
            .pr(px(10.))
            .flex_shrink_0()
            .gap(px(if compact { 1. } else { 6. }))
            .child(self.icon_btn(
                "toggle_sidebar",
                if self.sidebar_hidden {
                    "icons/panel-open.svg"
                } else {
                    "icons/panel.svg"
                },
                16.,
                pal.ink,
                pal,
                cx,
            ));
        if !self.search.is_empty() {
            bar = bar
                .child(
                    self.window_drag("search-title", cx)
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .items_center()
                        .child(div().truncate().child(self.search.clone())),
                )
                .child(self.icon_btn("close_search", "icons/close.svg", 16., pal.muted, pal, cx));
        } else {
            let mut title = self
                .window_drag("toolbar-drag", cx)
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .justify_center()
                .items_center()
                .font_weight(FontWeight::BOLD);
            if show_title {
                title = title.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(self.nav_parts(&self.view).1)
                        .with_animation(
                            "reveal-title",
                            Animation::new(Duration::from_millis(140)),
                            |v, t| v.opacity(t),
                        ),
                );
            }
            bar = bar
                .child(title)
                .when(self.sidebar_hidden, |v| {
                    v.child(self.icon_btn("open_search", "icons/search.svg", 16., pal.ink, pal, cx))
                })
                .when(self.view != "tags", |v| {
                    v.child(self.icon_btn(
                        "toggle_sort_menu",
                        "icons/sort.svg",
                        18.,
                        if self.view_options.active() {
                            pal.accent
                        } else {
                            pal.ink
                        },
                        pal,
                        cx,
                    ))
                })
                .when(project, |v| {
                    v.child(self.icon_btn(
                        "toggle_project_menu",
                        "icons/more.svg",
                        17.,
                        pal.ink,
                        pal,
                        cx,
                    ))
                });
        }
        if client {
            bar = bar.child(
                row()
                    .gap(px(if compact { 5. } else { 13. }))
                    .ml(px(if compact { 2. } else { 16. }))
                    .when(controls.minimize, |v| {
                        v.child(self.caption_button("minimize", "icons/minimize.svg", cx))
                    })
                    .when(controls.maximize, |v| {
                        v.child(self.caption_button(
                            "maximize",
                            if win.is_maximized() {
                                "icons/restore.svg"
                            } else {
                                "icons/maximize.svg"
                            },
                            cx,
                        ))
                    })
                    .child(self.caption_button("close", "icons/x.svg", cx)),
            );
        }
        bar
    }

    pub(super) fn modal_bar(&self, title: String, cx: &Context<Self>) -> Div {
        row()
            .h(px(46.))
            .w_full()
            .flex_shrink_0()
            .px(px(11.))
            .pl(px(43.))
            .child(
                self.window_drag("dialog-drag", cx)
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .justify_center()
                    .items_center()
                    .font_weight(FontWeight::BOLD)
                    .child(div().truncate().child(title)),
            )
            .child(self.caption_button("dismiss", "icons/x.svg", cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{home_view, pinned_width};
    #[test]
    fn pinned_pane_keeps_list_usable() {
        assert_eq!(pinned_width(960., 246., 360.), None);
        assert_eq!(pinned_width(1000., 420., 360.), None);
        assert_eq!(pinned_width(1080., 300., 660.), Some(480.));
        assert_eq!(pinned_width(1700., 300., 270.), Some(350.));
    }
    #[test]
    fn unknown_home_view_falls_back_to_today() {
        assert_eq!(home_view("tags"), "tags");
        assert_eq!(home_view("gone"), "today");
        assert_eq!(home_view(""), "today");
    }
}
