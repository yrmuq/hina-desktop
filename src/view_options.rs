use super::*;
use std::collections::BTreeSet;

#[derive(Default, Clone, Copy, PartialEq)]
enum Page {
    #[default]
    Main,
    Sort,
    Priority,
    Labels,
}

#[derive(Default)]
pub(super) struct ViewOptions {
    page: Page,
    pub(super) priorities: BTreeSet<i64>,
    pub(super) labels: BTreeSet<String>,
    pub(super) show_completed: bool,
}

impl ViewOptions {
    pub(super) fn open(&mut self) {
        self.page = Page::Main;
    }
    pub(super) fn active(&self) -> bool {
        !self.labels.is_empty() || !self.priorities.is_empty()
    }
    // Planlet treats selected priorities and labels as alternatives.
    pub(super) fn matches(&self, task: &V) -> bool {
        !self.active()
            || self
                .priorities
                .contains(&task["priority"].as_i64().unwrap_or(4))
            || (!self.labels.is_empty()
                && task_tags(task).iter().any(|tag| self.labels.contains(tag)))
    }
}

enum Choice {
    Page(Page),
    Priority(i64),
    Label(String),
    Completed,
    Clear,
}

impl Hina {
    fn change_view_option(&mut self, choice: Choice, cx: &mut Context<Self>) {
        let opt = &mut self.view_options;
        match choice {
            Choice::Page(page) => {
                opt.page = page;
                cx.notify();
                return;
            }
            Choice::Priority(level) => {
                if !opt.priorities.remove(&level) {
                    opt.priorities.insert(level);
                }
            }
            Choice::Label(label) => {
                if !opt.labels.remove(&label) {
                    opt.labels.insert(label);
                }
            }
            Choice::Completed => opt.show_completed = !opt.show_completed,
            Choice::Clear => {
                opt.labels.clear();
                opt.priorities.clear();
            }
        }
        self.layout = None;
        self.task_list.scroll_to(ListOffset::default());
        cx.notify();
    }

