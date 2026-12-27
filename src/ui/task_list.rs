//! 任务列表：增、删、改、完成。

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, Context, Entity, Focusable as _, MouseButton,
    Subscription, Window, div, prelude::*, px,
};
use jiff::civil::Date;

use super::text_input::{InputEvent, TextInput};
use super::title::{Layer, Title};
use super::widgets::{icon, icon_button, pressable};
use super::{TodoApp, icons};
use crate::store::{MAX_TITLE, Task};
use crate::theme::blend;

const ROW: f32 = 40.;
const FADE: Duration = Duration::from_millis(180);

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

#[cfg(test)]
impl Editor {
    pub fn input(&self) -> &Entity<TextInput> {
        &self.input
    }
}

impl TodoApp {
    pub(super) fn start_adding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_editor(Target::New(self.selected), "", window, cx);
        self.list.scroll_to_bottom();
    }

    fn start_editing(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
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
            InputEvent::Change => {}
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
        if let Target::New(date) = editor.target
            && self.add(date, input.read(cx).text())
        {
            input.update(cx, |input, cx| input.set_text("", cx));
            self.list.scroll_to_bottom();
            cx.notify();
            return;
        }
        self.finish_editor(window, cx);
    }

    fn add(&mut self, date: Date, title: &str) -> bool {
        self.shift_ring(date);
        self.store.add(date, title).is_some()
    }

    /// 保存已写的内容并关闭输入框。点到别处时也走这里，写了一半的字不会丢。
    fn finish_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_editor(cx);
        self.close_editor(window, cx);
    }

    fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn save_editor(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.take() {
            let text = editor.input.read(cx).text();
            match editor.target {
                Target::New(date) => {
                    self.add(date, text);
                }
                Target::Existing(id) => self.store.rename(id, text),
            }
        }
    }

    pub(super) fn toggle_done(&mut self, id: u64, done: bool, cx: &mut Context<Self>) {
        let Some(task) = self.store.tasks().find(|task| task.id == id) else {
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
        if let Some(date) = date {
            self.shift_ring(date);
        }
        let Some(task) = self.store.remove(id) else {
            return;
        };
        self.stage.scene.forget(id);
        self.leaving.push(task);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FADE).await;
            let _ = this.update(cx, |this, cx| {
                this.leaving.retain(|task| task.id != id);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_tasks(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let editing = self.editor.as_ref().map(|editor| editor.target);
        let mut tasks: Vec<(&Task, bool)> = self
            .store
            .tasks_on(self.selected)
            .map(|task| (task, false))
            .chain(self.leaving.iter().map(|task| (task, true)))
            .collect();
        // 编号就是添加顺序，淡出中的任务据此回到原来的位置。
        tasks.sort_by_key(|(task, _)| task.id);

        let mut rows: Vec<AnyElement> = tasks
            .into_iter()
            .map(|(task, leaving)| {
                if leaving {
                    self.render_leaving(task)
                } else if editing == Some(Target::Existing(task.id)) {
                    self.render_editor(cx)
                } else {
                    self.render_task(task, cx)
                }
            })
            .collect();
        if matches!(editing, Some(Target::New(_))) {
            rows.push(self.render_editor(cx));
        }
        let empty = rows.is_empty();
        div()
            .id("tasks")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.list)
            .px(px(12.))
            // 滚到底时，最后一行不被 XHot 头顶的撤销按钮挡住。
            .pb(px(38.))
            .mb(px(self.stage.reserve()))
            .children(rows)
            .when(empty, |list| {
                list.child(
                    div()
                        .pt(px(56.))
                        .flex()
                        .justify_center()
                        .text_size(px(14.))
                        .text_color(theme.secondary)
                        .child(self.texts().empty),
                )
            })
    }

    fn render_task(&self, task: &Task, cx: &mut Context<Self>) -> AnyElement {
        const GROUP: &str = "task";
        let theme = &self.theme;
        let (id, done) = (task.id, task.is_done());
        pressable(("task", id), 10., theme)
            .group(GROUP)
            .aria_label(task.title.clone())
            .cursor_default()
            .h(px(ROW))
            .flex()
            .items_center()
            .pl(px(4.))
            .pr(px(6.))
            .child(
                div()
                    .id("check")
                    .aria_label(self.texts().done)
                    .relative()
                    .flex_none()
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
            .child(self.render_title(task))
            .child(
                icon_button(
                    "delete",
                    icons::CLOSE,
                    self.texts().delete,
                    theme.secondary,
                    theme,
                )
                .invisible()
                .group_hover(GROUP, |style| style.visible())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.delete(id, cx);
                })),
            )
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    if event.click_count() == 2 {
                        this.start_editing(id, window, cx);
                    }
                }),
            )
            .into_any_element()
    }

    fn render_title(&self, task: &Task) -> impl IntoElement + use<> {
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
        div().flex_1().min_w_0().pl(px(4.)).child(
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
        div()
            .h(px(ROW))
            .overflow_hidden()
            .flex()
            .items_center()
            .pl(px(4.))
            .child(
                div()
                    .size(px(30.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.render_circle(task.is_done())),
            )
            .child(self.render_title(task))
            .with_animation(("leaving", task.id), Animation::new(FADE), |row, t| {
                row.opacity(1. - t).h(px(ROW * (1. - t)))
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
