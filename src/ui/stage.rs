//! 舞台：把文字山、飞行中的字、XHot 和撤销按钮画在列表之上，并按帧推进。

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, EntityId, Hsla, MouseDownEvent, MouseMoveEvent, PathBuilder, Pixels,
    Point, ScaledPixels, SharedString, Size, TransformationMatrix, Window, canvas, div, point,
    prelude::*, px, radians, size,
};
use jiff::civil::Date;

use super::task_list::NEW_ROW;
use super::title::Rows;
use super::widgets::{icon, pressable_on};
use super::xhot::{self, Xhot};
use super::{TodoApp, icons};
use crate::scene::{PILE_SIZE, Scene, Sprite, falling_count};
use crate::theme::blend;

/// 撤销按钮出现后停留多久。
const UNDO_STAY: Duration = Duration::from_secs(5);
const UNDO_SIDE: f32 = 28.;
/// 按钮与火苗尖之间的空隙。
const UNDO_GAP: f32 = 6.;
const UNDO_FADE: f32 = 0.18;
const APPEAR: f32 = 0.3;
/// 多久没有操作，XHot 开始闲时动作。
const IDLE: Duration = Duration::from_millis(2500);
/// 隔多久眨眼、扭头张望一次。中间完全不重绘，省电。
const LOOK_EVERY: Duration = Duration::from_secs(10);
/// 隔多久走动捡字、撒花一次。
const WORK_EVERY: Duration = Duration::from_secs(60);
/// 静止时多久看一次是否该开始。
const IDLE_CHECK: Duration = Duration::from_millis(500);
/// 闲时动作两次重绘至少隔多久：约 60 帧，留一点余量给刷新的抖动。
const IDLE_FRAME: Duration = Duration::from_millis(14);
const RING: f32 = 0.45;
/// 鼠标离 XHot 多近时，拨动文字会让它摇晃。
const SHAKE_REACH: f32 = 110.;

/// 到 `due` 之后的第一次屏幕刷新时重绘 `view`，始终对齐刷新，不会忽快忽慢。
fn redraw_at(due: Instant, turn: (Rc<Cell<u64>>, u64), view: EntityId, window: &Window) {
    window.on_next_frame(move |window, cx| {
        if turn.0.get() != turn.1 {
            return;
        }
        if Instant::now() >= due {
            cx.notify(view);
        } else {
            redraw_at(due, turn, view, window);
        }
    });
}

/// 圆环正从 `from` 变到当前完成度。
struct RingShift {
    from: f32,
    since: Instant,
}

pub struct Stage {
    pub scene: Scene,
    pub rows: Rows,
    pub xhot: Xhot,
    names: HashMap<usize, SharedString>,
    rings: HashMap<Date, RingShift>,
    last_frame: Option<Instant>,
    /// 开场的山淡入的程度；算好之前是 `None`。
    appeared: Option<f32>,
    /// 底部给山和 XHot 留出的高度。
    reserve: Option<f32>,
    undo_until: Option<Instant>,
    undo_opacity: f32,
    hovering: bool,
    mouse: (f32, f32),
    /// 用户最近一次操作。
    touched: Instant,
    /// 上一次张望、上一次捡字演完的时刻；用户操作后清空。
    looked: Option<Instant>,
    worked: Option<Instant>,
    /// 第几次推进，用来认出过期的重绘约定。
    turn: Rc<Cell<u64>>,
}

