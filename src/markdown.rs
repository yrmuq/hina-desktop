use crate::theme::Palette;
use gpui::*;

/// Renders a clean Markdown subset (headings, bullets, checklists, blockquotes, code lines, inline **bold**/`code`).
pub fn render_markdown(text: &str, pal: Palette) -> impl IntoElement {
    let mut root = div()
        .flex()
        .flex_col()
        .gap_1()
        .text_sm()
        .text_color(rgb(pal.ink));
    let mut in_code = false;
    for line in text.lines() {
        let trimmed = line.trim_end();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            root = root.child(
                div()
                    .px_2()
                    .py_0p5()
                    .rounded_sm()
                    .bg(rgb(pal.card_bg))
                    .text_xs()
                    .child(trimmed.to_owned()),
            );
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("### ") {
            root = root.child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_sm()
                    .child(h.to_owned()),
            );
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            root = root.child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_base()
                    .child(h.to_owned()),
            );
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            root = root.child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_lg()
                    .child(h.to_owned()),
            );
        } else if let Some(item) = trimmed
            .strip_prefix("- [x] ")
            .or_else(|| trimmed.strip_prefix("- [X] "))
        {
            root = root.child(
                div()
                    .flex()
                    .gap_2()
                    .text_color(rgb(pal.muted))
                    .line_through()
                    .child("☑")
                    .child(item.to_owned()),
            );
        } else if let Some(item) = trimmed.strip_prefix("- [ ] ") {
            root = root.child(div().flex().gap_2().child("☐").child(item.to_owned()));
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            root = root.child(
                div()
                    .flex()
                    .gap_2()
                    .child("•")
                    .child(render_inline(item, pal)),
            );
        } else if let Some(quote) = trimmed.strip_prefix("> ") {
            root = root.child(
                div()
                    .pl_3()
                    .border_l_2()
                    .border_color(rgb(pal.accent))
                    .text_color(rgb(pal.muted))
                    .child(quote.to_owned()),
            );
        } else if trimmed.is_empty() {
            root = root.child(div().h(px(6.)));
        } else {
            root = root.child(render_inline(trimmed, pal));
        }
    }
    root
}

fn render_inline(line: &str, pal: Palette) -> impl IntoElement {
    let mut row = div().flex().flex_wrap().gap_x_1();
    let mut rest = line;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("**") {
            if let Some((bold, tail)) = after.split_once("**") {
                row = row.child(div().font_weight(FontWeight::BOLD).child(bold.to_owned()));
                rest = tail;
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('`') {
            if let Some((code, tail)) = after.split_once('`') {
                row = row.child(
                    div()
                        .px_1()
                        .rounded_sm()
                        .bg(rgb(pal.card_bg))
                        .text_xs()
                        .child(code.to_owned()),
                );
                rest = tail;
                continue;
            }
        }
        let next_special = rest
            .find("**")
            .into_iter()
            .chain(rest.find('`'))
            .filter(|&i| i > 0)
            .min()
            .unwrap_or(rest.len());
        let (plain, tail) = rest.split_at(next_special);
        row = row.child(plain.to_owned());
        rest = tail;
    }
    row
}
