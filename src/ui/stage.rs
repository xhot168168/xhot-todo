//! 舞台：把文字山、飞行中的字、XHot 和撤销按钮画在列表之上，并按帧推进。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, Context, Hsla, MouseDownEvent, MouseMoveEvent, Pixels, SharedString, Size,
    TransformationMatrix, WeakEntity, Window, canvas, div, prelude::*, px, radians, size,
};
use jiff::civil::Date;

use super::layers::Layers;
use super::sprite::{Canvas, Sprite as Art, offset};
use super::task_list::{NEW_ROW, ROW, SPARE};
use super::title::Rows;
use super::widgets::{Hint, icon, pressable_on};
use super::xhot::{self, Xhot};
use super::{TodoApp, icons};
use crate::i18n::Lang;
use crate::scene::{PILE_SIZE, Scene, Sprite, falling_count};
use crate::theme::{Theme, blend};

/// 撤销按钮出现后停留多久。
const UNDO_STAY: Duration = Duration::from_secs(5);
const UNDO_SIDE: f32 = 28.;
/// 按钮与火苗尖之间的空隙。
const UNDO_GAP: f32 = 6.;
const UNDO_FADE: f32 = 0.18;
/// 多久没有操作，XHot 开始闲时动作。
const IDLE: Duration = Duration::from_millis(2500);
/// 开场时列表底部先让出多高，山堆好后再按实际调整。
const FIRST_RESERVE: f32 = 110. + xhot::HEIGHT;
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

/// 山和 XHot 画在图层里时，列表底部的留白差到多少才重新排版。排版要动用 GPU。
const LOOSE_RESERVE: f32 = 24.;

/// 此刻显示着的全文提示。
pub type OpenHint = Rc<RefCell<Option<WeakEntity<Hint>>>>;

