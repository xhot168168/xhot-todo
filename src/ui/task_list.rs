//! 任务列表：增、删、改、完成。

use std::collections::HashMap;
use std::ops::Range;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt as _, AnyElement, AnyView, App, ClickEvent, Context, Div, Entity,
    Focusable as _, MouseButton, MouseDownEvent, SharedString, Stateful, Subscription, Window, div,
    linear_color_stop, linear_gradient, prelude::*, px, svg,
};
use jiff::civil::Date;

use super::drag::Drag;
use super::stage::OpenHint;
use super::text_input::{InputEvent, TextInput};
use super::title::{Layer, Title};
use super::widgets::{Hint, icon, pressable, tool};
use super::{TodoApp, icons};
use crate::scene::ease_in_out;
use crate::store::{MAX_TITLE, Task};
use crate::theme::{Theme, blend};
use crate::week;

/// 标题只有一行时的行高。
pub const ROW: f32 = 40.;
/// 列表底边往上这么高的一段逐渐淡出。滚到底时最后一行下面也留出这么多空，
/// 不让它淡掉，也不被 XHot 头顶的撤销按钮挡住。
pub const SPARE: f32 = 52.;
const FADE: Duration = Duration::from_millis(180);
/// 一行滑到新位置用多久。
pub const SLIDE: f32 = 0.38;
/// 行尾小按钮的边长。
const ACTION: f32 = 26.;
/// 正在新增的那一行的编号，任务用不到这么大。
pub const NEW_ROW: u64 = u64::MAX;

/// 列表里的一行。
#[derive(Clone, Copy)]
enum Listed<'a> {
    Task(&'a Task),
    /// 已删除，正在淡出。
    Leaving(&'a Task),
    /// 正在新增的输入框。
    New,
}

impl Listed<'_> {
    fn id(self) -> u64 {
        match self {
            Self::Task(task) | Self::Leaving(task) => task.id,
            Self::New => NEW_ROW,
        }
    }
}

/// 各行的先后。换了位置的行从原处滑过去，不会一下子跳走。
#[derive(Default)]
pub struct Places {
    date: Option<Date>,
    order: Vec<u64>,
    /// 各行上一次画出来有多高。
    heights: HashMap<u64, f32>,
    /// 出发时离新位置多远，以及何时出发。
    slides: HashMap<u64, (f32, Instant)>,
}

impl Places {
    fn height(&self, id: u64) -> f32 {
        self.heights.get(&id).copied().unwrap_or(ROW)
    }

    /// 按 `order` 排列时，各行的顶边在哪。
    fn tops(&self, order: &[u64]) -> HashMap<u64, f32> {
        let mut top = 0.;
        let place = |id: &u64| {
            let at = (*id, top);
            top += self.height(*id);
            at
        };
        order.iter().map(place).collect()
    }

    /// `held` 是正被拖着的那一行，它自己跟着鼠标走。
    fn follow(&mut self, date: Date, order: Vec<u64>, held: Option<u64>, now: Instant) {
        self.slides
            .retain(|_, (_, since)| (now - *since).as_secs_f32() < SLIDE);
        if self.date != Some(date) {
            self.date = Some(date);
            self.slides.clear();
        } else if self.order != order {
            let before = self.tops(&self.order);
            for (id, top) in self.tops(&order) {
                let gap = before
                    .get(&id)
                    .map_or(0., |from| from + self.offset(id, now) - top);
                // 正在打字的那一行不滑，免得光标追不上。
                if gap != 0. && id != NEW_ROW && Some(id) != held {
                    self.slides.insert(id, (gap, now));
                }
            }
        }
        self.order = order;
    }

    /// 这一行此刻离自己的位置多远。
    fn offset(&self, id: u64, now: Instant) -> f32 {
        self.slides.get(&id).map_or(0., |(from, since)| {
            from * (1. - ease_in_out((now - *since).as_secs_f32() / SLIDE))
        })
    }

    /// 淡出的行高度已经收到 0，去掉时其他行不用再滑。
    fn forget(&mut self, id: u64) {
        self.order.retain(|other| *other != id);
    }
}

