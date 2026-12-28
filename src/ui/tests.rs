//! 用模拟的键盘和窗口走一遍主要流程。

use std::path::PathBuf;

use gpui::{
    ClipboardItem, Entity, EntityInputHandler as _, Modifiers, Pixels, Point, TestAppContext,
    VisualTestContext,
};

use super::*;
use crate::store::Settings;
use crate::theme::Accent;

struct Fixture<'a> {
    app: Entity<TodoApp>,
    cx: &'a mut VisualTestContext,
    dir: PathBuf,
}

impl Drop for Fixture<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl<'a> Fixture<'a> {
    fn new(name: &str, settings: Settings, cx: &'a mut TestAppContext) -> Self {
        let dir = std::env::temp_dir().join(format!("xhot-todo-ui-{}-{name}", std::process::id()));
        let (mut store, _) = Store::open(&dir);
        store.set_settings(settings);
        cx.update(text_input::bind_keys);
        let (app, cx) = cx.add_window_view(|window, cx| TodoApp::new(store, None, window, cx));
        cx.run_until_parked();
        Self { app, cx, dir }
    }

    fn update(&mut self, f: impl FnOnce(&mut TodoApp, &mut Window, &mut Context<TodoApp>)) {
        self.app.update_in(self.cx, f);
        self.cx.run_until_parked();
    }

    /// 重新从磁盘读出的今天的任务：标题和是否完成。
    fn saved(&self) -> Vec<(String, bool)> {
        let (store, _) = Store::open(&self.dir);
        store
            .tasks_on(week::today())
            .map(|task| (task.title.clone(), task.is_done()))
            .collect()
    }

    /// 头缩回去的动画靠屏幕刷新推进，测试里没有，直接关掉。
    fn close_perch(&mut self) {
        let main = self.cx.window_handle();
        self.cx.update(|_, cx| {
            for window in cx.windows() {
                if window != main {
                    let _ = window.update(cx, |_, window, _| window.remove_window());
                }
            }
        });
        self.cx.run_until_parked();
    }

    fn is_editing(&self) -> bool {
        self.app.read_with(self.cx, |app, _| app.editor.is_some())
    }
}

fn open(titles: &[(&str, bool)]) -> Vec<(String, bool)> {
    titles
        .iter()
        .map(|(t, done)| ((*t).to_owned(), *done))
        .collect()
}

#[gpui::test]
fn enter_keeps_adding_and_escape_discards(cx: &mut TestAppContext) {
    let mut it = Fixture::new("adding", Settings::default(), cx);
    it.update(|app, window, cx| app.start_adding(window, cx));
    it.cx.simulate_input("买牛奶");
    it.cx.simulate_keystrokes("enter");
    it.cx.simulate_input("Call Bob");
    it.cx.simulate_keystrokes("enter");
    it.cx.simulate_input("不要了");
    it.cx.simulate_keystrokes("escape");
    assert!(!it.is_editing());
    assert_eq!(it.saved(), open(&[("买牛奶", false), ("Call Bob", false)]));
}

#[gpui::test]
fn enter_on_empty_line_stops_adding(cx: &mut TestAppContext) {
    let mut it = Fixture::new("empty", Settings::default(), cx);
    it.update(|app, window, cx| app.start_adding(window, cx));
    it.cx.simulate_keystrokes("enter");
    assert!(!it.is_editing());
    assert_eq!(it.saved(), []);
}

#[gpui::test]
fn enter_while_composing_does_not_submit(cx: &mut TestAppContext) {
    let mut it = Fixture::new("composing", Settings::default(), cx);
    it.update(|app, window, cx| app.start_adding(window, cx));
    let input = it
        .app
        .read_with(it.cx, |app, _| app.editor.as_ref().unwrap().input().clone());
    input.update_in(it.cx, |input, window, cx| {
        input.replace_and_mark_text_in_range(None, "ni'hao", None, window, cx);
    });
    it.cx.simulate_keystrokes("enter");
    assert_eq!(it.saved(), []);
    input.update_in(it.cx, |input, window, cx| {
        input.replace_text_in_range(None, "你好", window, cx);
    });
    it.cx.simulate_keystrokes("enter");
    assert_eq!(it.saved(), open(&[("你好", false)]));
}

