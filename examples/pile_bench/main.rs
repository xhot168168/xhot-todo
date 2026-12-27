//! 里程碑 1 的验证窗口。
//!
//! - `cargo run --release --example pile_bench`：点击窗口，掉落一条任务。
//! - `cargo run --release --example pile_bench -- --bench`：自动测帧率，约 30 秒，结束后打印结果并退出。
//! - 再加 `--display=1`：窗口开在第 2 块显示器上，用来测不同倍率的屏幕。

mod stats;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, Hsla, MouseButton, Pixels, Point, ScaledPixels, SharedString, Size,
    TitlebarOptions, TransformationMatrix, Window, WindowBounds, WindowOptions, canvas, div, point,
    prelude::*, px, radians, rgb, size,
};
use stats::Samples;
use xhot_todo::glyph::{Glyph, GlyphFont};
use xhot_todo::pile::{MAX_LETTERS, NewLetter, Pile};

const WIDTH: f32 = 380.;
const HEIGHT: f32 = 720.;
const FONT_SIZE: f32 = 15.;
/// 字落进山里后缩到原来的多少。
const PILE_SCALE: f32 = 0.7;
const SHRINK: Duration = Duration::from_millis(400);
/// 相邻两个字脱落的间隔。
const PEEL: Duration = Duration::from_millis(35);
const ROW: (f32, f32) = (40., 200.);

const TASKS: &[&str] = &[
    "回复客户邮件并确认下周的会议时间",
    "Design review with PM",
    "修复 onboarding 流程的 3 个问题",
    "Project Blue - Full Screen",
    "整理本月报销单据，发给财务",
    "Collect items from the mailbox",
];

const BENCH_ROUNDS: usize = 6;
const ROUND: Duration = Duration::from_millis(2500);
const IDLE_CHECK: Duration = Duration::from_secs(2);

/// 还挂在任务行里、等着脱落的字。
struct Hanging {
    glyph: usize,
    /// 相对落笔点（行首基线）的左上角。
    x: f32,
    top: f32,
    release_at: Instant,
}

enum Bench {
    Off,
    /// 灌满字母山，等它静止。
    Filling {
        since: Instant,
    },
    /// 第几轮完成任务。
    Round {
        index: usize,
        since: Instant,
    },
    /// 等最后一轮静止，再确认不重绘。
    Settling {
        since: Instant,
    },
    Idle,
}

struct Spike {
    font: GlyphFont,
    glyphs: Vec<Glyph>,
    glyph_ids: HashMap<char, usize>,
    names: Vec<SharedString>,
    pile: Pile,
    hanging: Vec<Hanging>,
    /// 已脱落的字：字形编号与脱落时刻。
    drops: Vec<(usize, Instant)>,
    next_task: usize,
    last_frame: Option<Instant>,
    renders: usize,
    bench: Bench,
    interval: Samples,
    physics: Samples,
    paint: Rc<RefCell<Samples>>,
}

impl Spike {
    fn new(bench: bool, font: GlyphFont) -> Self {
        let mut this = Self {
            font,
            glyphs: Vec::new(),
            glyph_ids: HashMap::new(),
            names: Vec::new(),
            pile: Pile::new(WIDTH),
            hanging: Vec::new(),
            drops: Vec::new(),
            next_task: 0,
            last_frame: None,
            renders: 0,
            bench: Bench::Off,
            interval: Samples::default(),
            physics: Samples::default(),
            paint: Rc::default(),
        };
        this.fill();
        if bench {
            this.bench = Bench::Filling {
                since: Instant::now(),
            };
        }
        this
    }

    fn glyph_id(&mut self, ch: char) -> Option<usize> {
        if let Some(id) = self.glyph_ids.get(&ch) {
            return Some(*id);
        }
        let glyph = self.font.glyphs(&ch.to_string()).pop()??;
        let id = self.glyphs.len();
        self.names.push(format!("glyph/{ch}").into());
        self.glyphs.push(glyph);
        self.glyph_ids.insert(ch, id);
        Some(id)
    }

    fn drop_letter(&mut self, glyph: usize, center: (f32, f32), velocity: (f32, f32), spin: f32) {
        let shape = &self.glyphs[glyph];
        let scale = FONT_SIZE * PILE_SCALE;
        let id = self.drops.len();
        self.drops.push((glyph, Instant::now()));
        self.pile.push(
            NewLetter {
                glyph: id,
                owner: None,
                // 物理的地面在 y = 0，对应窗口底边。
                center: (center.0, center.1 - HEIGHT),
                angle: 0.,
                // 标点太薄会卡进缝里抖动，给碰撞盒一个下限。
                size: (
                    (shape.width * scale).max(2.5),
                    (shape.height * scale).max(2.5),
                ),
                velocity,
                spin,
            },
            true,
        );
    }

