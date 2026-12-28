//! 站在山顶的 XHot：动作的推进和绘制。
//!
//! 闲下来时循环表演：隔一会儿眨眼、扭头张望；隔久一些再边走边弯腰捡字，
//! 最后把字像撒花一样抛上天。
//! 每个关节都由弹簧追着目标走，时间表只负责给目标，所以动作衔接自然，
//! 随时可以打断。

use gpui::{Hsla, TransformationMatrix, radians, rgb, size};

use super::sprite::{Canvas, Sprite, offset};
use crate::pile::GRAVITY;
use crate::scene::{POUR_SPEED, Scene, ease_in_out, mix};
use crate::theme::{Appearance, Theme};

/// 头部图的边长；火苗在图里占 96%，实际约 36 px 高。
const HEAD: f32 = 37.6;
const NECK: f32 = 18.;
const HIP: f32 = 8.5;
const LIMB: f32 = 2.2;
/// 从脚底到火苗尖。
pub const HEIGHT: f32 = NECK + 33.;

const WALK_SPEED: f32 = 70.;
/// 走路时脸侧向前方多少，弧度：只看得清靠前的半张脸。
const PROFILE: f32 = 1.05;
/// 出发前提前多久转过脸去。
const TURN_AHEAD: f32 = 0.2;
/// 山顶比脚下高出这么多，才值得走过去。
const WORTH_WALKING: f32 = 14.;
const BLINK: f32 = 0.26;
const SMILE: f32 = 1.7;
const MAX_LEAN: f32 = 0.4;
const TORSO: f32 = NECK - HIP;
/// 脖子到头部图中心。
const HEAD_UP: f32 = HEAD / 2. - 3.;
/// 手离肩膀最远多少。
const REACH: f32 = 15.;

/// 张望一会儿，然后开始捡字。
const PICKING: f32 = 3.2;
/// 边走边捡：先走几步，再弯一次腰。五个来回一共 10 秒。
const WALK: f32 = 0.8;
const BEND: f32 = 1.2;
const LEG: f32 = WALK + BEND;
const BENDS: usize = 5;
/// 每次弯腰朝哪边，也是这一段往哪边走。隔一轮左右对调。
const SIDES: [f32; BENDS] = [1., 1., -1., -1., 1.];
/// 每段走到离出发点多远的地方，最后回到出发点。
const STOPS: [f32; BENDS] = [34., 70., 16., -42., 0.];
/// 弯腰后多久手碰到字，又过多久把字递到另一只手。
const GRAB: f32 = 0.56;
const STOW: f32 = 0.95;
/// 一次捡几个。
const HANDFUL: usize = 2;
const TOSS: f32 = PICKING + LEG * BENDS as f32;
/// 下蹲蓄力多久后抛出去。
const THROW: f32 = 0.42;
/// 一轮表演到此结束，等字落稳再来一轮。
const CURTAIN: f32 = TOSS + 2.6;
/// 眨眼的时刻：转头、换边时眨，像人一样。
const BLINKS: [f32; 5] = [0.4, 1.68, 2.75, PICKING + LEG * 2., TOSS + 1.7];

/// 正方形的图，内容居中，四周留白，见 `sprite`。
macro_rules! art {
    ($view:literal, $side:literal, $body:literal) => {
        concat!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"",
            $side,
            "\" height=\"",
            $side,
            "\" viewBox=\"",
            $view,
            " ",
            $side,
            " ",
            $side,
            "\">",
            $body,
            "</svg>"
        )
    };
}

const BODY_SVG: &str = art!(
    "-288 -290",
    1600,
    r##"<path d="M512 940C322 940 180 812 180 636 180 500 268 440 262 306 260 272 290 260 314 284 346 318 380 350 410 372 462 322 494 240 480 138 476 98 508 78 538 104 640 200 668 298 732 378 792 452 844 522 844 636 844 812 702 940 512 940Z"/>"##
);
const RIM_SVG: &str = art!(
    "-288 -290",
    1600,
    r##"<defs><path id="s" d="M512 940C322 940 180 812 180 636 180 500 268 440 262 306 260 272 290 260 314 284 346 318 380 350 410 372 462 322 494 240 480 138 476 98 508 78 538 104 640 200 668 298 732 378 792 452 844 522 844 636 844 812 702 940 512 940Z"/><clipPath id="c"><use href="#s"/></clipPath><filter id="b" filterUnits="userSpaceOnUse" x="62" y="0" width="900" height="1060" color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="20"/></filter></defs><g clip-path="url(#c)"><use href="#s" fill="none" stroke="#000" stroke-width="56" filter="url(#b)"/></g>"##
);
/// 两只眼睛和 logo 一样：待办圆圈和完成的勾。
const O_SVG: &str = art!(
    "46 300",
    680,
    r##"<circle cx="386" cy="640" r="70" fill="none" stroke="#000" stroke-width="54"/>"##
);
const CHECK_SVG: &str = art!(
    "302 300",
    680,
    r##"<path fill="none" stroke="#000" stroke-width="66" stroke-linecap="round" stroke-linejoin="round" d="M556 648 616 716 728 566"/>"##
);
const O_SMILE_SVG: &str = art!(
    "48 300",
    680,
    r##"<path fill="none" stroke="#000" stroke-width="62" stroke-linecap="round" d="M316 690Q388 556 460 690"/>"##
);
const CHECK_SMILE_SVG: &str = art!(
    "296 300",
    680,
    r##"<path fill="none" stroke="#000" stroke-width="62" stroke-linecap="round" d="M564 690Q636 556 708 690"/>"##
);

