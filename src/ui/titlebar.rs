//! 标题栏：拖动窗口，右侧是语言、外观、主题色和置顶。

use gpui::{Context, FontWeight, MouseButton, Window, WindowControlArea, div, prelude::*, px};

use super::widgets::{icon_button, pressable};
use super::{TodoApp, icons, pin};
use crate::i18n::Lang;
use crate::store::Settings;
use crate::theme::Appearance;

pub const HEIGHT: f32 = 42.;

impl TodoApp {
    pub(super) fn render_titlebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let on = |active| {
            if active {
                theme.accent
            } else {
                theme.secondary
            }
        };
        let texts = self.texts();
        let bar = div()
            .id("titlebar")
            .h(px(HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .child(
                div()
                    .id("drag")
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.dragging_window = true),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.dragging_window = false),
                    )
                    .on_mouse_move(cx.listener(|this, _, window, _| {
                        if std::mem::take(&mut this.dragging_window) {
                            window.start_window_move();
                        }
                    }))
                    .on_click(|event, window, _| {
                        if event.click_count() == 2 {
                            window.titlebar_double_click();
                        }
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .pr(px(10.))
                    .child(self.render_language(cx))
                    .child(self.render_appearance(cx))
                    .child(self.render_palette_button(cx))
                    .child(
                        icon_button(
                            "pin",
                            icons::PIN,
                            texts.pin,
                            on(self.settings.pinned),
                            theme,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.toggle_pin(window, cx))),
                    ),
            );
        #[cfg(not(target_os = "macos"))]
        let bar = bar.children(self.window_controls());
        bar
    }

    /// 两种语言并排写出，正在用的那个更醒目，点一下换到另一个。
    fn render_language(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let name = |lang: Lang| {
            let (color, weight) = if lang == self.lang {
                (theme.text, FontWeight::SEMIBOLD)
            } else {
                (theme.secondary, FontWeight::NORMAL)
            };
            div()
                .text_color(color)
                .font_weight(weight)
                .child(lang.name())
        };
        pressable("language", 7., theme)
            .h(px(28.))
            .px(px(7.))
            .flex()
            .items_center()
            .gap(px(2.))
            .text_size(px(12.))
            .line_height(px(16.))
            .aria_label(self.texts().language)
            .child(name(Lang::Zh))
            .child(div().text_color(theme.secondary).child("/"))
            .child(name(Lang::En))
            .on_click(cx.listener(|this, _, _, cx| {
                let lang = match this.lang {
                    Lang::Zh => Lang::En,
                    Lang::En => Lang::Zh,
                };
                let settings = Settings {
                    lang: Some(lang),
                    ..this.settings
                };
                this.apply(settings, cx);
            }))
    }

    fn render_appearance(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        pressable("appearance", 7., &self.theme)
            .size(px(28.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .aria_label(self.texts().appearance)
            .child(self.sun_moon.render(self.theme.secondary))
            .on_click(cx.listener(|this, _, _, cx| {
                let appearance = match this.target.appearance {
                    Appearance::Light => Appearance::Dark,
                    Appearance::Dark => Appearance::Light,
                };
                let settings = Settings {
                    appearance: Some(appearance),
                    ..this.settings
                };
                this.apply(settings, cx);
            }))
    }

    fn toggle_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pinned = !self.settings.pinned;
        if pin::set(window, pinned) {
            let settings = Settings {
                pinned,
                ..self.settings
            };
            self.apply(settings, cx);
        }
    }

    /// Windows 的最小化、最大化、关闭。点击由系统按区域处理。
    #[cfg(not(target_os = "macos"))]
    fn window_controls(&self) -> Vec<gpui::AnyElement> {
        let theme = &self.theme;
        [
            ("minimize", icons::MINIMIZE, WindowControlArea::Min),
            ("maximize", icons::MAXIMIZE, WindowControlArea::Max),
            ("close", icons::CLOSE, WindowControlArea::Close),
        ]
        .into_iter()
        .map(|(id, data, area)| {
            let hover = if area == WindowControlArea::Close {
                theme.danger.opacity(0.85)
            } else {
                super::widgets::hover_fill(theme)
            };
            div()
                .id(id)
                .w(px(44.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .window_control_area(area)
                .hover(move |style| style.bg(hover))
                .child(super::widgets::icon(data, 14., theme.text))
                .into_any_element()
        })
        .collect()
    }
}
