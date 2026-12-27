//! 点击涟漪：从指针处扩散，松开后淡出，裁剪在控件圆角内。

use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, DispatchPhase, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior, Hsla,
    InspectorElementId, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PathBuilder, Pixels, Position, Style, Window, fill, point, px, relative,
};

const EXPAND: Duration = Duration::from_millis(650);
const FADE: Duration = Duration::from_millis(200);
const OPACITY: f32 = 0.12;

/// 铺满父元素的涟漪层。父元素须为 `relative()`，圆角与 `radius` 一致。
pub fn ripple(id: impl Into<ElementId>, radius: Pixels, color: Hsla) -> Ripple {
    Ripple {
        id: id.into(),
        radius,
        color,
    }
}

pub struct Ripple {
    id: ElementId,
    radius: Pixels,
    color: Hsla,
}

struct Wave {
    /// 相对控件左上角的按下位置。
    origin: (f32, f32),
    pressed: Instant,
    released: Option<Instant>,
}

impl Wave {
    /// 扩散进度，先快后慢。
    fn progress(&self, now: Instant) -> f32 {
        let t = ((now - self.pressed).as_secs_f32() / EXPAND.as_secs_f32()).min(1.);
        1. - (1. - t).powi(3)
    }

    /// 剩余不透明度，按住时为 1。
    fn strength(&self, now: Instant) -> f32 {
        self.released.map_or(1., |at| {
            (1. - (now - at).as_secs_f32() / FADE.as_secs_f32()).max(0.)
        })
    }

    fn is_moving(&self, now: Instant) -> bool {
        self.released.is_some() || now - self.pressed < EXPAND
    }
}

type Waves = Rc<RefCell<Vec<Wave>>>;

impl Element for Ripple {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        style.inset.left = px(0.).into();
        style.inset.top = px(0.).into();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Hitbox {
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        _: &mut App,
    ) {
        let Some(id) = id else { return };
        let waves = window.with_element_state(id, |waves: Option<Waves>, _| {
            let waves = waves.unwrap_or_default();
            (waves.clone(), waves)
        });

        let now = Instant::now();
        waves.borrow_mut().retain(|wave| wave.strength(now) > 0.);
        for wave in waves.borrow().iter() {
            let color = self.color.opacity(OPACITY * wave.strength(now));
            paint_wave(wave, now, bounds, self.radius, color, window);
        }
        if waves.borrow().iter().any(|wave| wave.is_moving(now)) {
            window.request_animation_frame();
        }
        listen(waves, hitbox.clone(), bounds, window);
    }
}

fn listen(waves: Waves, hitbox: Hitbox, bounds: Bounds<Pixels>, window: &mut Window) {
    let view = window.current_view();
    window.on_mouse_event({
        let waves = waves.clone();
        move |event: &MouseDownEvent, phase, window, cx| {
            // 冒泡时后画的先收到，所以圆圈会先于它所在的任务行。
            // 用 `prevent_default` 占住这次按下，外层就不再起涟漪。
            let hit = phase == DispatchPhase::Bubble
                && event.button == MouseButton::Left
                && !window.default_prevented()
                && hitbox.is_hovered(window);
            if hit {
                window.prevent_default();
                let at = event.position - bounds.origin;
                waves.borrow_mut().push(Wave {
                    origin: (at.x.into(), at.y.into()),
                    pressed: Instant::now(),
                    released: None,
                });
                cx.notify(view);
            }
        }
    });
    let release = move |waves: &Waves, cx: &mut App| {
        let mut changed = false;
        for wave in waves.borrow_mut().iter_mut() {
            if wave.released.is_none() {
                wave.released = Some(Instant::now());
                changed = true;
            }
        }
        if changed {
            cx.notify(view);
        }
    };
    window.on_mouse_event({
        let waves = waves.clone();
        move |_: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture {
                release(&waves, cx);
            }
        }
    });
    // 拖动窗口等情况下收不到松开事件，靠下一次移动补上。
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && event.pressed_button.is_none() {
            release(&waves, cx);
        }
    });
}