/// 头部图里一个单位是多少像素，以及图中心的坐标。
const UNIT: f32 = HEAD / 900.;
const MIDDLE: (f32, f32) = (512., 510.);
/// 头和眼睛的图边长多少，内容离图中心最远多少。
const HEAD_ART: (f32, f32) = (1600., 450.);
const EYE_ART: (f32, f32) = (680., 150.);
/// 头的轮廓在脸这一带近似椭圆，这是它的两个半径。
const CHEEK: (f32, f32) = (332., 304.);
/// 圆圈和勾的横坐标、半宽，以及两只眼睛的半高。
const O_EYE: (f32, f32) = (386., 97.);
const CHECK_EYE: (f32, f32) = (642., 119.);
const EYE_TALL: f32 = 112.;
/// 眼睛最远到轮廓的几成处，外面是灰边。
const INSIDE: f32 = 0.94;
/// 脸画在一个球面上，扭头就是转动这个球。
const FACE: (f32, f32) = (512., 640.);
const FACE_RADIUS: f32 = 300.;

type Spot = (f32, f32);

/// 一个关节：弹簧追着目标走。
#[derive(Clone, Copy, Default)]
struct Joint {
    value: f32,
    speed: f32,
}

impl Joint {
    /// `pace` 越大越快；`damping` 是阻尼比，小于 1 会稍微过头再回来。
    fn follow(&mut self, goal: f32, pace: f32, damping: f32, dt: f32) {
        let (stiffness, damping) = (pace * pace, 2. * damping * pace);
        spring(
            &mut self.value,
            &mut self.speed,
            goal,
            stiffness,
            damping,
            dt,
        );
    }

    fn is_still(self, goal: f32) -> bool {
        self.value == goal && self.speed == 0.
    }
}

/// 表演到某一刻时，各个关节该去哪。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Goal {
    /// 脸转向哪边，弧度；正是右。
    yaw: f32,
    /// 正是低头。
    pitch: f32,
    /// 歪头。
    tilt: f32,
    /// 弯腰，正是向右。
    bend: f32,
    crouch: f32,
    /// 正朝哪边伸手去捡：-1、1；0 表示没有伸手。
    reach: f32,
    /// 另一只手是否托着字。
    holding: bool,
    hands_up: bool,
}

/// 每条是「从这一刻起，目标是这个值」。
fn at_time(keys: &[(f32, f32)], time: f32) -> f32 {
    keys.iter()
        .take_while(|(from, _)| *from <= time)
        .last()
        .map_or(0., |(_, value)| *value)
}

/// 时间表。张望的节奏取自桌面版 XHot：先望右上，再转向左边，最后回正。
fn goal(time: f32, flip: f32) -> Goal {
    if time < PICKING {
        return Goal {
            yaw: at_time(&[(0.8, 0.62), (1.76, -0.72), (2.66, 0.)], time),
            pitch: at_time(&[(0.8, -0.24), (1.76, 0.08), (2.66, 0.)], time),
            tilt: at_time(&[(0.8, 0.07), (1.76, -0.1), (2.66, 0.)], time),
            ..Goal::default()
        };
    }
    if time < TOSS {
        let (turn, since) = bend_at(time);
        let side = SIDES[turn] * flip;
        // 眼睛先看过去，身子再跟着弯；直起来时看一眼手里的字，再找下一个。
        let picking = Goal {
            holding: true,
            ..Goal::default()
        };
        return if since < 0. {
            Goal {
                yaw: side * PROFILE,
                pitch: 0.1,
                tilt: side * 0.05,
                bend: side * 0.12,
                ..picking
            }
        } else if since < 0.16 {
            Goal {
                yaw: side * 0.8,
                pitch: 0.3,
                bend: side * 0.3,
                crouch: 1.,
                ..picking
            }
        } else if since < GRAB + 0.08 {
            Goal {
                yaw: side * 0.72,
                pitch: 0.42,
                tilt: side * 0.06,
                bend: side * 0.95,
                crouch: 3.2,
                reach: side,
                ..picking
            }
        } else if since > BEND - TURN_AHEAD && turn + 1 < BENDS {
            Goal {
                yaw: SIDES[turn + 1] * flip * PROFILE,
                pitch: 0.1,
                ..picking
            }
        } else {
            Goal {
                yaw: side * 0.18,
                pitch: 0.24,
                tilt: side * -0.09,
                bend: side * 0.22,
                crouch: 0.8,
                ..picking
            }
        };
    }
    let since = time - TOSS;
    let up = (THROW - 0.12..1.5).contains(&since);
    Goal {
        // 抛出去后抬头看，再目送它们落下。
        yaw: at_time(&[(0.9, 0.3 * flip), (1.5, -0.3 * flip), (2.1, 0.)], since),
        pitch: at_time(
            &[(0., 0.2), (THROW - 0.1, -0.34), (1.4, 0.12), (2.1, 0.)],
            since,
        ),
        crouch: at_time(&[(0., 3.6), (THROW - 0.12, 0.)], since),
        holding: since < THROW,
        hands_up: up,
        ..Goal::default()
    }
}

