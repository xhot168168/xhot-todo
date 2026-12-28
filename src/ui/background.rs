//! 关掉窗口只是藏起来，程序继续在后台；这里管怎么藏、怎么再打开、怎么真正退出。
//!
//! macOS 有程序坞：藏起来后点图标就回来。Windows 藏起来的窗口不在任务栏里，
//! 所以放一个托盘图标，再次打开程序也会把它叫出来。

use gpui::{App, Window};

#[cfg(not(windows))]
use crate::i18n::Lang;

#[cfg(windows)]
pub use windows::{Tray, show_running};

/// 要关窗口时调用。返回 `true` 表示真的关掉。
pub fn on_close(window: &Window, tray: Option<&Tray>, cx: &App) -> bool {
    #[cfg(target_os = "macos")]
    {
        let _ = (window, tray);
        // 测试用的假系统没有实现隐藏。
        if !cfg!(test) {
            cx.hide();
        }
        false
    }
    #[cfg(windows)]
    {
        let _ = cx;
        // 没有托盘图标就叫不回来，也没处退出，所以真的关掉。
        tray.is_none() || windows::on_close(window)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (window, tray, cx);
        true
    }
}

/// macOS 和其他系统用不到托盘图标。
#[cfg(not(windows))]
pub struct Tray;

#[cfg(not(windows))]
impl Tray {
    pub fn new(_: &Window, _: Lang) -> Option<Self> {
        None
    }

    pub fn set_lang(&self, _: Lang) {}
}

#[cfg(windows)]
mod windows {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use gpui::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, IsIconic, PostMessageW, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow,
        ShowWindow, WM_CLOSE,
    };

    use super::super::APP_NAME;
    use crate::i18n::Lang;

    /// GPUI 给所有窗口用的类名。
    const CLASS: &str = "Zed::Window";
    const SHOW: &str = "show";
    const QUIT: &str = "quit";

    /// 从托盘菜单选了退出，接下来的关闭要真的关。
    static QUITTING: AtomicBool = AtomicBool::new(false);

    fn handle(window: &Window) -> Option<HWND> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        match handle.as_raw() {
            RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
            _ => None,
        }
    }

    pub fn on_close(window: &Window) -> bool {
        if QUITTING.load(Ordering::Relaxed) {
            return true;
        }
        let Some(window) = handle(window) else {
            return true;
        };
        // SAFETY: 句柄来自仍打开着的窗口。
        unsafe { ShowWindow(window, SW_HIDE) };
        false
    }

    fn show(window: HWND) {
        // SAFETY: 窗口若已不在，这些调用只会失败，没有别的影响。
        unsafe {
            let how = if IsIconic(window) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            };
            ShowWindow(window, how);
            SetForegroundWindow(window);
        }
    }

    /// 把已经在运行的那个程序的窗口叫出来。
    pub fn show_running() {
        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
        let (class, title) = (wide(CLASS), wide(APP_NAME));
        // SAFETY: 两个字符串都以 0 结尾，调用期间一直有效。
        let window = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
        if !window.is_null() {
            show(window);
        }
    }

    pub struct Tray {
        _icon: TrayIcon,
        show: MenuItem,
        quit: MenuItem,
    }

    impl Tray {
        /// 整个程序只能有一个。建不出来时返回 `None`。
        pub fn new(window: &Window, lang: Lang) -> Option<Self> {
            // 句柄不能跨线程传，数值可以；事件都在主线程处理。
            let window = handle(window)? as isize;
            Self::build(window, lang)
                .inspect_err(|error| eprintln!("放不了托盘图标：{error}"))
                .ok()
        }

        fn build(window: isize, lang: Lang) -> Result<Self, Box<dyn std::error::Error>> {
            let texts = lang.texts();
            let open = MenuItem::with_id(SHOW, texts.open, true, None);
            let quit = MenuItem::with_id(QUIT, texts.quit, true, None);
            let icon = TrayIconBuilder::new()
                .with_menu(Box::new(Menu::with_items(&[&open, &quit])?))
                .with_menu_on_left_click(false)
                .with_tooltip(APP_NAME)
                // 程序自带的图标，见 packaging/windows/app.rc。
                .with_icon(Icon::from_resource(1, None)?)
                .build()?;
            TrayIconEvent::set_event_handler(Some(move |event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show(window as HWND);
                }
            }));
            MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
                if event.id == SHOW {
                    show(window as HWND);
                } else if event.id == QUIT {
                    QUITTING.store(true, Ordering::Relaxed);
                    // SAFETY: 窗口若已不在，发送只会失败。
                    unsafe { PostMessageW(window as HWND, WM_CLOSE, 0, 0) };
                }
            })));
            Ok(Self {
                _icon: icon,
                show: open,
                quit,
            })
        }

        pub fn set_lang(&self, lang: Lang) {
            let texts = lang.texts();
            self.show.set_text(texts.open);
            self.quit.set_text(texts.quit);
        }
    }
}