impl Stage {
    pub fn new(viewport: Size<Pixels>) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos() as u64);
        Self {
            scene: Scene::new(viewport.width.into(), viewport.height.into(), seed),
            rows: Rows::default(),
            xhot: Xhot::default(),
            names: HashMap::new(),
            rings: HashMap::new(),
            last_frame: None,
            appeared: None,
            reserve: None,
            undo_until: None,
            undo_opacity: 0.,
            hovering: false,
            mouse: (0., 0.),
            touched: Instant::now(),
            looked: None,
            worked: None,
            turn: Rc::default(),
        }
    }

    fn ring_share(&self, date: Date, (done, total): (usize, usize)) -> f32 {
        let share = done as f32 / total.max(1) as f32;
        self.rings.get(&date).map_or(share, |shift| {
            let t = shift.progress();
            shift.from + (share - shift.from) * t
        })
    }

    /// 列表底部要让出多高。
    pub fn reserve(&self) -> f32 {
        self.reserve.unwrap_or(110. + xhot::HEIGHT)
    }

    /// 推进到现在。返回是否还要继续重绘。
    fn tick(&mut self, viewport: Size<Pixels>, can_undo: bool) -> bool {
        let now = Instant::now();
        let dt = self
            .last_frame
            .map_or(0., |at| (now - at).as_secs_f32())
            .min(1. / 30.);
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        self.scene.resize(width, height);
        self.scene.advance(dt, &self.rows.borrow());

        let mut active = self.scene.is_active();
        if let Some(appeared) = &mut self.appeared {
            *appeared = (*appeared + dt / APPEAR).min(1.);
            active |= *appeared < 1.;
            let (performing, working) = (self.xhot.is_performing(), self.xhot.is_working());
            self.xhot.update(dt, width, &mut self.scene);
            if performing && !self.xhot.is_performing() {
                self.looked = Some(now);
                if working {
                    self.worked = Some(now);
                }
            }
            active |= self.xhot.is_active();
            if self.may_perform() {
                let rested = |at: Instant| at.elapsed() > WORK_EVERY;
                self.xhot.perform(self.worked.is_none_or(rested));
                active = true;
            }

            let goal = self.scene.peak().1 + xhot::HEIGHT + 6.;
            let reserve = self.reserve.get_or_insert(goal);
            // 山静止后再调整列表高度，掉字时列表不跟着抖。
            if !self.scene.is_active() && (goal - *reserve).abs() > 0.5 {
                *reserve += (goal - *reserve) * (dt * 9.).min(1.);
                active = true;
            }
        }

        let wanted = can_undo && (self.hovering || self.undo_until.is_some_and(|at| now < at));
        let goal = if wanted { 1. } else { 0. };
        self.undo_opacity += (goal - self.undo_opacity).clamp(-dt / UNDO_FADE, dt / UNDO_FADE);
        active |= self.undo_opacity != goal;

        self.rings.retain(|_, shift| shift.progress() < 1.);
        active |= !self.rings.is_empty();
        self.last_frame = active.then_some(now);
        active
    }

    /// 用户歇手一会儿、一切都停下来以后，XHot 才开始闲时动作。
    fn may_perform(&self) -> bool {
        self.appeared == Some(1.)
            && self.touched.elapsed() > IDLE
            && self.looked.is_none_or(|at| at.elapsed() > LOOK_EVERY)
            && self.undo_opacity == 0.
            && !self.scene.is_active()
            && !self.xhot.is_active()
    }

    /// 用户有操作：打断闲时动作，重新计时。
    fn touch(&mut self) {
        self.touched = Instant::now();
        self.looked = None;
        self.worked = None;
        self.xhot.interrupt(&mut self.scene);
    }

    /// XHot 把刚写定的字举过头顶，再送到 `row` 那一行。
    pub fn lift(&mut self, row: u64, letters: Vec<(usize, char)>, height: f32) {
        if self.appeared.is_none() {
            return;
        }
        self.touch();
        let mut top = height - self.xhot.lift() - xhot::HEIGHT - 12.;
        if self.undo_opacity > 0. {
            // 头顶还有撤销按钮，举得更高一些。
            top -= UNDO_GAP + UNDO_SIDE;
        }
        let over = (self.xhot.x(), top);
        self.scene.lift(row, letters.into_iter(), over);
    }

    /// 撤销按钮的中心。
    fn undo_center(&self, height: f32) -> (f32, f32) {
        let foot = height - self.xhot.lift();
        (
            self.xhot.x(),
            foot - xhot::HEIGHT - UNDO_GAP - UNDO_SIDE / 2.,
        )
    }

    /// `at` 是否在 XHot 或它头顶的按钮上。
    fn is_over_xhot(&self, at: (f32, f32), height: f32) -> bool {
        let top = self.undo_center(height).1 - UNDO_SIDE / 2.;
        let foot = height - self.xhot.lift();
        self.appeared.is_some() && (at.0 - self.xhot.x()).abs() < 20. && (top..foot).contains(&at.1)
    }

    fn shapes(&mut self, sprites: impl Iterator<Item = Sprite>, opacity: f32) -> Vec<Shape> {
        sprites
            .map(|sprite| {
                let glyph = self.scene.glyph(sprite.glyph);
                let name = self
                    .names
                    .entry(sprite.glyph)
                    .or_insert_with(|| format!("glyph/{}", glyph.ch).into());
                Shape {
                    name: name.clone(),
                    svg: glyph.svg.clone(),
                    // 按山里的字号取图，静止时才最清晰。
                    size: size(px(glyph.width * PILE_SIZE), px(glyph.height * PILE_SIZE)),
                    center: sprite.center,
                    angle: sprite.angle,
                    scale: sprite.size / PILE_SIZE,
                    opacity: sprite.opacity * opacity,
                }
            })
            .collect()
    }
}