/// 正在捡第几回，弯腰开始了多久；还在走路时是负数。
fn bend_at(time: f32) -> (usize, f32) {
    let since = (time - PICKING).max(0.);
    let turn = ((since / LEG) as usize).min(BENDS - 1);
    (turn, since - turn as f32 * LEG - WALK)
}

/// 各部位相对脚底的位置，y 向下。
struct Bones {
    hip: Spot,
    neck: Spot,
    shoulder: Spot,
    head: Spot,
    /// 头的朝向。
    tilt: f32,
}

/// XHot 此刻的姿势。时间由外部传入。
#[derive(Clone, Default)]
pub struct Xhot {
    placed: bool,
    x: f32,
    goal: f32,
    /// 走路的速度。
    pace: f32,
    /// 这一轮表演从哪里出发。
    start: f32,
    /// 脚离地面多高。
    lift: f32,
    lift_speed: f32,
    /// 正从窗口顶上掉下来。
    falling: bool,
    lean: f32,
    lean_speed: f32,
    stride: f32,
    /// 迈步的幅度，起步和停下时渐变。
    gait: f32,
    walking: bool,
    /// 双手举起的程度，0 到 1。
    arms: f32,
    raising: bool,
    /// 眨眼、眯眼笑还剩多久。
    blink: f32,
    smile: f32,
    /// 表演进行到第几秒。
    act: Option<f32>,
    /// 演到第几秒为止。
    until: f32,
    /// 演过几轮。
    rounds: u32,
    yaw: Joint,
    pitch: Joint,
    tilt: Joint,
    bend: Joint,
    crouch: Joint,
    /// 火苗尖往旁边甩出多少，跟在头后面慢半拍。
    flame: Joint,
    /// 左右手，相对垂下时的位置。
    hands: [[Joint; 2]; 2],
}

impl Xhot {
    pub fn smile(&mut self) {
        self.smile = SMILE;
    }

    /// 脚下的山被拨动，朝 `push` 的方向晃一下。
    pub fn shake(&mut self, push: f32) {
        self.lean_speed = (self.lean_speed + push).clamp(-5., 5.);
    }

    /// 从离地 `top` 的地方掉下来，和倒下来的字一样快。
    pub fn drop_in(&mut self, top: f32) {
        (self.lift, self.lift_speed) = (top + 20., -POUR_SPEED);
        self.falling = true;
    }

    pub fn x(&self) -> f32 {
        self.x
    }

    pub fn lift(&self) -> f32 {
        self.lift
    }

    /// 开始表演闲时动作：眨眼、张望；`work` 时接着去捡字、撒花。
    pub fn perform(&mut self, work: bool) {
        self.act = Some(0.);
        self.until = if work { CURTAIN } else { PICKING };
        self.start = self.x;
    }

    pub fn is_falling(&self) -> bool {
        self.falling
    }

    pub fn is_performing(&self) -> bool {
        self.act.is_some()
    }

    /// 正在演的这一场包括捡字。
    pub fn is_working(&self) -> bool {
        self.is_performing() && self.until == CURTAIN
    }

    /// 用户有动作了：放下手里的字，收起姿势。
    pub fn interrupt(&mut self, scene: &mut Scene) {
        if self.act.take().is_some() {
            self.goal = self.x;
            scene.let_go();
        }
    }