fn hint(text: SharedString, theme: Theme, open: &OpenHint, cx: &mut App) -> AnyView {
    let hint = cx.new(|_| Hint { text, theme });
    *open.borrow_mut() = Some(hint.downgrade());
    hint.into()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Target {
    /// 在这一天新增。
    New(Date),
    /// 改已有任务的标题。
    Existing(u64),
}

pub struct Editor {
    target: Target,
    input: Entity<TextInput>,
    _events: Subscription,
}

impl Editor {
    pub fn input(&self) -> &Entity<TextInput> {
        &self.input
    }

    /// 正在写的是哪一行。
    pub fn row(&self) -> u64 {
        match self.target {
            Target::New(_) => NEW_ROW,
            Target::Existing(id) => id,
        }
    }
}

impl TodoApp {
    /// 过去的日子只能看，不能改。
    pub(super) fn is_past(&self) -> bool {
        self.selected < self.today
    }

    pub(super) fn start_adding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_past() {
            return;
        }
        self.open_editor(Target::New(self.selected), "", window, cx);
        self.scroll_to_row(NEW_ROW);
    }

    pub(super) fn start_editing(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_past() {
            return;
        }
        let title = self
            .store
            .tasks_on(self.selected)
            .find(|task| task.id == id && !task.is_done())
            .map(|task| task.title.clone());
        if let Some(title) = title {
            self.stage.scene.forget(id);
            self.open_editor(Target::Existing(id), &title, window, cx);
        }
    }

    fn open_editor(
        &mut self,
        target: Target,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save_editor(cx);
        let input = cx.new(|cx| TextInput::new(text, MAX_TITLE, cx));
        window.focus(&input.focus_handle(cx), cx);
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Edit { old, count, typed } => {
                this.lift_letters(old.clone(), *count, *typed, window, cx)
            }
            InputEvent::Submit => this.submit_editor(window, cx),
            InputEvent::Cancel => this.close_editor(window, cx),
        });
        self.editor = Some(Editor {
            target,
            input,
            _events: events,
        });
        cx.notify();
    }

    /// 回车：新增时接着写下一条，空着回车则结束；编辑时保存并结束。
    fn submit_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.editor else { return };
        let input = editor.input.clone();
        // 写着写着过了零点：存下这一条就结束，不再往昨天添加。
        if let Target::New(date) = editor.target
            && date >= week::today()
            && let Some(id) = self.add(date, input.read(cx).text())
        {
            self.stage.scene.redirect_lifts(NEW_ROW, id);
            input.update(cx, |input, cx| input.set_text("", cx));
            self.scroll_to_row(NEW_ROW);
            cx.notify();
            return;
        }
        self.finish_editor(window, cx);
    }

    fn add(&mut self, date: Date, title: &str) -> Option<u64> {
        self.shift_ring(date);
        self.store.add(date, title)
    }

    /// 输入框里的字变了：刚输入的让 XHot 举起来再送过去。
    fn lift_letters(
        &mut self,
        old: Range<usize>,
        count: usize,
        typed: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = &self.editor else { return };
        let text = editor.input.read(cx).text().chars().enumerate();
        let letters = text.skip(old.start).take(if typed { count } else { 0 });
        let row = editor.row();
        let height = f32::from(window.viewport_size().height);
        self.stage.lift(row, old, count, letters, height);
        cx.notify();
    }

    /// 从上到下的各行：没做完的在前，默认按添加顺序；做完的在后，默认按完成先后。
    /// 删除线还没划完的，暂时留在原位；正被拖着的，排在鼠标附近该去的地方。
    fn listed(&self) -> Vec<Listed<'_>> {
        let editor = self.editor.as_ref().map(|editor| editor.target);
        let new = matches!(editor, Some(Target::New(_))).then_some(Listed::New);
        let mut rows: Vec<Listed> = self
            .store
            .tasks_on(self.selected)
            .map(Listed::Task)
            .chain(self.leaving.iter().map(Listed::Leaving))
            .chain(new)
            .collect();
        rows.sort_by_key(|row| {
            let (sunk, place) = match row {
                Listed::Task(task) | Listed::Leaving(task) => (task.done_place(), task.place()),
                Listed::New => (None, NEW_ROW),
            };
            // 没做完的是 `None`，排在前面。
            let sunk = sunk.filter(|_| !self.stage.scene.is_striking(row.id()));
            (sunk, place)
        });
        if let Some(drag) = self
            .drag
            .as_ref()
            .filter(|drag| drag.lifted && drag.is_held())
            && let Some(from) = rows.iter().position(|row| row.id() == drag.id)
        {
            let row = rows.remove(from);
            let start = self.section(&rows, self.is_sunk(row)).start;
            rows.insert((start + drag.at).min(rows.len()), row);
        }
        rows
    }

    fn is_sunk(&self, row: Listed) -> bool {
        match row {
            Listed::Task(task) | Listed::Leaving(task) => {
                task.is_done() && !self.stage.scene.is_striking(task.id)
            }
            Listed::New => false,
        }
    }

    /// 做完的或没做完的那一段。正在新增的输入框始终在没做完的最后，不算在内。
    fn section(&self, rows: &[Listed], sunk: bool) -> std::ops::Range<usize> {
        let middle = rows
            .iter()
            .position(|row| self.is_sunk(*row))
            .unwrap_or(rows.len());
        if sunk {
            middle..rows.len()
        } else {
            let new = rows.iter().position(|row| matches!(row, Listed::New));
            0..new.unwrap_or(middle)
        }
    }

    /// 和 `id` 同类的其他行：它们上面有多高，以及各自的高度。
    pub(super) fn neighbors(&self, id: u64) -> (f32, Vec<f32>) {
        let mut rows = self.listed();
        let Some(from) = rows.iter().position(|row| row.id() == id) else {
            return (0., Vec::new());
        };
        let row = rows.remove(from);
        let section = self.section(&rows, self.is_sunk(row));
        let height = |row: &Listed| self.places.height(row.id());
        let above = rows[..section.start].iter().map(height).sum();
        (above, rows[section].iter().map(height).collect())
    }

    /// 和 `id` 一起重新排列的各条任务，按此刻的先后。
    pub(super) fn peers(&self, id: u64) -> Vec<u64> {
        let done = self.store.tasks().any(|t| t.id == id && t.is_done());
        let rows = self.listed();
        let ids = rows.iter().filter_map(|row| match row {
            Listed::Task(task) if task.is_done() == done => Some(task.id),
            _ => None,
        });
        ids.collect()
    }

    /// 这一行的顶边离列表开头多远。
    pub(super) fn top_of(&self, id: u64) -> Option<f32> {
        let order: Vec<u64> = self.listed().into_iter().map(Listed::id).collect();
        self.places.tops(&order).get(&id).copied()
    }

    #[cfg(test)]
    pub(super) fn shown_titles(&self) -> Vec<String> {
        let title = |row: Listed| match row {
            Listed::Task(task) | Listed::Leaving(task) => task.title.clone(),
            Listed::New => String::new(),
        };
        self.listed().into_iter().map(title).collect()
    }

    /// 跟上各行的新顺序。返回是否还有行在滑动。
    pub(super) fn tick_places(&mut self) -> bool {
        for (i, id) in self.places.order.iter().enumerate() {
            if let Some(bounds) = self.list.bounds_for_item(i) {
                self.places.heights.insert(*id, bounds.size.height.into());
            }
        }
        let order = self.listed().into_iter().map(Listed::id).collect();
        let held = self.drag.as_ref().map(|drag| drag.id);
        self.places
            .follow(self.selected, order, held, Instant::now());
        !self.places.slides.is_empty()
    }

    pub(super) fn scroll_to_row(&self, id: u64) {
        let rows = self.listed();
        match rows.iter().position(|row| row.id() == id) {
            // 到底部时连同下面的留白一起露出来。
            Some(at) if at + 1 == rows.len() => self.list.scroll_to_bottom(),
            Some(at) => self.list.scroll_to_item(at),
            None => {}
        }
    }

    /// 保存已写的内容并关闭输入框。点到别处时也走这里，写了一半的字不会丢。
    fn finish_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_editor(cx);
        self.close_editor(window, cx);
    }

    fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor = None;
        self.follow_today(cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn save_editor(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.take() {
            let row = editor.row();
            let text = editor.input.read(cx).text();
            match editor.target {
                Target::New(date) => {
                    if let Some(id) = self.add(date, text) {
                        self.stage.scene.redirect_lifts(row, id);
                    }
                }
                Target::Existing(id) => self.store.rename(id, text),
            }
        }
    }

    pub(super) fn toggle_done(&mut self, id: u64, done: bool, cx: &mut Context<Self>) {
        let task = self.store.tasks().find(|task| task.id == id);
        let Some(task) = task.filter(|task| task.date >= self.today) else {
            return;
        };
        let (title, date) = (task.title.clone(), task.date);
        self.shift_ring(date);
        self.store.set_done(id, done);
        if done {
            let rows = self.stage.rows.borrow();
            self.stage.scene.complete(id, &title, rows.get(&id));
            drop(rows);
            self.stage.xhot.smile();
            self.offer_undo(cx);
        } else {
            self.stage.scene.undo(id, &title);
        }
        cx.notify();
    }

    pub(super) fn delete(&mut self, id: u64, cx: &mut Context<Self>) {
        let date = self.store.tasks().find(|t| t.id == id).map(|t| t.date);
        let Some(date) = date.filter(|date| *date >= self.today) else {
            return;
        };
        self.shift_ring(date);
        let Some(task) = self.store.remove(id) else {
            return;
        };
        self.stage.scene.forget(id);
        self.leaving.push(task);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FADE).await;
            let _ = this.update(cx, |this, cx| {
                this.leaving.retain(|task| task.id != id);
                this.places.forget(id);
                this.stage.rows.borrow_mut().remove(&id);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_tasks(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let held = self.drag.as_ref().filter(|drag| drag.lifted);
        let held = held.map(|drag| drag.id);
        let editing = self.editor.as_ref().map(|editor| editor.target);
        let now = Instant::now();
        let rows: Vec<_> = self
            .listed()
            .into_iter()
            .map(|row| {
                let offset = self.places.offset(row.id(), now);
                let row = match row {
                    // 它正被拖着，画在上层，这里只留出空位。
                    Listed::Task(task) if held == Some(task.id) => {
                        div().h(px(self.places.height(task.id))).into_any_element()
                    }
                    Listed::Task(task) if self.is_past() => self.render_still(task),
                    Listed::Leaving(task) => self.render_leaving(task),
                    Listed::Task(task) if editing != Some(Target::Existing(task.id)) => {
                        self.render_task(task, cx)
                    }
                    Listed::Task(_) | Listed::New => self.render_editor(cx),
                };
                // 外层不动，滑动的位移才不会算进列表总长，改变滚动位置。
                div().child(div().relative().top(px(offset)).child(row))
            })
            .collect();
        let empty = rows.is_empty();
        div()
            .id("tasks")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.list)
            .px(px(12.))
            .pb(px(SPARE))
            .mb(px(self.stage.reserve()))
            .children(rows)
            .when(empty, |list| list.child(self.render_empty()))
    }

    /// 列表底边的渐变：没显示完的任务淡进底色里，不被切成一条线。不接鼠标。
    pub(super) fn render_fade(&self) -> impl IntoElement + use<> {
        let background = self.theme.background;
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(self.stage.reserve()))
            .h(px(SPARE))
            .bg(linear_gradient(
                0.,
                linear_color_stop(background, 0.),
                linear_color_stop(background.opacity(0.), 1.),
            ))
    }

    /// 一条任务也没有时的插图和说明。
    fn render_empty(&self) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let art = |data: &'static str, color| {
            svg()
                .data(data.as_bytes())
                .absolute()
                .inset_0()
                .size_full()
                .text_color(color)
        };
        let paper = blend(theme.background, theme.secondary, 0.75);
        div()
            .pt(px(44.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.))
            .text_size(px(14.))
            .text_color(theme.secondary)
            .child(
                div()
                    .relative()
                    .w(px(132.))
                    .h(px(108.))
                    .child(art(icons::EMPTY_PAPER, paper))
                    .child(art(icons::EMPTY_PENCIL, theme.accent)),
            )
            .child(if self.is_past() {
                self.texts().empty_past
            } else {
                self.texts().empty
            })
    }

    fn render_task(&self, task: &Task, cx: &mut Context<Self>) -> AnyElement {
        const GROUP: &str = "task";
        let theme = &self.theme;
        let (id, done) = (task.id, task.is_done());
        // 鼠标移到这一行才出现的小按钮。
        let action = |id: &'static str, data, label| {
            tool(id, label, theme)
                .mt(px(7.))
                .size(px(ACTION))
                .child(icon(data, 15., theme.secondary))
                .invisible()
                .group_hover(GROUP, |style| style.visible())
                // 按在按钮上不算拖动。
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        pressable(("task", id), 10., theme)
            .group(GROUP)
            .aria_label(task.title.clone())
            .cursor_default()
            .min_h(px(ROW))
            .flex()
            .items_start()
            .pl(px(4.))
            .pr(px(6.))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if let Some(top) = this.top_of(id) {
                        let list = this.list.bounds().top() + this.list.offset().y;
                        let mouse = event.position.y.into();
                        this.drag = Some(Drag::new(id, mouse, f32::from(list) + top));
                        cx.notify();
                    }
                }),
            )
            .child(
                div()
                    .id("check")
                    .aria_label(self.texts().done)
                    .relative()
                    .flex_none()
                    .mt(px(5.))
                    .size(px(30.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(super::ripple::ripple("ripple", px(15.), theme.accent))
                    .child(self.render_circle(done || self.stage.scene.is_task_returning(id)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_done(id, !done, cx);
                    })),
            )
            .child(
                self.render_title(task)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        // 连击只算一下：勾掉后这一行会移走，第二下可能点到别的任务。
                        if event.click_count() <= 1 {
                            this.toggle_done(id, !done, cx);
                        }
                    })),
            )
            .child(if done {
                // 占住编辑按钮的位置，勾选前后标题的折行才不会变。
                div().w(px(ACTION)).flex_none().into_any_element()
            } else {
                action("edit", icons::PENCIL, self.texts().rename)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.start_editing(id, window, cx);
                    }))
                    .into_any_element()
            })
            .child(
                action("delete", icons::CLOSE, self.texts().delete).on_click(cx.listener(
                    move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.delete(id, cx);
                    },
                )),
            )
            .into_any_element()
    }

    /// 只显示、不能操作的一行：过去的日子，或正被拖着。
    pub(super) fn render_still(&self, task: &Task) -> AnyElement {
        div()
            .id(("still", task.id))
            .min_h(px(ROW))
            .flex()
            .items_start()
            .pl(px(4.))
            .pr(px(6. + 2. * ACTION))
            .child(self.render_mark(task))
            .child(self.render_title(task))
            .into_any_element()
    }

    /// 不能点的圆圈。
    fn render_mark(&self, task: &Task) -> impl IntoElement + use<> {
        let done = task.is_done() || self.stage.scene.is_task_returning(task.id);
        div()
            .mt(px(5.))
            .size(px(30.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(self.render_circle(done))
    }

    fn render_title(&self, task: &Task) -> Stateful<Div> {
        let color = |lit| {
            if lit {
                self.theme.text
            } else {
                self.theme.done
            }
        };
        let done = task.is_done();
        let letters = self.stage.scene.visible_letters(task.id);
        let colors: Vec<_> = letters.as_ref().map_or_else(
            || vec![color(!done)],
            |l| l.iter().copied().map(color).collect(),
        );
        // emoji 不掉落，跟着其他字一起变淡。
        let faded = letters.map_or(done, |letters| letters.iter().any(|lit| !lit));
        let layer = |layer| Title {
            task: task.id,
            text: task.title.clone().into(),
            layer,
            colors: colors.clone(),
            rows: self.stage.rows.clone(),
        };
        let (length, heat) = self.stage.scene.strike(task.id, done);
        let strike = (length > 0.).then(|| {
            let color = blend(self.theme.done, self.theme.text, heat);
            div().absolute().inset_0().child(Title {
                colors: vec![color],
                ..layer(Layer::Strike(length))
            })
        });
        let theme = self.theme;
        let full: SharedString = task.title.clone().into();
        let rows = self.stage.rows.borrow();
        let cut = rows.get(&task.id).is_some_and(|row| row.cut) && self.drag.is_none();
        let title = div().id("title").flex_1().min_w_0().pl(px(4.)).py(px(9.));
        let title = title.when(cut, |title| {
            let open = self.stage.hint.clone();
            title.tooltip(move |_, cx| hint(full.clone(), theme, &open, cx))
        });
        title.child(
            div()
                .relative()
                .child(layer(Layer::Text))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .opacity(if faded { 0.45 } else { 1. })
                        .child(layer(Layer::Emoji)),
                )
                .children(strike),
        )
    }

    fn render_circle(&self, done: bool) -> impl IntoElement + use<> {
        let theme = &self.theme;
        div()
            .size(px(18.))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .map(|circle| {
                if done {
                    circle
                        .bg(theme.accent)
                        .child(icon(icons::CHECK, 12., theme.on_accent))
                } else {
                    circle.border(px(1.5)).border_color(theme.secondary)
                }
            })
    }

    fn render_leaving(&self, task: &Task) -> AnyElement {
        let rows = self.stage.rows.borrow();
        let lines = rows.get(&task.id).map_or(1, |row| row.lines.len().max(1));
        let height = ROW + (lines - 1) as f32 * 22.;
        div()
            .overflow_hidden()
            .child(self.render_still(task))
            .with_animation(("leaving", task.id), Animation::new(FADE), move |row, t| {
                row.opacity(1. - t).h(px(height * (1. - t)))
            })
            .into_any_element()
    }

    /// 输入行与任务行对齐，进入编辑时文字不会跳动。
    fn render_editor(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = &self.editor else {
            return div().into_any_element();
        };
        let theme = self.theme;
        let placeholder = self.texts().placeholder;
        editor.input.update(cx, |input, _| {
            input.set_colors(theme.accent, theme.secondary.opacity(0.7));
            input.set_placeholder(placeholder);
        });
        div()
            .id("editor")
            .h(px(ROW))
            .flex()
            .items_center()
            .pl(px(4.))
            .pr(px(10.))
            .child(
                div()
                    .size(px(30.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.render_circle(false)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(px(4.))
                    .child(editor.input.clone()),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.finish_editor(window, cx)))
            .into_any_element()
    }
}
