//! 文字山的物理：字掉落、碰撞、堆积、静止，以及鼠标搅动。
//!
//! 坐标单位是像素，x 从左墙算起，y 向下、地面为 0，所以山上的 y 都是负数。
//! 这样窗口高度变化时不用挪动任何东西。

use std::collections::VecDeque;

use rapier2d::prelude::*;

/// 山上最多保留多少个字。
pub const MAX_LETTERS: usize = 600;

const STEP: f32 = 1. / 60.;
/// 一帧最多补几步。卡顿后宁可慢一点，也不追帧追到更卡。
const MAX_STEPS_PER_FRAME: u32 = 2;
pub const GRAVITY: f32 = 1600.;
const WALL: f32 = 50.;
/// 墙的高度，高过任何显示器。
const WALL_HEIGHT: f32 = 8000.;
/// 刚松手的字先不与其他字碰撞，免得同一行的字互相卡住。
const FREE_FALL: f32 = 0.3;
/// 抛上去的字最多飞多久，之后一定恢复碰撞。
const MAX_RISE: f32 = 1.2;
/// 被搅动或弹开的字最快多快。
const MAX_SPEED: f32 = 900.;

/// 棍子能带动多远的字。
const STICK_REACH: f32 = 26.;
/// 被带动的字跟上棍子速度的多少，以及同时向上扬起多少。
const STICK_DRAG: f32 = 0.7;
const STICK_LIFT: f32 = 0.7;
/// 棍子追鼠标的最高速度。再快就会从字之间跳过去。
const STICK_SPEED: f32 = 1500.;
/// 鼠标停下多久后抽走棍子，让字落回去。
const STICK_IDLE: f32 = 0.12;
/// 被掀起的字受到的向中间的拉力，在墙边最大。没有它，搅几下字就全堆到两侧了。
const GATHER: f32 = 1300.;
/// 快过这个速度才算被掀起，静止的字不受影响。
const LOOSE_SPEED: f32 = 45.;
const BURST_RADIUS: f32 = 75.;
const BURST_SPEED: f32 = 620.;

const FIXED: Group = Group::GROUP_1;
const RESTING: Group = Group::GROUP_2;
const FALLING: Group = Group::GROUP_3;

/// 这个字来自哪条任务的第几个字，撤销时据此找回。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Owner {
    pub task: u64,
    pub index: usize,
}

/// 要放进山里的一个字。
#[derive(Clone, Copy, Debug)]
pub struct NewLetter {
    /// 调用方自己的字形编号，原样带回。
    pub glyph: usize,
    pub owner: Option<Owner>,
    /// 中心点。
    pub center: (f32, f32),
    pub angle: f32,
    pub size: (f32, f32),
    pub velocity: (f32, f32),
    pub spin: f32,
}

/// 这一刻某个字该画在哪。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub glyph: usize,
    pub center: (f32, f32),
    /// 弧度，顺时针为正。
    pub angle: f32,
    /// 放进来多少秒了。
    pub age: f32,
}

struct Letter {
    body: RigidBodyHandle,
    collider: ColliderHandle,
    glyph: usize,
    owner: Option<Owner>,
    size: (f32, f32),
    /// 上一步的位置，供两步之间插值。
    previous: (f32, f32, f32),
    age: f32,
    falling: bool,
    /// 被往上抛出去的，要等它落下来才参与碰撞。
    thrown: bool,
}

/// 跟着鼠标拨动文字的棍子。
///
/// 不做成刚体：刚体会把力一路传过去，贴地一划，整座山都被推到墙边。
#[derive(Default)]
struct Stick {
    at: (f32, f32),
    /// 鼠标的位置；`None` 表示棍子已抽走。
    target: Option<(f32, f32)>,
    idle: f32,
}

pub struct Pile {
    world: PhysicsWorld,
    letters: VecDeque<Letter>,
    right_wall: RigidBodyHandle,
    width: f32,
    stick: Stick,
    pending_time: f32,
}

