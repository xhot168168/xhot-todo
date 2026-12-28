//! 用户离开一会儿后，窗口被吸进最近的屏幕边缘，只留 XHot 的头趴在那里；点它再吐出来。
//!
//! 主窗口本身变不了形：先截一张图，盖上一个透明窗口，把图竖着切成细条画成弯的；
//! 趴着的头是另一个小窗口。截不到图时没有变形动画，直接换过去。
//!
//! 这两个窗口绘制时不能读 `TodoApp`：GPUI 会把读过的对象算到正在画的窗口名下，
//! 窗口一关，主界面的定时任务就都断了。需要的东西由 `TodoApp` 推过来。

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, Bounds, Context, Corners, Entity, Pixels, PlatformDisplay, RenderImage,
    WeakEntity, Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions,
    canvas, div, point, prelude::*, px, size,
};

use super::layers::Layers;
use super::sprite::Canvas;
use super::xhot::Xhot;
use super::{TodoApp, native};
use crate::scene::{Scene, ease_in_out, mix};
use crate::theme::Theme;

/// 离开多久后趴到屏幕边缘。
const AWAY: Duration = Duration::from_secs(15);
/// 窗口被吸进去或吐出来用多久，秒。
const SQUEEZE: f32 = 0.6;
/// 每条多宽，逻辑像素。
const STRIP: f32 = 3.;
/// 趴着的小窗口的边长。
const SIDE: f32 = 72.;
/// 头放大几倍，向屏幕里歪多少弧度，中心离边缘多远。
const SCALE: f32 = 1.4;
const TILT: f32 = 0.5;
const INSET: f32 = 17.;
/// 头探出来或缩回去用多久，秒。
const PEEK: f32 = 0.28;
/// 隔多久眨眼、张望一次。
const LOOK_EVERY: Duration = Duration::from_secs(6);
const LOOK_CHECK: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Edge {
    Left,
    Right,
}

/// 主窗口此刻不在，或正在离开、回来。
pub struct Tuck {
    edge: Edge,
    display: Rc<dyn PlatformDisplay>,
    /// 主窗口的位置。
    from: Bounds<Pixels>,
    /// 头的中心离屏幕顶上多远。
    y: Pixels,
    image: Option<Arc<RenderImage>>,
    genie: Option<Entity<Genie>>,
    perch: Option<Entity<Perch>>,
    returning: bool,
}

impl Tuck {
    /// 吸进去的动画用的窗口占哪一块：从主窗口的外侧一直到屏幕边缘。
    fn path(&self) -> Bounds<Pixels> {
        let screen = self.display.bounds();
        let (left, right) = match self.edge {
            Edge::Left => (screen.left(), self.from.right()),
            Edge::Right => (self.from.left(), screen.right()),
        };
        Bounds::from_corners(
            point(left, self.from.top().max(screen.top())),
            point(right, self.from.bottom().min(screen.bottom())),
        )
    }

    fn popup(&self, bounds: Bounds<Pixels>) -> WindowOptions {
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: false,
            // macOS 上由 `native::prepare` 显示，免得带上系统的淡入。
            show: !cfg!(target_os = "macos"),
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            display_id: Some(self.display.id()),
            window_background: WindowBackgroundAppearance::Transparent,
            inactive_frame_interval: None,
            ..Default::default()
        }
    }
}

impl TodoApp {
    /// 每隔一会儿看一次：没有置顶的窗口离开前台够久，就趴到边上去。
    pub(super) fn watch_away(&mut self, window: &Window, cx: &mut Context<Self>) {
        let here = window.is_window_active()
            || self.settings.pinned
            || window.is_fullscreen()
            || !native::is_shown(window);
        if here || self.tuck.is_some() {
            self.left = None;
            return;
        }
        let left = *self.left.get_or_insert_with(Instant::now);
        // 窗口不在前台时，鼠标在上面划过也算没离开。
        if left.max(self.stage.touched()).elapsed() >= AWAY {
            self.tuck_away(window, cx);
        }
    }

    pub(super) fn tuck_away(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(display) = window.display(cx) else {
            return;
        };
        self.left = None;
        let (screen, from) = (display.bounds(), window.bounds());
        let edge = if from.center().x < screen.center().x {
            Edge::Left
        } else {
            Edge::Right
        };
        let half = px(SIDE / 2.);
        let y = from
            .center()
            .y
            .clamp(screen.top() + half, screen.bottom() - half);
        let image = native::snapshot(window);
        let behind = native::number(window);
        self.tuck = Some(Tuck {
            edge,
            display,
            from,
            y,
            image,
            genie: None,
            perch: None,
            returning: false,
        });
        self.play_genie(behind, cx);
    }

