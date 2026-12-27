//! 站在山顶的 XHot：动作的推进和绘制。

use gpui::{
    App, Bounds, Hsla, PathBuilder, Pixels, Point, ScaledPixels, SharedString,
    TransformationMatrix, Window, point, px, radians, rgb, size,
};

use crate::scene::Scene;
use crate::theme::{Appearance, Theme};

/// 头部图的边长；火苗在图里占 96%，实际约 36 px 高。
const HEAD: f32 = 37.6;
const NECK: f32 = 18.;
const HIP: f32 = 8.5;
const LIMB: f32 = 2.2;
/// 从脚底到火苗尖。
pub const HEIGHT: f32 = NECK + 33.;

const WALK_SPEED: f32 = 70.;
/// 山顶比脚下高出这么多，才值得走过去。
const WORTH_WALKING: f32 = 14.;
const BLINK: f32 = 0.26;
const SMILE: f32 = 1.7;
const MAX_LEAN: f32 = 0.4;

macro_rules! head {
    ($body:literal) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="900" height="900" viewBox="62 60 900 900">"##,
            $body,
            "</svg>"
        )
    };
}

const BODY_SVG: &str = head!(
    r##"<path d="M512 940C322 940 180 812 180 636 180 500 268 440 262 306 260 272 290 260 314 284 346 318 380 350 410 372 462 322 494 240 480 138 476 98 508 78 538 104 640 200 668 298 732 378 792 452 844 522 844 636 844 812 702 940 512 940Z"/>"##
);
const RIM_SVG: &str = head!(
    r##"<defs><path id="s" d="M512 940C322 940 180 812 180 636 180 500 268 440 262 306 260 272 290 260 314 284 346 318 380 350 410 372 462 322 494 240 480 138 476 98 508 78 538 104 640 200 668 298 732 378 792 452 844 522 844 636 844 812 702 940 512 940Z"/><clipPath id="c"><use href="#s"/></clipPath><filter id="b" filterUnits="userSpaceOnUse" x="62" y="0" width="900" height="1060" color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="20"/></filter></defs><g clip-path="url(#c)"><use href="#s" fill="none" stroke="#000" stroke-width="56" filter="url(#b)"/></g>"##
);
const EYES_SVG: &str = head!(
    r##"<path d="M296.8 640C296.8 601 315 564.6 343.8 544.2 372.6 523.8 407.4 523.8 435.2 544.2 463 564.6 480 601 480 640 480 660.6 463.8 677 444.2 677 424.4 677 408.2 660.6 408.2 640 408.2 624 401.2 610.2 393.4 604.2 385.4 598.2 378.2 598.2 370 604.2 361.8 610.2 354.4 624 354.4 640 354.4 660.6 341.4 677 325.6 677 309.8 677 296.8 660.6 296.8 640ZM354.4 640C354.4 656 361.8 669.8 370 675.8 378.2 681.8 385.4 681.8 393.4 675.8 401.2 669.8 408.2 656 408.2 640 408.2 619.4 424.4 603 444.2 603 463.8 603 480 619.4 480 640 480 679 463 715.4 435.2 735.8 407.4 756.2 372.6 756.2 343.8 735.8 315 715.4 296.8 679 296.8 640 296.8 619.4 309.8 603 325.6 603 341.4 603 354.4 619.4 354.4 640Z"/><path d="M620.8 571.8C618 594.2 616.4 617.2 616.4 640 616.4 662.8 618 685.8 620.8 708.2 623.2 727.8 609.6 746.2 591.4 750.4 573.2 754.6 556 743.2 552.4 724 547.6 697 544.6 668.4 544.6 640 544.6 611.6 547.6 583 552.4 556 556 536.8 573.2 525.4 591.4 529.6 609.6 533.8 623.2 552.2 620.8 571.8ZM710.2 596C697.4 611.4 683.8 625.2 671.6 637.2 659.4 649.2 648.4 659.4 639.6 667.6 625.2 681.2 603.6 679.8 591 664.6 578.2 649.4 579.6 626 593.8 612.4 603.6 603.2 615 592.6 627.6 580.6 640 568.4 653.6 554.8 666.4 539.8 676.8 527.8 694 530.2 706.2 545.4 718.4 560.6 720.8 583.4 710.2 596ZM639.6 612.4C648.4 620.6 659.4 630.8 671.6 642.8 683.8 654.8 697.4 668.6 710.2 684 720.8 696.6 718.4 719.4 706.2 734.6 694 749.8 676.8 752.2 666.4 740.2 653.6 725.2 640 711.6 627.6 699.4 615 687.4 603.6 676.8 593.8 667.6 579.6 654 578.2 630.6 591 615.4 603.6 600.2 625.2 598.8 639.6 612.4Z"/>"##
);
const SMILE_SVG: &str = head!(
    r##"<path fill="none" stroke="#000" stroke-width="62" stroke-linecap="round" d="M316 690Q388 556 460 690M564 690Q636 556 708 690"/>"##
);
/// 眼睛中心在图中心下方多少，眨眼时绕它压扁。
const EYE_DROP: f32 = (640. - 510.) / 900. * HEAD;

