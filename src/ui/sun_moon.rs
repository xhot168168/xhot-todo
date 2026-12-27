// From Uiverse.io by Type-Delta - https://uiverse.io/Type-Delta/happy-mule-45
// MIT License, Copyright (c) Type-Delta

//! 浅色、深色切换：太阳和月亮互相变形。由上面的 CSS 组件改写，动作和时长不变。

use std::f32::consts::TAU;
use std::time::Instant;

use gpui::{Hsla, PathBuilder, Pixels, Point, canvas, point, prelude::*, px};

/// 组件的坐标系是 20×20，画出来的边长；与标题栏其他图标看上去一样大。
const SIDE: f32 = 15.;
const TURN: f32 = 0.4;
const ECLIPSE: f32 = 0.64;
const RAY: f32 = 0.4;
/// 六道光芒的圆心和各自晚多久出现。
const RAYS: [(f32, f32, f32); 6] = [
    (18., 10., 0.),
    (14., 16.928, 0.05),
    (6., 16.928, 0.1),
    (2., 10., 0.17),
    (6., 3.1718, 0.29),
    (14., 3.1718, 0.),
];
const LAST_RAY: f32 = 0.29 + RAY;

/// 某一刻的样子。
#[derive(Clone, Copy)]
struct Look {
    /// 角度。
    turn: f32,
    /// 日月本体的缩放。
    body: f32,
    /// 挡住月亮的那个圆，相对原位的偏移。
    shade: (f32, f32),
}

const MOON: Look = Look {
    turn: 40.,
    body: 1.,
    shade: (0., 0.),
};
const SUN: Look = Look {
    turn: 90.,
    body: 0.55,
    shade: (16., -3.),
};

#[derive(Clone, Copy)]
pub struct SunMoon {
    sun: bool,
    from: Look,
    since: Option<Instant>,
}

impl SunMoon {
    pub fn new(sun: bool) -> Self {
        Self {
            sun,
            from: if sun { SUN } else { MOON },
            since: None,
        }
    }

    /// 切到太阳或月亮。中途反悔时从当前的样子接着变。
    pub fn set(&mut self, sun: bool) {
        if self.sun != sun {
            let now = self.elapsed();
            self.from = self.look(now);
            self.sun = sun;
            self.since = Some(Instant::now());
        }
    }

    fn elapsed(&self) -> f32 {
        self.since
            .map_or(f32::MAX, |since| since.elapsed().as_secs_f32())
    }

    pub fn is_moving(&self) -> bool {
        self.elapsed() < LAST_RAY.max(ECLIPSE)
    }

    fn look(&self, time: f32) -> Look {
        let to = if self.sun { SUN } else { MOON };
        let from = self.from;
        // CSS 的 `ease`。
        let turn = bezier((time / TURN).min(1.), 0.25, 0.1, 0.25, 1.);
        let eclipse = bezier((time / ECLIPSE).min(1.), 0.41, 0.64, 0.32, 1.575);
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        Look {
            turn: mix(from.turn, to.turn, turn),
            body: mix(from.body, to.body, turn),
            shade: (
                mix(from.shade.0, to.shade.0, eclipse),
                mix(from.shade.1, to.shade.1, eclipse),
            ),
        }
    }

    pub fn render(self, color: Hsla) -> impl IntoElement {
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let time = self.elapsed();
                let look = self.look(time);
                let (sin, cos) = look.turn.to_radians().sin_cos();
                let center = bounds.center();
                let place = |(x, y): (f32, f32), scale: f32| {
                    let (x, y) = ((x - 10.) * scale, (y - 10.) * scale);
                    let unit = SIDE / 20.;
                    center
                        + point(
                            px((x * cos - y * sin) * unit),
                            px((x * sin + y * cos) * unit),
                        )
                };
                let mut fill = |points: Vec<Point<Pixels>>| {
                    let mut path = PathBuilder::fill();
                    path.add_polygon(&points, true);
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                };
                let body = crescent((11. + look.shade.0, 3. + look.shade.1));
                fill(body.into_iter().map(|at| place(at, look.body)).collect());
                if self.sun {
                    for (x, y, delay) in RAYS {
                        let t = ((time - delay) / RAY).clamp(0., 1.);
                        let scale = bezier(t, 0.25, 0.1, 0.25, 1.);
                        if scale > 0. {
                            fill(
                                arc((x, y), 1.5, 0., TAU, 16)
                                    .map(|at| place(at, scale))
                                    .collect(),
                            );
                        }
                    }
                }
            },
        )
        .size(px(SIDE))
        .flex_none()
    }
}

fn arc(
    center: (f32, f32),
    radius: f32,
    from: f32,
    to: f32,
    steps: usize,
) -> impl Iterator<Item = (f32, f32)> {
    (0..=steps).map(move |i| {
        let angle = from + (to - from) * i as f32 / steps as f32;
        (
            center.0 + radius * angle.cos(),
            center.1 + radius * angle.sin(),
        )
    })
}

/// 圆心 (10, 10)、半径 8 的圆，减去圆心在 `shade` 的同样大小的圆。
fn crescent(shade: (f32, f32)) -> Vec<(f32, f32)> {
    const R: f32 = 8.;
    let (dx, dy) = (shade.0 - 10., shade.1 - 10.);
    let distance = dx.hypot(dy);
    if distance >= R * 2. {
        return arc((10., 10.), R, 0., TAU, 48).collect();
    }
    let toward = dy.atan2(dx);
    let half = (distance / (R * 2.)).acos();
    let outer = arc((10., 10.), R, toward + half, toward - half + TAU, 40);
    let back = toward + TAU / 2.;
    outer
        .chain(arc(shade, R, back + half, back - half, 24))
        .collect()
}

/// CSS 的 `cubic-bezier`：时间 `t` 对应的进度，可以超过 1。
fn bezier(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let curve = |a: f32, b: f32, u: f32| {
        let v = 1. - u;
        3. * v * v * u * a + 3. * v * u * u * b + u * u * u
    };
    let (mut low, mut high) = (0., 1.);
    for _ in 0..16 {
        let middle = (low + high) / 2.;
        if curve(x1, x2, middle) < t {
            low = middle;
        } else {
            high = middle;
        }
    }
    if t >= 1. { 1. } else { curve(y1, y2, low) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezier_starts_and_ends_exactly() {
        assert!(bezier(0., 0.25, 0.1, 0.25, 1.).abs() < 1e-3);
        assert_eq!(bezier(1., 0.41, 0.64, 0.32, 1.575), 1.);
        // 这条曲线会冲过头再回来。
        assert!(bezier(0.7, 0.41, 0.64, 0.32, 1.575) > 1.);
    }

    #[test]
    fn moon_is_a_crescent_and_sun_is_whole() {
        let area = |points: Vec<(f32, f32)>| {
            let next = points.iter().cycle().skip(1);
            let twice: f32 = points
                .iter()
                .zip(next)
                .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
                .sum();
            twice.abs() / 2.
        };
        let whole = area(crescent((27., 0.)));
        assert!((whole - 201.).abs() < 2.);
        let moon = area(crescent((11., 3.)));
        assert!((90. ..125.).contains(&moon), "{moon}");
    }

    #[test]
    fn changing_mind_continues_from_the_current_look() {
        let mut switch = SunMoon::new(false);
        switch.set(true);
        let before = switch.look(switch.elapsed()).body;
        switch.set(false);
        assert!((switch.from.body - before).abs() < 0.05);
        assert!(switch.is_moving());
        assert!(!SunMoon::new(true).is_moving());
    }
}
