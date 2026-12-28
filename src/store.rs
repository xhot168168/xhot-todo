//! 任务和设置，存成一个本地 JSON。每次改动立即落盘。

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::i18n::Lang;
use crate::theme::{Accent, Appearance};

/// 标题最多多少个字。
pub const MAX_TITLE: usize = 100;
const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    /// 递增；没手动排过时，就是排列顺序。
    pub id: u64,
    pub title: String,
    pub date: Date,
    #[serde(default)]
    pub done_at: Option<Timestamp>,
    /// 手动拖动后，在没做完的里面排第几；撤销完成时据此回到原处。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    order: Option<u64>,
    /// 手动拖动后，在做完的里面排在哪。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    done_order: Option<Timestamp>,
}

impl Task {
    /// 在没做完的任务里的先后。
    pub fn place(&self) -> u64 {
        self.order.unwrap_or(self.id)
    }

    /// 在做完的任务里的先后；没做完时是 `None`。
    pub fn done_place(&self) -> Option<Timestamp> {
        self.done_at.map(|at| self.done_order.unwrap_or(at))
    }

    pub fn is_done(&self) -> bool {
        self.done_at.is_some()
    }
}

/// `None` 表示用户没选过，跟随系统。
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub lang: Option<Lang>,
    pub appearance: Option<Appearance>,
    pub accent: Accent,
    pub pinned: bool,
}

/// 上次关闭时窗口的位置和大小。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// 所在显示器的标识。macOS 上坐标是相对这块显示器的。
    pub display: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Default)]
struct Data {
    tasks: Vec<Task>,
    settings: Settings,
    frame: Option<Frame>,
}

pub struct Store {
    path: PathBuf,
    data: Data,
    next_id: u64,
    /// 旧文件一时读不出，或损坏了又挪不走时，不再写入，免得盖掉它。
    read_only: bool,
    save_failed: bool,
}

