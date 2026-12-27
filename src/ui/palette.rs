//! 主题色：标题栏里一个墨滴，点开是一排，选中即收起。

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, BoxShadow, Context, Hsla, MouseButton, Svg,
    Transformation, div, ease_out_quint, hsla, point, prelude::*, px, radians, svg,
};

use super::widgets::{hover_fill, pressable, pressable_on};
use super::{TodoApp, titlebar};
use crate::store::Settings;
use crate::theme::Accent;

const OPEN: Duration = Duration::from_millis(160);
const CELL: f32 = 28.;

const DROP: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M11.6 2.2C16.2 1.6 20.6 4.3 21.5 8.8 22.4 13.3 21 18 17.2 20.4 13.6 22.6 8.4 22.3 5.2 19.4 2.2 16.7 1.4 12 3 8.2 4.6 4.6 7.8 2.7 11.6 2.2Z"/></svg>"##;

/// 不太圆的墨滴；`index` 让每一滴的朝向不同。
fn drop(side: f32, color: Hsla, index: usize) -> Svg {
    svg()
        .data(DROP.as_bytes())
        .size(px(side))
        .flex_none()
        .text_color(color)
        .with_transformation(Transformation::rotate(radians(index as f32 * 0.9)))
}

impl TodoApp {
    pub(super) fn render_palette_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let index = Accent::ALL
            .iter()
            .position(|accent| *accent == self.settings.accent)
            .unwrap_or(0);
        pressable("accent", 7., theme)
            .size(px(CELL))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .aria_label(self.texts().accent)
            .when(self.palette, |button| button.bg(hover_fill(theme)))
            .child(drop(15., theme.accent, index))
            .on_click(cx.listener(|this, _, _, cx| {
                this.palette = !this.palette;
                cx.notify();
            }))
    }

    pub(super) fn close_palette(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.palette) {
            cx.notify();
        }
    }

    pub(super) fn choose_accent(&mut self, accent: Accent, cx: &mut Context<Self>) {
        self.palette = false;
        let settings = Settings {
            accent,
            ..self.settings
        };
        self.apply(settings, cx);
    }

    pub(super) fn render_palette(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.palette {
            return None;
        }
        let theme = &self.theme;
        let drops = Accent::ALL.into_iter().enumerate().map(|(i, accent)| {
            let color = accent.color(theme.appearance);
            let chosen = accent == self.settings.accent;
            let hover = if chosen {
                theme.text.opacity(0.08)
            } else {
                color.opacity(0.12)
            };
            pressable_on(("drop", i), 7., hover, color)
                .size(px(CELL))
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(if chosen {
                    theme.border
                } else {
                    gpui::transparent_black()
                })
                .when(chosen, |cell| cell.bg(theme.text.opacity(0.08)))
                .child(drop(15., color, i))
                .on_click(cx.listener(move |this, _, _, cx| this.choose_accent(accent, cx)))
        });
        let row = div()
            .id("palette")
            .absolute()
            .right(px(10.))
            .p(px(7.))
            .flex()
            .gap(px(4.))
            .rounded(px(12.))
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .shadow(vec![BoxShadow {
                color: hsla(0., 0., 0., 0.16),
                offset: point(px(0.), px(8.)),
                blur_radius: px(24.),
                spread_radius: px(0.),
                inset: false,
            }])
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(drops)
            .with_animation(
                "open",
                Animation::new(OPEN).with_easing(ease_out_quint()),
                |row, t| row.opacity(t).top(px(titlebar::HEIGHT - 6. + 6. * t)),
            );
        let overlay = div()
            .id("palette-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close_palette(cx)),
            )
            .child(row);
        Some(overlay.into_any_element())
    }
}
