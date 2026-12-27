//! 设置弹层：语言、外观、主题色，改动立即生效。

use gpui::{
    AnyElement, BoxShadow, Context, MouseButton, SharedString, Window, div, hsla, point,
    prelude::*, px,
};

use super::color_picker::Picker;
use super::titlebar;
use super::widgets::{hover_fill, pressable, pressable_on};
use super::{TodoApp, color_picker};
use crate::i18n::Lang;
use crate::store::Settings;
use crate::theme::{Accent, Appearance};

const WIDTH: f32 = 292.;

/// 打开着的弹层。
pub struct Panel {
    pub picker: Option<Picker>,
}

impl TodoApp {
    pub(super) fn toggle_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel.is_some() {
            self.close_settings(window, cx);
            return;
        }
        self.save_editor(cx);
        let custom = matches!(self.settings.accent, Accent::Custom(_));
        self.panel = Some(Panel {
            picker: custom.then(|| self.new_picker(window, cx)),
        });
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel.take().is_some() {
            // 拖动中途按 Esc 关闭时，颜色还没保存。
            self.store.set_settings(self.settings);
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn choose_preset(&mut self, accent: Accent, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.panel {
            panel.picker = None;
        }
        let settings = Settings {
            accent,
            ..self.settings
        };
        self.apply(settings, cx);
    }

    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.panel.as_ref()?;
        let theme = &self.theme;
        let texts = self.texts();
        let content = div()
            .id("settings-panel")
            .absolute()
            .top(px(titlebar::HEIGHT))
            .right(px(10.))
            .w(px(WIDTH))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .rounded(px(14.))
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .shadow(vec![BoxShadow {
                color: hsla(0., 0., 0., 0.18),
                offset: point(px(0.), px(8.)),
                blur_radius: px(28.),
                spread_radius: px(0.),
                inset: false,
            }])
            .text_size(px(14.))
            .line_height(px(20.))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.render_choice(
                texts.language,
                Lang::ALL.map(|lang| (lang.name(), lang == self.lang, lang)),
                |settings, lang| settings.lang = Some(lang),
                cx,
            ))
            .child(
                self.render_choice(
                    texts.appearance,
                    [
                        (texts.light, Appearance::Light),
                        (texts.dark, Appearance::Dark),
                    ]
                    .map(|(name, value)| (name, value == theme.appearance, value)),
                    |settings, appearance| settings.appearance = Some(appearance),
                    cx,
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(div().text_color(theme.secondary).child(texts.accent))
                    .child(self.render_swatches(panel, cx)),
            )
            .children(
                panel
                    .picker
                    .as_ref()
                    .map(|picker| self.render_picker(picker, cx)),
            );
        let overlay = div()
            .id("settings-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close_settings(window, cx)),
            )
            .child(content);
        Some(overlay.into_any_element())
    }

    /// 一行二选一。
    fn render_choice<T: Copy + 'static>(
        &self,
        label: &'static str,
        options: [(&'static str, bool, T); 2],
        set: fn(&mut Settings, T),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<T> {
        let theme = &self.theme;
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(div().text_color(theme.secondary).child(label))
            .child(
                div()
                    .flex()
                    .gap(px(2.))
                    .p(px(2.))
                    .rounded(px(9.))
                    .bg(theme.text.opacity(0.06))
                    .children(options.map(|(name, chosen, value)| {
                        let (hover, wave) = if chosen {
                            (theme.accent, theme.on_accent)
                        } else {
                            (hover_fill(theme), theme.text)
                        };
                        let id = SharedString::from(format!("{label}/{name}"));
                        pressable_on(id, 7., hover, wave)
                            .w(px(74.))
                            .py(px(4.))
                            .flex()
                            .justify_center()
                            .text_size(px(13.))
                            .child(name)
                            .when(chosen, |option| {
                                option.bg(theme.accent).text_color(theme.on_accent)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut settings = this.settings;
                                set(&mut settings, value);
                                this.apply(settings, cx);
                            }))
                    })),
            )
    }

    fn render_swatches(&self, panel: &Panel, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let swatch = |id: SharedString, chosen: bool| {
            pressable(id, 13., theme)
                .size(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .border(px(1.5))
                .border_color(if chosen {
                    theme.accent
                } else {
                    gpui::transparent_black()
                })
        };
        let presets = Accent::PRESETS.map(|accent| {
            let color = accent.color(theme.appearance);
            swatch(format!("{accent:?}").into(), accent == self.settings.accent)
                .child(div().size(px(18.)).rounded_full().bg(color))
                .on_click(cx.listener(move |this, _, _, cx| this.choose_preset(accent, cx)))
        });
        let custom = swatch("custom".into(), panel.picker.is_some())
            .aria_label(self.texts().custom_color)
            .child(color_picker::wheel(18.))
            .on_click(cx.listener(|this, _, window, cx| this.open_picker(window, cx)));
        div()
            .flex()
            .justify_between()
            .children(presets)
            .child(custom)
    }
}
