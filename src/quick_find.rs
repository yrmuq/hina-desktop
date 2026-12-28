use super::*;
use gpui_component::{
    input::{Enter, Escape, MoveDown, MoveUp},
    scroll::ScrollableElement,
};
use std::collections::HashMap;
use std::sync::{Arc, Weak};

#[derive(Default)]
pub(super) struct QuickFind {
    source: Weak<V>,
    entries: Vec<Entry>,
    projects: HashMap<String, String>,
    query: String,
    matches: Vec<Hit>,
    selected: Option<usize>,
    count: usize,
    has_task_matches: bool,
    scroll: UniformListScrollHandle,
}

enum Target {
    View(&'static str),
    Project(usize),
    Task(usize),
    Tag,
}

struct Entry {
    target: Target,
    title: String,
    folded: String,
    note: String,
}

impl Entry {
    fn new(target: Target, title: &str, description: &str) -> Self {
        Self {
            target,
            title: title.to_owned(),
            folded: title.to_lowercase(),
            note: description.to_lowercase(),
        }
    }

    fn heading(&self) -> u32 {
        match self.target {
            Target::View(_) => 403,
            Target::Project(_) => 213,
            Target::Task(_) => 226,
            Target::Tag => 214,
        }
    }
}

#[derive(Clone, Copy)]
enum Hit {
    Heading(u32),
    Entry(usize, Option<usize>),
}

// The lowercased string may have a different UTF-8 length. Map the
// match back to the original by characters to keep its casing intact.
fn note_snippet(text: &str, offset: usize) -> String {
    let mut folded = 0;
    let mut pos = 0usize;
    for ch in text.chars() {
        folded += ch.to_lowercase().map(char::len_utf8).sum::<usize>();
        if folded > offset {
            break;
        }
        pos += 1;
    }
    let start = pos.saturating_sub(20);
    let mut chars = text.chars().skip(start);
    let mut snippet = String::new();
    if start > 0 {
        snippet.push('…');
    }
    for ch in chars.by_ref().take(65) {
        snippet.push(if ch.is_whitespace() { ' ' } else { ch });
    }
    if chars.next().is_some() {
        snippet.push('…');
    }
    snippet
}

impl QuickFind {
    fn filter(&mut self) {
        self.matches.clear();
        self.count = 0;
        self.has_task_matches = false;
        self.selected = None;
        let needle = self.query.trim().to_lowercase();
        if needle.is_empty() {
            return;
        }
        let mut section = None;
        for (index, entry) in self.entries.iter().enumerate() {
            let offset = if entry.folded.contains(&needle) {
                None
            } else if let Some(pos) = entry.note.find(&needle) {
                Some(pos)
            } else {
                continue;
            };
            let heading = entry.heading();
            if section != Some(heading) {
                self.matches.push(Hit::Heading(heading));
                section = Some(heading);
            }
            self.matches.push(Hit::Entry(index, offset));
            self.count += 1;
            self.has_task_matches |= matches!(entry.target, Target::Task(_) | Target::Tag);
        }
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    fn step(&mut self, down: bool) {
        let start = self.selected.map_or(0, |i| i + 1);
        let cursor = if down {
            (start..self.matches.len())
                .find(|&i| matches!(self.matches[i], Hit::Entry(..)))
                .or(self.selected)
        } else {
            (0..self.selected.unwrap_or(0))
                .rev()
                .find(|&i| matches!(self.matches[i], Hit::Entry(..)))
        };
        self.selected = cursor;
        self.scroll
            .scroll_to_item(cursor.unwrap_or(0), ScrollStrategy::Nearest);
    }
}

impl Hina {
    // Reuse folded strings across keystrokes, but never retain the previous
    // profile snapshot or use its row positions after a sync.
    fn index_find(&mut self) {
        self.find.source = Arc::downgrade(&self.state);
        let mut entries = Vec::new();
        for &(key, _, title) in NAV {
            entries.push(Entry::new(Target::View(key), self.t(title), ""));
        }
        entries.push(Entry::new(Target::View("tags"), self.t(214), ""));
        let projects = rows(&self.state, "projects");
        let inbox = bound(&self.state, "inbox");
        let date = bound(&self.state, "date");
        self.find.projects = projects
            .iter()
            .map(|p| {
                let id = txt(p, "id");
                let name = if id == inbox {
                    self.t(2)
                } else if id == date {
                    self.t(9)
                } else {
                    txt(p, "name")
                };
                (id.to_owned(), name.to_owned())
            })
            .collect();
        for item in self
            .navigation
            .personal
            .iter()
            .chain(&self.navigation.shared)
        {
            if let Some(project) = projects.get(item.index) {
                entries.push(Entry::new(
                    Target::Project(item.index),
                    txt(project, "name"),
                    "",
                ));
            }
        }
        let deleted = deleted_ancestor_ids(&self.state);
        for (index, task) in rows(&self.state, "tasks").iter().enumerate() {
            if task["deleted"] == true
                || deleted.contains(txt(task, "id"))
                || self.navigation.inactive.contains(txt(task, "project"))
            {
                continue;
            }
            entries.push(Entry::new(
                Target::Task(index),
                txt(task, "title"),
                txt(task, "description"),
            ));
        }
        for tag in self.navigation.tags.keys() {
            entries.push(Entry::new(Target::Tag, tag, ""));
        }
        self.find.entries = entries;
        self.find.filter();
    }

