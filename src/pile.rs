//! 字母山的物理：字掉落、碰撞、堆积、静止。坐标单位是像素，y 向下。

use std::collections::VecDeque;

use rapier2d::prelude::*;

/// 山上最多保留多少个字。
pub const MAX_LETTERS: usize = 600;

const STEP: f32 = 1. / 60.;
/// 一帧最多补几步。卡顿后宁可慢一点，也不追帧追到更卡。
const MAX_STEPS_PER_FRAME: u32 = 2;
const GRAVITY: f32 = 1600.;
const WALL: f32 = 50.;

/// 要放进山里的一个字。
#[derive(Clone, Copy, Debug)]
pub struct NewLetter {
    /// 调用方自己的字形编号，原样带回。
    pub glyph: usize,
    /// 中心点。
    pub center: (f32, f32),
    pub size: (f32, f32),
    pub velocity: (f32, f32),
    pub spin: f32,
}

/// 这一刻某个字该画在哪。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub glyph: usize,
    pub center: (f32, f32),
    pub size: (f32, f32),
    /// 弧度，顺时针为正。
    pub angle: f32,
}

struct Letter {
    body: RigidBodyHandle,
    glyph: usize,
    size: (f32, f32),
    /// 上一步的位置，供两步之间插值。
    previous: (f32, f32, f32),
}

pub struct Pile {
    world: PhysicsWorld,
    letters: VecDeque<Letter>,
    pending_time: f32,
}

impl Pile {
    /// 左右是墙、底部是地面，上方敞开。
    pub fn new(width: f32, height: f32) -> Self {
        let mut world = PhysicsWorld::new();
        world.gravity = Vector::new(0., GRAVITY);
        world.integration_parameters.dt = STEP;
        world.integration_parameters.length_unit = 12.;
        let tall = height * 4.;
        for (x, y, hx, hy) in [
            (width / 2., height + WALL, width / 2. + WALL * 2., WALL),
            (-WALL, height - tall, WALL, tall + WALL),
            (width + WALL, height - tall, WALL, tall + WALL),
        ] {
            world.insert(
                RigidBodyBuilder::fixed().translation(Vector::new(x, y)),
                ColliderBuilder::cuboid(hx, hy).friction(0.9),
            );
        }
        Self {
            world,
            letters: VecDeque::new(),
            pending_time: 0.,
        }
    }

    /// 放进一个字。超过上限时移走最早的那个。
    pub fn push(&mut self, letter: NewLetter) {
        let (x, y) = letter.center;
        let (body, _) = self.world.insert(
            RigidBodyBuilder::dynamic()
                .translation(Vector::new(x, y))
                .linvel(Vector::new(letter.velocity.0, letter.velocity.1))
                .angvel(letter.spin)
                .angular_damping(0.6)
                .ccd_enabled(true),
            ColliderBuilder::cuboid(letter.size.0 / 2., letter.size.1 / 2.)
                .friction(0.8)
                .restitution(0.25),
        );
        self.letters.push_back(Letter {
            body,
            glyph: letter.glyph,
            size: letter.size,
            previous: (x, y, 0.),
        });
        while self.letters.len() > MAX_LETTERS {
            if let Some(oldest) = self.letters.pop_front() {
                self.world.remove_body(oldest.body);
            }
        }
    }

    /// 推进 `elapsed` 秒，返回实际走了几步。
    pub fn advance(&mut self, elapsed: f32) -> u32 {
        self.pending_time =
            (self.pending_time + elapsed.max(0.)).min(STEP * MAX_STEPS_PER_FRAME as f32);
        let mut steps = 0;
        // 留一点余量，避免浮点误差让 60 Hz 屏上某帧走 0 步、下一帧走 2 步。
        while self.pending_time >= STEP * 0.999 {
            for letter in &mut self.letters {
                letter.previous = pose(&self.world, letter.body);
            }
            self.world.step();
            self.pending_time = (self.pending_time - STEP).max(0.);
            steps += 1;
        }
        steps
    }