/// XHot 此刻的姿势。时间由外部传入。
#[derive(Clone, Default)]
pub struct Xhot {
    placed: bool,
    x: f32,
    goal: f32,
    /// 脚离地面多高。
    lift: f32,
    lift_speed: f32,
    lean: f32,
    lean_speed: f32,
    stride: f32,
    walking: bool,
    /// 双手举起的程度，0 到 1。
    arms: f32,
    raising: bool,
    /// 眨眼、眯眼笑还剩多久。
    blink: f32,
    smile: f32,
}

impl Xhot {
    pub fn blink(&mut self) {
        self.blink = BLINK;
    }

    pub fn smile(&mut self) {
        self.smile = SMILE;
    }

    /// 脚下的山被拨动，朝 `push` 的方向晃一下。
    pub fn shake(&mut self, push: f32) {
        self.lean_speed = (self.lean_speed + push).clamp(-5., 5.);
    }

    pub fn x(&self) -> f32 {
        self.x
    }

    pub fn lift(&self) -> f32 {
        self.lift
    }

    pub fn update(&mut self, dt: f32, width: f32, scene: &Scene) {
        let peak = scene.peak();
        if !self.placed {
            (self.x, self.goal, self.lift) = (peak.0, peak.0, scene.footing(peak.0));
            self.placed = true;
        }
        // 山静止后再决定去哪，免得搅动时来回跑。
        let far = peak.1 > scene.height_at(self.goal) + WORTH_WALKING;
        if far && !scene.is_active() {
            self.goal = peak.0;
        }
        self.goal = self.goal.clamp(24., (width - 24.).max(24.));
        let gap = self.goal - self.x;
        self.walking = gap.abs() > 0.5;
        if self.walking {
            self.x += gap.clamp(-WALK_SPEED * dt, WALK_SPEED * dt);
            self.stride += dt * 14.;
        } else {
            self.x = self.goal;
            self.stride = 0.;
        }

        self.raising = scene.is_returning();
        let arms = if self.raising { 1. } else { 0. };
        self.arms += (arms - self.arms).clamp(-dt / 0.22, dt / 0.16);
        self.blink = (self.blink - dt).max(0.);
        self.smile = (self.smile - dt).max(0.);

        let ground = scene.footing(self.x);
        spring(&mut self.lift, &mut self.lift_speed, ground, 260., 32., dt);
        spring(&mut self.lean, &mut self.lean_speed, 0., 130., 5.5, dt);
        self.lean = self.lean.clamp(-MAX_LEAN, MAX_LEAN);
    }

    pub fn is_active(&self) -> bool {
        self.walking
            || self.raising
            || self.arms > 0.
            || self.blink > 0.
            || self.smile > 0.
            || self.lean != 0.
            || self.lift_speed != 0.
    }

    /// 眼睛张开的程度：眨眼时先合上再睁开。
    fn openness(&self) -> f32 {
        if self.blink > 0. {
            let t = (self.blink / BLINK * 2. - 1.).abs();
            0.12 + 0.88 * t * t
        } else {
            1.
        }
    }

    /// 画在脚底位于 `(x, floor - lift)` 的地方。
    pub fn paint(&self, floor: f32, theme: &Theme, opacity: f32, window: &mut Window, cx: &App) {
        let dark = theme.appearance == Appearance::Dark;
        let (body, rim, eyes): (Hsla, Hsla, Hsla) = if dark {
            (theme.text, rgb(0x8E8E93).into(), rgb(0x161618).into())
        } else {
            (
                rgb(0x000000).into(),
                rgb(0xA1A1A6).into(),
                rgb(0xFFFFFF).into(),
            )
        };
        let foot = (self.x, floor - self.lift + 1.);
        let (sin, cos) = self.lean.sin_cos();
        let at = |x: f32, y: f32| {
            point(
                px(foot.0 + x * cos - y * sin),
                px(foot.1 + x * sin + y * cos),
            )
        };

        self.paint_limbs(at, theme.text.opacity(opacity), window);
        let head = at(0., -(NECK + HEAD / 2. - 3.));
        let head = (f32::from(head.x), f32::from(head.y));
        let mut layer = |name: &'static str, svg: &'static str, color: Hsla, squash: f32| {
            let dpr = window.scale_factor();
            let scaled = |x: f32, y: f32| point(ScaledPixels(x * dpr), ScaledPixels(y * dpr));
            let transform = TransformationMatrix::unit()
                .translate(scaled(head.0, head.1))
                .rotate(radians(self.lean))
                .translate(scaled(0., EYE_DROP))
                .scale(size(1., squash))
                .translate(scaled(-HEAD / 2., -HEAD / 2. - EYE_DROP));
            let painted = window.paint_svg(
                Bounds::new(Point::default(), size(px(HEAD), px(HEAD))),
                SharedString::from(name),
                Some(svg.as_bytes()),
                transform,
                color.opacity(opacity),
                cx,
            );
            if let Err(error) = painted {
                eprintln!("画 XHot 失败：{error}");
            }
        };
        layer("xhot/body", BODY_SVG, body, 1.);
        layer("xhot/rim", RIM_SVG, rim, 1.);
        if self.smile > 0. {
            layer("xhot/smile", SMILE_SVG, eyes, 1.);
        } else {
            layer("xhot/eyes", EYES_SVG, eyes, self.openness());
        }
    }