    /// 从屏幕边缘回来。
    pub(super) fn come_back(&mut self, cx: &mut Context<Self>) {
        let Some(tuck) = &mut self.tuck else {
            return;
        };
        if std::mem::replace(&mut tuck.returning, true) {
            return;
        }
        if let Some(perch) = tuck.perch.take() {
            perch.update(cx, |perch, cx| {
                perch.leaving = true;
                perch.kick = true;
                cx.notify();
            });
        }
        match &tuck.genie {
            // 还没吸完就回来，正在播的动画掉头。
            Some(genie) => genie.update(cx, |genie, _| genie.returning = true),
            None => self.play_genie(None, cx),
        }
    }

    /// 播放吸进去或吐出来的动画。`behind` 是主窗口的编号，动画紧贴在它上面，
    /// 不会盖住别的程序；没有就放在最前面。
    fn play_genie(&mut self, behind: Option<isize>, cx: &mut Context<Self>) {
        let Some(tuck) = &mut self.tuck else {
            return;
        };
        let Some(image) = tuck.image.clone() else {
            self.end_genie(cx);
            return;
        };
        let path = tuck.path();
        let options = tuck.popup(path);
        let app = cx.weak_entity();
        let genie = cx.new(|_| Genie {
            app,
            main: self.main,
            returning: tuck.returning,
            image,
            edge: tuck.edge,
            window: size(tuck.from.size.width.into(), tuck.from.size.height.into()),
            top: (tuck.from.top() - path.top()).into(),
            mouth: (tuck.y - path.top()).into(),
            time: if tuck.returning { 1. } else { 0. },
            last: None,
            frames: 0,
            over: None,
        });
        tuck.genie = Some(genie.clone());
        let opened = cx.open_window(options, move |window, _| {
            native::prepare(window, behind);
            genie
        });
        cx.spawn(async move |this, cx| {
            if let Err(error) = opened.await {
                eprintln!("放不了收起动画：{error}");
                let _ = this.update(cx, |this, cx| this.end_genie(cx));
            }
        })
        .detach();
    }

    /// 动画播完，或播不了。
    fn end_genie(&mut self, cx: &mut Context<Self>) {
        let Some(tuck) = &mut self.tuck else {
            return;
        };
        tuck.genie = None;
        if tuck.returning {
            self.tuck = None;
            self.with_main(cx, |window| {
                native::conceal(window, false);
                window.activate_window();
            });
            return;
        }
        let place = Bounds::new(
            point(
                match tuck.edge {
                    Edge::Left => tuck.display.bounds().left(),
                    Edge::Right => tuck.display.bounds().right() - px(SIDE),
                },
                tuck.y - px(SIDE / 2.),
            ),
            size(px(SIDE), px(SIDE)),
        );
        let (options, edge, app) = (tuck.popup(place), tuck.edge, cx.weak_entity());
        let (theme, label) = (self.target, self.texts().open);
        self.with_main(cx, |window| native::conceal(window, true));
        let opened = cx.open_window(options, move |window, cx| {
            native::prepare(window, None);
            let perch = cx.new(|cx| Perch::new(app.clone(), edge, theme, label, window, cx));
            let _ = app.update(cx, |app, cx| match &mut app.tuck {
                Some(tuck) if !tuck.returning => tuck.perch = Some(perch.clone()),
                _ => perch.update(cx, |perch, _| perch.leaving = true),
            });
            perch
        });
        cx.spawn(async move |this, cx| {
            if let Err(error) = opened.await {
                // 没有能点的头，就别把窗口藏着。
                eprintln!("XHot 趴不到屏幕边上：{error}");
                let _ = this.update(cx, |this, cx| this.come_back(cx));
            }
        })
        .detach();
    }

    /// 系统换了深浅色，趴着的头也跟着换。
    pub(super) fn refresh_perch(&self, cx: &mut Context<Self>) {
        let perch = self.tuck.as_ref().and_then(|tuck| tuck.perch.clone());
        if let Some(perch) = perch {
            perch.update(cx, |perch, cx| {
                perch.theme = self.target;
                perch.kick = true;
                cx.notify();
            });
        }
    }