    pub(super) fn find_changed(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.search_open && self.find.query != query {
            self.find.query = query.to_owned();
            self.find.filter();
            cx.notify();
        }
    }

    fn open_hit(&mut self, ix: usize, win: &mut Window, cx: &mut Context<Self>) {
        if !self.search_open || !self.find.source.ptr_eq(&Arc::downgrade(&self.state)) {
            return;
        }
        let Some(&Hit::Entry(index, _)) = self.find.matches.get(ix) else {
            return;
        };
        let entry = &self.find.entries[index];
        let (view, task) = match entry.target {
            Target::View(key) => (key.to_owned(), None),
            Target::Tag => (format!("tag:{}", entry.title), None),
            Target::Project(i) => (
                txt(&rows(&self.state, "projects")[i], "id").to_owned(),
                None,
            ),
            Target::Task(i) => {
                let t = &rows(&self.state, "tasks")[i];
                let key = if t["done"] == true {
                    "completed"
                } else {
                    "all"
                };
                (key.to_owned(), Some(txt(t, "id").to_owned()))
            }
        };
        self.act("close_search", win, cx);
        self.act(&format!("nav:{view}"), win, cx);
        if let Some(id) = task {
            self.act(&format!("edit:{id}"), win, cx);
            // The planner reveals inline rows after rebuilding the view.
            // A hidden child has no row, so inline_active falls back to the pane.
        }
    }

