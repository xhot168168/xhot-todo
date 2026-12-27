//! 各处共用的小控件。

use std::f32::consts::{PI, TAU};

use gpui::{
    Bounds, Context, Div, ElementId, Hsla, PathBuilder, Pixels, Point, SharedString, Stateful, Svg,
    Window, canvas, div, fill, point, prelude::*, px, size, svg,
};

use super::FONT;
use super::ripple::ripple;
use crate::theme::Theme;

pub fn icon(data: &'static str, side: f32, color: Hsla) -> Svg {
    svg()
        .data(data.as_bytes())
        .size(px(side))
        .flex_none()
        .text_color(color)
}

/// 鼠标悬停时的底色。
pub fn hover_fill(theme: &Theme) -> Hsla {
    theme.text.opacity(0.06)
}

/// 带涟漪和悬停底色的可点击区域，尺寸和内容由调用方补上。
pub fn pressable(id: impl Into<ElementId>, corner: f32, theme: &Theme) -> Stateful<Div> {
    pressable_on(id, corner, hover_fill(theme), theme.text)
}

/// 同上，用于自己有底色的控件：`hover` 是悬停时的底色，`wave` 是涟漪颜色。
/// 悬停样式只能设一次，调用方不要再调 `hover`。
pub fn pressable_on(
    id: impl Into<ElementId>,
    corner: f32,
    hover: Hsla,
    wave: Hsla,
) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .rounded(px(corner))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(ripple("ripple", px(corner), wave))
}

pub fn icon_button(
    id: impl Into<ElementId>,
    data: &'static str,
    label: impl Into<SharedString>,
    color: Hsla,
    theme: &Theme,
) -> Stateful<Div> {
    tool(id, label, theme).child(icon(data, 16., color))
}

/// 28 px 见方的按钮，内容居中，由调用方放入。
pub fn tool(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    pressable(id, 7., theme)
        .size(px(28.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .aria_label(label)
}

/// 当天完成度和颜色。没有任务时是一个灰点。
pub fn progress_ring(ring: Option<(f32, Hsla)>, theme: &Theme) -> impl IntoElement + use<> {
    const SIDE: f32 = 20.;
    const STROKE: f32 = 3.;
    let dot = theme.secondary.opacity(0.35);
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let center = bounds.center();
            let Some((share, color)) = ring else {
                // 边长取偶数，普通屏上才落在整像素。
                let side = px(6.);
                let at = center - point(side / 2., side / 2.);
                window.paint_quad(
                    fill(Bounds::new(at, size(side, side)), dot).corner_radii(side / 2.),
                );
                return;
            };
            let radius = (SIDE - STROKE) / 2.;
            paint_arc(center, radius, 1., STROKE, color.opacity(0.22), window);
            if share > 0. {
                paint_arc(center, radius, share, STROKE, color, window);
            }
        },
    )
    .size(px(SIDE))
    .flex_none()
}

/// 从正上方开始，顺时针画 `share` 圈。
fn paint_arc(
    center: Point<Pixels>,
    radius: f32,
    share: f32,
    width: f32,
    color: Hsla,
    window: &mut Window,
) {
    let steps = (share * 64.).ceil().max(2.) as usize;
    let at = |i: usize| {
        let angle = share * TAU * i as f32 / steps as f32 - PI / 2.;
        center + point(px(radius * angle.cos()), px(radius * angle.sin()))
    };
    let mut path = PathBuilder::stroke(px(width));
    path.move_to(at(0));
    // 整圈时最后一点交给 close，接缝处才不会露出缺口。
    let whole = share >= 1.;
    for i in 1..if whole { steps } else { steps + 1 } {
        path.line_to(at(i));
    }
    if whole {
        path.close();
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// 悬停时显示的全文。
pub struct Hint {
    pub text: SharedString,
    pub theme: Theme,
}

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        div()
            .max_w(px(300.))
            .px(px(10.))
            .py(px(7.))
            .rounded(px(8.))
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .shadow_md()
            .font_family(FONT)
            .text_size(px(13.))
            .line_height(px(19.))
            .text_color(theme.text)
            .child(self.text.clone())
    }
}
