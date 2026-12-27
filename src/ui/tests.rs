//! 用模拟的键盘和窗口走一遍主要流程。

use std::path::PathBuf;

use gpui::{Entity, EntityInputHandler as _, TestAppContext, VisualTestContext};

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
fn words_are_reported_once_they_are_settled(cx: &mut TestAppContext) {
    use super::text_input::InputEvent;
    use std::{cell::RefCell, rc::Rc};
    let mut it = Fixture::new("words", Settings::default(), cx);
    it.update(|app, window, cx| app.start_adding(window, cx));
    let input = it
        .app
        .read_with(it.cx, |app, _| app.editor.as_ref().unwrap().input().clone());
    let seen: Rc<RefCell<Vec<(usize, usize)>>> = Rc::default();
    let _events = it.cx.update(|_, cx| {
        let seen = seen.clone();
        cx.subscribe(&input, move |_, event, _| {
            if let InputEvent::Commit { from, count } = event {
                seen.borrow_mut().push((*from, *count));
            }
        })
    });
    let compose = |it: &mut Fixture, marked: &str, text: &str| {
        input.update_in(it.cx, |input, window, cx| {
            input.replace_and_mark_text_in_range(None, marked, None, window, cx);
            input.replace_text_in_range(None, text, window, cx);
        });
        std::mem::take(&mut *seen.borrow_mut())
    };
    assert_eq!(compose(&mut it, "zhou'bao", "周报"), [(0, 2)]);
    // 直接打的字，按空格才算写定；和选中的候选字连着时一起举。
    it.cx.simulate_input("v");
    assert_eq!(compose(&mut it, "ban", "版"), [(2, 2)]);
    it.cx.simulate_input(" abc");
    assert!(seen.borrow().is_empty());
    it.cx.simulate_keystrokes("backspace");
    it.cx.simulate_input(" ");
    assert_eq!(std::mem::take(&mut *seen.borrow_mut()), [(5, 2)]);
    it.cx.simulate_input("ok");
    it.cx.simulate_keystrokes("enter");
    assert_eq!(std::mem::take(&mut *seen.borrow_mut()), [(8, 2)]);
    it.cx.simulate_keystrokes("enter");
    assert!(seen.borrow().is_empty());
    assert_eq!(it.saved(), open(&[("周报v版 ab ok", false)]));
}
