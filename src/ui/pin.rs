//! 窗口置顶。GPUI 只能在建窗时决定层级，运行中切换要调系统接口。

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// 切换置顶，失败时返回 `false`。
pub fn set(window: &Window, pinned: bool) -> bool {
    HasWindowHandle::window_handle(window).is_ok_and(|handle| apply(handle.as_raw(), pinned))
}

#[cfg(target_os = "macos")]
type Native = objc2::rc::Retained<objc2_app_kit::NSWindow>;

/// 系统的窗口对象。
#[cfg(target_os = "macos")]
pub fn native(window: &Window) -> Option<Native> {
    from_handle(HasWindowHandle::window_handle(window).ok()?.as_raw())
}

#[cfg(target_os = "macos")]
fn from_handle(handle: RawWindowHandle) -> Option<Native> {
    let RawWindowHandle::AppKit(handle) = handle else {
        return None;
    };
    // SAFETY: 句柄来自仍打开着的窗口，GPUI 只在主线程调用界面代码。
    let view = unsafe { handle.ns_view.cast::<objc2_app_kit::NSView>().as_ref() };
    view.window()
}

#[cfg(target_os = "macos")]
fn apply(handle: RawWindowHandle, pinned: bool) -> bool {
    use objc2_app_kit::{NSFloatingWindowLevel, NSNormalWindowLevel};

    let Some(window) = from_handle(handle) else {
        return false;
    };
    window.setLevel(if pinned {
        NSFloatingWindowLevel
    } else {
        NSNormalWindowLevel
    });
    true
}

#[cfg(windows)]
fn apply(handle: RawWindowHandle, pinned: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };

    let RawWindowHandle::Win32(handle) = handle else {
        return false;
    };
    let level = if pinned { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // SAFETY: 句柄来自仍打开着的窗口。
    unsafe { SetWindowPos(handle.hwnd.get() as _, level, 0, 0, 0, 0, flags) != 0 }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn apply(_: RawWindowHandle, _: bool) -> bool {
    false
}
