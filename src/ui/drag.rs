//! 拖动一行任务来排序。
//!
//! 按住的那一行跟着鼠标走，可以拖到任何地方；其他行随时让出它该在的位置。
//! 没做完的始终在做完的前面，所以让出的位置不会越过两者的分界，
//! 松手后它自己滑回那里。

use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, Context, DispatchPhase, MouseButton, MouseMoveEvent, MouseUpEvent,
    canvas, div, hsla, point, prelude::*, px,
};

use super::TodoApp;
use super::task_list::{SLIDE, SPARE};
use crate::scene::ease_in_out;

/// 鼠标移动多远才算拖动，更近的当作点击。
const THRESHOLD: f32 = 4.;
/// 拖到列表上下边缘多近时开始滚动，以及每秒最多滚多快。
const EDGE: f32 = 36.;
const SCROLL_SPEED: f32 = 520.;

pub struct Drag {
    pub id: u64,
    /// 鼠标按在离这一行顶边多远的地方。
    grab: f32,
    pressed: f32,
    mouse: f32,
    /// 真的拖起来了，不只是按下。
    pub lifted: bool,
    /// 此刻该排在同类里的第几个。
    pub at: usize,
    /// 松手时顶边在窗口里的高度，以及松手的时刻。
    released: Option<(f32, Instant)>,
    ticked: Instant,
}

impl Drag {
    pub fn new(id: u64, mouse: f32, top: f32) -> Self {
        Self {
            id,
            grab: mouse - top,
            pressed: mouse,
            mouse,
            lifted: false,
            at: 0,
            released: None,
            ticked: Instant::now(),
        }
    }

    pub fn is_held(&self) -> bool {
        self.released.is_none()
    }
}

/// 顶边在 `top` 的一行，排第几个时离它最近。`heights` 是同类里其他行的高度。
fn nearest(top: f32, heights: &[f32]) -> usize {
    let mut slot = 0.;
    let mut best = (0, top.abs());
    for (i, height) in heights.iter().enumerate() {
        slot += height;
        if (top - slot).abs() < best.1 {
            best = (i + 1, (top - slot).abs());
        }
    }
    best.0
}

impl TodoApp {
    /// 推进拖动：靠近边缘时滚动，算出该让出的位置。返回是否还要继续重绘。
    pub(super) fn tick_drag(&mut self) -> bool {
        let now = Instant::now();
        let Some(drag) = &mut self.drag else {
            return false;
        };
        let elapsed = (now - drag.ticked).as_secs_f32().min(1. / 30.);
        drag.ticked = now;
        if let Some((_, since)) = drag.released {
            if (now - since).as_secs_f32() >= SLIDE {
                self.drag = None;
            }
            return true;
        }
        if !drag.lifted {
            return false;
        }
        let (id, mouse, top) = (drag.id, drag.mouse, drag.mouse - drag.grab);
        let list = self.list.bounds();
        let (first, last) = (f32::from(list.top()), f32::from(list.bottom()) - SPARE);
        let push = if mouse < first + EDGE {
            (first + EDGE - mouse) / EDGE
        } else {
            (last - EDGE - mouse).min(0.) / EDGE
        };
        let mut offset = self.list.offset();
        let before = offset.y;
        offset.y += px(push.clamp(-1., 1.) * SCROLL_SPEED * elapsed);
        offset.y = offset.y.max(-self.list.max_offset().y).min(px(0.));
        self.list.set_offset(offset);

        let (above, heights) = self.neighbors(id);
        let at = nearest(top - first - f32::from(offset.y) - above, &heights);
        if let Some(drag) = &mut self.drag {
            drag.at = at;
        }
        offset.y != before
    }

    fn drag_to(&mut self, mouse: f32, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_mut().filter(|drag| drag.is_held()) else {
            return;
        };
        drag.mouse = mouse;
        if !drag.lifted && (mouse - drag.pressed).abs() > THRESHOLD {
            drag.lifted = true;
        }
        if drag.lifted {
            cx.notify();
        }
    }

    /// 松手。`keep` 为假时放弃这次拖动，回到原来的位置。
    pub(super) fn drop_row(&mut self, keep: bool, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_ref().filter(|drag| drag.is_held()) else {
            return;
        };
        if !drag.lifted {
            self.drag = None;
            return;
        }
        if keep {
            let ids = self.peers(drag.id);
            self.store.arrange(&ids);
        }
        if let Some(drag) = &mut self.drag {
            drag.released = Some((drag.mouse - drag.grab, Instant::now()));
        }
        cx.notify();
    }

    /// 被拖起的那一行，画在所有东西上面；没拖起时只负责听鼠标。
    pub(super) fn render_drag(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let drag = self.drag.as_ref()?;
        let app = cx.entity();
        let listener = canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                // 拖到窗口外也要跟着，所以不看鼠标落在哪个元素上。
                window.on_mouse_event({
                    let app = app.clone();
                    move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            app.update(cx, |app, cx| {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    app.drag_to(event.position.y.into(), cx);
                                } else {
                                    // 松手发生在收不到消息的地方。
                                    app.drop_row(true, cx);
                                }
                            });
                        }
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        app.update(cx, |app, cx| app.drop_row(true, cx));
                    }
                });
            },
        )
        .absolute()
        .size_0();
        let layer = div().absolute().inset_0().child(listener);
        let task = self.store.tasks().find(|task| task.id == drag.id);
        let Some(task) = task.filter(|_| drag.lifted) else {
            return Some(layer.size_0().into_any_element());
        };
        let mut top = drag.mouse - drag.grab;
        let mut raised = 1.;
        if let Some((from, since)) = drag.released {
            let t = ease_in_out(since.elapsed().as_secs_f32() / SLIDE);
            let slot = f32::from(self.list.bounds().top() + self.list.offset().y)
                + self.top_of(drag.id).unwrap_or(0.);
            top = from + (slot - from) * t;
            // 途中仍盖住下面的字，快到位时才融进列表。
            raised = 1. - t.powi(5);
        }
        let theme = &self.theme;
        let row = div()
            .absolute()
            .left(px(12.))
            .right(px(12.))
            .top(px(top))
            .rounded(px(10.))
            .bg(theme.surface.opacity(raised))
            .shadow(vec![BoxShadow {
                color: hsla(0., 0., 0., 0.2 * raised),
                offset: point(px(0.), px(4.)),
                blur_radius: px(14.),
                spread_radius: px(0.),
                inset: false,
            }])
            .child(self.render_still(task));
        let layer = layer.when(drag.is_held(), |layer| layer.cursor_grabbing().occlude());
        Some(layer.child(row).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::nearest;

    #[test]
    fn the_nearest_slot_wins_and_never_leaves_the_section() {
        let heights = [40., 62., 40.];
        assert_eq!(nearest(-300., &heights), 0);
        assert_eq!(nearest(19., &heights), 0);
        assert_eq!(nearest(21., &heights), 1);
        assert_eq!(nearest(72., &heights), 2);
        assert_eq!(nearest(900., &heights), 3);
        assert_eq!(nearest(50., &[]), 0);
    }
}
