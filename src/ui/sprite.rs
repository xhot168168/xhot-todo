//! 画可以任意旋转、缩放的小图。
//!
//! GPUI 把小图和文字紧挨着拼在一张大图上，中间没有空隙。旋转后的图块，边缘像素会混进
//! 隔壁的图案，在普通分辨率的屏幕上就是一圈碎点；图块的边也没有过渡，有毛刺。
//! 所以内容放在一块大得多的透明图中央，画的时候只露出内容所在的方框，
//! 无论怎么转，图块的边都落在方框外面，不会被画出来。

use gpui::{
    App, Bounds, ContentMask, Hsla, PathBuilder, Pixels, Point, ScaledPixels, SharedString,
    TransformationMatrix, Window, point, px, size,
};

use super::layers::Pen;

/// 山和 XHot 画在哪。
pub enum Canvas<'a, 'b> {
    /// 和界面的其他部分一起，由 GPUI 画。
    Window(&'a mut Window, &'a App),
    /// 盖在窗口上的系统图层，见 `layers`。
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Layers(&'a mut Pen<'b>),
}

impl Canvas<'_, '_> {
    /// `place` 把以图中心为原点的坐标变到窗口里，单位都是逻辑像素。
    pub fn sprite(&mut self, art: &Sprite, place: TransformationMatrix, color: Hsla) {
        match self {
            Self::Window(window, cx) => art.paint(place, color, window, cx),
            Self::Layers(pen) => pen.sprite(art, place, color),
        }
    }

    /// 依次连接 `points` 的折线。
    pub fn line(&mut self, points: &[(f32, f32)], width: f32, color: Hsla) {
        match self {
            Self::Window(window, _) => {
                let mut path = PathBuilder::stroke(px(width));
                for (i, (x, y)) in points.iter().enumerate() {
                    let at = point(px(*x), px(*y));
                    if i == 0 {
                        path.move_to(at);
                    } else {
                        path.line_to(at);
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
            Self::Layers(pen) => pen.line(points, width, color),
        }
    }
}

pub struct Sprite<'a> {
    pub name: SharedString,
    /// 正方形，内容居中。
    pub svg: &'a str,
    /// 边长，像素。
    pub side: f32,
    /// 内容离中心最远多少像素。
    pub radius: f32,
}

/// 逻辑像素的位移，供拼变换矩阵用。
pub fn offset(x: f32, y: f32) -> Point<ScaledPixels> {
    point(ScaledPixels(x), ScaledPixels(y))
}

impl Sprite<'_> {
    fn paint(&self, place: TransformationMatrix, color: Hsla, window: &mut Window, cx: &App) {
        let dpr = window.scale_factor();
        // `paint_svg` 会把边长取整到像素，先自己取整，再用缩放补回来，大小才准。
        let side = (self.side * dpr).ceil();
        let fit = self.side * dpr / side;
        let [x, y] = place.translation;
        // 它也会把位置取整，慢速移动时会抖。所以固定画在原点，位置全部放进矩阵。
        let transform = TransformationMatrix {
            translation: [x * dpr, y * dpr],
            ..place
        }
        .scale(size(fit, fit))
        .translate(offset(-side / 2., -side / 2.));
        let mask = ContentMask {
            bounds: window_of(place, self.radius, 0.5 / dpr),
        };
        let painted = window.with_content_mask(Some(mask), |window| {
            window.paint_svg(
                Bounds::new(Point::default(), size(px(side / dpr), px(side / dpr))),
                self.name.clone(),
                Some(self.svg.as_bytes()),
                transform,
                color,
                cx,
            )
        });
        if let Err(error) = painted {
            eprintln!("画 {} 失败：{error}", self.name);
        }
    }
}

/// 半径 `radius` 的圆变换后占的方框，四周再加 `margin`。
fn window_of(place: TransformationMatrix, radius: f32, margin: f32) -> Bounds<Pixels> {
    let [x, y] = place.translation;
    let [w, h] = place
        .rotation_scale
        .map(|[a, b]| radius * a.hypot(b) + margin);
    Bounds::new(point(px(x - w), px(y - h)), size(px(w * 2.), px(h * 2.)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyph::side_for;
    use gpui::radians;

    /// 过渡边缘，加上方框对齐像素时向外取整，最多多露出这么多设备像素。
    const FRINGE: f32 = 1.5;

    #[test]
    fn edges_of_the_tile_are_never_shown() {
        for radius in [3., 8.6, 19.] {
            let half = side_for(radius, FRINGE) / 2.;
            for step in 0..64 {
                let angle = step as f32 * 0.1;
                let place = TransformationMatrix::unit()
                    .translate(offset(100., 50.))
                    .rotate(radians(angle));
                // 方框的四角转回图块自己的坐标，都应在图块里面。
                let shown = window_of(place, radius, FRINGE);
                for corner in [shown.origin, shown.top_right()] {
                    let (x, y) = (f32::from(corner.x) - 100., f32::from(corner.y) - 50.);
                    let (sin, cos) = angle.sin_cos();
                    let local = (x * cos + y * sin, y * cos - x * sin);
                    assert!(local.0.abs() <= half + 1e-3 && local.1.abs() <= half + 1e-3);
                }
            }
        }
    }
}
