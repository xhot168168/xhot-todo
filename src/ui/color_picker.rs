//! 调色盘：横向色相、纵向饱和度的取色区，明度滑条，HEX 输入。

use std::f32::consts::{PI, TAU};

use gpui::{
    AnyElement, Background, Bounds, Context, DispatchPhase, Entity, Hsla, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, Subscription, Window,
    canvas, div, fill, hsla, linear_color_stop, linear_gradient, point, prelude::*, px, rgb, size,
    white,
};

use super::TodoApp;
use super::text_input::{InputEvent, TextInput};
use crate::store::Settings;
use crate::theme::{Accent, parse_hex, to_hex};

const PAD_HEIGHT: f32 = 128.;
const SLIDER_HEIGHT: f32 = 14.;

#[derive(Clone, Copy, PartialEq)]
enum Pad {
    HueSaturation,
    Lightness,
}

/// 各分量单独存，拖到黑、白、灰时才不会丢掉色相。
pub struct Picker {
    hue: f32,
    saturation: f32,
    lightness: f32,
    hex: Entity<TextInput>,
    dragging: Option<Pad>,
    _events: Subscription,
}

impl Picker {
    fn color(&self) -> Hsla {
        hsla(self.hue, self.saturation, self.lightness, 1.)
    }

    #[cfg(test)]
    pub fn hex(&self) -> &Entity<TextInput> {
        &self.hex
    }

    fn set_color(&mut self, color: Hsla) {
        if color.s > 0. {
            self.hue = color.h;
        }
        self.saturation = color.s;
        self.lightness = color.l;
    }
}

impl TodoApp {
    /// 从当前主题色开始选。
    pub(super) fn new_picker(&self, window: &mut Window, cx: &mut Context<Self>) -> Picker {
        let color = match self.settings.accent {
            Accent::Custom(hex) => rgb(hex).into(),
            preset => preset.color(self.theme.appearance),
        };
        let text = format!("#{:06X}", to_hex(color));
        let hex = cx.new(|cx| TextInput::new(&text, 7, cx));
        let events = cx.subscribe_in(&hex, window, |this, hex, event, window, cx| match event {
            InputEvent::Change => {
                if let Some(value) = parse_hex(hex.read(cx).text()) {
                    this.pick(rgb(value).into(), cx);
                    this.store.set_settings(this.settings);
                }
            }
            InputEvent::Submit => window.focus(&this.focus, cx),
            InputEvent::Cancel => this.close_settings(window, cx),
        });
        let mut picker = Picker {
            hue: 0.,
            saturation: 0.,
            lightness: 0.,
            hex,
            dragging: None,
            _events: events,
        };
        picker.set_color(color);
        picker
    }

    pub(super) fn open_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self
            .panel
            .as_ref()
            .is_some_and(|panel| panel.picker.is_some());
        if open {
            return;
        }
        let picker = self.new_picker(window, cx);
        let color = picker.color();
        if let Some(panel) = &mut self.panel {
            panel.picker = Some(picker);
        }
        self.pick(color, cx);
        self.store.set_settings(self.settings);
    }

    /// 换成这个颜色，只改界面，不写磁盘。
    fn pick(&mut self, color: Hsla, cx: &mut Context<Self>) {
        if let Some(picker) = self.panel.as_mut().and_then(|panel| panel.picker.as_mut()) {
            picker.set_color(color);
        }
        self.settings = Settings {
            accent: Accent::Custom(to_hex(color)),
            ..self.settings
        };
        self.refresh_theme(cx);
    }

    fn drag(
        &mut self,
        pad: Pad,
        at: Point<Pixels>,
        bounds: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(picker) = self.panel.as_mut().and_then(|panel| panel.picker.as_mut()) else {
            return;
        };
        picker.dragging = Some(pad);
        let x = ((at.x - bounds.left()) / bounds.size.width).clamp(0., 1.);
        let y = ((at.y - bounds.top()) / bounds.size.height).clamp(0., 1.);
        match pad {
            Pad::HueSaturation => {
                // 最右端是 360°，和 0° 同色，停在它前面，光标才不会跳回最左。
                picker.hue = x.min(0.9999);
                picker.saturation = 1. - y;
                // 取色区按 50% 明度显示。原来的颜色近黑或近白时换到同样的明度，
                // 否则选什么都看不出区别。
                if !(0.2..=0.85).contains(&picker.lightness) {
                    picker.lightness = 0.5;
                }
            }
            Pad::Lightness => picker.lightness = x,
        }
        let (color, hex) = (picker.color(), picker.hex.clone());
        let (hue, saturation) = (picker.hue, picker.saturation);
        self.pick(color, cx);
        if let Some(picker) = self.panel.as_mut().and_then(|panel| panel.picker.as_mut()) {
            (picker.hue, picker.saturation) = (hue, saturation);
        }
        hex.update(cx, |hex, cx| {
            hex.set_text(&format!("#{:06X}", to_hex(color)), cx);
        });
    }

    fn finish_drag(&mut self) {
        let dragging = self
            .panel
            .as_mut()
            .and_then(|panel| panel.picker.as_mut())
            .and_then(|picker| picker.dragging.take());
        if dragging.is_some() {
            self.store.set_settings(self.settings);
        }
    }

    pub(super) fn render_picker(&self, picker: &Picker, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        picker.hex.update(cx, |hex, _| {
            hex.set_colors(theme.accent, theme.secondary);
        });
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(self.render_pad(Pad::HueSaturation, picker, cx))
            .child(self.render_pad(Pad::Lightness, picker, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .size(px(28.))
                            .flex_none()
                            .rounded(px(8.))
                            .bg(theme.accent),
                    )
                    .child(
                        div()
                            .flex_1()
                            .px(px(10.))
                            .py(px(4.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(theme.border)
                            .child(picker.hex.clone()),
                    ),
            )
            .into_any_element()
    }

    fn render_pad(
        &self,
        pad: Pad,
        picker: &Picker,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let color = picker.color();
        let dragging = picker.dragging == Some(pad);
        let this = cx.entity();
        let height = match pad {
            Pad::HueSaturation => PAD_HEIGHT,
            Pad::Lightness => SLIDER_HEIGHT,
        };
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                match pad {
                    Pad::HueSaturation => paint_hue_saturation(bounds, color, window),
                    Pad::Lightness => paint_lightness(bounds, color, window),
                }
                window.on_mouse_event({
                    let this = this.clone();
                    move |event: &MouseDownEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble
                            && event.button == MouseButton::Left
                            && hitbox.is_hovered(window)
                        {
                            this.update(cx, |this, cx| this.drag(pad, event.position, bounds, cx));
                        }
                    }
                });
                if !dragging {
                    return;
                }
                window.on_mouse_event({
                    let this = this.clone();
                    move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            this.update(cx, |this, cx| {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    this.drag(pad, event.position, bounds, cx);
                                } else {
                                    this.finish_drag();
                                }
                            });
                        }
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        this.update(cx, |this, _| this.finish_drag());
                    }
                });
            },
        )
        .w_full()
        .h(px(height))
    }
}

