//! 主窗口。

/// 主修饰键组合：macOS 用 Cmd，其他系统用 Ctrl。
macro_rules! shortcut {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

mod background;
mod drag;
mod icons;
#[cfg_attr(not(target_os = "macos"), path = "layers/none.rs")]
mod layers;
mod limits;
mod native;
mod palette;
mod perch;
mod pin;
mod ripple;
mod sprite;
mod stage;
mod sun_moon;
mod task_list;
#[cfg(test)]
mod tests;
mod text_input;
mod title;
mod titlebar;
mod week_strip;
mod widgets;
mod xhot;

#[cfg(windows)]
pub use background::show_running;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, Bounds, Context, FocusHandle, KeyBinding, Menu, MenuItem, MouseButton,
    OsAction, Pixels, ScrollHandle, TitlebarOptions, Window, WindowAppearance, WindowBounds,
    WindowOptions, actions, div, point, prelude::*, px, size,
};
use jiff::civil::Date;

use self::limits::MAX_SIZE;
use self::sun_moon::SunMoon;
use crate::i18n::{Lang, Texts};
use crate::store::{Frame, Settings, Store, Task};
use crate::theme::{Appearance, Theme};
use crate::week;

/// 给人看的名字。程序文件、数据目录和安装包文件名仍是 xhot-todo。
const APP_NAME: &str = "XHot Todo";
const DEFAULT_SIZE: (f32, f32) = (380., 720.);
const MIN_SIZE: (f32, f32) = (340., 560.);
const FONT: &str = if cfg!(target_os = "macos") {
    "PingFang SC"
} else {
    "Microsoft YaHei UI"
};
/// 窗口停止移动多久后才保存位置。
const FRAME_DELAY: Duration = Duration::from_millis(400);
/// 换主题时颜色过渡多久，秒。
const THEME_SHIFT: f32 = 0.22;
const DAY_CHECK: Duration = Duration::from_secs(20);

actions!(xhot_todo, [Quit, Hide, Close, Dismiss]);