#[gpui::test]
fn unsaved_text_survives_quitting(cx: &mut TestAppContext) {
    let mut it = Fixture::new("quit", Settings::default(), cx);
    it.update(|app, window, cx| app.start_adding(window, cx));
    it.cx.simulate_input("写到一半");
    it.cx.simulate_close();
    assert_eq!(it.saved(), open(&[("写到一半", false)]));
}

#[gpui::test]
fn five_quick_completions_can_all_be_undone(cx: &mut TestAppContext) {
    let mut it = Fixture::new("undo", Settings::default(), cx);
    let mut ids = Vec::new();
    it.update(|app, _, _| {
        ids = (0..5)
            .map(|i| app.store.add(app.today, &format!("任务{i}")).unwrap())
            .collect();
    });
    let titles = |done| {
        (0..5)
            .map(|i| (format!("任务{i}"), done))
            .collect::<Vec<_>>()
    };
    it.update(|app, _, cx| ids.iter().for_each(|id| app.toggle_done(*id, true, cx)));
    assert_eq!(it.saved(), titles(true));
    it.update(|app, _, cx| ids.iter().for_each(|id| app.toggle_done(*id, false, cx)));
    assert_eq!(it.saved(), titles(false));
}

#[gpui::test]
fn palette_opens_and_closes_on_choice(cx: &mut TestAppContext) {
    let mut it = Fixture::new("palette", Settings::default(), cx);
    for lang in Lang::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            for accent in Accent::ALL {
                it.update(|app, _, cx| {
                    let settings = Settings {
                        lang: Some(lang),
                        appearance: Some(appearance),
                        ..app.settings
                    };
                    app.apply(settings, cx);
                    app.palette = true;
                    cx.notify();
                });
                it.update(|app, _, cx| app.choose_accent(accent, cx));
                it.app.read_with(it.cx, |app, _| assert!(!app.palette));
                let (store, _) = Store::open(&it.dir);
                assert_eq!(store.settings().accent, accent);
            }
        }
    }
}

#[gpui::test]
fn dismissing_closes_the_palette(cx: &mut TestAppContext) {
    let mut it = Fixture::new("palette-escape", Settings::default(), cx);
    it.update(|app, _, cx| {
        app.palette = true;
        cx.notify();
    });
    it.cx.dispatch_action(Dismiss);
    it.app.read_with(it.cx, |app, _| assert!(!app.palette));
}

#[gpui::test]
fn undo_button_takes_back_the_latest_first(cx: &mut TestAppContext) {
    let mut it = Fixture::new("undo-latest", Settings::default(), cx);
    it.update(|app, _, cx| {
        for i in 0..3 {
            app.store.add(app.today, &format!("任务{i}"));
        }
        for id in [2, 1, 3] {
            app.toggle_done(id, true, cx);
            // 完成时间精确到能分出先后。
            std::thread::sleep(Duration::from_millis(2));
        }
    });
    let done = |it: &Fixture| -> Vec<bool> { it.saved().into_iter().map(|(_, d)| d).collect() };
    it.update(|app, _, cx| app.undo_latest(cx));
    assert_eq!(done(&it), [true, true, false]);
    it.update(|app, _, cx| app.undo_latest(cx));
    assert_eq!(done(&it), [false, true, false]);
    it.update(|app, _, cx| app.undo_latest(cx));
    it.update(|app, _, cx| app.undo_latest(cx));
    assert_eq!(done(&it), [false, false, false]);
}