    pub fn update(&mut self, dt: f32, width: f32, scene: &mut Scene) {
        let peak = scene.peak();
        if !self.placed {
            (self.x, self.goal) = (peak.0, peak.0);
            if !self.falling {
                self.lift = scene.footing(self.x);
            }
            self.placed = true;
        }
        // 山静止后再决定去哪，免得搅动时来回跑；表演中途也不走开。
        let far = peak.1 > scene.height_at(self.goal) + WORTH_WALKING;
        if far && !scene.is_active() && self.act.is_none() {
            self.goal = peak.0;
        }
        if self.act.is_none() {
            self.pace = WALK_SPEED;
        }
        self.goal = self.goal.clamp(24., (width - 24.).max(24.));
        let gap = self.goal - self.x;
        self.walking = gap.abs() > 0.5;
        if self.walking {
            let step = self.pace * dt;
            self.x += gap.clamp(-step, step);
            self.stride += (step * 0.2).max(dt * 11.);
            self.gait = (self.gait + dt / 0.1).min(1.);
        } else {
            self.x = self.goal;
            self.gait = (self.gait - dt / 0.12).max(0.);
            if self.gait == 0. {
                self.stride = 0.;
            }
        }

        let mut goal = self.act(dt, scene);
        if self.walking {
            // 不管为什么走，都侧着脸朝前。
            goal.yaw = gap.signum() * PROFILE;
        }
        self.raising = goal.hands_up || self.falling || scene.is_returning() || scene.is_lifting();
        let arms = if self.raising { 1. } else { 0. };
        self.arms += (arms - self.arms).clamp(-dt / 0.22, dt / 0.16);
        self.blink = (self.blink - dt).max(0.);
        self.smile = (self.smile - dt).max(0.);

        let ground = scene.footing(self.x);
        if self.falling {
            self.lift_speed -= GRAVITY * dt;
            self.lift += self.lift_speed * dt;
            if self.lift <= ground {
                (self.lift, self.lift_speed) = (ground, 0.);
                self.falling = false;
                // 落地时膝盖一弯。
                self.crouch.speed += 90.;
            }
        } else {
            spring(&mut self.lift, &mut self.lift_speed, ground, 260., 32., dt);
        }
        spring(&mut self.lean, &mut self.lean_speed, 0., 130., 5.5, dt);
        self.lean = self.lean.clamp(-MAX_LEAN, MAX_LEAN);

        self.yaw.follow(goal.yaw, 15., 0.82, dt);
        self.pitch.follow(goal.pitch, 15., 0.85, dt);
        self.tilt.follow(goal.tilt, 13., 0.6, dt);
        self.bend.follow(goal.bend, 11., 0.85, dt);
        self.crouch.follow(goal.crouch, 14., 0.75, dt);
        // 火苗往上飘：头歪过去时它留在原处，转头时被甩在后面。
        let trail = -self.yaw.speed * 0.035 - self.bones().tilt * 0.45;
        self.flame.follow(trail.clamp(-0.35, 0.35), 13., 0.45, dt);
        self.move_hands(goal, dt, scene);

        if self.act.is_some() || scene.carried_count() > 0 {
            let picking = self.act.filter(|time| (PICKING..TOSS).contains(time));
            let in_hand = picking.is_some_and(|time| (GRAB..STOW).contains(&bend_at(time).1));
            let fresh = if in_hand { HANDFUL } else { 0 };
            let hand = self.hand(self.side());
            let bundle = self.bundle();
            let floor = scene.floor();
            scene.carry(
                dt,
                self.in_window(hand, floor),
                self.in_window(bundle, floor),
                fresh,
            );
        }
    }

    /// 推进表演，触发眨眼、捡起、抛出这些一次性的事，返回此刻的目标姿势。
    fn act(&mut self, dt: f32, scene: &mut Scene) -> Goal {
        let Some(before) = self.act else {
            return Goal::default();
        };
        let now = before + dt;
        let passed = |at: f32| before < at && at <= now;
        if BLINKS.into_iter().any(passed) {
            self.blink = BLINK;
        }
        if (0..BENDS).any(|turn| passed(PICKING + turn as f32 * LEG + WALK + GRAB)) {
            let hand = self.in_window(self.hand(self.side()), scene.floor());
            for _ in 0..HANDFUL {
                scene.pick(hand, 22.);
            }
        }
        if passed(TOSS + THROW) {
            scene.toss();
            self.smile = 1.3;
            // 抛的时候跟着蹦一下。
            self.lift_speed += 190.;
        }
        if now >= self.until {
            self.act = None;
            self.rounds += u32::from(self.until == CURTAIN);
            return Goal::default();
        }
        self.act = Some(now);
        if (PICKING..TOSS).contains(&now) {
            let (turn, since) = bend_at(now);
            self.goal = self.start + STOPS[turn] * self.flip();
            // 走路的时间固定，远的地方走快些，到了正好弯腰。
            self.pace = (self.goal - self.x).abs() / (-since - 0.06).max(0.1);
        }
        goal(now, self.flip())
    }

    fn flip(&self) -> f32 {
        if self.rounds.is_multiple_of(2) {
            1.
        } else {
            -1.
        }
    }