impl Store {
    /// 读取 `dir` 里的数据。文件损坏时先备份再从空白开始，并返回备份路径。
    pub fn open(dir: &Path) -> (Self, Option<PathBuf>) {
        let mut store = Self {
            path: dir.join("data.json"),
            data: Data::default(),
            next_id: 1,
            read_only: false,
            save_failed: false,
        };
        let loaded = match fs::read(&store.path) {
            Ok(bytes) => parse(&bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return (store, None),
            // 没有权限、被别的程序占用等：文件本身可能完好，留在原处，下次打开再读。
            Err(error) => {
                eprintln!("读取 {} 失败：{error}", store.path.display());
                store.read_only = true;
                store.save_failed = true;
                return (store, None);
            }
        };
        if let Some(data) = loaded {
            store.next_id = data.tasks.iter().map(|task| task.id).max().unwrap_or(0) + 1;
            store.data = data;
            return (store, None);
        }
        let backup = dir.join(format!(
            "data.unreadable-{}.json",
            Timestamp::now().as_millisecond()
        ));
        if fs::rename(&store.path, &backup).is_ok() {
            (store, Some(backup))
        } else {
            store.read_only = true;
            store.save_failed = true;
            (store, None)
        }
    }

    pub fn settings(&self) -> Settings {
        self.data.settings
    }

    pub fn frame(&self) -> Option<&Frame> {
        self.data.frame.as_ref()
    }

    /// 最近一次保存是否失败。
    pub fn save_failed(&self) -> bool {
        self.save_failed
    }

    /// 某天的任务，按添加顺序。
    pub fn tasks_on(&self, date: Date) -> impl Iterator<Item = &Task> {
        self.data.tasks.iter().filter(move |task| task.date == date)
    }

    /// 所有日期的任务。
    pub fn tasks(&self) -> impl Iterator<Item = &Task> {
        self.data.tasks.iter()
    }

    /// 某天最近完成的一条。
    pub fn latest_done(&self, date: Date) -> Option<&Task> {
        self.tasks_on(date)
            .filter(|task| task.is_done())
            .max_by_key(|task| task.done_at)
    }

    /// 某天的（已完成，总数）。
    pub fn progress(&self, date: Date) -> (usize, usize) {
        self.tasks_on(date).fold((0, 0), |(done, total), task| {
            (done + usize::from(task.is_done()), total + 1)
        })
    }

    /// 新增一条。标题为空时不添加，返回 `None`。
    pub fn add(&mut self, date: Date, title: &str) -> Option<u64> {
        let title = clean_title(title)?;
        let id = self.next_id;
        self.next_id += 1;
        self.data.tasks.push(Task {
            id,
            title,
            date,
            done_at: None,
            order: None,
            done_order: None,
        });
        self.save();
        Some(id)
    }

    /// 改标题。改成空的、或任务已完成时保持原样。
    pub fn rename(&mut self, id: u64, title: &str) {
        let Some(title) = clean_title(title) else {
            return;
        };
        if let Some(task) = self.task_mut(id)
            && !task.is_done()
            && task.title != title
        {
            task.title = title;
            self.save();
        }
    }

    pub fn set_done(&mut self, id: u64, done: bool) {
        if let Some(task) = self.task_mut(id)
            && task.is_done() != done
        {
            task.done_at = done.then(Timestamp::now);
            task.done_order = None;
            self.save();
        }
    }

    /// 按 `ids` 的先后重新排列这几条，它们应当都做完了，或都没做完。
    /// 只是把它们原有的位置互换，不影响其他任务。
    pub fn arrange(&mut self, ids: &[u64]) {
        let find = |id: &u64| self.data.tasks.iter().find(|task| task.id == *id);
        let before: Vec<&Task> = ids.iter().filter_map(find).collect();
        if before.len() != ids.len() {
            return;
        }
        if before.iter().all(|task| task.is_done()) {
            let mut places: Vec<_> = before.iter().map(|task| task.done_place()).collect();
            places.sort();
            for (id, place) in ids.iter().zip(places) {
                if let Some(task) = self.task_mut(*id) {
                    task.done_order = place;
                }
            }
        } else {
            let mut places: Vec<_> = before.iter().map(|task| task.place()).collect();
            places.sort();
            for (id, place) in ids.iter().zip(places) {
                if let Some(task) = self.task_mut(*id) {
                    task.order = Some(place);
                }
            }
        }
        self.save();
    }

    /// 删除并返回这条任务，界面还要用它播放淡出。
    pub fn remove(&mut self, id: u64) -> Option<Task> {
        let index = self.data.tasks.iter().position(|task| task.id == id)?;
        let task = self.data.tasks.remove(index);
        self.save();
        Some(task)
    }

    pub fn set_settings(&mut self, settings: Settings) {
        if self.data.settings != settings {
            self.data.settings = settings;
            self.save();
        }
    }

    pub fn set_frame(&mut self, frame: Frame) {
        if self.data.frame.as_ref() != Some(&frame) {
            self.data.frame = Some(frame);
            self.save();
        }
    }

    fn task_mut(&mut self, id: u64) -> Option<&mut Task> {
        self.data.tasks.iter_mut().find(|task| task.id == id)
    }

    /// 上次没存上的话再试一次。
    pub fn retry(&mut self) {
        if self.save_failed {
            self.save();
        }
    }

    fn save(&mut self) {
        if self.read_only {
            return;
        }
        let result = self.write();
        if let Err(error) = &result {
            eprintln!("保存 {} 失败：{error}", self.path.display());
        }
        self.save_failed = result.is_err();
    }

    /// 先写临时文件再改名，中途断电也不会留下半个文件。
    fn write(&self) -> io::Result<()> {
        #[derive(Serialize)]
        struct Out<'a> {
            version: u32,
            tasks: &'a [Task],
            settings: &'a Settings,
            frame: &'a Option<Frame>,
        }
        let json = serde_json::to_vec_pretty(&Out {
            version: VERSION,
            tasks: &self.data.tasks,
            settings: &self.data.settings,
            frame: &self.data.frame,
        })?;
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temporary = self.path.with_extension("json.tmp");
        let mut file = File::create(&temporary)?;
        file.write_all(&json)?;
        file.sync_all()?;
        fs::rename(&temporary, &self.path)
    }
}

