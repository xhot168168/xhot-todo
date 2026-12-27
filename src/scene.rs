//! 完成、撤销、换语言时，每个字什么时候在哪。不依赖界面，可单测。
//!
//! 对外用窗口坐标（左上角为原点，y 向下）；物理部分的地面在窗口底边。

use std::collections::{HashMap, VecDeque};

use crate::glyph::{Glyph, GlyphFont};
use crate::heap::{self, Random};
use crate::i18n::Lang;
use crate::pile::{MAX_LETTERS, NewLetter, Owner, Pile, Placed, shortest_turn};

/// 列表里的字号，与界面一致。
pub const ROW_SIZE: f32 = 15.;
/// 山里的字号。
pub const PILE_SIZE: f32 = 13.;
/// 首次打开时山有多高。
const FIRST_HEIGHT: f32 = 110.;
/// 山最多占窗口高度的多少。
const MAX_SHARE: f32 = 0.25;
/// 从列表字号缩到山里字号用多久。
const SHRINK: f32 = 0.4;

/// 一个字接一个字松手，最多隔多久；字多时缩短，保证总时长。
const RELEASE_GAP: f32 = 0.022;
const RELEASE_TOTAL: f32 = 0.6;

/// 撤销：从山里升到半空用多久。
const RISE: f32 = 0.42;
/// 从第一个字到最后一个字，依次开始归位要多久。
const RETURN_TOTAL: f32 = 0.5;
const RETURN_GAP: f32 = 0.045;
/// 一个字从半空飞回列表用多久。
const RETURN: f32 = 0.42;

const GHOST: f32 = 0.35;
/// 换语言时每秒倒下多少个字。
const POUR_RATE: f32 = 220.;
/// 分批移走旧字时，两批之间隔多久。
const TRIM_GAP: f32 = 0.25;

type Point = (f32, f32);

/// 列表里一行标题的实际排版，每次绘制后更新。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// 每个字的落笔点横坐标，没显示出来的字都落在省略号处。
    pub pens: Vec<f32>,
    pub baseline: f32,
}

/// 要画的一个字。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    pub glyph: usize,
    pub center: Point,
    pub angle: f32,
    /// 字号。
    pub size: f32,
    pub opacity: f32,
}

/// 撤销时相邻两个字之间的细线。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thread {
    pub from: Point,
    pub to: Point,
    pub opacity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    center: Point,
    angle: f32,
    size: f32,
}

#[derive(Clone, Copy, Debug)]
enum Place {
    /// 在列表里，正常颜色。
    Home,
    /// 还在列表里，到点就松手。
    Holding { until: f32 },
    /// 不在列表里，那里留着灰色字。
    Gone,
    /// 正从山里飞回列表。
    Flying {
        from: Pose,
        hover: Point,
        start: f32,
        /// 离开半空、开始归位的时刻。
        leave: f32,
    },
}

#[derive(Clone, Debug)]
struct Letter {
    /// 空格和 emoji 没有轮廓，只变色，不移动。
    glyph: Option<usize>,
    place: Place,
}

struct Ghost {
    sprite: Sprite,
    age: f32,
}

/// 字形缓存。
struct Shapes {
    font: Option<GlyphFont>,
    glyphs: Vec<Glyph>,
    ids: HashMap<char, Option<usize>>,
}

impl Shapes {
    fn id(&mut self, ch: char) -> Option<usize> {
        if is_emoji(ch) {
            return None;
        }
        if let Some(id) = self.ids.get(&ch) {
            return *id;
        }
        let glyph = self
            .font
            .as_ref()
            .and_then(|font| font.glyphs(ch.encode_utf8(&mut [0; 4])).pop().flatten());
        let id = glyph.map(|glyph| {
            self.glyphs.push(glyph);
            self.glyphs.len() - 1
        });
        self.ids.insert(ch, id);
        id
    }