    fn move_hands(&mut self, goal: Goal, dt: f32, scene: &Scene) {
        let bones = self.bones();
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let rest = hanging(&bones, side);
            let target = if goal.reach == side {
                // 伸到那一侧的字面上，山坡低就伸得低一些。
                let x = side * 15.;
                let drop = self.lift - scene.height_at_narrow(self.x + x);
                (x, drop.clamp(-9., 7.) - 1.)
            } else if goal.holding && side != self.side() {
                (bones.shoulder.0 + side * 11.5, bones.shoulder.1 + 0.5)
            } else {
                rest
            };
            let hand = &mut self.hands[i];
            hand[0].follow(target.0 - rest.0, 17., 0.85, dt);
            hand[1].follow(target.1 - rest.1, 17., 0.85, dt);
        }
    }

    /// 手此刻在哪，够不着时停在手臂最长处。
    fn hand(&self, side: f32) -> Spot {
        let bones = self.bones();
        let rest = hanging(&bones, side);
        let hand = self.hands[usize::from(side > 0.)];
        let shoulder = bones.shoulder;
        let arm = (
            rest.0 + hand[0].value - shoulder.0,
            rest.1 + hand[1].value - shoulder.1,
        );
        let share = (REACH / arm.0.hypot(arm.1).max(0.001)).min(1.);
        (shoulder.0 + arm.0 * share, shoulder.1 + arm.1 * share)
    }

    /// 正在捡字的是哪一边；抛的时候沿用最后一次的。
    fn side(&self) -> f32 {
        let turn = self.act.map_or(0, |time| bend_at(time).0);
        SIDES[turn] * self.flip()
    }

    /// 捡来的字托在另一只手上；举手时跟着送到头顶。
    fn bundle(&self) -> Spot {
        let side = -self.side();
        let hand = self.hand(side);
        let up = self.raised();
        (
            (hand.0 + side * 5.) * (1. - up),
            mix(hand.1 - 6., -(HEIGHT + 4.), up),
        )
    }

    fn raised(&self) -> f32 {
        ease_in_out(self.arms)
    }

    fn bones(&self) -> Bones {
        let bend = self.bend.value;
        // 弯腰时屁股往反方向坐，重心才稳。
        let hip = (-bend * 1.8, -HIP + self.crouch.value);
        let along = |from: Spot, angle: f32, length: f32| {
            (from.0 + angle.sin() * length, from.1 - angle.cos() * length)
        };
        let neck = along(hip, bend, TORSO);
        // 头比身子弯得少，好看清前面。
        let tilt = bend * 0.55 + self.tilt.value;
        Bones {
            hip,
            neck,
            shoulder: along(hip, bend, TORSO - 3.),
            head: along(neck, tilt, HEAD_UP),
            tilt,
        }
    }

    /// 身上某一点在窗口里的位置。
    fn in_window(&self, at: Spot, floor: f32) -> Spot {
        let (sin, cos) = self.lean.sin_cos();
        (
            self.x + at.0 * cos - at.1 * sin,
            floor - self.lift + 1. + at.0 * sin + at.1 * cos,
        )
    }

    pub fn is_active(&self) -> bool {
        self.act.is_some()
            || self.falling
            || self.walking
            || self.gait > 0.
            || self.raising
            || self.arms > 0.
            || self.blink > 0.
            || self.smile > 0.
            || self.lean != 0.
            || self.lift_speed != 0.
            || !self.is_neutral()
    }

    fn is_neutral(&self) -> bool {
        let face = [self.yaw, self.pitch, self.tilt, self.flame];
        let body = [self.bend, self.crouch];
        let hands = self.hands.into_iter().flatten();
        let mut joints = face.into_iter().chain(body).chain(hands);
        joints.all(|joint| joint.is_still(0.))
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

    /// 先画身子和四肢，手里的字夹在身子和头之间，不会挡住脸。
    pub fn paint_body(&self, floor: f32, theme: &Theme, canvas: &mut Canvas) {
        self.paint_limbs(&self.bones(), floor, theme.text, canvas);
    }

    /// 脚底位于 `(x, floor - lift)` 时的头。
    pub fn paint_head(&self, floor: f32, theme: &Theme, canvas: &mut Canvas) {
        let bones = self.bones();
        let at = self.in_window(bones.head, floor);
        self.paint_face(at, self.lean + bones.tilt, 1., theme, canvas);
    }

    /// 只画一个头，中心在 `at`，放大到 `scale` 倍。
    pub fn paint_face(&self, at: Spot, angle: f32, scale: f32, theme: &Theme, canvas: &mut Canvas) {
        let dark = theme.appearance == Appearance::Dark;
        let (body, rim, eyes): (Hsla, Hsla, Hsla) = if dark {
            (theme.text, rgb(0x8E8E93).into(), theme.background)
        } else {
            (
                rgb(0x000000).into(),
                rgb(0xA1A1A6).into(),
                rgb(0xFFFFFF).into(),
            )
        };
        // 以下巴为轴，把火苗推歪；扭头时脸侧过去，整个头略微收窄。
        let chin = (940. - MIDDLE.1) * UNIT;
        let sway = self.flame.value;
        let sway = TransformationMatrix {
            rotation_scale: [[1., -sway], [0., 1.]],
            translation: [sway * chin, 0.],
        };
        let narrow = 1. - 0.07 * self.yaw.value.sin().abs();
        let head = TransformationMatrix::unit()
            .translate(offset(at.0, at.1))
            .rotate(radians(angle))
            .scale(size(scale, scale))
            .compose(sway);
        let mut layer = |name: &'static str, svg, art: (f32, f32), color: Hsla, place| {
            let art = Sprite {
                name: name.into(),
                svg,
                side: art.0 * UNIT,
                radius: art.1 * UNIT,
            };
            canvas.sprite(&art, place, color);
        };
        let whole = head.scale(size(narrow, 1.));
        layer("xhot/body", BODY_SVG, HEAD_ART, body, whole);
        layer("xhot/rim", RIM_SVG, HEAD_ART, rim, whole);
        let smiling = self.smile > 0.;
        let pair = if smiling {
            [
                ("xhot/smile-o", O_SMILE_SVG, (388., 103.)),
                ("xhot/smile-check", CHECK_SMILE_SVG, (636., 103.)),
            ]
        } else {
            [
                ("xhot/o", O_SVG, O_EYE),
                ("xhot/check", CHECK_SVG, CHECK_EYE),
            ]
        };
        for (name, svg, side) in pair {
            let eye = Eye::seen(side, self.yaw.value, self.pitch.value, narrow);
            let squash = if smiling { 1. } else { self.openness() };
            let place = head
                .translate(offset(eye.at.0, eye.at.1))
                .scale(size(eye.scale.0, eye.scale.1 * squash));
            layer(name, svg, EYE_ART, eyes.opacity(eye.opacity), place);
        }
    }

    fn paint_limbs(&self, bones: &Bones, floor: f32, color: Hsla, canvas: &mut Canvas) {
        let raised = self.raised();
        let swing = self.stride.sin() * 3.5 * self.gait;
        let mut lines = vec![vec![bones.neck, bones.hip]];
        for side in [-1., 1.] {
            let foot = (side * (3.8 - swing.abs() * 0.3) + swing * side, 0.);
            let knee = elbow(bones.hip, foot, HIP + 0.4, side);
            lines.push(vec![bones.hip, knee, foot]);
            // 举起时绕到火苗两旁。
            let shoulder = bones.shoulder;
            let hand = self.hand(side);
            let bent = elbow(shoulder, hand, 10.6, side);
            let up = |down: Spot, x: f32, y: f32| {
                (
                    mix(down.0, shoulder.0 + side * x, raised),
                    mix(down.1, shoulder.1 + y, raised),
                )
            };
            lines.push(vec![shoulder, up(bent, 15.5, -1.), up(hand, 19., -12.)]);
        }
        for line in lines {
            let points: Vec<Spot> = line
                .into_iter()
                .map(|at| self.in_window(at, floor))
                .collect();
            canvas.line(&points, LIMB, color);
        }
    }
}