    pub(super) fn clear_filters(&self, pal: Palette, cx: &Context<Self>) -> Stateful<Div> {
        row()
            .id("reset-filters")
            .h(px(32.))
            .gap(px(5.))
            .px_2()
            .rounded_md()
            .text_size(px(14.))
            .text_color(rgb(pal.accent))
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(pal.card_hover)))
            .child(icons::icon("icons/x.svg", 14., pal.accent))
            .child(self.t(442).to_owned())
            .on_click(cx.listener(|h, _, _, cx| h.change_view_option(Choice::Clear, cx)))
    }

    pub(super) fn view_options_menu(&self, pal: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let options = &self.view_options;
        let mode = self.state["preferences"]["sortMode"]
            .as_str()
            .unwrap_or("manual");
        let modes = [
            ("manual", 254),
            ("title", 256),
            ("date", 9),
            ("priority", 255),
        ];
        let item = move |key: SharedString| {
            row()
                .id(key)
                .w_full()
                .h(px(35.))
                .px(px(9.))
                .gap(px(8.))
                .flex_shrink_0()
                .cursor_pointer()
                .rounded(px(7.))
                .hover(move |d| d.bg(rgb(pal.card_hover)))
        };
        let name = |label: String| div().min_w_0().flex_1().truncate().child(label);
        let divider = || div().my(px(5.)).h(px(1.)).bg(rgb(pal.border));
        let check = || icons::icon("icons/check.svg", 16., pal.accent);
        let page = |target: Page, label: u32, icon: &'static str, summary: String| {
            item(format!("option-page-{label}").into())
                .child(icons::icon(icon, 16., pal.ink))
                .child(name(self.t(label).to_owned()))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(pal.muted))
                        .child(summary),
                )
                .child(icons::icon("icons/chevron-right.svg", 14., pal.muted))
                .on_click(
                    cx.listener(move |h, _, _, cx| h.change_view_option(Choice::Page(target), cx)),
                )
        };
        let mut menu = column()
            .id("sort-menu")
            .occlude()
            .absolute()
            .top(px(43.))
            .right(px(10.))
            .w(px(250.))
            .max_h(relative(0.82))
            .overflow_y_scroll()
            .p(px(6.))
            .gap_0()
            .rounded_xl()
            .bg(rgb(pal.card_bg))
            .border_1()
            .border_color(rgb(pal.border))
            .shadow_lg()
            .text_size(px(15.));
        if options.page != Page::Main {
            let label = match options.page {
                Page::Sort => 253,
                Page::Priority => 33,
                _ => 441,
            };
            menu = menu
                .child(
                    item("options-back".into())
                        .font_weight(FontWeight::BOLD)
                        .child(icons::icon("icons/chevron-left.svg", 16., pal.ink))
                        .child(name(self.t(label).to_owned()))
                        .on_click(cx.listener(|h, _, _, cx| {
                            h.change_view_option(Choice::Page(Page::Main), cx)
                        })),
                )
                .child(divider());
        }
        match options.page {
            Page::Main => {
                let summary = modes
                    .iter()
                    .find(|(k, _)| *k == mode)
                    .map(|(_, n)| self.t(*n))
                    .unwrap_or_default();
                let count = |n: usize| if n > 0 { n.to_string() } else { String::new() };
                menu = menu
                    .child(page(Page::Sort, 253, "icons/sort.svg", summary.to_owned()))
                    .child(divider())
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .text_size(px(13.))
                            .text_color(rgb(pal.muted))
                            .font_weight(FontWeight::BOLD)
                            .child(self.t(440).to_owned()),
                    )
                    .child(page(
                        Page::Priority,
                        33,
                        "icons/flag.svg",
                        count(options.priorities.len()),
                    ))
                    .child(page(
                        Page::Labels,
                        441,
                        "icons/tag-outline.svg",
                        count(options.labels.len()),
                    ))
                    .when(options.active(), |d| d.child(self.clear_filters(pal, cx)))
                    .child(divider());
                if self.view == "today" && self.search.is_empty() {
                    let on = options.show_completed;
                    menu = menu.child(
                        item("options-completed".into())
                            .gap(px(4.))
                            .child(icons::icon("icons/check-round.svg", 16., pal.ink))
                            .child(name(self.t(17).to_owned()).text_size(px(14.)))
                            .child(
                                row()
                                    .w(px(38.))
                                    .h(px(22.))
                                    .p(px(3.))
                                    .rounded_full()
                                    .bg(rgb(if on { pal.accent } else { pal.muted }))
                                    .when(on, |d| d.justify_end())
                                    .child(div().size(px(16.)).rounded_full().bg(rgb(0xffffff))),
                            )
                            .on_click(cx.listener(|h, _, _, cx| {
                                h.change_view_option(Choice::Completed, cx)
                            })),
                    );
                }
                menu = menu.child(
                    item("sort-branches".into())
                        .child(icons::icon("icons/arrow-down.svg", 16., pal.ink))
                        .child(name(self.t(444).to_owned()))
                        .on_click(cx.listener(|h, _, w, cx| h.act("toggle_all_subtasks", w, cx))),
                );
            }
            Page::Sort => {
                for (key, label) in modes {
                    menu =
                        menu.child(
                            item(format!("sort-opt:{key}").into())
                                .child(name(self.t(label).to_owned()))
                                .when(key == mode, |d| d.child(check()))
                                .on_click(cx.listener(move |h, _, w, cx| {
                                    h.act(&format!("sort:{key}"), w, cx)
                                })),
                        );
                }
            }
            Page::Priority => {
                for level in 1..=4 {
                    let tint = if level == 4 {
                        pal.muted
                    } else {
                        theme::priority_color(&pal, level)
                    };
                    menu = menu.child(
                        item(format!("filter-{level}").into())
                            .child(icons::icon("icons/flag.svg", 16., tint))
                            .child(name(format!("P{level}")))
                            .when(options.priorities.contains(&level), |d| d.child(check()))
                            .on_click(cx.listener(move |h, _, _, cx| {
                                h.change_view_option(Choice::Priority(level), cx)
                            })),
                    );
                }
            }
            Page::Labels => {
                let mut labels: BTreeSet<_> = self
                    .navigation
                    .tags
                    .keys()
                    .cloned()
                    .chain(options.labels.iter().cloned())
                    .collect();
                if options.show_completed || matches!(self.view.as_str(), "completed" | "trash") {
                    for task in rows(&self.state, "tasks") {
                        if task["done"] == true || task["deleted"] == true {
                            labels.extend(task_tags(task));
                        }
                    }
                }
                if labels.is_empty() {
                    menu = menu.child(
                        div()
                            .p_2()
                            .text_color(rgb(pal.muted))
                            .child(self.t(222).to_owned()),
                    );
                }
                for label in labels {
                    menu = menu.child(
                        item(format!("filter-tag:{label}").into())
                            .child(icons::icon("icons/tag-outline.svg", 16., pal.muted))
                            .child(name(label.clone()))
                            .when(options.labels.contains(&label), |d| d.child(check()))
                            .on_click(cx.listener(move |h, _, _, cx| {
                                h.change_view_option(Choice::Label(label.clone()), cx)
                            })),
                    );
                }
            }
        }
        menu
    }
}

#[cfg(test)]
mod tests {
    use super::{ViewOptions, json};
    #[test]
    fn priorities_and_labels_match_alternatives_and_persist_when_reopened() {
        let mut opt = ViewOptions::default();
        assert!(opt.matches(&json!({})));
        opt.priorities.insert(2);
        opt.labels.insert("work".into());
        assert!(opt.matches(&json!({"priority":2})));
        assert!(opt.matches(&json!({"tags":"home, #work"})));
        assert!(!opt.matches(&json!({"priority":1,"tags":["home"]})));
        opt.priorities.insert(4);
        assert!(opt.matches(&json!({})));
        opt.open();
        assert!(opt.active());
    }
}