    /// 字号为 `size` 时笔画的宽高。
    fn extent(&self, glyph: usize, size: f32) -> Point {
        let glyph = &self.glyphs[glyph];
        (glyph.width * size, glyph.height * size)
    }
}

/// 完成一条、撤销一条都会改动的整个画面。
pub struct Scene {
    shapes: Shapes,
    pile: Pile,
    random: Random,
    width: f32,
    height: f32,
    now: f32,
    /// 正在播放动画的任务。
    shows: HashMap<u64, Vec<Letter>>,
    ghosts: Vec<Ghost>,
    /// 换语言后等着倒下来的字。
    pouring: VecDeque<usize>,
    pour_debt: f32,
    /// 还要等多久才能移走下一批。
    trim_wait: f32,
}

impl Scene {
    pub fn new(width: f32, height: f32, seed: u64) -> Self {
        Self {
            shapes: Shapes {
                font: GlyphFont::system(),
                glyphs: Vec::new(),
                ids: HashMap::new(),
            },
            pile: Pile::new(width),
            random: Random::new(seed),
            width,
            height,
            now: 0.,
            shows: HashMap::new(),
            ghosts: Vec::new(),
            pouring: VecDeque::new(),
            pour_debt: 0.,
            trim_wait: 0.,
        }
    }

    pub fn glyph(&self, id: usize) -> &Glyph {
        &self.shapes.glyphs[id]
    }

    /// 准备开场的山：`done` 是历史上完成过的总字数。
    ///
    /// 返回的闭包负责算到静止，几百个字要算一会儿，放到后台线程执行，
    /// 再把结果交给 [`Scene::arrive`]。
    pub fn prepare(&mut self, lang: Lang, done: usize) -> impl FnOnce() -> Pile + Send + use<> {
        let width = self.width;
        let letters = self.heap(lang, done);
        move || {
            let mut pile = Pile::new(width);
            for letter in letters {
                pile.push(letter, false);
            }
            // 摆放时已接近堆好的样子，通常两三秒内静止。
            for _ in 0..600 {
                if pile.is_settled() {
                    break;
                }
                pile.advance(1. / 60.);
            }
            pile
        }
    }

    /// 后台算好的山就位。等待期间可能已经有字掉下来，一并搬过去。
    pub fn arrive(&mut self, mut pile: Pile) {
        pile.set_width(self.width);
        let early = std::mem::replace(&mut self.pile, pile);
        self.pile.absorb(early);
    }

    fn heap(&mut self, lang: Lang, done: usize) -> Vec<NewLetter> {
        // 汉字接近方形，字母窄小，格子按语言取大小。摆好后还会塌下去一些，
        // `sink` 是静止后与摆放时的高度比，实测得出。
        let (cell, sink) = match lang {
            Lang::Zh => (13.5, 0.77),
            Lang::En => (10.5, 0.72),
        };
        let first = heap::cells_for_height(self.width, FIRST_HEIGHT / sink, cell);
        let most = heap::cells_for_height(self.width, self.max_height() * 0.9 / sink, cell);
        let count = (first + done).min(most).min(MAX_LETTERS);
        let chars = heap::characters(lang, count, &mut self.random);
        let cells = heap::cells(self.width, count, cell);
        chars
            .into_iter()
            .zip(cells)
            .filter_map(|(ch, (x, up))| {
                let glyph = self.shapes.id(ch)?;
                Some(NewLetter {
                    glyph,
                    owner: None,
                    center: (x, -up),
                    angle: self.random.signed() * 1.2,
                    size: self.shapes.extent(glyph, PILE_SIZE),
                    velocity: (0., 0.),
                    spin: 0.,
                })
            })
            .collect()
    }

    fn max_height(&self) -> f32 {
        self.height * MAX_SHARE
    }

    pub fn resize(&mut self, width: f32, height: f32) {
        (self.width, self.height) = (width, height);
        self.pile.set_width(width);
    }