    /// 稍后对主窗口做 `change`；现在可能正在画别的窗口。
    fn with_main(&self, cx: &mut App, change: impl FnOnce(&mut Window) + 'static) {
        let main = self.main;
        cx.defer(move |cx| {
            let _ = main.update(cx, |_, window, _| change(window));
        });
    }
}

/// 收起到 `time`（0 到 1）时，离窗口外侧 `x` 处的一条在哪：上下边缘在窗口高度里占的位置。
/// `depth` 是窗口外侧到屏幕边缘的距离，`mouth` 是边缘处那个口子的位置。
fn squeeze(time: f32, x: f32, depth: f32, height: f32, mouth: f32) -> (f32, f32) {
    let bent = ease_in_out(time / 0.5) * ease_in_out(x / depth);
    let half = SIDE / 4.;
    (mix(0., mouth - half, bent), mix(height, mouth + half, bent))
}

/// 窗口向屏幕边缘滑了多远。
fn slide(time: f32, depth: f32) -> f32 {
    let t = ((time - 0.2) / 0.8).max(0.);
    depth * t * t
}

struct Genie {
    app: WeakEntity<TodoApp>,
    main: AnyWindowHandle,
    returning: bool,
    image: Arc<RenderImage>,
    edge: Edge,
    /// 主窗口的大小。
    window: gpui::Size<f32>,
    /// 主窗口的上边、屏幕边缘口子的位置，都相对这个动画窗口。
    top: f32,
    mouth: f32,
    /// 0 是原来的窗口，1 是全被吸进去。
    time: f32,
    last: Option<Instant>,
    frames: u32,
    /// 播完后又过了几帧。
    over: Option<u32>,
}

impl Render for Genie {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frames += 1;
        let now = Instant::now();
        let dt = self
            .last
            .replace(now)
            .map_or(0., |at| (now - at).as_secs_f32());
        // 头两帧原样不动：先盖住，再把下面真正的窗口藏起来，中间不会闪。
        if self.frames > 2 && self.over.is_none() {
            let step = dt.min(1. / 30.) / SQUEEZE;
            self.time = (self.time + if self.returning { -step } else { step }).clamp(0., 1.);
        }
        if self.frames == 2 && !self.returning {
            let main = self.main;
            cx.defer(move |cx| {
                let _ = main.update(cx, |_, window, _| native::conceal(window, true));
            });
        }
        let ended = self.frames > 2 && self.time == if self.returning { 0. } else { 1. };
        match &mut self.over {
            None if ended => {
                self.over = Some(0);
                let app = self.app.clone();
                cx.defer(move |cx| {
                    let _ = app.update(cx, |app, cx| app.end_genie(cx));
                });
            }
            None => {}
            // 真正的窗口先露出来，再撤掉盖着的图。
            Some(frames) => {
                *frames += 1;
                if *frames > 3 {
                    window.remove_window();
                }
            }
        }
        window.request_animation_frame();

        let (image, edge, size) = (self.image.clone(), self.edge, self.window);
        let (time, top, mouth) = (self.time, self.top, self.mouth);
        div().size_full().child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| {
                    let depth = f32::from(bounds.size.width);
                    let gone = slide(time, depth);
                    let end = depth.min(gone + size.width);
                    let flip = |x: f32, width: f32| match edge {
                        Edge::Right => x,
                        Edge::Left => depth - x - width,
                    };
                    let mut x = (gone / STRIP).floor() * STRIP;
                    while x < end {
                        let (upper, lower) =
                            squeeze(time, x + STRIP / 2., depth, size.height, mouth - top);
                        let strip = |x: f32, width: f32| {
                            Bounds::new(
                                point(px(flip(x, width)), px(top + upper)),
                                gpui::size(px(width), px(lower - upper)),
                            )
                        };
                        let _ = window.paint_image(
                            strip(x, STRIP),
                            strip(gone, size.width),
                            Corners::default(),
                            image.clone(),
                            0,
                            false,
                        );
                        x += STRIP;
                    }
                },
            )
            .size_full(),
        )
    }
}