    /// 所有字都静止了，不必再逐帧重绘。
    pub fn is_settled(&self) -> bool {
        self.letters
            .iter()
            .all(|letter| self.world.bodies[letter.body].is_sleeping())
    }

    pub fn len(&self) -> usize {
        self.letters.len()
    }

    pub fn is_empty(&self) -> bool {
        self.letters.is_empty()
    }

    /// 每个字当前的位置，已在两个物理步之间插值，高刷屏上也平滑。
    pub fn letters(&self) -> impl Iterator<Item = Placed> + '_ {
        let t = (self.pending_time / STEP).clamp(0., 1.);
        self.letters.iter().map(move |letter| {
            let now = pose(&self.world, letter.body);
            let was = letter.previous;
            let settled = self.world.bodies[letter.body].is_sleeping();
            let mix = |a: f32, b: f32| if settled { b } else { a + (b - a) * t };
            Placed {
                glyph: letter.glyph,
                center: (mix(was.0, now.0), mix(was.1, now.1)),
                size: letter.size,
                angle: if settled {
                    now.2
                } else {
                    was.2 + shortest_turn(was.2, now.2) * t
                },
            }
        })
    }

    /// 山顶的 y 坐标；没有字时为 `None`。
    pub fn top(&self) -> Option<f32> {
        self.letters()
            .map(|letter| letter.center.1 - letter.size.1 / 2.)
            .min_by(f32::total_cmp)
    }
}

fn pose(world: &PhysicsWorld, body: RigidBodyHandle) -> (f32, f32, f32) {
    let body = &world.bodies[body];
    let at = body.translation();
    (at.x, at.y, body.rotation().angle())
}

/// 从 `from` 转到 `to` 的最短角度，跨过 ±π 时不会倒转一整圈。
fn shortest_turn(from: f32, to: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (to - from + PI).rem_euclid(TAU) - PI
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f32 = 380.;
    const H: f32 = 720.;

    fn letter(i: usize) -> NewLetter {
        NewLetter {
            glyph: i,
            center: (W / 2. + (i % 9) as f32 * 14. - 56., -((i / 9) as f32) * 14.),
            size: (9., 10.),
            velocity: (0., 0.),
            spin: (i % 5) as f32 - 2.,
        }
    }

    fn settle(pile: &mut Pile, seconds: f32) -> bool {
        for _ in 0..(seconds / STEP) as u32 {
            pile.advance(STEP);
            if pile.is_settled() {
                return true;
            }
        }
        false
    }

    #[test]
    fn full_pile_settles_inside_the_window() {
        let mut pile = Pile::new(W, H);
        for i in 0..MAX_LETTERS {
            pile.push(letter(i));
        }
        assert!(settle(&mut pile, 30.), "30 秒内应全部静止");
        for l in pile.letters() {
            assert!((0. ..=W).contains(&l.center.0), "{l:?} 越过左右边界");
            assert!(l.center.1 <= H, "{l:?} 掉出地面");
        }
        assert!(pile.top().unwrap() > H / 2., "山不应超过半个窗口");
    }

    #[test]
    fn oldest_letter_leaves_when_full() {
        let mut pile = Pile::new(W, H);
        for i in 0..MAX_LETTERS + 3 {
            pile.push(letter(i));
        }
        assert_eq!(pile.len(), MAX_LETTERS);
        assert_eq!(pile.letters().next().unwrap().glyph, 3);
    }

    #[test]
    fn long_stall_does_not_pile_up_steps() {
        let mut pile = Pile::new(W, H);
        pile.push(letter(0));
        assert_eq!(pile.advance(5.), MAX_STEPS_PER_FRAME);
        assert_eq!(pile.advance(0.), 0);
    }

    #[test]
    fn turn_takes_the_short_way() {
        assert!((shortest_turn(3.1, -3.1) - 0.0832).abs() < 1e-3);
        assert!((shortest_turn(-3.1, 3.1) + 0.0832).abs() < 1e-3);
    }
}