    /// 从中间上方倒下 600 个字。
    fn fill(&mut self) {
        let text: Vec<char> = TASKS.concat().chars().filter(|c| *c != ' ').collect();
        for i in 0..MAX_LETTERS {
            let Some(glyph) = self.glyph_id(text[i % text.len()]) else {
                continue;
            };
            let (column, row) = ((i % 12) as f32, (i / 12) as f32);
            let center = (WIDTH / 2. + (column - 5.5) * 14., HEIGHT * 0.5 - row * 14.);
            self.drop_letter(glyph, center, (0., 200.), (i % 7) as f32 - 3.);
        }
    }

    /// 完成一条任务：从最后一个字开始依次脱落。
    fn complete_task(&mut self) {
        let text = TASKS[self.next_task % TASKS.len()];
        self.next_task += 1;
        let start = Instant::now();
        let count = text.chars().count();
        let mut pen = 0.;
        for (i, ch) in text.chars().enumerate() {
            let Some(id) = self.glyph_id(ch) else {
                pen += FONT_SIZE * 0.3;
                continue;
            };
            let glyph = &self.glyphs[id];
            let x = pen + glyph.left * FONT_SIZE;
            // 验证用的近似字距；正式版直接取界面排版结果。
            pen += (glyph.left.max(0.) * 2. + glyph.width) * FONT_SIZE;
            self.hanging.push(Hanging {
                glyph: id,
                x,
                top: glyph.top * FONT_SIZE,
                release_at: start + PEEL * (count - 1 - i) as u32,
            });
        }
    }

    fn release_due(&mut self, now: Instant) {
        let (due, rest) = std::mem::take(&mut self.hanging)
            .into_iter()
            .partition(|h: &Hanging| h.release_at <= now);
        self.hanging = rest;
        for h in due {
            let glyph = &self.glyphs[h.glyph];
            let center = (
                ROW.0 + h.x + glyph.width * FONT_SIZE / 2.,
                ROW.1 - h.top + glyph.height * FONT_SIZE / 2.,
            );
            let spin = (self.drops.len() % 5) as f32 * 1.6 - 3.2;
            self.drop_letter(h.glyph, center, (70., 0.), spin);
        }
    }

    fn is_active(&self) -> bool {
        !self.hanging.is_empty() || !self.pile.is_settled()
    }

    fn tick(&mut self, now: Instant, cx: &mut Context<Self>) {
        let elapsed = self.last_frame.map(|at| now - at);
        self.release_due(now);
        let before = Instant::now();
        self.pile.advance(elapsed.unwrap_or_default().as_secs_f32());
        let physics = before.elapsed();

        match self.bench {
            Bench::Off | Bench::Idle => {}
            Bench::Filling { since } => {
                if self.pile.is_settled() || since.elapsed() > Duration::from_secs(12) {
                    println!(
                        "灌满 {} 字用时 {:.1}s，已静止：{}，山高 {:.0}px",
                        self.pile.len(),
                        since.elapsed().as_secs_f32(),
                        self.pile.is_settled(),
                        self.pile.peak(14.).1
                    );
                    self.paint.borrow_mut().clear();
                    self.complete_task();
                    self.bench = Bench::Round {
                        index: 0,
                        since: now,
                    };
                }
            }
            Bench::Round { index, since } => {
                if let Some(elapsed) = elapsed {
                    self.interval.push(elapsed);
                }
                self.physics.push(physics);
                if now - since >= ROUND {
                    if index + 1 < BENCH_ROUNDS {
                        self.complete_task();
                        self.bench = Bench::Round {
                            index: index + 1,
                            since: now,
                        };
                    } else {
                        self.report();
                        self.bench = Bench::Settling { since: now };
                    }
                }
            }
            Bench::Settling { since } => {
                let settled = !self.is_active();
                if settled || since.elapsed() > Duration::from_secs(10) {
                    println!(
                        "最后一轮后 {:.1}s 静止：{settled}",
                        since.elapsed().as_secs_f32()
                    );
                    self.bench = Bench::Idle;
                    self.check_idle(cx);
                }
            }
        }
        self.last_frame = Some(now);
    }

    fn report(&self) {
        let paint = self.paint.borrow();
        println!("完成任务 {BENCH_ROUNDS} 轮，共 {} 帧", self.interval.len());
        println!("  帧间隔  {}", self.interval.summary());
        println!(
            "  低于 60fps 的帧（间隔 > 17.5ms）{:.2}%",
            self.interval.share_over(17.5) * 100.
        );
        println!("  物理    {}", self.physics.summary());
        println!("  提交绘制 {}", paint.summary());
    }