    fn find_row(&self, ix: usize, pal: Palette, cx: &Context<Self>) -> AnyElement {
        let Some(&hit) = self.find.matches.get(ix) else {
            return div().into_any_element();
        };
        let (index, offset) = match hit {
            Hit::Heading(id) => {
                return row()
                    .h(px(38.))
                    .pl(px(14.))
                    .text_size(px(14.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(pal.muted))
                    .child(self.t(id).to_owned())
                    .into_any_element();
            }
            Hit::Entry(index, offset) => (index, offset),
        };
        let entry = &self.find.entries[index];
        let mut sub = None;
        let mark = match entry.target {
            Target::View(key) => sidebar::filter_icon(key, self.dark),
            Target::Tag => div().child(icons::icon("icons/tag-outline.svg", 16., pal.muted)),
            Target::Project(i) => {
                let project = &rows(&self.state, "projects")[i];
                let icon = txt(project, "icon");
                if icon.is_empty() {
                    let color = theme::parse_hex_color(txt(project, "color")).unwrap_or(pal.muted);
                    div()
                        .size(px(17.))
                        .rounded_full()
                        .border_2()
                        .border_color(rgb(color))
                } else {
                    div().child(emoji_span(icon.to_owned(), 16.))
                }
            }
            Target::Task(i) => {
                let task = &rows(&self.state, "tasks")[i];
                let color = theme::priority_color(&pal, task["priority"].as_i64().unwrap_or(4));
                sub = offset
                    .map(|pos| note_snippet(txt(task, "description"), pos))
                    .or_else(|| self.find.projects.get(txt(task, "project")).cloned());
                div()
                    .size(px(17.))
                    .rounded(px(5.))
                    .border_2()
                    .border_color(rgb(color))
                    .when(task["done"] == true, |d| {
                        d.bg(rgb(pal.accent))
                            .child(icons::icon("icons/check.svg", 13., 0xffffff))
                    })
            }
        };
        row()
            .id(("find-result", ix))
            .w_full()
            .h(px(38.))
            .px(px(6.))
            .rounded(px(6.))
            .cursor_pointer()
            .gap(px(6.))
            .when(self.find.selected == Some(ix), |d| d.bg(rgb(pal.active_bg)))
            .hover(move |d| d.bg(rgb(pal.card_hover)))
            .child(
                row()
                    .w(px(22.))
                    .flex_shrink_0()
                    .justify_center()
                    .child(mark),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap_0()
                    .child(
                        div()
                            .truncate()
                            .line_height(px(20.))
                            .child(entry.title.clone()),
                    )
                    .when_some(sub, |d, text| {
                        d.child(
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(rgb(pal.muted))
                                .child(text),
                        )
                    }),
            )
            .on_click(cx.listener(move |h, _, w, cx| h.open_hit(ix, w, cx)))
            .into_any_element()
    }

    pub(super) fn render_find(&mut self, pal: Palette, cx: &Context<Self>) -> Stateful<Div> {
        if !self.find.query.trim().is_empty()
            && !self.find.source.ptr_eq(&Arc::downgrade(&self.state))
        {
            self.index_find();
        }
        let panel = column()
            .id("quick-find")
            .w(px(425.))
            .h(px(350.))
            .max_w_full()
            .max_h_full()
            .rounded(px(18.))
            .overflow_hidden()
            .occlude()
            .bg(rgb(pal.detail_bg))
            .shadow_lg()
            .gap_0()
            .text_size(px(16.))
            .capture_action(cx.listener(|h, _: &MoveDown, _, cx| {
                cx.stop_propagation();
                h.find.step(true);
                cx.notify();
            }))
            .capture_action(cx.listener(|h, _: &MoveUp, _, cx| {
                cx.stop_propagation();
                h.find.step(false);
                cx.notify();
            }))
            .capture_action(cx.listener(|h, _: &Escape, w, cx| {
                cx.stop_propagation();
                h.act("close_search", w, cx);
            }))
            .capture_action(cx.listener(|h, _: &Enter, w, cx| {
                cx.stop_propagation();
                if h.find.selected.is_none() {
                    h.find.step(true);
                }
                if let Some(ix) = h.find.selected {
                    h.open_hit(ix, w, cx);
                }
            }))
            .child(
                row()
                    .h(px(56.))
                    .flex_shrink_0()
                    .px(px(12.))
                    .gap(px(6.))
                    .when_some(self.search_input.as_ref(), |d, input| {
                        d.child(div().flex_1().min_w_0().child(
                            Input::new(input).cleanable(true).prefix(icons::icon(
                                "icons/search.svg",
                                16.,
                                pal.muted,
                            )),
                        ))
                    })
                    .child(
                        div()
                            .id("cancel-find")
                            .px(px(9.))
                            .py(px(6.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(move |d| d.bg(rgb(pal.card_hover)))
                            .child(self.t(198).to_owned())
                            .on_click(cx.listener(|h, _, w, cx| h.act("close_search", w, cx))),
                    ),
            );
        if self.find.matches.is_empty() {
            let message = if self.find.query.trim().is_empty() {
                431
            } else {
                433
            };
            return panel.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(30.))
                    .child(
                        div()
                            .min_w_0()
                            .w_full()
                            .whitespace_normal()
                            .text_center()
                            .child(self.t(message).to_owned()),
                    ),
            );
        }
        let list = uniform_list(
            "find-results",
            self.find.matches.len(),
            cx.processor(move |h, range: std::ops::Range<usize>, _, cx| {
                range.map(|ix| h.find_row(ix, pal, cx)).collect()
            }),
        )
        .track_scroll(&self.find.scroll)
        .size_full();
        panel
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .px(px(6.))
                    .child(list)
                    .vertical_scrollbar(&self.find.scroll),
            )
            .child(
                row()
                    .id("show-all-matches")
                    .h(px(34.))
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(rgb(pal.border))
                    .justify_center()
                    .text_size(px(14.))
                    .text_color(rgb(pal.muted))
                    .child(format!("{} · {}", self.t(344), self.find.count))
                    .when(self.find.has_task_matches, |d| {
                        d.cursor_pointer()
                            .hover(move |d| d.bg(rgb(pal.card_hover)))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(rgb(pal.accent))
                                    .child(self.t(432).to_owned()),
                            )
                            .on_click(cx.listener(|h, _, w, cx| {
                                h.act(&format!("search_results:{}", h.find.query.trim()), w, cx)
                            }))
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, Hit, QuickFind, Target, note_snippet};
    #[test]
    fn search_skips_headings_and_keeps_unicode_snippets() {
        let note = "Заголовок и текст, в котором есть 🍀 удача";
        let mut find = QuickFind {
            entries: vec![
                Entry::new(Target::Project(0), "Удача", ""),
                Entry::new(Target::Task(0), "Задача", note),
            ],
            query: " УДАЧА ".into(),
            ..Default::default()
        };
        find.filter();
        assert_eq!(find.count, 2);
        assert!(find.has_task_matches);
        find.step(true);
        assert_eq!(find.selected, Some(1));
        find.step(true);
        assert_eq!(find.selected, Some(3));
        let Hit::Entry(_, Some(offset)) = find.matches[3] else {
            panic!()
        };
        assert!(note_snippet(note, offset).ends_with("🍀 удача"));
        find.step(false);
        assert_eq!(find.selected, Some(1));
        find.query.clear();
        find.filter();
        assert_eq!(find.count, 0);
        assert!(!find.has_task_matches);
        assert_eq!(find.selected, None);
    }
}