    /// 完成一条：从最后一个字开始依次松手。
    pub fn complete(&mut self, task: u64, title: &str) {
        let mut letters = self.letters(task, title, Place::Home);
        let gap = RELEASE_GAP.min(RELEASE_TOTAL / letters.len().max(1) as f32);
        let last = letters.len();
        for (i, letter) in letters.iter_mut().enumerate() {
            match letter.place {
                Place::Home => {
                    letter.place = Place::Holding {
                        until: self.now + gap * (last - 1 - i) as f32,
                    };
                }
                // 撤销到一半又完成：还在半空的字从当前位置直接掉下去。
                Place::Flying { .. } => {
                    if let (Some(glyph), Some(pose)) =
                        (letter.glyph, self.flight(&letter.place, None))
                    {
                        self.drop(glyph, Owner { task, index: i }, pose, false);
                    }
                    letter.place = Place::Gone;
                }
                Place::Holding { .. } | Place::Gone => {}
            }
        }
        self.shows.insert(task, letters);
    }

    /// 撤销一条：字从山里升起，再从第一个字开始归位。
    pub fn undo(&mut self, task: u64, title: &str) {
        let mut letters = self.letters(task, title, Place::Gone);
        let taken: HashMap<usize, Placed> = self.pile.take(task).into_iter().collect();
        let (peak, up) = self.pile.peak(14.);
        let count = letters.len().max(1);
        let gap = RETURN_GAP.min(RETURN_TOTAL / count as f32);
        // 字少时聚在山顶上方，字多时铺满窗口。
        let spread = (count as f32 * 22.).min(self.width - 60.);
        let left = (peak - spread / 2.).min(self.width - 30. - spread).max(30.);
        for (i, letter) in letters.iter_mut().enumerate() {
            match letter.place {
                Place::Holding { .. } => letter.place = Place::Home,
                Place::Gone => {
                    let from = taken.get(&i).map_or_else(
                        || Pose {
                            // 已不在山里，从山顶生成同样的字。
                            center: (peak + self.random.signed() * 16., self.height - up - 4.),
                            angle: self.random.signed() * 1.5,
                            size: PILE_SIZE,
                        },
                        |placed| Pose {
                            center: (placed.center.0, placed.center.1 + self.height),
                            angle: placed.angle,
                            size: PILE_SIZE,
                        },
                    );
                    let along = (i as f32 + 0.5) / count as f32;
                    let hover = (
                        left + spread * along + self.random.signed() * 6.,
                        self.height - up - 95. + self.random.signed() * 22.,
                    );
                    let start = self.now + 0.12 * along;
                    letter.place = Place::Flying {
                        from,
                        hover,
                        start,
                        leave: self.now + 0.12 + RISE + gap * i as f32,
                    };
                }
                Place::Home | Place::Flying { .. } => {}
            }
        }
        self.shows.insert(task, letters);
    }

    /// 取出这条任务各个字现在的状态；没在播放动画的，全部是 `rest`。
    fn letters(&mut self, task: u64, title: &str, rest: Place) -> Vec<Letter> {
        self.shows.remove(&task).unwrap_or_else(|| {
            title
                .chars()
                .map(|ch| Letter {
                    glyph: self.shapes.id(ch),
                    place: rest,
                })
                .collect()
        })
    }

    /// 立即结束这条任务的动画，直接到最终状态。没落地的字不再出现。
    pub fn forget(&mut self, task: u64) {
        self.shows.remove(&task);
    }

    /// 列表要换成别的日期了：还没松手的字立刻全部落下，飞在半空的淡出。
    pub fn leave_list(&mut self, rows: &HashMap<u64, Row>) {
        for (task, letters) in std::mem::take(&mut self.shows) {
            for (index, letter) in letters.iter().enumerate() {
                let Some(glyph) = letter.glyph else { continue };
                match letter.place {
                    Place::Holding { .. } => {
                        if let Some(pose) = self.home(glyph, rows.get(&task), index) {
                            self.drop(glyph, Owner { task, index }, pose, true);
                        }
                    }
                    Place::Flying { .. } => {
                        if let Some(pose) = self.flight(&letter.place, None) {
                            self.ghosts.push(Ghost {
                                sprite: sprite(glyph, pose, 1.),
                                age: 0.,
                            });
                        }
                    }
                    Place::Home | Place::Gone => {}
                }
            }
        }
    }