/// 到 `due` 之后的第一次屏幕刷新时推进 `app`，始终对齐刷新，不会忽快忽慢。
fn step_at(due: Instant, turn: (Rc<Cell<u64>>, u64), app: WeakEntity<TodoApp>, window: &Window) {
    window.on_next_frame(move |window, cx| {
        if turn.0.get() != turn.1 {
            return;
        }
        if Instant::now() >= due {
            let _ = app.update(cx, |app, cx| app.step(window, cx));
        } else {
            step_at(due, turn, app, window);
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
    /// XHot 开场还没落地。
    opening: bool,
    /// 底部给山和 XHot 留出的高度。
    reserve: f32,
    /// 正在调整 `reserve`。
    fitting: bool,
    /// 建不出来或用不着时是 `None`，山和 XHot 就一直画在窗口里。
    layers: Option<Layers>,
    /// 山和 XHot 此刻画在图层里。
    layered: bool,
    pub hint: OpenHint,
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
            opening: true,
            reserve: FIRST_RESERVE,
            fitting: false,
            layers: None,
            layered: false,
            hint: Rc::default(),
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
        self.reserve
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
        let (performing, working) = (self.xhot.is_performing(), self.xhot.is_working());
        self.xhot.update(dt, width, &mut self.scene);
        if performing && !self.xhot.is_performing() {
            self.looked = Some(now);
            if working {
                self.worked = Some(now);
            }
        }
        self.opening &= self.xhot.is_falling();
        active |= self.xhot.is_active();
        if self.may_perform() {
            let rested = |at: Instant| at.elapsed() > WORK_EVERY;
            self.xhot.perform(self.worked.is_none_or(rested));
            active = true;
        }

        active |= self.fit_reserve(dt, height);

        // 搅动时鼠标常常划过 XHot，等山停稳再给按钮。
        let hovering = self.hovering && !(self.layered && self.scene.is_active());
        let wanted = can_undo && (hovering || self.undo_until.is_some_and(|at| now < at));
        let goal = if wanted { 1. } else { 0. };
        self.undo_opacity += (goal - self.undo_opacity).clamp(-dt / UNDO_FADE, dt / UNDO_FADE);
        active |= self.undo_opacity != goal;

        self.rings.retain(|_, shift| shift.progress() < 1.);
        active |= !self.rings.is_empty();
        self.last_frame = active.then_some(now);
        active
    }

    /// 按山的高度调整列表底部的留白。返回是否还在调。
    fn fit_reserve(&mut self, dt: f32, height: f32) -> bool {
        // 山静止后再调，掉字时列表不跟着抖。
        self.fitting &= !self.scene.is_active();
        if self.scene.is_active() {
            return false;
        }
        let goal = self.scene.peak().1 + xhot::HEIGHT + 6.;
        let gap = goal - self.reserve;
        if self.layered && !self.fitting {
            // 捡走的字还会抛回来，演完再说。
            if self.xhot.is_performing() {
                return false;
            }
            // 任务没占到那里，留白多少都看不出来，记下就好，不必重新排版。
            if self.is_clear_below(height - goal.max(self.reserve)) {
                self.reserve = goal;
                return false;
            }
        }
        let loose = self.layered && !self.fitting;
        let slack = if loose { LOOSE_RESERVE } else { 0.5 };
        self.fitting = gap.abs() > slack;
        if self.fitting {
            self.reserve += gap * (dt * 9.).min(1.);
        }
        self.fitting
    }

    /// 任务都在 `y` 以上，连底部渐变的那一段也没碰到。
    fn is_clear_below(&self, y: f32) -> bool {
        let rows = self.rows.borrow();
        let lines = rows.values().flat_map(|row| &row.lines);
        let lowest = lines.map(|line| line.baseline).reduce(f32::max);
        lowest.is_some_and(|baseline| baseline + SPARE + ROW < y)
    }

    /// 用户歇手一会儿、一切都停下来以后，XHot 才开始闲时动作。
    fn may_perform(&self) -> bool {
        // 有图层可用时，等换进去再演。
        (self.layered || self.layers.is_none())
            && self.touched.elapsed() > IDLE
            && self.looked.is_none_or(|at| at.elapsed() > LOOK_EVERY)
            && self.undo_opacity == 0.
            && !self.scene.is_active()
            && !self.xhot.is_active()
    }

    /// 除了山和 XHot，舞台上没有别的在动，可以画进图层。
    /// 开场时就在图层里，之后山和 XHot 怎么动都行；离开过再换回去，得等山停下，
    /// 列表底部的留白才来得及调准。
    fn fits_layers(&self) -> bool {
        self.undo_opacity == 0.
            && self.rings.is_empty()
            && !self.fitting
            && self.scene.is_list_still()
            && !matches!(&*self.hint.borrow(), Some(hint) if hint.is_upgradable())
            && (self.layered || self.opening || !self.scene.is_active())
    }

    /// 换上一座 `lang` 的山：XHot 先从顶上掉下来，字紧跟着倒下。
    pub fn pour(&mut self, lang: Lang, done: usize) {
        self.touch();
        self.scene.change_language(lang, done);
        self.xhot.drop_in(self.scene.floor());
    }

    pub fn touched(&self) -> Instant {
        self.touched
    }

    #[cfg(test)]
    pub fn set_touched(&mut self, at: Instant) {
        self.touched = at;
    }

    /// 用户有操作：打断闲时动作，重新计时。
    fn touch(&mut self) {
        self.touched = Instant::now();
        self.looked = None;
        self.worked = None;
        self.xhot.interrupt(&mut self.scene);
    }

    /// XHot 把刚输入的字举过头顶，再送到 `row` 那一行。参数同 `Scene::lift`。
    pub fn lift(
        &mut self,
        row: u64,
        old: Range<usize>,
        count: usize,
        letters: impl Iterator<Item = (usize, char)>,
        height: f32,
    ) {
        self.touch();
        let mut top = height - self.xhot.lift() - xhot::HEIGHT - 12.;
        if self.undo_opacity > 0. {
            // 头顶还有撤销按钮，举得更高一些。
            top -= UNDO_GAP + UNDO_SIDE;
        }
        let over = (self.xhot.x(), top);
        self.scene.lift(row, old, count, letters, over);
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
        (at.0 - self.xhot.x()).abs() < 20. && (top..foot).contains(&at.1)
    }

    fn shapes(&mut self, sprites: Vec<Sprite>) -> Vec<Shape> {
        sprites
            .into_iter()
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
                    side: glyph.side * PILE_SIZE,
                    radius: glyph.width.hypot(glyph.height) / 2. * PILE_SIZE,
                    center: sprite.center,
                    angle: sprite.angle,
                    scale: sprite.size / PILE_SIZE,
                    opacity: sprite.opacity,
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
    side: f32,
    radius: f32,
    center: (f32, f32),
    angle: f32,
    scale: f32,
    opacity: f32,
}

impl Shape {
    /// 描一圈底色再画，叠在一起也分得清每个字。
    fn paint_outlined(&self, color: Hsla, edge: Hsla, canvas: &mut Canvas) {
        for (dx, dy) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
            let center = (self.center.0 + dx, self.center.1 + dy);
            self.paint_at(center, edge, canvas);
        }
        self.paint(color, canvas);
    }

    fn paint(&self, color: Hsla, canvas: &mut Canvas) {
        self.paint_at(self.center, color, canvas);
    }

    fn paint_at(&self, center: (f32, f32), color: Hsla, canvas: &mut Canvas) {
        let place = TransformationMatrix::unit()
            .translate(offset(center.0, center.1))
            .rotate(radians(self.angle))
            .scale(size(self.scale, self.scale));
        let art = Art {
            name: self.name.clone(),
            svg: &self.svg,
            side: self.side,
            radius: self.radius,
        };
        canvas.sprite(&art, place, color.opacity(self.opacity));
    }
}

/// 这一刻的山和 XHot。拷一份出来，画的时候不必借用整个窗口状态。
struct Picture {
    pile: Vec<Shape>,
    carried: Vec<Shape>,
    xhot: Xhot,
    theme: Theme,
}

impl Picture {
    fn paint(&self, floor: f32, canvas: &mut Canvas) {
        let theme = &self.theme;
        for shape in &self.pile {
            shape.paint(theme.text, canvas);
        }
        self.xhot.paint_body(floor, theme, canvas);
        for shape in &self.carried {
            shape.paint_outlined(theme.text, theme.background, canvas);
        }
        self.xhot.paint_head(floor, theme, canvas);
    }
}

impl TodoApp {
    /// 开场：山从顶上倒下来，之后等着开始闲时动作。
    pub(super) fn start_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let done = self.done_letters();
        self.stage.pour(self.lang, done);
        self.stage.layers = Layers::attach(window);
        cx.spawn_in(window, async move |this, cx| {
            // 开演后由逐帧重绘接着推进，这里只负责在静止时叫醒它。
            loop {
                cx.background_executor().timer(IDLE_CHECK).await;
                let checked = this.update_in(cx, |this, window, cx| {
                    // 窗口看不见时没有屏幕刷新，约好的推进只会越攒越多。
                    if window.is_visible() && this.tuck.is_none() && this.stage.may_perform() {
                        this.wake(window, cx);
                    }
                    this.watch_away(window, cx);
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

    /// 推进舞台。返回是否还要继续。
    fn advance_stage(&mut self, window: &Window) -> bool {
        let can_undo = !self.is_past() && self.store.latest_done(self.selected).is_some();
        // 换一个编号，之前约好的推进随之作废，免得几条约定叠在一起越画越勤。
        self.stage.turn.set(self.stage.turn.get() + 1);
        self.stage.tick(window.viewport_size(), can_undo)
    }

    /// 每次重绘整个界面时调用。
    pub(super) fn tick_stage(&mut self, window: &Window, cx: &Context<Self>) {
        self.place_editor(cx);
        let active = self.advance_stage(window);
        // 删除线划完的那一刻起，各行开始换位置。
        let dragging = self.tick_drag();
        let sliding = self.tick_places() || dragging;
        let fading = self.tick_theme();
        if !fading && self.fits_layers() {
            self.show_layers(window, cx);
        } else {
            self.leave_layers(window, cx);
        }
        if fading || sliding {
            window.request_animation_frame();
        } else if active {
            self.keep_going(window, cx);
        }
    }

    /// 山和 XHot 画在图层里时，只推进它们，不重绘界面。
    fn step(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.stage.layered {
            cx.notify();
            return;
        }
        let active = self.advance_stage(window);
        if !self.fits_layers() {
            cx.notify();
            return;
        }
        self.show_layers(window, cx);
        if active {
            self.keep_going(window, cx);
        }
    }

    /// 约好下一次推进。
    fn keep_going(&self, window: &Window, cx: &Context<Self>) {
        let performing = self.stage.xhot.is_performing();
        if !performing && !self.stage.layered {
            window.request_animation_frame();
            return;
        }
        // 闲时动作会一直循环，画得省一些。窗口不在前台时，GPUI 自己会再降到 30 帧。
        let rest = if performing {
            IDLE_FRAME
        } else {
            Duration::ZERO
        };
        let turn = (self.stage.turn.clone(), self.stage.turn.get());
        step_at(Instant::now() + rest, turn, cx.weak_entity(), window);
    }

    /// 山或 XHot 要动起来了。
    fn wake(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.stage.layered {
            let turn = self.stage.turn.get() + 1;
            self.stage.turn.set(turn);
            let turn = (self.stage.turn.clone(), turn);
            step_at(Instant::now(), turn, cx.weak_entity(), window);
        } else {
            cx.notify();
        }
    }

    /// 弹层和拖着的行要盖在山上面，这时只能画在窗口里。
    fn fits_layers(&self) -> bool {
        self.stage.layers.is_some()
            && !self.palette
            && self.drag.is_none()
            && self.stage.fits_layers()
    }

    fn show_layers(&mut self, window: &Window, cx: &App) {
        let picture = self.picture();
        let floor = f32::from(window.viewport_size().height);
        if let Some(layers) = &mut self.stage.layers {
            layers.show(window, cx, |canvas| picture.paint(floor, canvas));
            self.stage.layered = true;
        }
    }

    /// 改回画在窗口里。图层晚两帧再藏，等窗口里的先显示出来，中间不会闪。
    fn leave_layers(&mut self, window: &Window, cx: &Context<Self>) {
        if !std::mem::take(&mut self.stage.layered) {
            return;
        }
        let this = cx.weak_entity();
        window.on_next_frame(move |window, _| {
            window.on_next_frame(move |_, cx| {
                let _ = this.update(cx, |this, _| {
                    if !this.stage.layered
                        && let Some(layers) = &mut this.stage.layers
                    {
                        layers.hide();
                    }
                });
            });
        });
    }

    fn picture(&mut self) -> Picture {
        let pile: Vec<Sprite> = self.stage.scene.pile_sprites().collect();
        let carried: Vec<Sprite> = self.stage.scene.carried_sprites().collect();
        Picture {
            pile: self.stage.shapes(pile),
            carried: self.stage.shapes(carried),
            xhot: self.stage.xhot.clone(),
            theme: self.theme,
        }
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
    pub(super) fn touch(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.stage.xhot.is_performing() {
            self.wake(window, cx);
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
            self.touch(window, cx);
        }
        if self.palette || self.drag.as_ref().is_some_and(|drag| drag.lifted) {
            self.stage.scene.stop_stirring();
            return;
        }
        let hovering = self.stage.is_over_xhot(at, height);
        if hovering != self.stage.hovering {
            self.stage.hovering = hovering;
            self.wake(window, cx);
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
            self.wake(window, cx);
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
            self.wake(window, cx);
        }
    }

    /// 盖在列表之上、弹层之下的一层。
    pub(super) fn render_stage(&mut self) -> impl IntoElement + use<> {
        let text = self.theme.text;
        let (flying, threads) = self.stage.scene.flying(&self.stage.rows.borrow());
        let flying = self.stage.shapes(flying);
        let picture = (!self.stage.layered).then(|| self.picture());
        canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                let mut canvas = Canvas::Window(window, cx);
                if let Some(picture) = &picture {
                    picture.paint(bounds.bottom().into(), &mut canvas);
                }
                for thread in &threads {
                    let color = text.opacity(0.3 * thread.opacity);
                    canvas.line(&[thread.from, thread.to], 1., color);
                }
                for shape in &flying {
                    shape.paint(text, &mut canvas);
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
        if self.stage.undo_opacity <= 0. {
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