#[gpui::test]
fn undo_only_touches_the_selected_day(cx: &mut TestAppContext) {
    let mut it = Fixture::new("undo-day", Settings::default(), cx);
    it.update(|app, _, cx| {
        let id = app.store.add(app.today, "今天的").unwrap();
        app.toggle_done(id, true, cx);
        app.select(week::shift(app.today, 1), cx);
        app.undo_latest(cx);
    });
    assert_eq!(it.saved(), open(&[("今天的", true)]));
}

#[gpui::test]
fn every_animated_change_can_be_drawn(cx: &mut TestAppContext) {
    let mut it = Fixture::new("animated", Settings::default(), cx);
    let mut id = 0;
    it.update(|app, _, _| {
        let title = "很长的标题 with emoji 🥛 会被截断".repeat(3);
        id = app.store.add(app.today, &title).unwrap();
    });
    it.update(|app, _, cx| app.toggle_done(id, true, cx));
    it.update(|app, _, cx| app.toggle_done(id, false, cx));
    it.update(|app, _, cx| app.select(week::shift(app.today, 1), cx));
    it.update(|app, _, cx| app.select(app.today, cx));
    let settings = Settings {
        lang: Some(Lang::En),
        ..Settings::default()
    };
    it.update(|app, _, cx| app.apply(settings, cx));
    it.update(|app, _, cx| app.delete(id, cx));
    assert_eq!(it.saved(), []);
}

/// 列表里从上到下的标题。
fn shown(it: &Fixture) -> Vec<String> {
    it.app.read_with(it.cx, |app, _| app.shown_titles())
}

#[gpui::test]
fn finished_tasks_sink_below_open_ones(cx: &mut TestAppContext) {
    let mut it = Fixture::new("sink", Settings::default(), cx);
    it.update(|app, _, cx| {
        for title in ["一", "二", "三", "四"] {
            app.store.add(app.today, title);
        }
        app.toggle_done(1, true, cx);
    });
    assert_eq!(shown(&it), ["一", "二", "三", "四"], "划线时留在原位");
    let finish = |it: &mut Fixture| {
        it.update(|app, _, cx| {
            for _ in 0..60 {
                app.stage.scene.advance(1. / 30., &Default::default());
            }
            cx.notify();
        });
    };
    finish(&mut it);
    assert_eq!(shown(&it), ["二", "三", "四", "一"]);
    it.update(|app, _, cx| app.toggle_done(3, true, cx));
    finish(&mut it);
    assert_eq!(shown(&it), ["二", "四", "一", "三"]);
    // 新增的排在没做完的后面，撤销的回到原来的位置。
    it.update(|app, window, cx| app.start_adding(window, cx));
    it.cx.simulate_input("五");
    it.cx.simulate_keystrokes("enter escape");
    assert_eq!(shown(&it), ["二", "四", "五", "一", "三"]);
    it.update(|app, _, cx| app.undo_latest(cx));
    assert_eq!(shown(&it), ["二", "三", "四", "五", "一"]);
}

#[gpui::test]
fn every_keystroke_is_reported(cx: &mut TestAppContext) {
    use super::text_input::InputEvent;
    use std::{cell::RefCell, rc::Rc};
    let mut it = Fixture::new("words", Settings::default(), cx);
    it.update(|app, window, cx| app.start_adding(window, cx));
    let input = it
        .app
        .read_with(it.cx, |app, _| app.editor.as_ref().unwrap().input().clone());
    let seen: Rc<RefCell<Vec<_>>> = Rc::default();
    let _events = it.cx.update(|_, cx| {
        let seen = seen.clone();
        cx.subscribe(&input, move |_, event, _| {
            if let InputEvent::Edit { old, count, typed } = event {
                seen.borrow_mut().push((old.clone(), *count, *typed));
            }
        })
    });
    let take = || std::mem::take(&mut *seen.borrow_mut());
    it.cx.simulate_input("v");
    assert_eq!(take(), [(0..0, 1, true)]);
    assert!(
        it.app
            .read_with(it.cx, |app, _| app.stage.scene.is_lifting()),
        "打一个字就举"
    );
    // 拼音也举，每次只报新打的那个字母；选好后整段换成汉字。
    input.update_in(it.cx, |input, window, cx| {
        for marked in ["b", "ba", "ba"] {
            input.replace_and_mark_text_in_range(None, marked, None, window, cx);
        }
        input.replace_text_in_range(None, "版", window, cx);
    });
    assert_eq!(take(), [(1..1, 1, true), (2..2, 1, true), (1..3, 1, true)]);
    it.cx.simulate_keystrokes("backspace");
    assert_eq!(take(), [(1..2, 0, true)]);
    it.cx
        .write_to_clipboard(ClipboardItem::new_string("贴的".into()));
    it.cx.dispatch_action(super::text_input::Paste);
    assert_eq!(take(), [(1..1, 2, false)]);
    it.cx.simulate_keystrokes("enter enter");
    assert_eq!(take(), []);
    assert_eq!(it.saved(), open(&[("v贴的", false)]));
}