impl Pile {
    /// 左右是墙、底部是地面，上方敞开。
    pub fn new(width: f32) -> Self {
        let mut world = PhysicsWorld::new();
        world.gravity = Vector::new(0., GRAVITY);
        world.integration_parameters.dt = STEP;
        world.integration_parameters.length_unit = 12.;
        let mut fixed = |x, y, half_width, half_height| {
            let (body, _) = world.insert(
                RigidBodyBuilder::fixed().translation(Vector::new(x, y)),
                ColliderBuilder::cuboid(half_width, half_height)
                    .friction(0.9)
                    .collision_groups(groups(FIXED, RESTING | FALLING)),
            );
            body
        };
        // 地面做得足够宽，窗口拉宽时不用跟着改。
        fixed(0., WALL, 20000., WALL);
        fixed(-WALL, -WALL_HEIGHT / 2., WALL, WALL_HEIGHT);
        let right_wall = fixed(width + WALL, -WALL_HEIGHT / 2., WALL, WALL_HEIGHT);
        Self {
            world,
            letters: VecDeque::new(),
            right_wall,
            width,
            stick: Stick::default(),
            pending_time: 0.,
        }
    }

    /// 窗口宽度变了：挪右墙，墙外的字收回来，让山重新塌好。
    pub fn set_width(&mut self, width: f32) {
        if self.width == width {
            return;
        }
        self.width = width;
        let middle = Vector::new(width + WALL, -WALL_HEIGHT / 2.);
        self.world.bodies[self.right_wall].set_translation(middle, true);
        for letter in &self.letters {
            let half = letter.size.0.max(letter.size.1) / 2.;
            let body = &mut self.world.bodies[letter.body];
            let at = body.translation();
            let x = at.x.min(width - half).max(half);
            let y = at.y;
            body.set_translation(Vector::new(x, y), true);
        }
    }

    /// 放进一个字。`falls` 表示它是刚从列表里掉下来的。
    pub fn push(&mut self, letter: NewLetter, falls: bool) {
        let (x, y) = letter.center;
        // 标点太薄会卡进缝里抖动，给碰撞盒一个下限。
        let size = (letter.size.0.max(2.5), letter.size.1.max(2.5));
        let (body, collider) = self.world.insert(
            RigidBodyBuilder::dynamic()
                .translation(Vector::new(x, y))
                .rotation(letter.angle)
                .linvel(Vector::new(letter.velocity.0, letter.velocity.1))
                .angvel(letter.spin)
                .angular_damping(0.6)
                .ccd_enabled(true),
            ColliderBuilder::cuboid(size.0 / 2., size.1 / 2.)
                .friction(0.8)
                .restitution(0.25)
                .collision_groups(letter_groups(falls)),
        );
        self.letters.push_back(Letter {
            body,
            collider,
            glyph: letter.glyph,
            owner: letter.owner,
            size,
            previous: (x, y, letter.angle),
            age: 0.,
            falling: falls,
            thrown: letter.velocity.1 < -100.,
        });
    }

    /// 把捡走的字放回来：它早已缩到山里的字号，所以带着 `age`。
    pub fn push_aged(&mut self, letter: NewLetter, age: f32) {
        self.push(letter, true);
        if let Some(new) = self.letters.back_mut() {
            new.age = age;
        }
    }

    /// 取走最早的一个字。
    pub fn pop_oldest(&mut self) -> Option<Placed> {
        self.remove_at(0)
    }

    /// 取走某条任务还在山里的字，返回它们是第几个字、此刻在哪。
    pub fn take(&mut self, task: u64) -> Vec<(usize, Placed)> {
        let mut taken = Vec::new();
        let mut i = 0;
        while i < self.letters.len() {
            match self.letters[i].owner {
                Some(owner) if owner.task == task => {
                    taken.extend(self.remove_at(i).map(|placed| (owner.index, placed)));
                }
                _ => i += 1,
            }
        }
        taken
    }