impl RingShift {
    fn progress(&self) -> f32 {
        let t = (self.since.elapsed().as_secs_f32() / RING).min(1.);
        1. - (1. - t).powi(3)
    }
}

/// 一个字这一帧怎么画。
struct Shape {
    name: SharedString,
    svg: Arc<str>,
    size: Size<Pixels>,
    center: (f32, f32),
    angle: f32,
    scale: f32,
    opacity: f32,
}

impl Shape {
    /// 描一圈底色再画，叠在一起也分得清每个字。
    fn paint_outlined(&self, color: Hsla, edge: Hsla, window: &mut Window, cx: &App) {
        for (dx, dy) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
            let center = (self.center.0 + dx, self.center.1 + dy);
            self.paint_at(center, edge, window, cx);
        }
        self.paint(color, window, cx);
    }

    fn paint(&self, color: Hsla, window: &mut Window, cx: &App) {
        self.paint_at(self.center, color, window, cx);
    }

    fn paint_at(&self, center: (f32, f32), color: Hsla, window: &mut Window, cx: &App) {
        let dpr = window.scale_factor();
        let scaled = |x: f32, y: f32| point(ScaledPixels(x * dpr), ScaledPixels(y * dpr));
        // `paint_svg` 会把 bounds 取整到像素，直接用它定位，慢速移动时会抖。
        // 所以 bounds 固定在原点，位置全部放进变换矩阵。
        let (w, h) = (f32::from(self.size.width), f32::from(self.size.height));
        let transform = TransformationMatrix::unit()
            .translate(scaled(center.0, center.1))
            .rotate(radians(self.angle))
            .scale(size(self.scale, self.scale))
            .translate(scaled(-w / 2., -h / 2.));
        let painted = window.paint_svg(
            Bounds::new(Point::default(), self.size),
            self.name.clone(),
            Some(self.svg.as_bytes()),
            transform,
            color.opacity(self.opacity),
            cx,
        );
        if let Err(error) = painted {
            eprintln!("画 {} 失败：{error}", self.name);
        }
    }
}