/// 列表里第 `index` 行、从左边数 `x` 处，在窗口里的位置；`down` 是离行顶多远。
fn spot(it: &Fixture, index: usize, x: f32, down: f32) -> Point<Pixels> {
    it.app.read_with(it.cx, |app, _| {
        let row = app.list.bounds_for_item(index).unwrap();
        point(px(x), row.top() + app.list.offset().y + px(down))
    })
}

/// 从 `from` 按住拖到 `to`，松手并等它归位。
fn drag(it: &mut Fixture, from: Point<Pixels>, to: Point<Pixels>) {
    let none = Modifiers::default();
    it.cx.simulate_mouse_down(from, MouseButton::Left, none);
    for i in 1..=4 {
        let at = from + (to - from) * (i as f32 / 4.);
        it.cx.simulate_mouse_move(at, MouseButton::Left, none);
        it.update(|_, _, cx| cx.notify());
    }
    it.cx.simulate_mouse_up(to, MouseButton::Left, none);
    std::thread::sleep(Duration::from_millis(400));
    it.update(|_, _, cx| cx.notify());
    it.update(|app, _, _| assert!(app.drag.is_none(), "松手后应当归位"));
}

#[gpui::test]
fn dragging_reorders_within_open_or_finished_tasks(cx: &mut TestAppContext) {
    let mut it = Fixture::new("drag", Settings::default(), cx);
    it.update(|app, _, cx| {
        for title in ["一", "二", "三", "四", "五"] {
            app.store.add(app.today, title);
        }
        app.store.set_done(4, true);
        app.store.set_done(5, true);
        cx.notify();
    });
    assert_eq!(shown(&it), ["一", "二", "三", "四", "五"]);
    // 没做完的拖到最底下，停在没做完的末尾。
    let (from, to) = (spot(&it, 0, 120., 20.), spot(&it, 4, 120., 200.));
    drag(&mut it, from, to);
    assert_eq!(shown(&it), ["二", "三", "一", "四", "五"]);
    // 做完的拖到最顶上，停在做完的开头。
    let (from, to) = (spot(&it, 4, 120., 20.), spot(&it, 0, 120., -100.));
    drag(&mut it, from, to);
    assert_eq!(shown(&it), ["二", "三", "一", "五", "四"]);
    let done: Vec<bool> = it.saved().into_iter().map(|(_, done)| done).collect();
    assert_eq!(done, [false, false, false, true, true], "拖动不会勾选");
    // Esc 放弃。
    let none = Modifiers::default();
    let (from, to) = (spot(&it, 0, 120., 20.), spot(&it, 2, 120., 30.));
    it.cx.simulate_mouse_down(from, MouseButton::Left, none);
    it.cx.simulate_mouse_move(to, MouseButton::Left, none);
    it.update(|_, _, cx| cx.notify());
    assert_eq!(
        shown(&it),
        ["三", "一", "二", "五", "四"],
        "拖动时就让出位置"
    );
    it.cx.dispatch_action(Dismiss);
    assert_eq!(shown(&it), ["二", "三", "一", "五", "四"]);
}