fn paint_wave(
    wave: &Wave,
    now: Instant,
    bounds: Bounds<Pixels>,
    corner: Pixels,
    color: Hsla,
    window: &mut Window,
) {
    let shape = RoundedRect {
        width: bounds.size.width.into(),
        height: bounds.size.height.into(),
        corner: f32::from(corner),
    };
    let reach = shape.farthest_corner(wave.origin);
    let radius = reach * wave.progress(now);
    // 圆已盖满控件，直接画圆角矩形，边缘最干净。
    if radius >= reach * 0.999 {
        window.paint_quad(fill(bounds, color).corner_radii(corner));
        return;
    }
    let outline = shape.clip_circle(wave.origin, radius);
    let mut path = PathBuilder::fill();
    for (i, (x, y)) in outline.into_iter().enumerate() {
        let to = bounds.origin + point(px(x), px(y));
        if i == 0 {
            path.move_to(to);
        } else {
            path.line_to(to);
        }
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// 左上角在原点的圆角矩形。
struct RoundedRect {
    width: f32,
    height: f32,
    corner: f32,
}

impl RoundedRect {
    fn corner(&self) -> f32 {
        self.corner.min(self.width / 2.).min(self.height / 2.)
    }

    fn farthest_corner(&self, (x, y): (f32, f32)) -> f32 {
        x.max(self.width - x).hypot(y.max(self.height - y))
    }

    /// 圆与圆角矩形相交部分的轮廓。
    ///
    /// GPUI 只能按矩形裁剪，所以自己求交：两个形状都是凸的，圆心又在矩形内，
    /// 从圆心沿每个方向看，边界就是「半径」和「到矩形边的距离」中较小的那个。
    fn clip_circle(&self, center: (f32, f32), radius: f32) -> Vec<(f32, f32)> {
        const ROUND: usize = 72;
        const CORNER: usize = 6;
        let r = self.corner();
        let mut angles: Vec<f32> = (0..ROUND).map(|i| i as f32 / ROUND as f32 * TAU).collect();
        // 细长控件的圆角只占很小的角度，单独补点，免得被切成斜边。
        for (cx, cy, start) in [
            (self.width - r, self.height - r, 0.),
            (r, self.height - r, PI / 2.),
            (r, r, PI),
            (self.width - r, r, PI * 1.5),
        ] {
            for i in 0..=CORNER {
                let a = start + PI / 2. * i as f32 / CORNER as f32;
                let (x, y) = (cx + r * a.cos(), cy + r * a.sin());
                angles.push((y - center.1).atan2(x - center.0).rem_euclid(TAU));
            }
        }
        angles.sort_by(f32::total_cmp);
        angles
            .into_iter()
            .map(|angle| {
                let direction = (angle.cos(), angle.sin());
                let distance = radius.min(self.distance_to_edge(center, direction));
                (
                    center.0 + direction.0 * distance,
                    center.1 + direction.1 * distance,
                )
            })
            .collect()
    }

    /// 从内部一点沿单位方向走多远碰到边。
    fn distance_to_edge(&self, (x, y): (f32, f32), (dx, dy): (f32, f32)) -> f32 {
        let along = |at: f32, d: f32, limit: f32| {
            if d > 1e-6 {
                (limit - at) / d
            } else if d < -1e-6 {
                -at / d
            } else {
                f32::INFINITY
            }
        };
        let straight = along(x, dx, self.width)
            .min(along(y, dy, self.height))
            .max(0.);
        let r = self.corner();
        let hit = (x + dx * straight, y + dy * straight);
        let center = (
            hit.0.clamp(r, self.width - r),
            hit.1.clamp(r, self.height - r),
        );
        if center.0 == hit.0 || center.1 == hit.1 {
            return straight;
        }
        // 落在圆角区，改求与圆角所在圆的较远交点。
        let (ox, oy) = (x - center.0, y - center.1);
        let b = ox * dx + oy * dy;
        let c = ox * ox + oy * oy - r * r;
        (-b + (b * b - c).max(0.).sqrt()).clamp(0., straight)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: RoundedRect = RoundedRect {
        width: 340.,
        height: 40.,
        corner: 10.,
    };

    fn inside(shape: &RoundedRect, (x, y): (f32, f32)) -> bool {
        let r = shape.corner();
        let nearest = (x.clamp(r, shape.width - r), y.clamp(r, shape.height - r));
        (x - nearest.0).hypot(y - nearest.1) <= r + 0.01
    }

    #[test]
    fn outline_stays_inside_control_and_circle() {
        for center in [(170., 20.), (5., 5.), (335., 38.), (0.5, 20.)] {
            for radius in [3., 25., 120., 300.] {
                for at in ROW.clip_circle(center, radius) {
                    assert!(inside(&ROW, at), "{at:?} 越过圆角，圆心 {center:?}");
                    let distance = (at.0 - center.0).hypot(at.1 - center.1);
                    assert!(distance <= radius + 0.01);
                }
            }
        }
    }

    #[test]
    fn small_circle_is_not_clipped() {
        for at in ROW.clip_circle((170., 20.), 8.) {
            assert!(((at.0 - 170.).hypot(at.1 - 20.) - 8.).abs() < 0.01);
        }
    }

    #[test]
    fn full_circle_covers_the_whole_control() {
        let outline = ROW.clip_circle((170., 20.), 1000.);
        let area: f32 = outline
            .iter()
            .zip(outline.iter().cycle().skip(1))
            .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
            .sum::<f32>()
            / 2.;
        let expected = 340. * 40. - (4. - PI) * 100.;
        assert!(
            (area - expected).abs() < 5.,
            "面积 {area}，应约为 {expected}"
        );
    }

    #[test]
    fn wave_expands_then_fades() {
        let pressed = Instant::now();
        let mut wave = Wave {
            origin: (0., 0.),
            pressed,
            released: None,
        };
        let half = pressed + EXPAND / 2;
        assert!(wave.progress(half) > 0.8, "应先快后慢");
        assert_eq!(wave.progress(pressed + EXPAND), 1.);
        assert!(!wave.is_moving(pressed + EXPAND), "按住不放时不应持续重绘");
        wave.released = Some(half);
        assert!((wave.strength(half + FADE / 2) - 0.5).abs() < 0.01);
        assert_eq!(wave.strength(half + FADE), 0.);
    }
}