/// 打开主窗口。`backup` 是损坏的旧数据被挪到的位置。
pub fn open(store: Store, backup: Option<PathBuf>, cx: &mut App) {
    text_input::bind_keys(cx);
    cx.bind_keys([
        KeyBinding::new(shortcut!("q"), Quit, None),
        KeyBinding::new(shortcut!("w"), Close, Some("TodoApp")),
        KeyBinding::new("escape", Dismiss, Some("TodoApp")),
    ]);
    #[cfg(target_os = "macos")]
    cx.bind_keys([KeyBinding::new("cmd-h", Hide, None)]);
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());

    let (bounds, display_id) = initial_bounds(&store, cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.), px(14.))),
        }),
        app_owns_titlebar_drag: true,
        display_id,
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        // 趴在屏幕边上的小窗口关掉时不退出。
        let main = window.window_handle().window_id();
        cx.on_window_closed(move |cx, closed| {
            if closed == main {
                cx.quit();
            }
        })
        .detach();
        cx.new(|cx| TodoApp::new(store, backup, window, cx))
    });
    cx.spawn(async move |cx| {
        if let Err(error) = opened.await {
            eprintln!("打不开窗口：{error}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    cx.activate(true);
}

/// 回到上次的位置；那块显示器不在了，或窗口会落在屏幕外时居中。
fn initial_bounds(store: &Store, cx: &App) -> (Bounds<Pixels>, Option<gpui::DisplayId>) {
    let saved = store.frame().and_then(|frame| {
        let display = cx.displays().into_iter().find(|display| {
            display
                .uuid()
                .is_ok_and(|id| id.to_string() == frame.display)
        })?;
        let bounds = Bounds::new(
            point(px(frame.x), px(frame.y)),
            size(
                px(frame.width.clamp(MIN_SIZE.0, MAX_SIZE.0)),
                px(frame.height.clamp(MIN_SIZE.1, MAX_SIZE.1)),
            ),
        );
        // 标题栏中点看得见，窗口就拖得回来。
        let grip = point(bounds.center().x, bounds.top() + px(20.));
        display
            .bounds()
            .contains(&grip)
            .then(|| (bounds, Some(display.id())))
    });
    saved.unwrap_or_else(|| {
        let default = size(px(DEFAULT_SIZE.0), px(DEFAULT_SIZE.1));
        (Bounds::centered(None, default, cx), None)
    })
}

pub struct TodoApp {
    store: Store,
    settings: Settings,
    system: Appearance,
    lang: Lang,
    /// 此刻显示的配色，换主题时从旧的平滑过渡到 `target`。
    theme: Theme,
    target: Theme,
    theme_shift: Option<(Theme, Instant)>,
    sun_moon: SunMoon,
    today: Date,
    selected: Date,
    editor: Option<task_list::Editor>,
    /// 已删除、正在淡出的任务。
    leaving: Vec<Task>,
    places: task_list::Places,
    /// 按住或拖着的那一行。
    drag: Option<drag::Drag>,
    /// 主题色那一排是否展开。
    palette: bool,
    backup: Option<PathBuf>,
    /// 按住了标题栏，移动时开始拖窗口。
    dragging_window: bool,
    tray: Option<background::Tray>,
    focus: FocusHandle,
    list: ScrollHandle,
    pending_frame: Option<gpui::Task<()>>,
    stage: stage::Stage,
    main: AnyWindowHandle,
    /// 窗口从什么时候起不在前台。
    left: Option<Instant>,
    /// 收到屏幕边缘时才有。
    tuck: Option<perch::Tuck>,
}

impl TodoApp {
    fn new(
        store: Store,
        backup: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = store.settings();
        let system = system_appearance(window);
        let today = week::today();
        let theme = Theme::new(settings.appearance.unwrap_or(system), settings.accent);
        let mut this = Self {
            store,
            settings,
            system,
            lang: settings.lang.unwrap_or_else(Lang::system),
            theme,
            target: theme,
            theme_shift: None,
            sun_moon: SunMoon::new(theme.appearance == Appearance::Light),
            today,
            selected: today,
            editor: None,
            leaving: Vec::new(),
            places: task_list::Places::default(),
            drag: None,
            palette: false,
            backup,
            dragging_window: false,
            tray: None,
            focus: cx.focus_handle(),
            list: ScrollHandle::new(),
            pending_frame: None,
            stage: stage::Stage::new(window.viewport_size()),
            main: window.window_handle(),
            left: None,
            tuck: None,
        };
        this.start_stage(window, cx);
        window.focus(&this.focus, cx);
        if settings.pinned && !pin::set(window, true) {
            eprintln!("窗口置顶失败");
            this.settings.pinned = false;
        }
        set_menus(this.lang, cx);
        hide_zoom_button(window);
        limits::apply(window);
        this.tray = background::Tray::new(window, this.lang);

        cx.observe_window_appearance(window, |this, window, cx| {
            this.system = system_appearance(window);
            this.refresh_theme(cx);
        })
        .detach();
        // 点程序坞、任务栏或切换程序也能回来。
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.come_back(cx);
            }
        })
        .detach();
        cx.observe_window_bounds(window, |this, window, cx| {
            this.pending_frame = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(FRAME_DELAY).await;
                let _ = this.update_in(cx, |this, window, cx| this.save_frame(window, cx));
            }));
        })
        .detach();
        // 关窗口和退出都要留住还没回车的文字。
        window.on_window_should_close(cx, {
            let this = cx.weak_entity();
            move |window, cx| {
                this.update(cx, |this, cx| this.close(window, cx))
                    .unwrap_or(true)
            }
        });
        cx.on_app_quit(|this, cx| {
            this.save_editor(cx);
            this.store.retry();
            async {}
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DAY_CHECK).await;
                if this.update(cx, |this, cx| this.follow_today(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        this
    }

    fn texts(&self) -> &'static Texts {
        self.lang.texts()
    }

    fn refresh_theme(&mut self, cx: &mut Context<Self>) {
        let appearance = self.settings.appearance.unwrap_or(self.system);
        let target = Theme::new(appearance, self.settings.accent);
        if target != self.target {
            self.target = target;
            self.theme_shift = Some((self.theme, Instant::now()));
            self.sun_moon.set(appearance == Appearance::Light);
            self.refresh_perch(cx);
        }
        cx.notify();
    }

    /// 推进换主题的过渡。返回是否还在变。
    fn tick_theme(&mut self) -> bool {
        if let Some((from, since)) = self.theme_shift {
            let t = (since.elapsed().as_secs_f32() / THEME_SHIFT).min(1.);
            self.theme = from.blend(&self.target, t);
            if t >= 1. {
                self.theme = self.target;
                self.theme_shift = None;
            }
        }
        self.theme_shift.is_some() || self.sun_moon.is_moving()
    }

    /// 换上新设置并保存。
    fn apply(&mut self, settings: Settings, cx: &mut Context<Self>) {
        let lang = settings.lang.unwrap_or(self.lang);
        if lang != self.lang {
            self.lang = lang;
            let done = self.done_letters();
            self.stage.pour(lang, done);
            set_menus(lang, cx);
            if let Some(tray) = &self.tray {
                tray.set_lang(lang);
            }
        }
        self.settings = settings;
        self.store.set_settings(settings);
        self.refresh_theme(cx);
    }

    /// 过了零点，正停在「今天」的话跟到新的一天。正在打字就等写完再说。
    fn follow_today(&mut self, cx: &mut Context<Self>) {
        let today = week::today();
        if today != self.today && self.editor.is_none() {
            let before = std::mem::replace(&mut self.today, today);
            if self.selected == before {
                self.select(today, cx);
            }
            cx.notify();
        }
    }

    fn select(&mut self, date: Date, cx: &mut Context<Self>) {
        if self.selected != date {
            self.selected = date;
            {
                // 动画不跟到别的日期：没松手的字立刻落下，没归位的淡出。
                let mut rows = self.stage.rows.borrow_mut();
                self.stage.scene.leave_list(&rows);
                rows.clear();
            }
            self.hide_undo();
            self.leaving.clear();
            self.drag = None;
            self.list.set_offset(point(px(0.), px(0.)));
            cx.notify();
        }
    }

    /// 要关窗口：先存好。返回 `true` 表示真的关掉，否则只是藏起来。
    fn close(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        self.save_frame(window, cx);
        self.save_editor(cx);
        self.store.retry();
        background::on_close(window, self.tray.as_ref(), cx)
    }

    fn save_frame(&mut self, window: &Window, cx: &App) {
        let WindowBounds::Windowed(bounds) = window.window_bounds() else {
            return;
        };
        let display = window.display(cx).and_then(|display| display.uuid().ok());
        if let Some(display) = display {
            self.store.set_frame(Frame {
                display: display.to_string(),
                x: bounds.origin.x.into(),
                y: bounds.origin.y.into(),
                width: bounds.size.width.into(),
                height: bounds.size.height.into(),
            });
        }
    }

    /// 数据读写出了问题时的一行提示。
    fn notice(&self) -> Option<String> {
        if self.store.save_failed() {
            return Some(self.texts().save_failed.to_owned());
        }
        let name = self.backup.as_ref()?.file_name()?.to_string_lossy();
        Some(format!("{} {name}", self.texts().data_unreadable))
    }
}

