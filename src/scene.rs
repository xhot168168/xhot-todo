//! 完成、撤销、换语言时，每个字什么时候在哪。不依赖界面，可单测。
//!
//! 对外用窗口坐标（左上角为原点，y 向下）；物理部分的地面在窗口底边。

use std::collections::{HashMap, VecDeque};
use std::ops::Range;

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

/// 删除线从左划到右：起步时间，加上每秒划过多少像素，总时长有上限。
const STRIKE_BASE: f32 = 0.22;
const STRIKE_SPEED: f32 = 450.;
const STRIKE_MAX: f32 = 0.85;
/// 划完后线的颜色从正常变灰用多久。
const STRIKE_COOL: f32 = 0.3;
/// 划完后停顿多久，这一行才往下排。
const STRIKE_PAUSE: f32 = 0.12;
/// 撤销时整条线缩回去用多久。
const STRIKE_BACK: f32 = 0.32;
/// 省略号里藏着的字一个接一个地掉，每个隔多久。
const HIDDEN_GAP: f32 = 0.006;

/// 撤销：从山里升到半空用多久。
const RISE: f32 = 0.42;
/// 从第一个字到最后一个字，依次开始归位要多久。
const RETURN_TOTAL: f32 = 0.5;
const RETURN_GAP: f32 = 0.045;
/// 一个字从半空飞回列表用多久。
const RETURN: f32 = 0.42;

/// 填入的字升到头顶后举多久。
const HOLD: f32 = 0.5;
/// 举着的字之间的距离，字多时会挤一挤。
const HOLD_GAP: f32 = 18.;
/// 接着输入时头顶最多留几个字，再多就先送走最早的。
const HOLD_MAX: usize = 12;

const GHOST: f32 = 0.35;
/// 开场和换语言时每秒倒下多少个字，每个字一开始落得多快。
const POUR_RATE: f32 = 220.;
pub const POUR_SPEED: f32 = 500.;
/// XHot 先掉下来，字晚这么久。
const POUR_WAIT: f32 = 0.25;
/// 分批移走旧字时，两批之间隔多久。
const TRIM_GAP: f32 = 0.25;

type Point = (f32, f32);

/// 列表里一行标题的实际排版，每次绘制后更新。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// 每个字的落笔点横坐标，没显示出来的字都落在省略号处。
    pub pens: Vec<f32>,
    /// 折成的各行，从上到下。
    pub lines: Vec<Line>,
    /// 放不下，末尾用了省略号。
    pub cut: bool,
}

/// 折行后的一行。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// 从第几个字开始。
    pub first: usize,
    pub left: f32,
    /// 显示出来的文字的右端。
    pub end: f32,
    pub baseline: f32,
}

impl Row {
    /// 第 `index` 个字在第几行。
    fn line_of(&self, index: usize) -> Option<usize> {
        self.lines.iter().rposition(|line| line.first <= index)
    }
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

impl Place {
    fn start(&self) -> f32 {
        match self {
            Place::Flying { start, .. } => *start,
            _ => 0.,
        }
    }
}

/// 正在变长或缩回的删除线。长度是占整行文字的比例。
#[derive(Clone, Copy, Debug)]
struct Strike {
    from: f32,
    to: f32,
    start: f32,
    duration: f32,
}

impl Strike {
    fn length(&self, now: f32) -> f32 {
        let t = ((now - self.start) / self.duration.max(0.001)).clamp(0., 1.);
        mix(self.from, self.to, t)
    }

    /// 1 是正在划，0 是已经凉下来、和灰色字一样。
    fn heat(&self, now: f32) -> f32 {
        1. - ((now - self.start - self.duration) / STRIKE_COOL).clamp(0., 1.)
    }