/// 一只眼睛转过一定角度后，看上去在哪、多宽。
struct Eye {
    /// 相对头部图中心。
    at: Spot,
    scale: Spot,
    opacity: f32,
}

impl Eye {
    /// `x`、`wide` 是这只眼睛正脸时的横坐标和半宽，`narrow` 是头此刻收窄到几成。
    fn seen((x, wide): (f32, f32), yaw: f32, pitch: f32, narrow: f32) -> Self {
        let rest = ((x - FACE.0) / FACE_RADIUS).asin();
        let turned = rest + yaw;
        let depth = turned.cos() * pitch.cos();
        let scale = (turned.cos().max(0.05) / rest.cos(), pitch.cos());
        let (x, y) = (
            FACE_RADIUS * turned.sin() * pitch.cos(),
            FACE_RADIUS * pitch.sin(),
        );
        // 头不是正球，转多了眼睛会探出轮廓，往脸中间收到刚好放得下。
        let keep = {
            let (a, c) = (x.abs() / (CHEEK.0 * narrow), y.abs() / CHEEK.1);
            // 眼睛四角是圆的，按八成算。
            let b = 0.8 * wide * scale.0 / (CHEEK.0 * narrow);
            let d = 0.8 * EYE_TALL * scale.1 / CHEEK.1;
            // 解 (ka + b)² + (kc + d)² = INSIDE²
            let (p, q) = (a * a + c * c, a * b + c * d);
            let room = (INSIDE * INSIDE - b * b - d * d).max(0.);
            if p > 0. {
                (((q * q + p * room).sqrt() - q) / p).min(1.)
            } else {
                1.
            }
        };
        Self {
            at: (
                (FACE.0 + x * keep - MIDDLE.0) * UNIT,
                (FACE.1 + y * keep - MIDDLE.1) * UNIT,
            ),
            // 收进来的同时变窄，不和另一只眼睛叠在一起。
            scale: (scale.0 * keep, scale.1),
            // 转到侧面背后时淡出。
            opacity: ((depth - 0.1) / 0.2).clamp(0., 1.),
        }
    }
}