    /// 换语言：旧字淡出，再倒入一座新语言的山。
    pub fn change_language(&mut self, lang: Lang, done: usize) {
        while let Some(placed) = self.pile.pop_oldest() {
            self.fade(placed);
        }
        self.pouring = self
            .heap(lang, done)
            .into_iter()
            .map(|letter| letter.glyph)
            .collect();
    }

    fn fade(&mut self, placed: Placed) {
        let sprite = self.pile_sprite(&placed);
        self.ghosts.push(Ghost { sprite, age: 0. });
    }

    /// 列表里第 `index` 个字此刻的位置。
    fn home(&self, glyph: usize, row: Option<&Row>, index: usize) -> Option<Pose> {
        let row = row?;
        let shape = &self.shapes.glyphs[glyph];
        Some(Pose {
            center: (
                row.pens.get(index)? + (shape.left + shape.width / 2.) * ROW_SIZE,
                row.baseline - (shape.top - shape.height / 2.) * ROW_SIZE,
            ),
            angle: 0.,
            size: ROW_SIZE,
        })
    }

    fn flight(&self, place: &Place, home: Option<Pose>) -> Option<Pose> {
        let Place::Flying {
            from,
            hover,
            start,
            leave,
        } = *place
        else {
            return None;
        };
        let rise = ease_out(((self.now - start) / RISE).clamp(0., 1.));
        // 在半空轻轻浮动，不至于僵住。
        let float = (self.now * 5. + hover.0 * 0.05).sin() * 3. * rise;
        let raised = Pose {
            center: (
                mix(from.center.0, hover.0, rise),
                mix(from.center.1, hover.1, rise) + float,
            ),
            angle: from.angle + shortest_turn(from.angle, 0.) * rise * 0.6,
            size: from.size,
        };
        let Some(home) = home else {
            return Some(raised);
        };
        let back = ease_in_out(((self.now - leave) / RETURN).clamp(0., 1.));
        Some(Pose {
            center: (
                mix(raised.center.0, home.center.0, back),
                mix(raised.center.1, home.center.1, back),
            ),
            angle: raised.angle * (1. - back),
            size: mix(raised.size, home.size, back),
        })
    }

    fn drop(&mut self, glyph: usize, owner: Owner, pose: Pose, from_row: bool) {
        // 到上限后，每进来一个字就移走最早的一个。
        let full =
            self.pile.len() >= MAX_LETTERS || self.pile.peak(14.).1 >= self.max_height() * 0.97;
        if full && let Some(oldest) = self.pile.pop_oldest() {
            self.fade(oldest);
        }
        let velocity = if from_row {
            (40. + self.random.signed() * 25., 0.)
        } else {
            (self.random.signed() * 60., 0.)
        };
        let letter = NewLetter {
            glyph,
            owner: Some(owner),
            center: (pose.center.0, pose.center.1 - self.height),
            angle: pose.angle,
            size: self.shapes.extent(glyph, PILE_SIZE),
            velocity,
            spin: self.random.signed() * 3.5,
        };
        self.pile.push(letter, true);
    }

    /// 推进 `elapsed` 秒。`rows` 是列表里各行此刻的排版。
    pub fn advance(&mut self, elapsed: f32, rows: &HashMap<u64, Row>) {
        // 与物理部分一致：卡顿后宁可慢一点，也不跳过一大段。
        let elapsed = elapsed.clamp(0., 1. / 30.);
        self.now += elapsed;
        self.release(rows);
        self.pour(elapsed);
        self.trim(elapsed);
        self.pile.advance(elapsed);
        for ghost in &mut self.ghosts {
            ghost.age += elapsed;
        }
        self.ghosts.retain(|ghost| ghost.age < GHOST);
    }