    fn is_over(&self, now: f32) -> bool {
        now >= self.start + self.duration + STRIKE_COOL
    }
}

/// 刚填进输入框的一个字：从山里升起，举在 XHot 头顶，再飞向 `row` 那一行。
struct Lifted {
    row: u64,
    /// 是那一行的第几个字。
    index: usize,
    glyph: usize,
    place: Place,
    /// 该举在哪。字数变了就慢慢挪过去，不跳。
    goal: Point,
}

impl Lifted {
    fn is_held(&self, now: f32) -> bool {
        matches!(self.place, Place::Flying { leave, .. } if now < leave)
    }
}

/// XHot 捡在手里的一个字。
#[derive(Clone, Copy, Debug)]
struct Carried {
    glyph: usize,
    owner: Option<Owner>,
    pose: Pose,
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

    /// 山里一个字平均占多大，单位是字号的平方。取一批固定的字来算。
    fn mean_area(&mut self, lang: Lang) -> f32 {
        let sample = heap::characters(lang, 160, &mut Random::new(3));
        let ids: Vec<usize> = sample.into_iter().filter_map(|ch| self.id(ch)).collect();
        let area = |id: &usize| {
            let (width, height) = self.extent(*id, 1.);
            width * height
        };
        ids.iter().map(area).sum::<f32>() / ids.len().max(1) as f32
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
    strikes: HashMap<u64, Strike>,
    carried: Vec<Carried>,
    lifts: Vec<Lifted>,
    ghosts: Vec<Ghost>,
    /// 换语言后等着倒下来的字。
    pouring: VecDeque<usize>,
    pour_debt: f32,
    pour_wait: f32,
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
            strikes: HashMap::new(),
            carried: Vec::new(),
            lifts: Vec::new(),
            ghosts: Vec::new(),
            pouring: VecDeque::new(),
            pour_debt: 0.,
            pour_wait: 0.,
            trim_wait: 0.,
        }
    }

    pub fn glyph(&self, id: usize) -> &Glyph {
        &self.shapes.glyphs[id]
    }

    /// 直接得到一座已经静止的山，不播放倒下来的过程。
    #[cfg(test)]
    pub fn settled(width: f32, height: f32, seed: u64, lang: Lang, done: usize) -> Self {
        let mut scene = Self::new(width, height, seed);
        for letter in scene.heap(lang, done) {
            scene.pile.push(letter, false);
        }
        for _ in 0..600 {
            if scene.pile.is_settled() {
                break;
            }
            scene.pile.advance(1. / 60.);
        }
        scene
    }

    /// 从窗口顶上倒下一座山：`done` 是历史上完成过的总字数。
    pub fn pour_in(&mut self, lang: Lang, done: usize) {
        self.pour_wait = POUR_WAIT;
        self.pouring = self
            .heap(lang, done)
            .into_iter()
            .map(|letter| letter.glyph)
            .collect();
    }