    /// 静止后等一会儿，数这段时间里又重绘了几次。
    fn check_idle(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let timer = |d| cx.background_executor().timer(d);
            timer(Duration::from_millis(500)).await;
            let before = this.read_with(cx, |this, _| this.renders).unwrap_or(0);
            timer(IDLE_CHECK).await;
            let after = this.read_with(cx, |this, _| this.renders).unwrap_or(0);
            println!(
                "静止后 {}s 内重绘 {} 次",
                IDLE_CHECK.as_secs(),
                after - before
            );
            cx.update(|cx| cx.quit());
        })
        .detach();
    }
}

/// 一个字这一帧怎么画。
struct Sprite {
    name: SharedString,
    svg: Arc<str>,
    size: Size<Pixels>,
    center: (f32, f32),
    angle: f32,
    scale: f32,
}

fn paint_sprite(sprite: &Sprite, color: Hsla, window: &mut Window, cx: &App) {
    let dpr = window.scale_factor();
    let scaled = |x: f32, y: f32| point(ScaledPixels(x * dpr), ScaledPixels(y * dpr));
    // `paint_svg` 会把 bounds 取整到像素，直接用它定位，慢速移动时会抖。
    // 所以 bounds 固定在原点，位置全部放进变换矩阵。
    let (w, h) = (f32::from(sprite.size.width), f32::from(sprite.size.height));
    let transform = TransformationMatrix::unit()
        .translate(scaled(sprite.center.0, sprite.center.1))
        .rotate(radians(sprite.angle))
        .scale(size(sprite.scale, sprite.scale))
        .translate(scaled(-w / 2., -h / 2.));
    let bounds = Bounds::new(Point::default(), sprite.size);
    if let Err(error) = window.paint_svg(
        bounds,
        sprite.name.clone(),
        Some(sprite.svg.as_bytes()),
        transform,
        color,
        cx,
    ) {
        eprintln!("画 {} 失败：{error}", sprite.name);
    }
}

impl Render for Spike {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        self.renders += 1;
        self.tick(now, cx);
        if self.is_active() || !matches!(self.bench, Bench::Off | Bench::Idle) {
            window.request_animation_frame();
        } else {
            // 静止期间不计时，下次从头开始。
            self.last_frame = None;
        }

        let sprite = |glyph: usize, center, angle, scale| {
            let shape = &self.glyphs[glyph];
            Sprite {
                name: self.names[glyph].clone(),
                svg: shape.svg.clone(),
                size: size(px(shape.width * FONT_SIZE), px(shape.height * FONT_SIZE)),
                center,
                angle,
                scale,
            }
        };
        let mut sprites: Vec<Sprite> = self
            .pile
            .letters()
            .map(|letter| {
                let (glyph, at) = self.drops[letter.glyph];
                let t = ((now - at).as_secs_f32() / SHRINK.as_secs_f32()).min(1.);
                sprite(
                    glyph,
                    (letter.center.0, letter.center.1 + HEIGHT),
                    letter.angle,
                    1. + (PILE_SCALE - 1.) * t,
                )
            })
            .collect();
        sprites.extend(self.hanging.iter().map(|h| {
            let shape = &self.glyphs[h.glyph];
            let center = (
                ROW.0 + h.x + shape.width * FONT_SIZE / 2.,
                ROW.1 - h.top + shape.height * FONT_SIZE / 2.,
            );
            sprite(h.glyph, center, 0., 1.)
        }));

        let samples = self.paint.clone();
        div()
            .size_full()
            .bg(rgb(0xF6F6F4))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if matches!(this.bench, Bench::Off) {
                        this.complete_task();
                        cx.notify();
                    }
                }),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, cx| {
                        let before = Instant::now();
                        let color = rgb(0x1B1B1A).into();
                        for sprite in &sprites {
                            paint_sprite(sprite, color, window, cx);
                        }
                        samples.borrow_mut().push(before.elapsed());
                    },
                )
                .size_full(),
            )
    }
}

fn main() {
    let bench = std::env::args().any(|arg| arg == "--bench");
    let display =
        std::env::args().find_map(|arg| arg.strip_prefix("--display=")?.parse::<usize>().ok());
    let Some(font) = GlyphFont::system() else {
        eprintln!("找不到可用的系统中文字体");
        std::process::exit(1);
    };
    gpui_platform::application().run(move |cx: &mut App| {
        let display_id = display
            .and_then(|index| cx.displays().get(index).cloned())
            .map(|display| display.id());
        let bounds = Bounds::centered(display_id, size(px(WIDTH), px(HEIGHT)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("xhot-todo".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                display_id,
                is_resizable: false,
                // 默认在失去焦点时降到 30fps，会让测量失真。
                inactive_frame_interval: None,
                ..Default::default()
            },
            move |window, cx| {
                println!("屏幕倍率 {}", window.scale_factor());
                cx.new(|_| Spike::new(bench, font))
            },
        );
        cx.spawn(async move |cx| {
            if let Err(error) = opened.await {
                eprintln!("打不开窗口：{error}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}