/// 手自然垂下时的位置。
fn hanging(bones: &Bones, side: f32) -> Spot {
    (bones.shoulder.0 + side * 6.5, bones.shoulder.1 + 7.5)
}

/// 两段一样长、总长 `length` 的肢体，关节朝 `side` 那边弯。
fn elbow(from: Spot, to: Spot, length: f32, side: f32) -> Spot {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let distance = dx.hypot(dy).max(0.001);
    let out = (length * length - distance * distance).max(0.).sqrt() / 2.;
    let normal = (dy / distance, -dx / distance);
    let sign = if normal.0 * side < 0. { -1. } else { 1. };
    (
        (from.0 + to.0) / 2. + normal.0 * out * sign,
        (from.1 + to.1) / 2. + normal.1 * out * sign,
    )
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
        let mut scene = Scene::settled(380., 720., 3, crate::i18n::Lang::Zh, 0);
        let mut xhot = Xhot::default();
        rest(&mut scene, &mut xhot);
        (scene, xhot)
    }

    fn rest(scene: &mut Scene, xhot: &mut Xhot) {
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
    fn drops_in_ahead_of_the_letters() {
        let mut scene = Scene::new(380., 720., 3);
        let mut xhot = Xhot::default();
        scene.pour_in(crate::i18n::Lang::Zh, 0);
        xhot.drop_in(720.);
        let mut time = 0.;
        let (mut first, mut landed) = (None, None);
        while time < 12. && (scene.is_active() || xhot.is_active()) {
            scene.advance(FRAME, &HashMap::new());
            xhot.update(FRAME, 380., &mut scene);
            time += FRAME;
            if scene.letter_count() > 0 {
                first.get_or_insert(time);
            }
            if !xhot.falling {
                landed.get_or_insert(time);
            }
        }
        let first = first.unwrap();
        assert!((first - 0.25).abs() < 0.03, "第一个字在 {first} 秒出现");
        assert!(landed.unwrap() < 0.8);
        assert!((xhot.lift() - scene.footing(xhot.x())).abs() < 0.1);
    }

    #[test]
    fn every_gesture_ends() {
        let (mut scene, mut xhot) = stage();
        xhot.blink = BLINK;
        assert!(xhot.is_active());
        rest(&mut scene, &mut xhot);
        xhot.smile();
        rest(&mut scene, &mut xhot);
        for _ in 0..30 {
            xhot.shake(3.);
            xhot.update(FRAME, 380., &mut scene);
            assert!(xhot.lean.abs() <= MAX_LEAN);
        }
        rest(&mut scene, &mut xhot);
        assert_eq!(xhot.lean, 0.);
    }

    #[test]
    fn raises_hands_while_letters_return() {
        let (mut scene, mut xhot) = stage();
        scene.undo(1, "撤销");
        let mut highest: f32 = 0.;
        while scene.is_returning() {
            scene.advance(FRAME, &HashMap::new());
            xhot.update(FRAME, 380., &mut scene);
            highest = highest.max(xhot.arms);
        }
        assert_eq!(highest, 1.);
    }

    #[test]
    fn raises_hands_while_letters_are_lifted() {
        let (mut scene, mut xhot) = stage();
        scene.lift(1, 0..0, 2, "举起".chars().enumerate(), (190., 400.));
        for _ in 0..30 {
            scene.advance(FRAME, &HashMap::new());
            xhot.update(FRAME, 380., &mut scene);
        }
        assert_eq!(xhot.arms, 1.);
        while scene.is_active() {
            scene.advance(FRAME, &HashMap::new());
            xhot.update(FRAME, 380., &mut scene);
        }
        rest(&mut scene, &mut xhot);
        assert_eq!(xhot.arms, 0.);
    }

    #[test]
    fn eyes_close_and_reopen() {
        let mut xhot = Xhot::default();
        assert_eq!(xhot.openness(), 1.);
        xhot.blink = BLINK / 2.;
        assert!(xhot.openness() < 0.2);
    }

    #[test]
    fn a_whole_performance_picks_letters_and_throws_them_back() {
        let (mut scene, mut xhot) = stage();
        let count = scene.letter_count();
        for _ in 0..2 {
            xhot.perform(true);
            let (mut most, mut left, mut right) = (0, 0f32, 0f32);
            let (home, mut near, mut far) = (xhot.x(), f32::MAX, f32::MIN);
            let mut time = 0.;
            let (mut walked, mut sideways) = (0, 0);
            while xhot.is_performing() {
                scene.advance(FRAME, &HashMap::new());
                let before = xhot.x();
                xhot.update(FRAME, 380., &mut scene);
                time += FRAME;
                let step = xhot.x() - before;
                if step.abs() > 0.3 {
                    walked += 1;
                    // 刚起步的几帧还在转头。
                    sideways += usize::from(xhot.yaw.value * step.signum() > 0.75);
                }
                most = most.max(scene.carried_count());
                left = left.min(xhot.yaw.value);
                right = right.max(xhot.yaw.value);
                (near, far) = (near.min(xhot.x()), far.max(xhot.x()));
                assert_eq!(scene.letter_count() + scene.carried_count(), count);
            }
            assert!((time - CURTAIN).abs() < 0.1);
            assert!(
                sideways * 10 >= walked * 9,
                "走 {walked} 帧，侧脸 {sideways} 帧"
            );
            assert!(most >= 6, "只捡到 {most} 个");
            assert!(far - near > 80., "只走了 {near} 到 {far}");
            assert!((xhot.x() - home).abs() < 1., "应回到出发点");
            assert!(left < -0.6 && right > 0.6, "扭头 {left} 到 {right}");
            assert_eq!(scene.carried_count(), 0);
            while scene.is_active() || xhot.is_active() {
                scene.advance(FRAME, &HashMap::new());
                xhot.update(FRAME, 380., &mut scene);
            }
            assert!(xhot.is_neutral());
        }
    }

    #[test]
    fn a_short_performance_only_looks_around() {
        let (mut scene, mut xhot) = stage();
        let (x, mut turned, mut time) = (xhot.x(), 0f32, 0.);
        xhot.perform(false);
        assert!(!xhot.is_working());
        while xhot.is_performing() {
            scene.advance(FRAME, &HashMap::new());
            xhot.update(FRAME, 380., &mut scene);
            turned = turned.max(xhot.yaw.value.abs());
            time += FRAME;
            assert_eq!((xhot.x(), scene.carried_count()), (x, 0));
        }
        assert!(turned > 0.6 && (time - PICKING).abs() < 0.1);
        rest(&mut scene, &mut xhot);
    }

    #[test]
    fn interrupting_at_any_moment_returns_every_letter() {
        for moment in [0.9, 3.6, 4.6, 6.5, 8.9, 11.7, TOSS + 0.2, TOSS + 1.] {
            let (mut scene, mut xhot) = stage();
            let count = scene.letter_count();
            xhot.perform(true);
            for _ in 0..(moment / FRAME) as usize {
                scene.advance(FRAME, &HashMap::new());
                xhot.update(FRAME, 380., &mut scene);
            }
            xhot.interrupt(&mut scene);
            assert!(!xhot.is_performing());
            assert_eq!(scene.letter_count(), count, "在第 {moment} 秒打断");
            for _ in 0..600 {
                scene.advance(FRAME, &HashMap::new());
                xhot.update(FRAME, 380., &mut scene);
            }
            assert!(
                !scene.is_active() && !xhot.is_active(),
                "第 {moment} 秒打断后没停下"
            );
        }
    }

    #[test]
    fn eyes_turn_like_a_face_on_a_ball() {
        let rest = Eye::seen(O_EYE, 0., 0., 1.);
        assert!((rest.at.0 - (O_EYE.0 - MIDDLE.0) * UNIT).abs() < 1e-3);
        assert!((rest.scale.0 - 1.).abs() < 1e-3);
        // 向右看：两眼都右移，远的那只更窄。
        let near = Eye::seen(O_EYE, 0.7, 0., 1.);
        let far = Eye::seen(CHECK_EYE, 0.7, 0., 1.);
        assert!(near.at.0 > rest.at.0 && far.scale.0 < near.scale.0);
        assert!(Eye::seen(CHECK_EYE, 1.4, 0., 1.).opacity == 0.);
    }

    #[test]
    fn eyes_stay_inside_the_head() {
        for step in 0..400 {
            let yaw = (step % 20) as f32 * 0.12 - 1.14;
            let pitch = (step / 20) as f32 * 0.05 - 0.45;
            for side in [O_EYE, CHECK_EYE] {
                let eye = Eye::seen(side, yaw, pitch, 0.94);
                let out = (eye.at.0 / UNIT + MIDDLE.0 - FACE.0).abs() + 0.8 * side.1 * eye.scale.0;
                let down =
                    (eye.at.1 / UNIT + MIDDLE.1 - FACE.1).abs() + 0.8 * EYE_TALL * eye.scale.1;
                let edge = (out / (CHEEK.0 * 0.94)).hypot(down / CHEEK.1);
                assert!(edge < INSIDE + 1e-3, "yaw {yaw} pitch {pitch} 到了 {edge}");
            }
        }
    }
}
