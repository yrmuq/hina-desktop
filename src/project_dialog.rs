use super::*;

impl Hina {
    pub(super) fn project_form(&self, pal: Palette, cx: &Context<Self>) -> Div {
        let icon = txt(&self.draft, "icon");
        let color = theme::parse_hex_color(txt(&self.draft, "color")).unwrap_or(pal.accent);
        let mut picker = div()
            .id("choose-project-icon")
            .size(px(64.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(rgb(pal.card_bg))
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(pal.card_hover)))
            .on_click(cx.listener(|h, _, w, cx| h.act("emoji_picker", w, cx)));
        picker = if icon.is_empty() {
            picker.child(
                div()
                    .size(px(32.))
                    .rounded_full()
                    .border_4()
                    .border_color(rgb(color)),
            )
        } else {
            picker.child(emoji_span(icon.to_owned(), 32.))
        };
        let mut body = column()
            .gap(px(12.))
            .flex_shrink_0()
            .child(row().justify_center().child(picker));
        if self.project_emoji_open {
            let mut categories = row().flex_wrap().gap_1();
            for (idx, (_, icon, _)) in emoji::GROUPS.iter().enumerate() {
                categories = categories.child(self.emoji_btn(
                    &format!("emoji_group:{idx}"),
                    icon,
                    18.,
                    self.emoji_query.is_empty() && self.emoji_group == idx,
                    pal,
                    cx,
                ));
            }
            let mut grid = row().flex_wrap().gap_1();
            for em in emoji::list_emojis(self.emoji_group, &self.emoji_query, 64) {
                grid = grid.child(self.emoji_btn(
                    &format!("pick_emoji:{em}"),
                    em,
                    20.,
                    icon == em,
                    pal,
                    cx,
                ));
            }
            body = body
                .child(
                    row()
                        .child(div().min_w_0().flex_1().child(Input::new(&self.inputs[1])))
                        .child(self.icon_btn(
                            "emoji_search",
                            "icons/search.svg",
                            16.,
                            pal.ink,
                            pal,
                            cx,
                        )),
                )
                .child(categories)
                .child(grid);
        }
        let card = || {
            column()
                .rounded(px(12.))
                .bg(rgb(pal.card_bg))
                .gap_0()
                .flex_shrink_0()
                .overflow_hidden()
        };
        let line = || div().mx_3().h(px(1.)).bg(rgb(pal.border));
        let enabled = !icon.is_empty();
        let fields = card()
            .child(
                div()
                    .p_2()
                    .child(Input::new(&self.inputs[0]).appearance(false)),
            )
            .child(line())
            .child(
                row()
                    .id("emoji-switch")
                    .px_3()
                    .h(px(46.))
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(pal.card_hover)))
                    .child(div().flex_1().child(self.t(421).to_owned()))
                    .child(
                        row()
                            .w(px(42.))
                            .h(px(24.))
                            .p(px(3.))
                            .rounded_full()
                            .bg(rgb(if enabled { pal.accent } else { pal.border }))
                            .when(enabled, |d| d.justify_end())
                            .child(div().size(px(18.)).rounded_full().bg(rgb(0xffffff))),
                    )
                    .on_click(cx.listener(|h, _, w, cx| h.act("emoji_switch", w, cx))),
            )
            .child(line())
            .child(
                div()
                    .p_2()
                    .min_h(px(100.))
                    .child(Input::new(&self.inputs[2]).appearance(false)),
            );
        let mut swatches = row().flex_wrap().px_3().py_2().justify_between();
        for hex in theme::COLOR_SWATCHES {
            let active = txt(&self.draft, "color") == *hex;
            let k = format!("proj_color:{hex}");
            swatches = swatches.child(
                div()
                    .id(SharedString::from(k.clone()))
                    .size(px(26.))
                    .flex()
                    .justify_center()
                    .items_center()
                    .rounded_full()
                    .cursor_pointer()
                    .bg(rgb(theme::parse_hex_color(hex).unwrap_or(pal.card_hover)))
                    .when(active, |d| {
                        d.child(icons::icon(
                            "icons/check.svg",
                            15.,
                            if hex.is_empty() { pal.ink } else { 0xffffff },
                        ))
                    })
                    .on_click(cx.listener(move |h, _, w, cx| h.act(&k, w, cx))),
            );
        }
        body.child(fields).child(card().child(swatches))
    }
}