    fn heap(&mut self, lang: Lang, done: usize) -> Vec<NewLetter> {
        // 汉字接近方形，字母窄小，格子按语言取大小。摆好后还会塌下去一些，
        // `sink` 是静止后与摆放时的高度比，用苹方实测得出，`area` 是当时每个字的平均面积。
        // 别的字体字形大小不同，同样多的字堆得更高或更矮，按面积折算。
        let (cell, sink, area) = match lang {
            Lang::Zh => (13.5, 0.77, 0.676),
            Lang::En => (10.5, 0.72, 0.352),
        };
        let sink = sink * (self.shapes.mean_area(lang) / area).clamp(0.7, 1.4);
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

    /// 完成一条：删除线从左往右划过去，划到哪个字，哪个字就被戳落。
    /// `row` 是这一行此刻的排版。
    pub fn complete(&mut self, task: u64, title: &str, row: Option<&Row>) {
        let mut letters = self.letters(task, title, Place::Home);
        let (marks, width) = marks(letters.len(), row);
        let whole = (STRIKE_BASE + width / STRIKE_SPEED).min(STRIKE_MAX);
        let from = self.strike(task, false).0;
        self.strikes.insert(
            task,
            Strike {
                from,
                to: 1.,
                start: self.now,
                duration: whole * (1. - from),
            },
        );
        let mut hidden = 0;
        for (i, letter) in letters.iter_mut().enumerate() {
            hidden += usize::from(i > 0 && marks[i] == marks[i - 1]);
            match letter.place {
                Place::Home => {
                    letter.place = Place::Holding {
                        until: self.now
                            + whole * (marks[i] - from).max(0.)
                            + hidden as f32 * HIDDEN_GAP,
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
        self.let_go();
        let mut letters = self.letters(task, title, Place::Gone);
        let from = self.strike(task, true).0;
        self.strikes.insert(
            task,
            Strike {
                from,
                to: 0.,
                start: self.now,
                duration: STRIKE_BACK * from,
            },
        );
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
        self.strikes.remove(&task);
    }

    /// 列表要换成别的日期了：还没松手的字立刻全部落下，飞在半空的淡出。
    pub fn leave_list(&mut self, rows: &HashMap<u64, Row>) {
        self.strikes.clear();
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
        self.let_go();
        while let Some(placed) = self.pile.pop_oldest() {
            self.fade(placed);
        }
        self.pour_in(lang, done);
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
                row.lines[row.line_of(index)?].baseline
                    - (shape.top - shape.height / 2.) * ROW_SIZE,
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
        let back = ease_in_out((self.now - leave) / RETURN);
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
        // 被线头从左边戳中：往右弹开，稍稍跳起，再翻着跟头落下。
        let (velocity, spin) = if from_row {
            let push = (95. + self.random.signed() * 35., -70.);
            (push, 5. + self.random.signed() * 3.)
        } else {
            let random = self.random.signed();
            ((random * 60., 0.), self.random.signed() * 3.5)
        };
        let letter = NewLetter {
            glyph,
            owner: Some(owner),
            center: (pose.center.0, pose.center.1 - self.height),
            angle: pose.angle,
            size: self.shapes.extent(glyph, PILE_SIZE),
            velocity,
            spin,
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
        let follow = 1. - (-14. * elapsed).exp();
        for letter in &mut self.lifts {
            if let Place::Flying { hover, .. } = &mut letter.place {
                hover.0 += (letter.goal.0 - hover.0) * follow;
                hover.1 += (letter.goal.1 - hover.1) * follow;
            }
        }
        let now = self.now;
        self.strikes.retain(|_, strike| !strike.is_over(now));
    }

    /// 某条任务的删除线：长度占整行文字的比例，以及颜色有多醒目。
    pub fn strike(&self, task: u64, done: bool) -> (f32, f32) {
        self.strikes
            .get(&task)
            .map_or((if done { 1. } else { 0. }, 0.), |strike| {
                (strike.length(self.now), strike.heat(self.now))
            })
    }

    /// 删除线还在往前划，划完再停顿一小下。
    pub fn is_striking(&self, task: u64) -> bool {
        self.strikes.get(&task).is_some_and(|strike| {
            strike.to == 1. && self.now < strike.start + strike.duration + STRIKE_PAUSE
        })
    }

    /// `row` 这一行的第 `old` 几个字换成了 `count` 个新字。其中 `letters` 是刚输入的，
    /// 从 XHot 脚边升到以 `over` 为中心的头顶，和还举着的排在一起，停止输入后再飞过去。
    /// 真正的文字已经显示在那一行，所以飞到时淡出，山里的字也不增减。
    pub fn lift(
        &mut self,
        row: u64,
        old: Range<usize>,
        count: usize,
        letters: impl Iterator<Item = (usize, char)>,
        over: Point,
    ) {
        let now = self.now;
        // 换掉的字（比如选字前的拼音）就地淡出，后面的字跟着挪位置。
        for mut letter in std::mem::take(&mut self.lifts) {
            if letter.row == row && letter.is_held(now) && letter.index >= old.start {
                if letter.index < old.end {
                    if let Some(pose) = self.flight(&letter.place, None) {
                        let sprite = sprite(letter.glyph, pose, 1.);
                        self.ghosts.push(Ghost { sprite, age: 0. });
                    }
                    continue;
                }
                letter.index = letter.index - old.len() + count;
            }
            self.lifts.push(letter);
        }
        let glyphs: Vec<(usize, usize)> = letters
            .filter_map(|(index, ch)| Some((index, self.shapes.id(ch)?)))
            .collect();
        let fresh = glyphs.len();
        // 头顶放不下的，从最早举起的开始送走；上一行的也送走。
        let mut held: Vec<&mut Lifted> = self
            .lifts
            .iter_mut()
            .filter(|letter| letter.is_held(now))
            .collect();
        held.sort_by(|a, b| b.place.start().total_cmp(&a.place.start()));
        let mut room = if fresh > 0 {
            HOLD_MAX.saturating_sub(fresh)
        } else {
            held.len()
        };
        for letter in held {
            if letter.row == row && room > 0 {
                room -= 1;
            } else if let Place::Flying { leave, .. } = &mut letter.place {
                *leave = now;
            }
        }
        for (i, (index, glyph)) in glyphs.into_iter().enumerate() {
            let x = over.0 + self.random.signed() * 34.;
            let place = Place::Flying {
                from: Pose {
                    center: (x, self.height - self.pile.height_at(x, 3.) + 2.),
                    angle: self.random.signed() * 1.5,
                    size: PILE_SIZE,
                },
                hover: over,
                start: now + 0.03 * i as f32 / (fresh as f32).max(6.) * 6.,
                leave: f32::INFINITY,
            };
            self.lifts.push(Lifted {
                row,
                index,
                glyph,
                place,
                goal: over,
            });
        }
        self.lifts.sort_by_key(|letter| (letter.row, letter.index));

        let held = |letter: &&mut Lifted| letter.is_held(now);
        let count = self.lifts.iter_mut().filter(held).count() as f32;
        let gap = HOLD_GAP.min((self.width - 48.) / count);
        let half = gap * (count - 1.) / 2.;
        let middle = over.0.min(self.width - 24. - half).max(24. + half);
        let turns = RETURN_GAP.min(RETURN_TOTAL / count);
        for (i, letter) in self.lifts.iter_mut().filter(held).enumerate() {
            let along = (i as f32 * gap - half) / half.max(1.);
            letter.goal = (
                middle + i as f32 * gap - half,
                // 中间高两边低，像一道拱；每个字再高低错开一点。
                over.1 + along * along * 7. + (letter.index as f32 * 2.4).sin() * 3.,
            );
            if let Place::Flying { hover, leave, .. } = &mut letter.place {
                if leave.is_infinite() {
                    *hover = letter.goal;
                }
                if fresh > 0 {
                    *leave = now + RISE + HOLD + turns * i as f32;
                }
            }
        }
    }

    /// 输入的内容存成了另一行，还没到的字改飞那里。
    pub fn redirect_lifts(&mut self, from: u64, to: u64) {
        for letter in &mut self.lifts {
            if letter.row == from {
                letter.row = to;
            }
        }
    }

    pub fn is_lifting(&self) -> bool {
        self.lifts.iter().any(|letter| letter.is_held(self.now))
    }

    /// XHot 从窗口里的 `at` 附近捡起一个字。
    pub fn pick(&mut self, at: Point, reach: f32) -> bool {
        let picked = self.pile.pick((at.0, at.1 - self.height), reach);
        if let Some((owner, placed)) = picked {
            let sprite = self.pile_sprite(&placed);
            self.carried.push(Carried {
                glyph: placed.glyph,
                owner,
                pose: Pose {
                    center: sprite.center,
                    angle: sprite.angle,
                    size: sprite.size,
                },
            });
        }
        picked.is_some()
    }

    /// 捡来的字跟着手走：最后 `fresh` 个还捏在 `hand` 里，其余托在 `bundle`。
    pub fn carry(&mut self, elapsed: f32, hand: Point, bundle: Point, fresh: usize) {
        let kept = self.carried.len().saturating_sub(fresh);
        let follow = 1. - (-elapsed * 24.).exp();
        for (i, letter) in self.carried.iter_mut().enumerate() {
            let goal = if i < kept {
                // 按黄金角一圈圈排开，聚成一小堆。
                let (sin, cos) = (i as f32 * 2.4).sin_cos();
                let radius = 3.9 * (i as f32).sqrt();
                (
                    bundle.0 + cos * radius,
                    bundle.1 - i as f32 * 0.9 + sin * radius * 0.8,
                )
            } else {
                (hand.0 + (i - kept) as f32 * 5. - 2., hand.1)
            };
            let pose = &mut letter.pose;
            pose.center.0 += (goal.0 - pose.center.0) * follow;
            pose.center.1 += (goal.1 - pose.center.1) * follow;
            let tilt = (i as f32 * 1.7).sin() * 0.7;
            pose.angle += shortest_turn(pose.angle, tilt) * follow * 0.4;
        }
    }

    pub fn carried_count(&self) -> usize {
        self.carried.len()
    }

    /// 像撒花一样把捡来的字全抛上天。
    pub fn toss(&mut self) {
        for letter in std::mem::take(&mut self.carried) {
            let velocity = (
                self.random.signed() * 230.,
                -640. + self.random.signed() * 170.,
            );
            let spin = self.random.signed() * 14.;
            self.put_back(letter, velocity, spin);
        }
    }

    /// 被打断了：捡来的字就地松手。
    pub fn let_go(&mut self) {
        for letter in std::mem::take(&mut self.carried) {
            let velocity = (self.random.signed() * 50., 0.);
            let spin = self.random.signed() * 3.;
            self.put_back(letter, velocity, spin);
        }
    }

    fn put_back(&mut self, letter: Carried, velocity: Point, spin: f32) {
        let Pose { center, angle, .. } = letter.pose;
        let new = NewLetter {
            glyph: letter.glyph,
            owner: letter.owner,
            center: (center.0, center.1 - self.height),
            angle,
            size: self.shapes.extent(letter.glyph, PILE_SIZE),
            velocity,
            spin,
        };
        self.pile.push_aged(new, SHRINK);
    }

    /// XHot 手里的字，画在它身前。
    pub fn carried_sprites(&self) -> impl Iterator<Item = Sprite> + '_ {
        self.carried.iter().map(|c| sprite(c.glyph, c.pose, 1.))
    }

    pub fn floor(&self) -> f32 {
        self.height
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
        self.lifts.retain(
            |letter| matches!(letter.place, Place::Flying { leave, .. } if now < leave + RETURN),
        );
        self.shows.retain(|_, letters| {
            let same = |f: fn(&Place) -> bool| letters.iter().all(|letter| f(&letter.place));
            !same(|p| matches!(p, Place::Home)) && !same(|p| matches!(p, Place::Gone))
        });
    }

    fn pour(&mut self, elapsed: f32) {
        self.pour_wait = (self.pour_wait - elapsed).max(0.);
        // 等旧字淡得差不多了再倒。
        if self.pouring.is_empty()
            || self.pour_wait > 0.
            || self.ghosts.iter().any(|ghost| ghost.age < GHOST * 0.6)
        {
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
                velocity: (0., POUR_SPEED),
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
            || !self.strikes.is_empty()
            || !self.lifts.is_empty()
            || !self.ghosts.is_empty()
            || !self.pouring.is_empty()
            || !self.pile.is_settled()
            || self.is_too_high()
    }

    /// 列表里没有字在动：没有正在掉落、归位或飞过去的，也没有正在划的删除线。
    pub fn is_list_still(&self) -> bool {
        self.shows.is_empty() && self.strikes.is_empty() && self.lifts.is_empty()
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
        // 升起时显现，归位时消失。
        let shares = |start: f32, leave: f32| {
            let appear = ((self.now - start) / RISE).clamp(0., 1.);
            let vanish = ((self.now - leave) / RETURN).clamp(0., 1.);
            (appear, vanish)
        };
        // 前一个字的行、位置、消失了多少。
        let mut before: Option<(u64, Point, f32)> = None;
        for letter in &self.lifts {
            let row = rows.get(&letter.row);
            let last = row.map_or(0, |row| row.pens.len().saturating_sub(1));
            let home = self.home(letter.glyph, row, letter.index.min(last));
            let (Some(pose), Place::Flying { start, leave, .. }) =
                (self.flight(&letter.place, home), letter.place)
            else {
                continue;
            };
            let (appear, vanish) = shares(start, leave);
            if let Some((row, from, gone)) = before
                && row == letter.row
            {
                threads.push(Thread {
                    from,
                    to: pose.center,
                    opacity: appear * (1. - vanish.max(gone)),
                });
            }
            before = Some((letter.row, pose.center, vanish));
            sprites.push(sprite(letter.glyph, pose, 1. - vanish.powi(3)));
        }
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
                    let (appear, vanish) = shares(start, leave);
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

    /// `x` 处表面的高度，供伸手去捡。
    pub fn height_at_narrow(&self, x: f32) -> f32 {
        self.pile.height_at(x, 1.)
    }

    #[cfg(test)]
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

/// 删除线划到整行的多少时碰到各个字的中间，以及整行有多宽。
fn marks(count: usize, row: Option<&Row>) -> (Vec<f32>, f32) {
    if let Some(row) = row
        && row.pens.len() == count
    {
        // 先划完上一行再划下一行，所以把各行首尾相接来算。
        let widths = row.lines.iter().map(|line| (line.end - line.left).max(0.));
        let width: f32 = widths.clone().sum();
        let marks: Option<Vec<f32>> = (0..count)
            .map(|i| {
                let at = row.line_of(i)?;
                let line = &row.lines[at];
                let pen = row.pens[i];
                // 藏在省略号里的字，落笔点都一样。
                let next = match row.pens.get(i + 1) {
                    Some(next) if row.line_of(i + 1) == Some(at) => *next,
                    _ => line.end,
                };
                let middle = (pen + next.min(pen + ROW_SIZE)) / 2.;
                let before: f32 = widths.clone().take(at).sum();
                Some(((before + middle - line.left) / width).min(1.))
            })
            .collect();
        if let Some(marks) = marks.filter(|_| width > 0.) {
            return (marks, width);
        }
    }
    let marks = (0..count).map(|i| (i as f32 + 0.5) / count as f32);
    (marks.collect(), count as f32 * ROW_SIZE)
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

pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

/// 慢起慢停。
pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f32 = 380.;
    const H: f32 = 720.;
    const FRAME: f32 = 1. / 60.;

    fn scene(lang: Lang, done: usize) -> Scene {
        Scene::settled(W, H, 42, lang, done)
    }

    fn rows(task: u64, title: &str) -> HashMap<u64, Row> {
        let pens = (0..title.chars().count())
            .map(|i| 50. + i as f32 * 15.)
            .collect();
        HashMap::from([(
            task,
            Row {
                pens,
                lines: vec![Line {
                    first: 0,
                    left: 50.,
                    end: 50. + title.chars().count() as f32 * 15.,
                    baseline: 200.,
                }],
                cut: false,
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
            let mut scene = scene(lang, 0);
            assert!(!scene.is_active(), "开场应直接静止");
            let (_, height) = scene.peak();
            let area = scene.shapes.mean_area(lang);
            println!("{lang:?} 高 {height}，字的平均面积 {area}");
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
    fn strike_knocks_letters_off_from_left_to_right() {
        let title = "写周报，发邮件";
        let rows = rows(1, title);
        let mut scene = scene(Lang::Zh, 0);
        scene.complete(1, title, rows.get(&1));
        let mut seen = Vec::new();
        for _ in 0..60 {
            if let Some(visible) = scene.visible_letters(1) {
                let gone = visible.iter().filter(|v| !**v).count();
                assert!(visible[..gone].iter().all(|v| !*v), "先掉的应是前面的字");
                // 线头到了哪，字就掉到哪。
                let tip = scene.strike(1, true).0 * visible.len() as f32;
                assert!((tip - gone as f32).abs() < 1.2, "线头 {tip}，掉了 {gone}");
                seen.push(gone);
            }
            scene.advance(FRAME, &rows);
        }
        assert!(seen.is_sorted());
        assert!(seen.len() > 5, "应逐个松手，不是一起掉");
        assert!(scene.visible_letters(1).is_none(), "掉完后不再单独处理");
        assert_eq!(scene.strike(1, true), (1., 0.));
    }

    #[test]
    fn completing_then_undoing_restores_the_pile() {
        let title = "Design review 下周三 🎉";
        let rows = rows(9, title);
        let mut scene = scene(Lang::Zh, 0);
        let before = scene.letter_count();
        scene.complete(9, title, rows.get(&9));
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
        scene.complete(1, &title, rows.get(&1));
        for _ in 0..55 {
            scene.advance(FRAME, &rows);
        }
        assert!(scene.visible_letters(1).is_none(), "0.92 秒内应全部松手");
    }

    #[test]
    fn lifted_letters_hover_overhead_then_land_on_the_row() {
        let rows = rows(7, "写周报");
        let mut scene = scene(Lang::Zh, 0);
        let before = scene.letter_count();
        let over = (W / 2., 400.);
        scene.lift(7, 0..0, 3, "写周报".chars().enumerate(), over);
        assert!(scene.is_lifting());
        for _ in 0..40 {
            scene.advance(FRAME, &rows);
        }
        let (sprites, threads) = scene.flying(&rows);
        assert_eq!((sprites.len(), threads.len()), (3, 2));
        for sprite in &sprites {
            assert!((sprite.center.1 - over.1).abs() < 16., "{sprite:?}");
        }
        assert!(sprites.is_sorted_by(|a, b| a.center.0 < b.center.0));
        // 停下来才飞过去。
        for _ in 0..45 {
            scene.advance(FRAME, &rows);
        }
        assert!(!scene.is_lifting());
        scene.redirect_lifts(7, 9);
        let time = play(&mut scene, &HashMap::new());
        assert!(time < 1.5, "没有那一行时也要按时结束：{time}");
        assert_eq!(scene.letter_count(), before);
    }

    #[test]
    fn letters_stay_overhead_while_typing_goes_on() {
        let mut scene = scene(Lang::En, 0);
        let (none, over) = (HashMap::new(), (W / 2., 400.));
        let held = |scene: &Scene| -> Vec<usize> {
            let held = scene.lifts.iter().filter(|it| it.is_held(scene.now));
            held.map(|it| it.index).collect()
        };
        for i in 0..20 {
            let before = scene.flying(&none).0;
            scene.lift(1, i..i, 1, [(i, 'a')].into_iter(), over);
            let after = scene.flying(&none).0;
            for (a, b) in before.iter().zip(&after) {
                assert!((a.center.0 - b.center.0).abs() < 0.1, "不应跳动");
            }
            for _ in 0..12 {
                scene.advance(FRAME, &none);
            }
        }
        assert_eq!(held(&scene), Vec::from_iter(8..20), "只留最近的");
        // 选好字：拼音撤下，换成两个字；粘贴和删除不举新的字。
        scene.lift(1, 8..20, 2, (8..).zip("周报".chars()), over);
        assert_eq!(held(&scene), [8, 9]);
        scene.lift(1, 0..0, 3, std::iter::empty(), over);
        assert_eq!(held(&scene), [11, 12]);
        scene.lift(1, 12..13, 0, std::iter::empty(), over);
        assert_eq!(held(&scene), [11]);
        // 换到下一行，上一行的先送走。
        scene.lift(2, 0..0, 1, [(0, 'b')].into_iter(), over);
        assert_eq!(held(&scene), [0]);
    }

    #[test]
    fn a_long_lift_stays_inside_the_window() {
        let mut scene = scene(Lang::En, 0);
        let text = "abcdefghij".repeat(6);
        scene.lift(1, 0..0, 60, text.chars().enumerate(), (20., 400.));
        for _ in 0..35 {
            scene.advance(FRAME, &HashMap::new());
        }
        for sprite in scene.flying(&HashMap::new()).0 {
            assert!((10. ..W - 10.).contains(&sprite.center.0), "{sprite:?}");
        }
    }

    #[test]
    fn undo_pulls_the_strike_back() {
        let title = "写周报，发邮件";
        let rows = rows(1, title);
        let mut scene = scene(Lang::Zh, 0);
        scene.complete(1, title, rows.get(&1));
        for _ in 0..15 {
            scene.advance(FRAME, &rows);
        }
        let halfway = scene.strike(1, true).0;
        assert!((0.2..0.95).contains(&halfway), "{halfway}");
        scene.undo(1, title);
        assert!(
            (scene.strike(1, false).0 - halfway).abs() < 0.01,
            "不应跳变"
        );
        play(&mut scene, &rows);
        assert_eq!(scene.strike(1, false), (0., 0.));
    }

    #[test]
    fn letters_hidden_by_the_ellipsis_leave_last() {
        let row = Row {
            pens: vec![0., 15., 30., 45., 45., 45.],
            lines: vec![Line {
                end: 60.,
                ..Line::default()
            }],
            cut: true,
        };
        let (marks, width) = marks(6, Some(&row));
        assert_eq!(width, 60.);
        assert!(marks.is_sorted() && marks[5] <= 1.);
        assert_eq!(marks[3], marks[4]);
    }

    #[test]
    fn strike_crosses_the_first_line_before_the_second() {
        let line = |first, end, baseline| Line {
            first,
            left: 10.,
            end,
            baseline,
        };
        let row = Row {
            pens: vec![10., 25., 40., 10., 25.],
            lines: vec![line(0, 55., 20.), line(3, 40., 42.)],
            cut: false,
        };
        let (marks, width) = marks(5, Some(&row));
        assert_eq!(width, 75.);
        assert!(marks.is_sorted_by(|a, b| a < b), "{marks:?}");
        assert!(marks[2] < 0.6 && marks[3] > 0.6, "{marks:?}");
        let mut scene = scene(Lang::Zh, 0);
        let glyph = scene.shapes.id('写').unwrap();
        let y = |i| scene.home(glyph, Some(&row), i).unwrap().center.1;
        assert!((y(3) - y(2) - 22.).abs() < 1e-3);
    }

    #[test]
    fn picked_letters_come_back_and_can_still_be_undone() {
        let title = "捡起来的字";
        let rows = rows(4, title);
        for toss in [true, false] {
            let mut scene = scene(Lang::Zh, 0);
            let before = scene.letter_count();
            scene.complete(4, title, rows.get(&4));
            play(&mut scene, &rows);
            let (x, up) = scene.peak();
            while scene.carried_count() < 8 {
                assert!(scene.pick((x, H - up), 60.));
            }
            scene.carry(FRAME, (x, H - up), (x, H - up - 12.), 1);
            assert_eq!(scene.letter_count(), before + 5 - 8);
            if toss {
                scene.toss();
                play(&mut scene, &rows);
                assert_eq!(scene.letter_count(), before + 5);
            }
            // 没抛就撤销：手里的字也要能找回来。
            scene.undo(4, title);
            assert_eq!(scene.carried_count(), 0);
            assert_eq!(scene.letter_count(), before);
        }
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
                scene.complete(3, title, rows.get(&3));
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
            scene.complete(task, &title, all.get(&task));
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
    fn opening_pours_the_whole_pile_from_above() {
        for lang in Lang::ALL {
            let mut scene = Scene::new(W, H, 42);
            scene.pour_in(lang, 0);
            assert_eq!(scene.letter_count(), 0, "开场时地上还没有字");
            scene.advance(FRAME, &HashMap::new());
            assert!(scene.pile_sprites().all(|sprite| sprite.center.1 < 40.));
            let time = play(&mut scene, &HashMap::new());
            assert!(time < 12., "用了 {time} 秒");
            let height = scene.peak().1;
            assert!((70. ..150.).contains(&height), "山高 {height}");
        }
    }

    #[test]
    fn switching_days_midway_keeps_every_letter() {
        let title = "切换日期";
        let rows = rows(2, title);
        let mut scene = scene(Lang::Zh, 0);
        let before = scene.letter_count();
        scene.complete(2, title, rows.get(&2));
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