    /// 捡走离 `at` 最近的一个静止的字，超出 `reach` 就捡不到。
    pub fn pick(&mut self, at: (f32, f32), reach: f32) -> Option<(Option<Owner>, Placed)> {
        let (i, _) = self
            .letters
            .iter()
            .enumerate()
            .filter(|(_, letter)| !letter.falling)
            .map(|(i, letter)| {
                let (x, y, _) = pose(&self.world, letter.body);
                (i, (x - at.0).hypot(y - at.1))
            })
            .filter(|(_, distance)| *distance < reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let owner = self.letters[i].owner;
        Some((owner, self.remove_at(i)?))
    }

    fn remove_at(&mut self, i: usize) -> Option<Placed> {
        let letter = self.letters.remove(i)?;
        let (x, y, angle) = pose(&self.world, letter.body);
        self.world.remove_body(letter.body);
        // 压在它上面的字要立刻叫醒，否则外面会以为山还静止着，不再推进。
        self.wake_near((x, y), 30.);
        Some(Placed {
            glyph: letter.glyph,
            center: (x, y),
            angle,
            age: letter.age,
        })
    }

    /// 鼠标移到了 `at`，像棍子一样拨开沿途的字。
    pub fn stir(&mut self, at: (f32, f32)) {
        if self.stick.target.is_none() {
            // 从别处进来时直接出现在入口，不能把来路上的字都扫一遍。
            self.stick.at = at;
        }
        self.stick.target = Some(at);
        self.stick.idle = 0.;
    }

    /// 鼠标离开了山。
    pub fn stop_stirring(&mut self) {
        self.stick.target = None;
    }

    fn wake_near(&mut self, at: (f32, f32), radius: f32) {
        for letter in &self.letters {
            let (x, y, _) = pose(&self.world, letter.body);
            if (x - at.0).hypot(y - at.1) < radius {
                self.world.bodies[letter.body].wake_up(true);
            }
        }
    }

    /// 在 `at` 按了一下，附近的字向外弹开。返回碰到了几个字。
    pub fn burst(&mut self, at: (f32, f32)) -> usize {
        let mut hit = 0;
        for (i, letter) in self.letters.iter().enumerate() {
            let (x, y, _) = pose(&self.world, letter.body);
            let (dx, dy) = (x - at.0, y - at.1);
            let distance = dx.hypot(dy);
            if distance >= BURST_RADIUS {
                continue;
            }
            hit += 1;
            let force = BURST_SPEED * (1. - distance / BURST_RADIUS);
            let away = 1. / distance.max(1.);
            let body = &mut self.world.bodies[letter.body];
            // 往下的字会被地面挡住，整体再加一点向上的力才弹得起来。
            let push = Vector::new(dx * away * force, dy * away * force - force * 0.6);
            let velocity = body.linvel() + push;
            body.set_linvel(velocity, true);
            body.set_angvel((i % 7) as f32 * 3. - 9., true);
        }
        hit
    }

    /// 推进 `elapsed` 秒，返回实际走了几步。
    pub fn advance(&mut self, elapsed: f32) -> u32 {
        // 都静止时不必空算；XHot 做闲时动作期间，山大多是静止的。
        if self.is_settled() {
            self.pending_time = 0.;
            return 0;
        }
        self.pending_time =
            (self.pending_time + elapsed.max(0.)).min(STEP * MAX_STEPS_PER_FRAME as f32);
        let mut steps = 0;
        // 留一点余量，避免浮点误差让 60 Hz 屏上某帧走 0 步、下一帧走 2 步。
        while self.pending_time >= STEP * 0.999 {
            self.step();
            self.pending_time = (self.pending_time - STEP).max(0.);
            steps += 1;
        }
        steps
    }

    fn step(&mut self) {
        self.move_stick();
        for letter in &mut self.letters {
            letter.previous = pose(&self.world, letter.body);
            letter.age += STEP;
            let rising = letter.thrown
                && letter.age < MAX_RISE
                && self.world.bodies[letter.body].linvel().y < 200.;
            if letter.falling && letter.age > FREE_FALL && !rising {
                letter.falling = false;
                self.world.colliders[letter.collider].set_collision_groups(letter_groups(false));
            }
        }
        self.world.step();
        for letter in &self.letters {
            let body = &mut self.world.bodies[letter.body];
            if body.is_sleeping() {
                continue;
            }
            // 正在下落的字不限速，只管住被搅起来的，免得飞出窗口。
            let velocity = body.linvel();
            let loose = !letter.falling && velocity.x.hypot(velocity.y) > LOOSE_SPEED;
            let gather = if loose {
                (1. - body.translation().x / self.width * 2.) * GATHER * STEP
            } else {
                0.
            };
            let up = velocity.y.max(-MAX_SPEED);
            let side = (velocity.x + gather).clamp(-MAX_SPEED, MAX_SPEED);
            if up != velocity.y || side != velocity.x {
                body.set_linvel(Vector::new(side, up), false);
            }
            // 挤得太狠时可能穿过墙或地面，拉回来。
            let at = body.translation();
            let inside = (at.x.clamp(0., self.width), at.y.min(0.));
            if inside != (at.x, at.y) {
                body.set_translation(Vector::new(inside.0, inside.1), true);
            }
        }
    }

    fn move_stick(&mut self) {
        let Some(target) = self.stick.target else {
            return;
        };
        self.stick.idle += STEP;
        if self.stick.idle > STICK_IDLE {
            self.stop_stirring();
            return;
        }
        let at = self.stick.at;
        let (dx, dy) = (target.0 - at.0, target.1 - at.1);
        let share = (STICK_SPEED * STEP / dx.hypot(dy).max(0.001)).min(1.);
        if share < 1. {
            // 还没追上鼠标，不算停下。
            self.stick.idle = 0.;
        }
        let step = (dx * share, dy * share);
        self.stick.at = (at.0 + step.0, at.1 + step.1);
        let speed = step.0.hypot(step.1) / STEP;
        if speed < 1. {
            return;
        }
        // 一步可能跨过好几个字，按离这段路的距离算，不会漏掉中间的。
        let length = step.0 * step.0 + step.1 * step.1;
        for (i, letter) in self.letters.iter().enumerate() {
            let (x, y, _) = pose(&self.world, letter.body);
            let along = (((x - at.0) * step.0 + (y - at.1) * step.1) / length).clamp(0., 1.);
            let away = (x - at.0 - step.0 * along, y - at.1 - step.1 * along);
            let distance = away.0.hypot(away.1);
            if distance >= STICK_REACH || letter.falling {
                continue;
            }
            let near = 1. - distance / STICK_REACH;
            let goal = Vector::new(
                step.0 / STEP * STICK_DRAG,
                step.1 / STEP * STICK_DRAG - speed * STICK_LIFT,
            );
            let body = &mut self.world.bodies[letter.body];
            let velocity = body.linvel();
            body.set_linvel(velocity + (goal - velocity) * near * 0.8, true);
            let spin = body.angvel() + near * speed * 0.006 * if i % 2 == 0 { 1. } else { -1. };
            body.set_angvel(spin.clamp(-18., 18.), true);
        }
    }

    /// 所有字都静止了，不必再逐帧重绘。
    pub fn is_settled(&self) -> bool {
        self.stick.target.is_none()
            && self
                .letters
                .iter()
                .all(|letter| self.world.bodies[letter.body].is_sleeping())
    }

    /// 是否还有刚松手、没落到山上的字。
    pub fn has_falling(&self) -> bool {
        self.letters.iter().any(|letter| letter.falling)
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
                angle: if settled {
                    now.2
                } else {
                    was.2 + shortest_turn(was.2, now.2) * t
                },
                age: letter.age,
            }
        })
    }

    /// 没在飞的字：横坐标、半宽、顶边的高度。
    fn resting(&self) -> impl Iterator<Item = (f32, f32, f32)> + '_ {
        self.letters.iter().filter_map(|letter| {
            let body = &self.world.bodies[letter.body];
            let (at, velocity) = (body.translation(), body.linvel());
            let resting = !letter.falling && velocity.x.hypot(velocity.y) < 150.;
            resting.then_some((at.x, letter.size.0 / 2., letter.size.1 / 2. - at.y))
        })
    }

    /// `x` 两侧 `reach` 以内，山有多高。正在飞的字不算。
    pub fn height_at(&self, x: f32, reach: f32) -> f32 {
        self.resting()
            .filter(|(at, half, _)| (at - x).abs() < reach + half)
            .fold(0., |height, (_, _, top)| height.max(top))
    }

    /// 山最高处的横坐标和高度，按 `reach` 半径取平整的地方。
    pub fn peak(&self, reach: f32) -> (f32, f32) {
        let steps = (self.width / 12.).max(1.) as usize;
        let gap = self.width / steps as f32;
        // 每帧要用好几次，所以每个字只看一遍，记到它够得着的几处。
        let mut heights = vec![0f32; steps + 1];
        for (at, half, top) in self.resting() {
            let first = ((at - reach - half) / gap).max(0.).ceil() as usize;
            let last = ((at + reach + half) / gap).max(0.) as usize;
            for height in heights.iter_mut().take(last + 1).skip(first) {
                *height = height.max(top);
            }
        }
        heights
            .into_iter()
            .enumerate()
            .map(|(i, height)| (i as f32 * gap, height))
            .filter(|(x, _)| (reach * 2.0..=self.width - reach * 2.).contains(x))
            // 一样高时取靠中间的。
            .max_by(|a, b| {
                let score = |p: &(f32, f32)| p.1 - (p.0 - self.width / 2.).abs() * 0.05;
                score(a).total_cmp(&score(b))
            })
            .unwrap_or((self.width / 2., 0.))
    }
}