    fn release(&mut self, rows: &HashMap<u64, Row>) {
        let now = self.now;
        let mut dropped = Vec::new();
        for (task, letters) in &mut self.shows {
            for (index, letter) in letters.iter_mut().enumerate() {
                match letter.place {
                    Place::Holding { until } if until <= now => {
                        letter.place = Place::Gone;
                        dropped.extend(letter.glyph.map(|glyph| (*task, index, glyph)));
                    }
                    Place::Flying { leave, .. } if leave + RETURN <= now => {
                        letter.place = Place::Home;
                    }
                    _ => {}
                }
            }
        }
        for (task, index, glyph) in dropped {
            if let Some(pose) = self.home(glyph, rows.get(&task), index) {
                self.drop(glyph, Owner { task, index }, pose, true);
            }
        }
        self.shows.retain(|_, letters| {
            let same = |f: fn(&Place) -> bool| letters.iter().all(|letter| f(&letter.place));
            !same(|p| matches!(p, Place::Home)) && !same(|p| matches!(p, Place::Gone))
        });
    }

    fn pour(&mut self, elapsed: f32) {
        // 等旧字淡得差不多了再倒。
        if self.pouring.is_empty() || self.ghosts.iter().any(|ghost| ghost.age < GHOST * 0.6) {
            return;
        }
        self.pour_debt += elapsed * POUR_RATE;
        while self.pour_debt >= 1. {
            self.pour_debt -= 1.;
            let Some(glyph) = self.pouring.pop_front() else {
                self.pour_debt = 0.;
                return;
            };
            let half = (self.width * 0.24).min(120.);
            let letter = NewLetter {
                glyph,
                owner: None,
                center: (
                    self.width / 2. + self.random.signed() * half,
                    -self.height - 20.,
                ),
                angle: self.random.signed() * 3.,
                size: self.shapes.extent(glyph, PILE_SIZE),
                velocity: (0., 500.),
                spin: self.random.signed() * 5.,
            };
            self.pile.push(letter, true);
        }
    }

    /// 山超过上限时（窗口变矮，或一下子掉下来很多字），从最早的字开始分批移走。
    fn trim(&mut self, elapsed: f32) {
        self.trim_wait = (self.trim_wait - elapsed).max(0.);
        if self.trim_wait == 0. && self.is_too_high() {
            self.trim_wait = TRIM_GAP;
            for _ in 0..self.pile.len().div_ceil(25) {
                if let Some(oldest) = self.pile.pop_oldest() {
                    self.fade(oldest);
                }
            }
        }
    }

    fn is_too_high(&self) -> bool {
        self.pouring.is_empty()
            && !self.pile.has_falling()
            && self.pile.peak(14.).1 > self.max_height() * 1.06
    }

    /// 还有东西在动，需要继续重绘。
    pub fn is_active(&self) -> bool {
        !self.shows.is_empty()
            || !self.ghosts.is_empty()
            || !self.pouring.is_empty()
            || !self.pile.is_settled()
            || self.is_too_high()
    }

    /// 是否有字正在归位。
    pub fn is_returning(&self) -> bool {
        self.shows.keys().any(|task| self.is_task_returning(*task))
    }

    pub fn is_task_returning(&self, task: u64) -> bool {
        self.shows.get(&task).is_some_and(|letters| {
            letters
                .iter()
                .any(|letter| matches!(letter.place, Place::Flying { .. }))
        })
    }

    /// 正在播放动画的任务里，各个字此刻是否以正常颜色显示在列表中。
    pub fn visible_letters(&self, task: u64) -> Option<Vec<bool>> {
        let letters = self.shows.get(&task)?;
        Some(
            letters
                .iter()
                .map(|letter| matches!(letter.place, Place::Home | Place::Holding { .. }))
                .collect(),
        )
    }