/// 取色区固定按 50% 明度显示：跟着当前明度走的话，调暗后整块都是黑的。
///
/// HSL 在明度不变时，颜色就是灰色与纯色按饱和度线性混合，
/// 所以六段横向渐变叠一层纵向的灰，与逐像素计算的结果一致。
fn paint_hue_saturation(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    const PARTS: usize = 6;
    let width = f32::from(bounds.size.width);
    // 每段对齐到整像素，拼接处才没有细缝。
    let edge = |i: usize| (width * i as f32 / PARTS as f32).round();
    for i in 0..PARTS {
        let part = Bounds::new(
            bounds.origin + point(px(edge(i)), px(0.)),
            size(px(edge(i + 1) - edge(i)), bounds.size.height),
        );
        let hue = |i: usize| hsla(i as f32 / PARTS as f32, 1., 0.5, 1.);
        window.paint_quad(fill(part, horizontal(hue(i), hue(i + 1))));
    }
    let gray = hsla(0., 0., 0.5, 1.);
    let veil = linear_gradient(
        180.,
        linear_color_stop(gray.opacity(0.), 0.),
        linear_color_stop(gray, 1.),
    );
    window.paint_quad(fill(bounds, veil));
    let at = point(
        bounds.left() + bounds.size.width * color.h,
        bounds.top() + bounds.size.height * (1. - color.s),
    );
    paint_knob(at, hsla(color.h, color.s, 0.5, 1.), window);
}

fn paint_lightness(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let radius = bounds.size.height / 2.;
    let half = (bounds.size.width / 2.).floor();
    let at = |l| Hsla { l, ..color };
    let left = Bounds::new(bounds.origin, size(half, bounds.size.height));
    let right = Bounds::from_corners(
        point(bounds.left() + half, bounds.top()),
        bounds.bottom_right(),
    );
    let none = px(0.);
    window.paint_quad(
        fill(left, horizontal(at(0.), at(0.5))).corner_radii(gpui::Corners {
            top_left: radius,
            bottom_left: radius,
            top_right: none,
            bottom_right: none,
        }),
    );
    window.paint_quad(
        fill(right, horizontal(at(0.5), at(1.))).corner_radii(gpui::Corners {
            top_left: none,
            bottom_left: none,
            top_right: radius,
            bottom_right: radius,
        }),
    );
    // 两端留出半个滑块，滑块不会伸出滑条。
    let x = bounds.left() + radius + (bounds.size.width - radius * 2.) * color.l;
    paint_knob(point(x, bounds.center().y), color, window);
}

fn horizontal(from: Hsla, to: Hsla) -> Background {
    linear_gradient(90., linear_color_stop(from, 0.), linear_color_stop(to, 1.))
}

fn paint_knob(center: Point<Pixels>, color: Hsla, window: &mut Window) {
    for (radius, color) in [
        (9., hsla(0., 0., 0., 0.25)),
        (8., white()),
        (5.5, color.opacity(1.)),
    ] {
        let side = px(radius * 2.);
        let origin = center - point(px(radius), px(radius));
        window
            .paint_quad(fill(Bounds::new(origin, size(side, side)), color).corner_radii(side / 2.));
    }
}

/// 「自选颜色」入口的小色轮。
pub fn wheel(side: f32) -> impl IntoElement {
    const PARTS: usize = 24;
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let center = bounds.center();
            let radius = side / 2.;
            let at = |turn: f32| {
                let angle = turn * TAU - PI / 2.;
                center + point(px(radius * angle.cos()), px(radius * angle.sin()))
            };
            for i in 0..PARTS {
                let turn = |i: f32| i / PARTS as f32;
                let mut path = PathBuilder::fill();
                path.move_to(center);
                path.line_to(at(turn(i as f32)));
                path.line_to(at(turn(i as f32 + 0.5)));
                // 多盖住下一格一点，免得露出缝。
                path.line_to(at(turn(i as f32 + 1.1)));
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, hsla(turn(i as f32), 0.8, 0.58, 1.));
                }
            }
        },
    )
    .size(px(side))
}