fn groups(member: Group, with: Group) -> InteractionGroups {
    InteractionGroups::new(member, with, InteractionTestMode::And)
}

fn letter_groups(falling: bool) -> InteractionGroups {
    if falling {
        groups(FALLING, FIXED)
    } else {
        groups(RESTING, FIXED | RESTING)
    }
}

fn pose(world: &PhysicsWorld, body: RigidBodyHandle) -> (f32, f32, f32) {
    let body = &world.bodies[body];
    let at = body.translation();
    (at.x, at.y, body.rotation().angle())
}

/// 从 `from` 转到 `to` 的最短角度，跨过 ±π 时不会倒转一整圈。
pub fn shortest_turn(from: f32, to: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (to - from + PI).rem_euclid(TAU) - PI
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f32 = 380.;

    fn letter(i: usize) -> NewLetter {
        NewLetter {
            glyph: i,
            owner: Some(Owner {
                task: (i / 10) as u64,
                index: i % 10,
            }),
            center: (
                W / 2. + (i % 20) as f32 * 14. - 133.,
                -10. - (i / 20) as f32 * 13.,
            ),
            angle: 0.,
            size: (9., 10.),
            velocity: (0., 0.),
            spin: 0.,
        }
    }

    fn pile(count: usize) -> Pile {
        let mut pile = Pile::new(W);
        for i in 0..count {
            pile.push(letter(i), false);
        }
        assert!(settle(&mut pile, 20.), "20 秒内应全部静止");
        pile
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

    fn assert_inside(pile: &Pile, width: f32) {
        for l in pile.letters() {
            assert!((0. ..=width).contains(&l.center.0), "{l:?} 越过左右边界");
            assert!(l.center.1 <= 0., "{l:?} 掉出地面");
        }
    }

    #[test]
    fn full_pile_settles_inside_the_window() {
        let pile = pile(MAX_LETTERS);
        assert_inside(&pile, W);
        assert!(pile.peak(10.).1 < 360., "山不应超过半个窗口");
    }

    #[test]
    fn the_peak_is_the_highest_spot() {
        let pile = pile(300);
        let (x, height) = pile.peak(14.);
        assert!((height - pile.height_at(x, 14.)).abs() < 0.01);
        let highest = pile.height_at(W / 2., W);
        assert!(height > highest - 10., "山顶 {height}，最高的字 {highest}");
    }

    #[test]
    fn letters_of_one_task_can_be_taken_back() {
        let mut pile = pile(100);
        let mut taken: Vec<usize> = pile.take(3).into_iter().map(|(i, _)| i).collect();
        taken.sort_unstable();
        assert_eq!(taken, (0..10).collect::<Vec<_>>());
        assert_eq!(pile.len(), 90);
        assert!(pile.take(3).is_empty());
        assert!(!pile.is_settled(), "抽走字后上面的应塌下来");
        assert!(settle(&mut pile, 20.));
    }

    #[test]
    fn stirring_moves_letters_then_settles() {
        let mut pile = pile(200);
        let before: Vec<Placed> = pile.letters().collect();
        // 贴着地面从左划到右，用时约半秒。
        for i in 0..30 {
            pile.stir((30. + i as f32 * 11., -20.));
            pile.advance(STEP);
        }
        assert!(!pile.is_settled());
        let moved = pile
            .letters()
            .zip(&before)
            .filter(|(now, was)| {
                (now.center.0 - was.center.0).hypot(now.center.1 - was.center.1) > 5.
            })
            .count();
        assert!(moved > 40, "只有 {moved} 个字被拨动");
        assert!(settle(&mut pile, 10.), "鼠标停住后应静止");
        assert_inside(&pile, W);
    }

    #[test]
    fn stays_a_mound_after_a_lot_of_stirring() {
        let mut pile = pile(250);
        for round in 0..8 {
            for i in 0..34 {
                let along = 20. + i as f32 * 10.;
                let x = if round % 2 == 0 { along } else { W - along };
                pile.stir((x, -18. - (i % 5) as f32 * 9.));
                pile.advance(STEP);
            }
        }
        assert!(settle(&mut pile, 20.));
        let edges = (pile.height_at(25., 14.) + pile.height_at(W - 25., 14.)) / 2.;
        let middle = pile.height_at(W / 2., 40.);
        assert!(middle > edges, "中间高 {middle}，两边高 {edges}");
    }

    #[test]
    fn faster_strokes_throw_letters_farther() {
        let thrown = |step: f32| {
            let mut pile = pile(150);
            let mut fastest: f32 = 0.;
            for i in 0..(300. / step) as usize {
                pile.stir((40. + i as f32 * step, -25.));
                pile.advance(STEP);
                for letter in &pile.letters {
                    let v = pile.world.bodies[letter.body].linvel();
                    fastest = fastest.max(v.x.hypot(v.y));
                }
            }
            fastest
        };
        let (fast, slow) = (thrown(22.), thrown(4.));
        assert!(fast > slow * 1.5, "快划 {fast}，慢划 {slow}");
    }

    #[test]
    fn bursting_stays_inside_and_settles() {
        let mut pile = pile(200);
        let mut highest: f32 = 0.;
        for i in 0..12 {
            assert!(pile.burst((60. + i as f32 * 22., -15.)) > 0);
            for _ in 0..10 {
                pile.advance(STEP);
                highest = pile.letters().fold(highest, |top, l| top.min(l.center.1));
            }
        }
        assert!(highest > -560., "字飞得太高：{highest}");
        assert!(settle(&mut pile, 20.));
        assert_inside(&pile, W);
    }

    #[test]
    fn shrinking_the_window_keeps_letters_inside() {
        let mut pile = Pile::new(700.);
        for i in 0..200 {
            let mut letter = letter(i);
            letter.center.0 = 20. + (i % 40) as f32 * 17.;
            letter.center.1 = -10. - (i / 40) as f32 * 13.;
            pile.push(letter, false);
        }
        settle(&mut pile, 20.);
        for width in (340..700).rev().step_by(12) {
            pile.set_width(width as f32);
            pile.advance(STEP);
        }
        pile.set_width(340.);
        assert!(settle(&mut pile, 30.));
        assert_inside(&pile, 340.);
    }

    #[test]
    fn long_stall_does_not_pile_up_steps() {
        let mut pile = Pile::new(W);
        pile.push(letter(0), true);
        assert_eq!(pile.advance(5.), MAX_STEPS_PER_FRAME);
        assert_eq!(pile.advance(0.), 0);
    }

    #[test]
    fn turn_takes_the_short_way() {
        assert!((shortest_turn(3.1, -3.1) - 0.0832).abs() < 1e-3);
        assert!((shortest_turn(-3.1, 3.1) + 0.0832).abs() < 1e-3);
    }
}
