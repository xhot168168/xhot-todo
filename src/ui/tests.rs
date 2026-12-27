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
fn settings_panel_renders_in_every_state(cx: &mut TestAppContext) {
    let mut it = Fixture::new("settings", Settings::default(), cx);
    for lang in Lang::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            for accent in [Accent::Ink, Accent::Custom(0x2F6FED)] {
                it.update(|app, window, cx| {
                    app.apply(
                        Settings {
                            lang: Some(lang),
                            appearance: Some(appearance),
                            accent,
                            pinned: false,
                        },
                        cx,
                    );
                    app.toggle_settings(window, cx);
                    let custom = matches!(accent, Accent::Custom(_));
                    assert_eq!(app.panel.as_ref().unwrap().picker.is_some(), custom);
                });
                it.update(|app, window, cx| app.close_settings(window, cx));
            }
        }
    }
}

#[gpui::test]
fn typing_hex_changes_the_accent(cx: &mut TestAppContext) {
    let mut it = Fixture::new("hex", Settings::default(), cx);
    it.update(|app, window, cx| app.toggle_settings(window, cx));
    it.update(|app, window, cx| app.open_picker(window, cx));
    let hex = it.app.read_with(it.cx, |app, _| {
        app.panel
            .as_ref()
            .unwrap()
            .picker
            .as_ref()
            .unwrap()
            .hex()
            .clone()
    });
    hex.update_in(it.cx, |hex, window, cx| {
        hex.select_everything(cx);
        hex.replace_text_in_range(None, "#C2478A", window, cx);
    });
    it.cx.run_until_parked();
    let (store, _) = Store::open(&it.dir);
    assert_eq!(store.settings().accent, Accent::Custom(0xC2478A));
}