#[gpui::test]
fn clicking_the_title_toggles_it(cx: &mut TestAppContext) {
    let mut it = Fixture::new("click", Settings::default(), cx);
    it.update(|app, _, cx| {
        app.store.add(app.today, "点文字");
        cx.notify();
    });
    let at = spot(&it, 0, 70., 20.);
    it.cx.simulate_click(at, Modifiers::default());
    assert_eq!(it.saved(), open(&[("点文字", true)]));
    it.cx.simulate_click(at, Modifiers::default());
    assert_eq!(it.saved(), open(&[("点文字", false)]));
}

#[gpui::test]
fn past_days_are_read_only(cx: &mut TestAppContext) {
    let mut it = Fixture::new("past", Settings::default(), cx);
    it.update(|app, _, cx| {
        let day = week::shift(app.today, -1);
        for title in ["一", "二", "三"] {
            app.store.add(day, title);
        }
        app.store.set_done(3, true);
        app.select(day, cx);
    });
    let circle = spot(&it, 0, 31., 20.);
    let title = spot(&it, 1, 70., 20.);
    it.cx.simulate_click(circle, Modifiers::default());
    it.cx.simulate_click(title, Modifiers::default());
    let (from, to) = (spot(&it, 0, 120., 20.), spot(&it, 1, 120., 35.));
    drag(&mut it, from, to);
    it.update(|app, window, cx| {
        app.start_adding(window, cx);
        app.start_editing(1, window, cx);
        app.delete(1, cx);
        app.toggle_done(1, true, cx);
        app.undo_latest(cx);
    });
    assert!(!it.is_editing());
    assert_eq!(shown(&it), ["一", "二", "三"]);
    let (store, _) = Store::open(&it.dir);
    let done: Vec<bool> = store.tasks().map(|task| task.is_done()).collect();
    assert_eq!(done, [false, false, true]);
    // 明天照常可以改。
    it.update(|app, window, cx| {
        app.select(week::shift(app.today, 1), cx);
        app.start_adding(window, cx);
    });
    assert!(it.is_editing());
}

#[gpui::test]
fn long_titles_take_two_lines_then_get_cut(cx: &mut TestAppContext) {
    let mut it = Fixture::new("lines", Settings::default(), cx);
    it.cx.simulate_resize(size(px(380.), px(720.)));
    it.update(|app, _, cx| {
        for count in [4, 30, 100] {
            app.store.add(app.today, &"字".repeat(count));
        }
        cx.notify();
    });
    let heights: Vec<f32> = (0..3)
        .map(|i| {
            it.app.read_with(it.cx, |app, _| {
                app.list.bounds_for_item(i).unwrap().size.height.into()
            })
        })
        .collect();
    assert_eq!(heights, [40., 62., 62.]);
    it.app.read_with(it.cx, |app, _| {
        let rows = app.stage.rows.borrow();
        assert_eq!([1, 2, 3].map(|id| rows[&id].cut), [false, false, true]);
        assert_eq!(rows[&3].pens.len(), 100);
        assert_eq!(rows[&2].lines.len(), 2);
    });
}