/// 设置或窗口位置读不懂时只丢掉它们自己，不连累任务。
fn parse(bytes: &[u8]) -> Option<Data> {
    #[derive(Deserialize)]
    struct In {
        version: u32,
        tasks: Vec<Task>,
        #[serde(default)]
        settings: serde_json::Value,
        #[serde(default)]
        frame: serde_json::Value,
    }
    fn lenient<T: DeserializeOwned + Default>(value: serde_json::Value) -> T {
        serde_json::from_value(value).unwrap_or_default()
    }
    let file: In = serde_json::from_slice(bytes).ok()?;
    (file.version == VERSION).then(|| Data {
        tasks: file.tasks,
        settings: lenient(file.settings),
        frame: lenient(file.frame),
    })
}

/// 去掉首尾空白，换行变空格，截到最长字数；没内容时返回 `None`。
fn clean_title(title: &str) -> Option<String> {
    let line = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title: String = line.graphemes(true).take(MAX_TITLE).collect();
    (!title.is_empty()).then_some(title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    /// 测试用的临时目录，用完即删。
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("xhot-todo-test-{}-{name}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn open(&self) -> Store {
            let (store, problem) = Store::open(&self.0);
            assert_eq!(problem, None);
            store
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const DAY: Date = date(2026, 12, 27);

    fn titles(store: &Store) -> Vec<&str> {
        store.tasks_on(DAY).map(|t| t.title.as_str()).collect()
    }

    #[test]
    fn arranging_survives_reopening_and_undoing() {
        let dir = Dir::new("arrange");
        let mut store = dir.open();
        let ids: Vec<u64> = ["一", "二", "三", "四"]
            .map(|title| store.add(DAY, title).unwrap())
            .to_vec();
        let [a, b, c, d] = ids[..] else { panic!() };
        let sorted = |store: &Store| {
            let mut tasks: Vec<&Task> = store.tasks_on(DAY).collect();
            tasks.sort_by_key(|task| (task.done_place(), task.place()));
            tasks.iter().map(|task| task.id).collect::<Vec<_>>()
        };
        store.arrange(&[d, a, b, c]);
        assert_eq!(sorted(&store), [d, a, b, c]);
        assert_eq!(sorted(&dir.open()), [d, a, b, c]);
        // 做完的另排；撤销后回到原来的位置；新增的仍在最后。
        store.set_done(a, true);
        store.set_done(c, true);
        assert_eq!(sorted(&store), [d, b, a, c]);
        store.arrange(&[c, a]);
        assert_eq!(sorted(&store), [d, b, c, a]);
        assert_eq!(store.latest_done(DAY).unwrap().id, c, "撤销仍按完成时间");
        store.set_done(a, false);
        let e = store.add(DAY, "五").unwrap();
        assert_eq!(sorted(&store), [d, a, b, e, c]);
        store.set_done(a, true);
        assert_eq!(sorted(&store), [d, b, e, c, a], "重新完成的排最后");
    }

    #[test]
    fn changes_survive_reopening() {
        let dir = Dir::new("reopen");
        let mut store = dir.open();
        let a = store.add(DAY, "写周报").unwrap();
        let b = store.add(DAY, "Design review").unwrap();
        let c = store.add(DAY, "报销").unwrap();
        store.add(date(2026, 12, 28), "明天的事").unwrap();
        store.set_done(a, true);
        store.rename(b, "  Design\nreview 2 ");
        store.remove(c);
        let settings = Settings {
            lang: Some(Lang::En),
            appearance: Some(Appearance::Dark),
            accent: Accent::Blue,
            pinned: true,
        };
        store.set_settings(settings);
        let frame = Frame {
            display: "主屏".into(),
            x: -100.,
            y: 20.,
            width: 380.,
            height: 720.,
        };
        store.set_frame(frame.clone());
        assert!(!store.save_failed());

        let mut store = dir.open();
        assert_eq!(titles(&store), ["写周报", "Design review 2"]);
        assert_eq!(store.progress(DAY), (1, 2));
        assert_eq!(store.settings(), settings);
        assert_eq!(store.frame(), Some(&frame));
        // 新任务的编号不能和已有的重复。
        let d = store.add(DAY, "新的").unwrap();
        assert!(d > b);
        assert_eq!(titles(&store), ["写周报", "Design review 2", "新的"]);
    }

    #[test]
    fn completing_keeps_order_and_can_be_undone() {
        let dir = Dir::new("order");
        let mut store = dir.open();
        let ids: Vec<u64> = (0..5)
            .map(|i| store.add(DAY, &format!("任务{i}")).unwrap())
            .collect();
        for id in &ids {
            store.set_done(*id, true);
        }
        assert_eq!(store.progress(DAY), (5, 5));
        for id in ids.iter().rev() {
            store.set_done(*id, false);
        }
        assert_eq!(store.progress(DAY), (0, 5));
        assert_eq!(
            titles(&store),
            ["任务0", "任务1", "任务2", "任务3", "任务4"]
        );
    }

    #[test]
    fn titles_are_cleaned() {
        assert_eq!(clean_title("  \n\t "), None);
        assert_eq!(clean_title(" 买\n牛奶 ").as_deref(), Some("买 牛奶"));
        let long = "👨‍👩‍👧".repeat(MAX_TITLE + 5);
        let kept = clean_title(&long).unwrap();
        assert_eq!(kept.graphemes(true).count(), MAX_TITLE);
    }

    #[test]
    fn done_tasks_cannot_be_renamed() {
        let dir = Dir::new("rename");
        let mut store = dir.open();
        let id = store.add(DAY, "原标题").unwrap();
        store.rename(id, "   ");
        assert_eq!(titles(&store), ["原标题"]);
        store.set_done(id, true);
        store.rename(id, "新标题");
        assert_eq!(titles(&store), ["原标题"]);
    }

    #[test]
    fn broken_file_is_backed_up() {
        let dir = Dir::new("broken");
        for broken in ["{ 半个文件", r#"{"version":99,"tasks":[]}"#] {
            fs::write(dir.0.join("data.json"), broken).unwrap();
            let (mut store, backup) = Store::open(&dir.0);
            assert_eq!(fs::read_to_string(backup.unwrap()).unwrap(), broken);
            store.add(DAY, "照常可用").unwrap();
            assert_eq!(titles(&dir.open()), ["照常可用"]);
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_is_left_alone() {
        let dir = Dir::new("unreadable");
        // 目录读不出内容，但不是「文件不存在」。
        let path = dir.0.join("data.json");
        fs::create_dir(&path).unwrap();
        let (mut store, backup) = Store::open(&dir.0);
        assert_eq!(backup, None);
        store.add(DAY, "存不下").unwrap();
        store.retry();
        assert!(store.save_failed());
        assert!(path.is_dir(), "不应挪走或盖掉");
    }

    #[test]
    fn broken_settings_do_not_lose_tasks() {
        let dir = Dir::new("settings");
        let mut store = dir.open();
        store.add(DAY, "还在").unwrap();
        let path = dir.0.join("data.json");
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, text.replace("\"ink\"", "\"不认识的颜色\"")).unwrap();
        let store = dir.open();
        assert_eq!(titles(&store), ["还在"]);
        assert_eq!(store.settings(), Settings::default());
    }

    #[test]
    fn failed_save_is_reported() {
        let dir = Dir::new("failed");
        let mut store = dir.open();
        store.add(DAY, "一").unwrap();
        // 用同名目录占住临时文件的位置，让写入失败。
        let blocker = dir.0.join("data.json.tmp");
        fs::create_dir(&blocker).unwrap();
        store.add(DAY, "二").unwrap();
        assert!(store.save_failed());
        assert_eq!(titles(&store), ["一", "二"], "界面上仍应保留");
        fs::remove_dir(&blocker).unwrap();
        store.retry();
        assert_eq!(titles(&dir.open()), ["一", "二"]);
        store.add(DAY, "三").unwrap();
        assert!(!store.save_failed());
        assert_eq!(titles(&dir.open()), ["一", "二", "三"]);
    }
}
