//! 周条和列表标题。

use gpui::{Context, FontWeight, div, prelude::*, px};

use super::widgets::{hover_fill, icon, pressable, pressable_on, progress_ring, tool};
use super::{TodoApp, icons};
use crate::week;

impl TodoApp {
    pub(super) fn render_week(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let texts = self.texts();
        let arrow = |id, data, label, weeks| {
            tool(id, label, theme)
                .child(icon(data, 16., theme.secondary))
                .w(px(22.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select(week::shift(this.selected, weeks), cx);
                }))
        };
        let days = week::days(self.selected).map(|date| {
            let selected = date == self.selected;
            let today = date == self.today;
            let label = if selected {
                theme.accent
            } else {
                theme.secondary
            };
            let number = if selected || today {
                theme.accent
            } else {
                theme.text
            };
            let weight = if selected || today {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            };
            let fill = theme.accent.opacity(0.1);
            let hover = if selected { fill } else { hover_fill(theme) };
            let id = ("day", date.weekday().to_monday_zero_offset() as usize);
            pressable_on(id, 10., hover, theme.text)
                .flex_1()
                .min_w_0()
                .py(px(7.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(5.))
                .text_size(px(12.))
                .line_height(px(16.))
                .when(selected, |day| day.bg(fill))
                .child(
                    div()
                        .text_color(label)
                        .font_weight(weight)
                        .child(self.lang.weekday(date)),
                )
                .child(progress_ring(self.ring(date), theme))
                .child(
                    div()
                        .text_color(number)
                        .font_weight(weight)
                        .child(date.day().to_string()),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.select(date, cx)))
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(2.))
            .px(px(8.))
            .pt(px(4.))
            .child(arrow(
                "previous-week",
                icons::PREVIOUS,
                texts.previous_week,
                -1,
            ))
            .children(days)
            .child(arrow("next-week", icons::NEXT, texts.next_week, 1))
    }

    pub(super) fn render_heading(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let texts = self.texts();
        let title = if self.selected == self.today {
            texts.today.to_owned()
        } else {
            self.lang.long_date(self.selected, self.today)
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px(px(12.))
            .pt(px(18.))
            .pb(px(6.))
            .child(
                pressable("heading", 8., theme)
                    .px(px(8.))
                    .py(px(3.))
                    .text_size(px(19.))
                    .line_height(px(26.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title)
                    .on_click(cx.listener(|this, _, _, cx| this.select(this.today, cx))),
            )
            // 过去的日子只能看。
            .children((!self.is_past()).then(|| {
                pressable("add", 8., theme)
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .px(px(8.))
                    .py(px(4.))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .text_color(theme.accent)
                    .child(texts.add)
                    .child(icon(icons::PLUS, 15., theme.accent))
                    .on_click(cx.listener(|this, _, window, cx| this.start_adding(window, cx)))
            }))
    }
}