    fn pile_sprite(&self, placed: &Placed) -> Sprite {
        // 掉落的头一帧 `age` 为 0，正好是列表字号；其他字出现在画面里时早已缩完。
        let shrink = (placed.age / SHRINK).min(1.);
        Sprite {
            glyph: placed.glyph,
            center: (placed.center.0, placed.center.1 + self.height),
            angle: placed.angle,
            size: mix(ROW_SIZE, PILE_SIZE, shrink),
            opacity: 1.,
        }
    }

    /// 山里的、正在掉的、正在淡出的字。
    pub fn pile_sprites(&self) -> impl Iterator<Item = Sprite> + '_ {
        let ghosts = self.ghosts.iter().map(|ghost| Sprite {
            opacity: 1. - ghost.age / GHOST,
            ..ghost.sprite
        });
        ghosts.chain(self.pile.letters().map(|placed| self.pile_sprite(&placed)))
    }

    /// 正在归位的字，和它们之间的细线。
    pub fn flying(&self, rows: &HashMap<u64, Row>) -> (Vec<Sprite>, Vec<Thread>) {
        let (mut sprites, mut threads) = (Vec::new(), Vec::new());
        for (task, letters) in &self.shows {
            let mut before: Option<Point> = None;
            for (index, letter) in letters.iter().enumerate() {
                let Some(glyph) = letter.glyph else { continue };
                let home = self.home(glyph, rows.get(task), index);
                let Place::Flying { start, leave, .. } = letter.place else {
                    before = None;
                    continue;
                };
                let Some(pose) = self.flight(&letter.place, home) else {
                    continue;
                };
                if let Some(before) = before {
                    let appear = ((self.now - start) / RISE).clamp(0., 1.);
                    let vanish = ((self.now - leave) / RETURN).clamp(0., 1.);
                    threads.push(Thread {
                        from: before,
                        to: pose.center,
                        opacity: appear * (1. - vanish),
                    });
                }
                before = Some(pose.center);
                sprites.push(sprite(glyph, pose, 1.));
            }
        }
        (sprites, threads)
    }

    /// 山顶的位置和高度。
    pub fn peak(&self) -> (f32, f32) {
        self.pile.peak(14.)
    }

    pub fn height_at(&self, x: f32) -> f32 {
        self.pile.height_at(x, 14.)
    }

    /// 在 `x` 处站得住脚的高度，只看脚下那一小块。
    pub fn footing(&self, x: f32) -> f32 {
        self.pile.height_at(x, 3.)
    }

    pub fn letter_count(&self) -> usize {
        self.pile.len()
    }

    /// 鼠标移动到窗口里的 `at`。返回是否碰到了山。
    pub fn stir(&mut self, at: Point) -> bool {
        // 留一点余量，从山的上方进来时已经准备好。
        let reach = self.height_at(at.0) + 30.;
        let near = self.height - at.1 < reach && !self.pile.is_empty();
        if near {
            self.pile.stir((at.0, at.1 - self.height));
        } else {
            self.pile.stop_stirring();
        }
        near
    }

    pub fn stop_stirring(&mut self) {
        self.pile.stop_stirring();
    }

    /// 在窗口里的 `at` 按下。返回是否弹开了字。
    pub fn burst(&mut self, at: Point) -> bool {
        self.height - at.1 < self.height_at(at.0) + 12.
            && self.pile.burst((at.0, at.1 - self.height)) > 0
    }
}

fn sprite(glyph: usize, pose: Pose, opacity: f32) -> Sprite {
    Sprite {
        glyph,
        center: pose.center,
        angle: pose.angle,
        size: pose.size,
        opacity,
    }
}

/// 标题里会掉进山里的字数：空白和 emoji 不算。
pub fn falling_count(title: &str) -> usize {
    title
        .chars()
        .filter(|ch| !ch.is_whitespace() && !is_emoji(*ch))
        .count()
}