impl TodoApp {
    /// 在后台算好开场的山，之后等着开始闲时动作。
    pub(super) fn start_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let job = self.stage.scene.prepare(self.lang, self.done_letters());
        let pile = cx.background_executor().spawn(async move { job() });
        cx.spawn_in(window, async move |this, cx| {
            let pile = pile.await;
            let ready = this.update(cx, |this, cx| {
                this.stage.scene.arrive(pile);
                this.stage.appeared = Some(0.);
                cx.notify();
            });
            if ready.is_err() {
                return;
            }
            // 开演后由逐帧重绘接着推进，这里只负责在静止时叫醒它。
            loop {
                cx.background_executor().timer(IDLE_CHECK).await;
                let checked = this.update(cx, |this, cx| {
                    if this.stage.may_perform() {
                        cx.notify();
                    }
                });
                if checked.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// 历史上完成的任务里，会掉进山里的总字数。
    pub(super) fn done_letters(&self) -> usize {
        self.store
            .tasks()
            .filter(|task| task.is_done())
            .map(|task| falling_count(&task.title))
            .sum()
    }

    /// 在改动 `date` 的任务之前调用，圆环会从现在的样子过渡过去。
    pub(super) fn shift_ring(&mut self, date: Date) {
        let progress = self.store.progress(date);
        if progress.1 > 0 {
            let from = self.stage.ring_share(date, progress);
            let since = Instant::now();
            self.stage.rings.insert(date, RingShift { from, since });
        }
    }

    /// 圆环此刻的完成度和颜色；没有任务时是 `None`。
    pub(super) fn ring(&self, date: Date) -> Option<(f32, Hsla)> {
        let progress = self.store.progress(date);
        if progress.1 == 0 {
            return None;
        }
        let share = progress.0 as f32 / progress.1 as f32;
        let color = self.theme.ring_color(share);
        let color = self.stage.rings.get(&date).map_or(color, |shift| {
            blend(self.theme.ring_color(shift.from), color, shift.progress())
        });
        Some((self.stage.ring_share(date, progress), color))
    }

    pub(super) fn tick_stage(&mut self, window: &Window, cx: &Context<Self>) {
        let can_undo = !self.is_past() && self.store.latest_done(self.selected).is_some();
        self.place_editor(cx);
        let active = self.stage.tick(window.viewport_size(), can_undo);
        // 删除线划完的那一刻起，各行开始换位置。
        let dragging = self.tick_drag();
        let sliding = self.tick_places() || dragging;
        let shifting = self.tick_theme() || sliding;
        // 换一个编号，之前约好的重绘随之作废，免得几条约定叠在一起越画越勤。
        let turn = self.stage.turn.get() + 1;
        self.stage.turn.set(turn);
        if !active && !shifting {
            return;
        }
        if shifting || !self.stage.xhot.is_performing() {
            window.request_animation_frame();
            return;
        }
        // 闲时动作会一直循环，画得省一些。窗口不在前台时，GPUI 自己会再降到 30 帧。
        redraw_at(
            Instant::now() + IDLE_FRAME,
            (self.stage.turn.clone(), turn),
            cx.entity_id(),
            window,
        );
    }

    /// 输入框里的字排在哪，也告诉舞台，举起的字好飞过去。
    fn place_editor(&self, cx: &Context<Self>) {
        let mut rows = self.stage.rows.borrow_mut();
        rows.remove(&NEW_ROW);
        if let Some(editor) = &self.editor
            && let Some(row) = editor.input().read(cx).row()
        {
            rows.insert(editor.row(), row);
        }
    }

    /// 刚完成一条：XHot 笑一下，头顶的撤销按钮停留几秒。
    pub(super) fn offer_undo(&mut self, cx: &mut Context<Self>) {
        self.stage.undo_until = Some(Instant::now() + UNDO_STAY);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(UNDO_STAY).await;
            // 到点后重绘一次，淡出才会开始。
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    pub(super) fn hide_undo(&mut self) {
        self.stage.undo_until = None;
        self.stage.undo_opacity = 0.;
    }

    pub(super) fn undo_latest(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.store.latest_done(self.selected).map(|task| task.id) else {
            return;
        };
        self.toggle_done(id, false, cx);
        self.scroll_to_row(id);
        self.offer_undo(cx);
    }

    /// 任何操作都会打断闲时动作。
    pub(super) fn touch(&mut self, cx: &mut Context<Self>) {
        if self.stage.xhot.is_performing() {
            cx.notify();
        }
        self.stage.touch();
    }

    pub(super) fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = (f32::from(event.position.x), f32::from(event.position.y));
        let height = f32::from(window.viewport_size().height);
        let before = std::mem::replace(&mut self.stage.mouse, at);
        if at != before {
            self.touch(cx);
        }
        if self.palette || self.drag.as_ref().is_some_and(|drag| drag.lifted) {
            self.stage.scene.stop_stirring();
            return;
        }
        let hovering = self.stage.is_over_xhot(at, height);
        if hovering != self.stage.hovering {
            self.stage.hovering = hovering;
            cx.notify();
        }
        // 去点头顶的按钮时不该顺手把山搅乱。
        if hovering {
            self.stage.scene.stop_stirring();
        } else if self.stage.scene.stir(at) {
            let foot = (self.stage.xhot.x(), height - self.stage.xhot.lift());
            let distance = (at.0 - foot.0).hypot(at.1 - foot.1);
            if distance < SHAKE_REACH {
                let near = 1. - distance / SHAKE_REACH;
                self.stage.xhot.shake((at.0 - before.0) * 0.12 * near);
            }
            cx.notify();
        }
    }

    pub(super) fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = (f32::from(event.position.x), f32::from(event.position.y));
        let height = f32::from(window.viewport_size().height);
        if !self.palette && !self.stage.is_over_xhot(at, height) && self.stage.scene.burst(at) {
            let away = self.stage.xhot.x() - at.0;
            let near = 1. - (away.abs() / SHAKE_REACH).min(1.);
            self.stage.xhot.shake(away.signum() * 3.5 * near);
            cx.notify();
        }
    }

    /// 盖在列表之上、弹层之下的一层。
    pub(super) fn render_stage(&mut self) -> impl IntoElement + use<> {
        let theme = self.theme;
        let opacity = self.stage.appeared.unwrap_or(0.);
        let pile: Vec<Sprite> = self.stage.scene.pile_sprites().collect();
        let (flying, threads) = self.stage.scene.flying(&self.stage.rows.borrow());
        let pile = self.stage.shapes(pile.into_iter(), opacity);
        let flying = self.stage.shapes(flying.into_iter(), 1.);
        let carried: Vec<Sprite> = self.stage.scene.carried_sprites().collect();
        let carried = self.stage.shapes(carried.into_iter(), 1.);
        // 画的时候才用得到的姿势，拷一份进去，不必借用整个窗口状态。
        let xhot = self.stage.appeared.map(|_| self.stage.xhot.clone());
        canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                let floor = f32::from(bounds.bottom());
                for shape in &pile {
                    shape.paint(theme.text, window, cx);
                }
                if let Some(xhot) = &xhot {
                    xhot.paint_body(floor, &theme, opacity, window);
                    for shape in &carried {
                        shape.paint_outlined(theme.text, theme.background, window, cx);
                    }
                    xhot.paint_head(floor, &theme, opacity, window, cx);
                }
                for thread in &threads {
                    let mut line = PathBuilder::stroke(px(1.));
                    line.move_to(point(px(thread.from.0), px(thread.from.1)));
                    line.line_to(point(px(thread.to.0), px(thread.to.1)));
                    if let Ok(line) = line.build() {
                        window.paint_path(line, theme.text.opacity(0.3 * thread.opacity));
                    }
                }
                for shape in &flying {
                    shape.paint(theme.text, window, cx);
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    pub(super) fn render_undo(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if self.stage.undo_opacity <= 0. || self.stage.appeared.is_none() {
            return None;
        }
        let theme = &self.theme;
        let (x, y) = self
            .stage
            .undo_center(f32::from(window.viewport_size().height));
        let side = px(UNDO_SIDE);
        Some(
            div()
                .absolute()
                .left(px(x) - side / 2.)
                .top(px(y) - side / 2.)
                .opacity(self.stage.undo_opacity)
                .child(
                    pressable_on(
                        "undo",
                        UNDO_SIDE / 2.,
                        theme.accent.opacity(0.85),
                        theme.on_accent,
                    )
                    .size(side)
                    .bg(theme.accent)
                    .flex()
                    .items_center()
                    .justify_center()
                    .aria_label(self.texts().undo)
                    .child(icon(icons::UNDO, 16., theme.on_accent))
                    .on_click(cx.listener(|this, _, _, cx| this.undo_latest(cx))),
                ),
        )
    }
}
