//! 窗口最大能拉到多大。GPUI 只管最小尺寸，最大尺寸要调系统接口。

use gpui::Window;

/// 13 英寸 iPad Pro 竖屏的大小。
pub const MAX_SIZE: (f32, f32) = (1032., 1376.);

#[cfg(target_os = "macos")]
pub fn apply(window: &Window) {
    if let Some(window) = super::pin::native(window) {
        let (width, height) = MAX_SIZE;
        window.setContentMaxSize(objc2_core_foundation::CGSize::new(
            width.into(),
            height.into(),
        ));
    }
}

#[cfg(windows)]
pub fn apply(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::Shell::SetWindowSubclass;

    let handle = HasWindowHandle::window_handle(window).map(|handle| handle.as_raw());
    if let Ok(RawWindowHandle::Win32(handle)) = handle {
        // SAFETY: 句柄来自仍打开着的窗口，调用在它所属的主线程上。
        unsafe { SetWindowSubclass(handle.hwnd.get() as _, Some(limit), 1, 0) };
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn apply(_: &Window) {}

/// 系统来问窗口能有多大时，在 GPUI 答完之后补上最大尺寸。
#[cfg(windows)]
unsafe extern "system" fn limit(
    window: windows_sys::Win32::Foundation::HWND,
    message: u32,
    wide: windows_sys::Win32::Foundation::WPARAM,
    long: windows_sys::Win32::Foundation::LPARAM,
    _: usize,
    _: usize,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::Shell::DefSubclassProc;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetWindowRect, IsIconic, MINMAXINFO, WM_GETMINMAXINFO,
    };

    // SAFETY: 参数原样来自系统；这条消息的 `long` 指向一个可写的 `MINMAXINFO`。
    unsafe {
        let answer = DefSubclassProc(window, message, wide, long);
        if message == WM_GETMINMAXINFO {
            let scale = GetDpiForWindow(window).max(96) as f32 / 96.;
            // 窗口的大小包含看不见的边框。
            let (mut outer, mut inner) = (RECT::default(), RECT::default());
            let known = IsIconic(window) == 0
                && GetWindowRect(window, &mut outer) != 0
                && GetClientRect(window, &mut inner) != 0;
            let border = if known {
                (
                    outer.right - outer.left - inner.right,
                    outer.bottom - outer.top - inner.bottom,
                )
            } else {
                (0, 0)
            };
            let width = (MAX_SIZE.0 * scale) as i32 + border.0;
            let height = (MAX_SIZE.1 * scale) as i32 + border.1;
            let info = &mut *(long as *mut MINMAXINFO);
            info.ptMaxTrackSize.x = width;
            info.ptMaxTrackSize.y = height;
            info.ptMaxSize.x = info.ptMaxSize.x.min(width);
            info.ptMaxSize.y = info.ptMaxSize.y.min(height);
        }
        answer
    }
}