    fn paint_limbs(
        &self,
        at: impl Fn(f32, f32) -> Point<Pixels>,
        color: Hsla,
        window: &mut Window,
    ) {
        let raised = self.arms * self.arms * (3. - 2. * self.arms);
        let mix = |down: f32, up: f32| down + (up - down) * raised;
        let swing = self.stride.sin() * 3.5;
        let shoulder = -(NECK - 3.);
        let mut lines = vec![vec![(0., -NECK), (0., -HIP)]];
        for side in [-1., 1.] {
            let foot = side * (3.8 - swing.abs() * 0.3) + swing * side;
            lines.push(vec![(0., -HIP), (foot, 0.)]);
            // 手垂在身侧；举起时绕到火苗两旁。
            lines.push(vec![
                (0., shoulder),
                (side * mix(4.5, 15.5), shoulder + mix(3.5, -1.)),
                (side * mix(6.5, 19.), shoulder + mix(7.5, -12.)),
            ]);
        }
        for line in lines {
            let mut path = PathBuilder::stroke(px(LIMB));
            for (i, (x, y)) in line.into_iter().enumerate() {
                if i == 0 {
                    path.move_to(at(x, y));
                } else {
                    path.line_to(at(x, y));
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
    }
}

/// 带阻尼的弹簧；足够接近时直接停在目标上，好让画面停止重绘。
fn spring(value: &mut f32, speed: &mut f32, goal: f32, stiffness: f32, damping: f32, dt: f32) {
    *speed += ((goal - *value) * stiffness - *speed * damping) * dt;
    *value += *speed * dt;
    if (goal - *value).abs() < 0.4 / stiffness && speed.abs() < 0.05 {
        *value = goal;
        *speed = 0.;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const FRAME: f32 = 1. / 60.;

    fn stage() -> (Scene, Xhot) {
        let mut scene = Scene::new(380., 720., 3);
        let job = scene.prepare(crate::i18n::Lang::Zh, 0);
        let pile = job();
        scene.arrive(pile);
        let mut xhot = Xhot::default();
        rest(&scene, &mut xhot);
        (scene, xhot)
    }

    fn rest(scene: &Scene, xhot: &mut Xhot) {
        for _ in 0..600 {
            xhot.update(FRAME, 380., scene);
            if !xhot.is_active() {
                return;
            }
        }
        panic!("10 秒内没有站稳");
    }

    #[test]
    fn stands_on_the_peak() {
        let (scene, xhot) = stage();
        assert!((xhot.lift() - scene.footing(xhot.x())).abs() < 0.1);
        assert!(scene.peak().1 - scene.height_at(xhot.x()) <= WORTH_WALKING);
    }

    #[test]
    fn every_gesture_ends() {
        let (scene, mut xhot) = stage();
        xhot.blink();
        assert!(xhot.is_active());
        rest(&scene, &mut xhot);
        xhot.smile();
        rest(&scene, &mut xhot);
        for _ in 0..30 {
            xhot.shake(3.);
            xhot.update(FRAME, 380., &scene);
            assert!(xhot.lean.abs() <= MAX_LEAN);
        }
        rest(&scene, &mut xhot);
        assert_eq!(xhot.lean, 0.);
    }

    #[test]
    fn raises_hands_while_letters_return() {
        let (mut scene, mut xhot) = stage();
        scene.undo(1, "撤销");
        let mut highest: f32 = 0.;
        while scene.is_returning() {
            scene.advance(FRAME, &HashMap::new());
            xhot.update(FRAME, 380., &scene);
            highest = highest.max(xhot.arms);
        }
        assert_eq!(highest, 1.);
    }

    #[test]
    fn eyes_close_and_reopen() {
        let mut xhot = Xhot::default();
        assert_eq!(xhot.openness(), 1.);
        xhot.blink = BLINK / 2.;
        assert!(xhot.openness() < 0.2);
    }
}