impl Render for TodoApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tick_stage(window, cx);
        let theme = self.theme;
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(FONT)
            .text_size(px(15.))
            .line_height(px(22.))
            .key_context("TodoApp")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| {
                this.close_palette(cx);
                this.drop_row(false, cx);
            }))
            .on_action(cx.listener(|this, _: &Close, window, cx| {
                if this.close(window, cx) {
                    window.remove_window();
                }
            }))
            .capture_key_down(cx.listener(|this, _, window, cx| this.touch(window, cx)))
            .capture_any_mouse_down(cx.listener(|this, _, window, cx| this.touch(window, cx)))
            .on_scroll(cx.listener(|this, _, window, cx| this.touch(window, cx)))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .child(self.render_titlebar(cx))
            .child(self.render_week(cx))
            .child(self.render_heading(cx))
            .children(self.notice().map(|notice| {
                div()
                    .px(px(20.))
                    .pb(px(6.))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(theme.danger)
                    .child(notice)
            }))
            .child(self.render_tasks(cx))
            .child(self.render_fade())
            .child(self.render_stage())
            .children(self.render_undo(window, cx))
            .children(self.render_palette(cx))
            .children(self.render_drag(cx))
    }
}

/// 去掉 macOS 左上角的绿色按钮；Windows 的按钮是自己画的，本来就不画它。
fn hide_zoom_button(window: &Window) {
    #[cfg(target_os = "macos")]
    if let Some(window) = pin::native(window)
        && let Some(button) = window.standardWindowButton(objc2_app_kit::NSWindowButton::ZoomButton)
    {
        button.setHidden(true);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

fn system_appearance(window: &Window) -> Appearance {
    match window.appearance() {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => Appearance::Dark,
        WindowAppearance::Light | WindowAppearance::VibrantLight => Appearance::Light,
    }
}

/// macOS 顶部菜单；没有它，复制粘贴等系统快捷键在菜单里找不到。
fn set_menus(lang: Lang, cx: &App) {
    let texts = lang.texts();
    cx.set_menus([
        Menu::new(APP_NAME).items([
            MenuItem::action(texts.hide, Hide),
            MenuItem::action(texts.quit, Quit),
        ]),
        Menu::new(texts.edit).items([
            MenuItem::os_action(texts.cut, text_input::Cut, OsAction::Cut),
            MenuItem::os_action(texts.copy, text_input::Copy, OsAction::Copy),
            MenuItem::os_action(texts.paste, text_input::Paste, OsAction::Paste),
            MenuItem::os_action(texts.select_all, text_input::SelectAll, OsAction::SelectAll),
        ]),
    ]);
}