#[gpui::test]
fn the_last_task_clears_the_fade_when_scrolled_to_the_end(cx: &mut TestAppContext) {
    let mut it = Fixture::new("fade", Settings::default(), cx);
    it.update(|app, _, cx| {
        for i in 0..40 {
            app.store.add(app.today, &format!("任务{i}"));
        }
        cx.notify();
    });
    // 一种是直接滚到底，一种是拖着一行靠在底边等它滚到底。
    it.update(|app, _, cx| {
        app.list.scroll_to_bottom();
        cx.notify();
    });
    let gap = |it: &Fixture| -> f32 {
        it.app.read_with(it.cx, |app, _| {
            let row = app.list.bounds_for_item(39).unwrap();
            (app.list.bounds().bottom() - row.bottom() - app.list.offset().y).into()
        })
    };
    assert_eq!(gap(&it), task_list::SPARE);
    it.update(|app, _, cx| {
        app.list.set_offset(point(px(0.), px(0.)));
        cx.notify();
    });
    let none = Modifiers::default();
    let from = spot(&it, 0, 120., 20.);
    it.cx.simulate_mouse_down(from, MouseButton::Left, none);
    let to = point(px(120.), px(2000.));
    it.cx.simulate_mouse_move(to, MouseButton::Left, none);
    // 每次重绘最多按三十分之一秒滚动，80 次足够滚完。
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(34));
        it.update(|_, _, cx| cx.notify());
    }
    assert_eq!(gap(&it), task_list::SPARE);
    // 放弃后其他行滑回去，滑的时候列表总长不变，仍停在底部。
    it.cx.dispatch_action(Dismiss);
    for _ in 0..5 {
        std::thread::sleep(Duration::from_millis(100));
        it.update(|_, _, cx| cx.notify());
    }
    assert_eq!(gap(&it), task_list::SPARE);
}

#[gpui::test]
fn writing_past_midnight_then_moves_on_to_the_new_day(cx: &mut TestAppContext) {
    let mut it = Fixture::new("midnight", Settings::default(), cx);
    let mut yesterday = week::today();
    it.update(|app, window, cx| {
        // 假装这个窗口是昨天打开的，输入框开着过了零点。
        yesterday = app.today.yesterday().unwrap();
        (app.today, app.selected) = (yesterday, yesterday);
        app.start_adding(window, cx);
        app.follow_today(cx);
        assert_eq!(app.selected, yesterday, "打字时不换日期");
    });
    it.cx.simulate_input("昨晚写的");
    it.cx.simulate_keystrokes("enter");
    assert!(!it.is_editing(), "存下这一条就结束");
    it.update(|app, _, _| {
        assert_eq!((app.today, app.selected), (week::today(), week::today()));
        assert_eq!(app.store.tasks_on(yesterday).count(), 1);
    });
}

/// 离开前台 `seconds` 秒后，屏幕上一共有几个窗口。
fn windows_after_leaving(it: &mut Fixture, seconds: u64) -> usize {
    it.cx.deactivate_window();
    it.update(|app, _, _| {
        let past = Instant::now() - Duration::from_secs(seconds);
        app.left = Some(past);
        app.stage.set_touched(past);
    });
    it.cx.executor().advance_clock(Duration::from_secs(1));
    it.cx.run_until_parked();
    it.cx.update(|_, cx| cx.windows().len())
}

#[gpui::test]
fn leaving_for_a_while_tucks_the_window_away(cx: &mut TestAppContext) {
    let mut it = Fixture::new("away", Settings::default(), cx);
    assert_eq!(windows_after_leaving(&mut it, 14), 1, "还不到 15 秒");
    let (id, main) = (it.app.entity_id(), it.cx.window_handle());
    for round in 1..=2 {
        assert_eq!(windows_after_leaving(&mut it, 15), 2, "第 {round} 轮");
        // 小窗口绘制时若读了主界面，主界面就被算到它名下，它一关定时任务就全断了。
        let home = TestAppContext::update(it.cx, |cx| {
            cx.with_window(id, |window, _| window.window_handle())
        });
        assert_eq!(home, Some(main), "第 {round} 轮");
        it.update(|app, _, cx| app.come_back(cx));
        it.close_perch();
        it.app
            .read_with(it.cx, |app, _| assert!(app.tuck.is_none()));
    }
}

#[gpui::test]
fn a_pinned_window_stays(cx: &mut TestAppContext) {
    let mut it = Fixture::new("pinned", Settings::default(), cx);
    it.update(|app, _, _| app.settings.pinned = true);
    assert_eq!(windows_after_leaving(&mut it, 60), 1);
}