/// 趴在屏幕边缘的头。
struct Perch {
    app: WeakEntity<TodoApp>,
    edge: Edge,
    theme: Theme,
    label: &'static str,
    /// 一座空的山，XHot 站在上面照常眨眼、张望。
    scene: Scene,
    xhot: Xhot,
    /// 有图层时不动用 GPU，见 `layers`。
    layers: Option<Layers>,
    /// 探出来的程度，0 到 1。
    out: f32,
    leaving: bool,
    /// 下次重绘时要接着推进。
    kick: bool,
    last: Option<Instant>,
    looked: Instant,
}

impl Perch {
    fn new(
        app: WeakEntity<TodoApp>,
        edge: Edge,
        theme: Theme,
        label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK_CHECK).await;
                let checked = this.update_in(cx, |this, window, cx| {
                    let rested = this.last.is_none() && this.looked.elapsed() > LOOK_EVERY;
                    if rested && window.is_visible() {
                        this.xhot.perform(false);
                        this.step(window, cx);
                    }
                });
                if checked.is_err() {
                    return;
                }
            }
        })
        .detach();
        let mut xhot = Xhot::default();
        // 一探头就先张望一次。
        xhot.perform(false);
        Self {
            app,
            edge,
            theme,
            label,
            scene: Scene::new(SIDE, SIDE, 0),
            xhot,
            layers: Layers::attach(window),
            out: 0.,
            leaving: false,
            kick: true,
            last: None,
            looked: Instant::now(),
        }
    }

    /// 推进一帧，还在动就约好下一帧。
    fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = self
            .last
            .map_or(0., |at| (now - at).as_secs_f32())
            .min(1. / 30.);
        let goal = if self.leaving { 0. } else { 1. };
        self.out += (goal - self.out).clamp(-dt / PEEK, dt / PEEK);
        if self.leaving && self.out == 0. {
            window.remove_window();
            return;
        }
        let looking = self.xhot.is_performing();
        self.xhot.update(dt, SIDE, &mut self.scene);
        if looking && !self.xhot.is_performing() {
            self.looked = now;
        }
        let picture = self.picture();
        if let Some(layers) = &mut self.layers {
            layers.show(window, cx, |canvas| picture(canvas));
        } else {
            cx.notify();
        }
        let active = self.out != goal || self.xhot.is_active();
        self.last = active.then_some(now);
        if active {
            let this = cx.weak_entity();
            window.on_next_frame(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.step(window, cx));
            });
        }
    }

    fn picture(&self) -> impl Fn(&mut Canvas) + 'static {
        let (theme, xhot) = (self.theme, self.xhot.clone());
        let hidden = (1. - ease_in_out(self.out)) * (INSET + SIDE / 2.);
        let (x, tilt) = match self.edge {
            Edge::Left => (INSET - hidden, TILT),
            Edge::Right => (SIDE - INSET + hidden, -TILT),
        };
        move |canvas| xhot.paint_face((x, SIDE / 2.), tilt, SCALE, &theme, canvas)
    }
}

impl Render for Perch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.kick) && self.last.is_none() {
            // 正在画，不能马上推进。
            let this = cx.weak_entity();
            window.on_next_frame(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.step(window, cx));
            });
        }
        let app = self.app.clone();
        let picture = self.layers.is_none().then(|| self.picture());
        div()
            .id("perch")
            .size_full()
            .cursor_pointer()
            .aria_label(self.label)
            .on_click(move |_, _, cx| {
                let _ = app.update(cx, |app, cx| app.come_back(cx));
            })
            .children(picture.map(|picture| {
                canvas(
                    |_, _, _| {},
                    move |_, (), window, cx| picture(&mut Canvas::Window(window, cx)),
                )
                .size_full()
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_bends_into_the_mouth() {
        let (depth, height, mouth) = (900., 720., 360.);
        for x in [0., 300., depth] {
            assert_eq!(squeeze(0., x, depth, height, mouth), (0., height));
        }
        assert_eq!(slide(0., depth), 0.);
        assert_eq!(slide(1., depth), depth, "最后整个窗口都在屏幕外");
        // 离边缘越近越窄，外侧保持原来的高度。
        let tall = |x: f32| {
            let (top, bottom) = squeeze(0.6, x, depth, height, mouth);
            bottom - top
        };
        assert_eq!(tall(0.), height);
        assert!(tall(0.) > tall(400.) && tall(400.) > tall(depth));
        assert!((tall(depth) - SIDE / 2.).abs() < 0.01);
    }
}