/// 会显示成彩色图案、没有单色轮廓的字符。
pub fn is_emoji(ch: char) -> bool {
    matches!(ch,
        '\u{1F000}'..='\u{1FAFF}' | '\u{2600}'..='\u{27BF}' | '\u{2B00}'..='\u{2BFF}'
        | '\u{FE0F}' | '\u{200D}' | '\u{20E3}' | '\u{E0020}'..='\u{E007F}')
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

fn ease_in_out(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f32 = 380.;
    const H: f32 = 720.;
    const FRAME: f32 = 1. / 60.;

    fn scene(lang: Lang, done: usize) -> Scene {
        let mut scene = Scene::new(W, H, 42);
        let job = scene.prepare(lang, done);
        let pile = job();
        scene.arrive(pile);
        scene
    }

    fn rows(task: u64, title: &str) -> HashMap<u64, Row> {
        let pens = (0..title.chars().count())
            .map(|i| 50. + i as f32 * 15.)
            .collect();
        HashMap::from([(
            task,
            Row {
                pens,
                baseline: 200.,
            },
        )])
    }

    /// 播放到静止，返回用了多少秒。
    fn play(scene: &mut Scene, rows: &HashMap<u64, Row>) -> f32 {
        for i in 0..1200 {
            if !scene.is_active() {
                return i as f32 * FRAME;
            }
            scene.advance(FRAME, rows);
        }
        panic!("20 秒内没有静止");
    }

    #[test]
    fn first_pile_is_about_the_right_height_and_still() {
        for lang in Lang::ALL {
            let scene = scene(lang, 0);
            assert!(!scene.is_active(), "开场应直接静止");
            let (_, height) = scene.peak();
            assert!((92. ..130.).contains(&height), "{lang:?} 高 {height}");
        }
    }

    #[test]
    fn pile_grows_with_history_up_to_the_limit() {
        for lang in Lang::ALL {
            let small = scene(lang, 0).letter_count();
            assert_eq!(scene(lang, 30).letter_count(), small + 30);
            let full = scene(lang, 100_000);
            assert!(full.letter_count() <= MAX_LETTERS);
            assert!(full.peak().1 <= H * MAX_SHARE * 1.06, "{}", full.peak().1);
        }
    }

    #[test]
    fn letters_leave_from_last_to_first() {
        let title = "写周报，发邮件";
        let rows = rows(1, title);
        let mut scene = scene(Lang::Zh, 0);
        scene.complete(1, title);
        let mut seen = Vec::new();
        for _ in 0..60 {
            if let Some(visible) = scene.visible_letters(1) {
                let left = visible.iter().filter(|v| **v).count();
                assert!(visible[..left].iter().all(|v| *v), "剩下的应是前面的字");
                seen.push(left);
            }
            scene.advance(FRAME, &rows);
        }
        assert!(seen.is_sorted_by(|a, b| a >= b));
        assert!(seen.len() > 5, "应逐个松手，不是一起掉");
        assert!(scene.visible_letters(1).is_none(), "掉完后不再单独处理");
    }

    #[test]
    fn completing_then_undoing_restores_the_pile() {
        let title = "Design review 下周三 🎉";
        let rows = rows(9, title);
        let mut scene = scene(Lang::Zh, 0);
        let before = scene.letter_count();
        scene.complete(9, title);
        let fall = play(&mut scene, &rows);
        assert_eq!(scene.letter_count(), before + falling_count(title));
        assert!(fall < 6., "用了 {fall} 秒才静止");

        scene.undo(9, title);
        assert!(scene.is_returning());
        let mut time = 0.;
        while scene.is_returning() {
            scene.advance(FRAME, &rows);
            time += FRAME;
        }
        assert!((1. ..1.7).contains(&time), "归位用了 {time} 秒");
        assert_eq!(scene.letter_count(), before);
        assert!(scene.visible_letters(9).is_none());
    }

    #[test]
    fn long_titles_do_not_take_longer() {
        let title = "字".repeat(100);
        let rows = rows(1, &title);
        let mut scene = scene(Lang::Zh, 0);
        scene.complete(1, &title);
        for _ in 0..40 {
            scene.advance(FRAME, &rows);
        }
        assert!(scene.visible_letters(1).is_none(), "0.67 秒内应全部松手");
    }

    #[test]
    fn undo_without_letters_in_the_pile_still_plays() {
        let title = "重启之前完成的";
        let rows = rows(5, title);
        let mut scene = scene(Lang::Zh, 7);
        let before = scene.letter_count();
        scene.undo(5, title);
        let (sprites, _) = scene.flying(&rows);
        assert_eq!(sprites.len(), title.chars().count());
        play(&mut scene, &rows);
        assert_eq!(scene.letter_count(), before);
    }

    #[test]
    fn changing_mind_midway_never_loses_or_duplicates_letters() {
        let title = "来回点很多次";
        let rows = rows(3, title);
        let mut scene = scene(Lang::Zh, 0);
        let before = scene.letter_count();
        let mut done = false;
        for frames in [3, 9, 20, 5, 40, 55, 2, 70, 12] {
            done = !done;
            if done {
                scene.complete(3, title);
            } else {
                scene.undo(3, title);
            }
            for _ in 0..frames {
                scene.advance(FRAME, &rows);
            }
        }
        assert!(done);
        play(&mut scene, &rows);
        assert_eq!(scene.letter_count(), before + 6);
        scene.undo(3, title);
        play(&mut scene, &rows);
        assert_eq!(scene.letter_count(), before);
    }

    #[test]
    fn full_pile_swaps_old_letters_for_new_ones() {
        let mut scene = scene(Lang::Zh, 100_000);
        let title = "一次完成很多事情".repeat(8);
        let mut all = HashMap::new();
        for task in 1..=4 {
            all.extend(rows(task, &title));
            scene.complete(task, &title);
        }
        let before = scene.letter_count();
        play(&mut scene, &all);
        let after = scene.letter_count();
        assert!(
            after < before + 4 * 64,
            "到上限后应移走旧字：{before} → {after}"
        );
        let height = scene.peak().1;
        let limit = H * MAX_SHARE;
        assert!(height <= limit * 1.07, "山高 {height} 超过上限");
        assert!(height >= limit * 0.75, "移走太多，山只剩 {height}");
        assert_eq!(scene.pile.take(4).len(), 64, "刚掉下来的字应留在山里");
    }

    #[test]
    fn changing_language_pours_a_similar_pile() {
        let mut scene = scene(Lang::Zh, 0);
        let height = scene.peak().1;
        scene.change_language(Lang::En, 0);
        let time = play(&mut scene, &HashMap::new());
        assert!(time < 8., "用了 {time} 秒");
        let new = scene.peak().1;
        assert!((new - height).abs() < 45., "从 {height} 变成 {new}");
        for placed in scene.pile.letters() {
            assert!(scene.glyph(placed.glyph).ch.is_ascii_alphabetic());
        }
    }

    #[test]
    fn switching_days_midway_keeps_every_letter() {
        let title = "切换日期";
        let rows = rows(2, title);
        let mut scene = scene(Lang::Zh, 0);
        let before = scene.letter_count();
        scene.complete(2, title);
        scene.advance(FRAME, &rows);
        scene.leave_list(&rows);
        play(&mut scene, &HashMap::new());
        assert_eq!(scene.letter_count(), before + 4);
    }

    #[test]
    fn shrinking_the_window_trims_the_pile() {
        let mut scene = scene(Lang::Zh, 100_000);
        scene.resize(W, 560.);
        play(&mut scene, &HashMap::new());
        assert!(scene.peak().1 <= 560. * MAX_SHARE * 1.07);
    }

    #[test]
    fn emoji_and_spaces_do_not_fall() {
        assert_eq!(falling_count("a 山 🎉❤️👨‍👩‍👧"), 2);
    }
}
