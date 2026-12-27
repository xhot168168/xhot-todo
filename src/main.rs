#![cfg_attr(windows, windows_subsystem = "windows")]

use std::fs::{self, File, TryLockError};
use std::path::PathBuf;

use xhot_todo::store::Store;
use xhot_todo::ui;

/// 数据目录。开发时可用环境变量换一个，免得动到真实数据。
fn data_dir() -> Option<PathBuf> {
    std::env::var_os("XHOT_TODO_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| Some(dirs::data_dir()?.join("xhot-todo")))
}

fn main() {
    let Some(dir) = data_dir() else {
        eprintln!("找不到系统的数据目录");
        std::process::exit(1);
    };
    // 同时开两个会互相覆盖数据，锁一直持有到进程结束。
    let lock = fs::create_dir_all(&dir).and_then(|()| File::create(dir.join("lock")));
    if let Ok(lock) = &lock
        && let Err(TryLockError::WouldBlock) = lock.try_lock()
    {
        eprintln!("XHot Todo 已经在运行");
        #[cfg(windows)]
        ui::show_running();
        return;
    }
    let (store, backup) = Store::open(&dir);
    gpui_platform::application().run(move |cx| ui::open(store, backup, cx));
}
