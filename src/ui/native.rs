//! 收起主窗口要用的系统接口：截图、藏起来、摆放透明的小窗口。

pub use sys::{conceal, is_shown, number, prepare, snapshot};

/// 逐行排好、每个像素依次是蓝绿红和不透明度的图。
#[cfg(all(any(target_os = "macos", windows), not(test)))]
fn image(width: u32, height: u32, pixels: Vec<u8>) -> Option<std::sync::Arc<gpui::RenderImage>> {
    let pixels = image::RgbaImage::from_raw(width, height, pixels)?;
    let frame = image::Frame::new(pixels);
    Some(std::sync::Arc::new(gpui::RenderImage::new(vec![frame])))
}

#[cfg(all(target_os = "macos", not(test)))]
mod sys {
    use std::sync::Arc;

    use gpui::{RenderImage, Window};
    use objc2_app_kit::{NSNormalWindowLevel, NSWindowAnimationBehavior, NSWindowOrderingMode};
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{CGDataProvider, CGImage, CGWindowImageOption, CGWindowListOption};

    use super::super::pin;

    pub fn number(window: &Window) -> Option<isize> {
        pin::native(window).map(|window| window.windowNumber())
    }

    /// 没有被用户藏起来或最小化。
    pub fn is_shown(window: &Window) -> bool {
        pin::native(window).is_some_and(|window| window.isVisible() && !window.isMiniaturized())
    }

    /// 窗口此刻的样子。被完全挡住或在别的桌面时没有必要播动画，返回 `None`。
    pub fn snapshot(window: &Window) -> Option<Arc<RenderImage>> {
        let native = pin::native(window)?;
        if !window.is_visible() || !native.isOnActiveSpace() {
            return None;
        }
        // 这样写表示「窗口有多大就截多大」。截自己的窗口不需要录屏权限。
        let whole = CGRect::new(
            CGPoint::new(f64::INFINITY, f64::INFINITY),
            CGSize::new(0., 0.),
        );
        // 替代它的 ScreenCaptureKit 会向用户要录屏权限。
        #[allow(deprecated)]
        let shot = objc2_core_graphics::CGWindowListCreateImage(
            whole,
            CGWindowListOption::OptionIncludingWindow,
            u32::try_from(native.windowNumber()).ok()?,
            CGWindowImageOption::BoundsIgnoreFraming | CGWindowImageOption::BestResolution,
        )?;
        let shot = Some(&*shot);
        let (width, height) = (CGImage::width(shot), CGImage::height(shot));
        let data = CGDataProvider::data(CGImage::data_provider(shot).as_deref())?.to_vec();
        let mut pixels = Vec::with_capacity(width * height * 4);
        for row in data.chunks(CGImage::bytes_per_row(shot)).take(height) {
            pixels.extend_from_slice(row.get(..width * 4)?);
        }
        super::image(width as u32, height as u32, pixels)
    }

    /// 变透明而不是真的藏起来：点程序坞图标、切换程序时，系统照样会激活它。
    pub fn conceal(window: &Window, concealed: bool) {
        if let Some(window) = pin::native(window) {
            window.setAlphaValue(if concealed { 0. } else { 1. });
            window.setIgnoresMouseEvents(concealed);
        }
    }

    /// 显示一个透明的小窗口，没有阴影和系统动画。
    pub fn prepare(window: &Window, behind: Option<isize>) {
        let Some(window) = pin::native(window) else {
            return;
        };
        window.setHasShadow(false);
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        if let Some(main) = behind {
            window.setLevel(NSNormalWindowLevel);
            window.orderWindow_relativeTo(NSWindowOrderingMode::Above, main);
        } else {
            window.orderFrontRegardless();
        }
    }
}

#[cfg(all(windows, not(test)))]
mod sys {
    use std::ptr::null_mut;
    use std::sync::Arc;

    use gpui::{RenderImage, Window};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, CreateCompatibleDC, CreateDIBSection,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, SelectObject,
    };
    use windows_sys::Win32::Storage::Xps::{PW_CLIENTONLY, PrintWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetClientRect, GetWindowLongPtrW, IsIconic, IsWindowVisible, SW_RESTORE,
        SW_SHOWMINNOACTIVE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowLongPtrW,
        SetWindowPos, ShowWindow, WS_CAPTION, WS_POPUP,
    };

    /// 连 GPU 画的内容一起截，`windows-sys` 没有收录这个常量。
    const PW_RENDERFULLCONTENT: u32 = 2;

    fn handle(window: &Window) -> Option<HWND> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
            _ => None,
        }
    }

    pub fn number(_: &Window) -> Option<isize> {
        None
    }

    /// 没有被用户藏起来或最小化。
    pub fn is_shown(window: &Window) -> bool {
        // SAFETY: 句柄来自仍打开着的窗口。
        handle(window)
            .is_some_and(|window| unsafe { IsWindowVisible(window) != 0 && IsIconic(window) == 0 })
    }

    /// 窗口此刻的样子。
    pub fn snapshot(window: &Window) -> Option<Arc<RenderImage>> {
        let window = handle(window)?;
        // SAFETY: 句柄来自仍打开着的窗口；位图的大小与读出的长度一致，用完都释放。
        unsafe {
            let mut area = RECT::default();
            if GetClientRect(window, &mut area) == 0 || area.right <= 0 || area.bottom <= 0 {
                return None;
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: area.right,
                    // 负数表示从上往下排。
                    biHeight: -area.bottom,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let canvas = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(canvas, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let mut pixels = None;
            if !bitmap.is_null() && !bits.is_null() {
                let before = SelectObject(canvas, bitmap);
                if PrintWindow(window, canvas, PW_CLIENTONLY | PW_RENDERFULLCONTENT) != 0 {
                    GdiFlush();
                    let length = area.right as usize * area.bottom as usize * 4;
                    let mut copy = std::slice::from_raw_parts(bits.cast::<u8>(), length).to_vec();
                    copy.iter_mut()
                        .skip(3)
                        .step_by(4)
                        .for_each(|alpha| *alpha = 255);
                    pixels = Some(copy);
                }
                SelectObject(canvas, before);
                DeleteObject(bitmap);
            }
            DeleteDC(canvas);
            super::image(area.right as u32, area.bottom as u32, pixels?)
        }
    }

    /// 最小化但不播系统动画：任务栏上的按钮还在，点它就回来。
    pub fn conceal(window: &Window, concealed: bool) {
        let Some(window) = handle(window) else {
            return;
        };
        // SAFETY: 句柄来自仍打开着的窗口，属性的长度与类型一致。
        unsafe {
            let still = |on: i32| {
                DwmSetWindowAttribute(
                    window,
                    DWMWA_TRANSITIONS_FORCEDISABLED as u32,
                    (&raw const on).cast(),
                    size_of::<i32>() as u32,
                );
            };
            still(1);
            if concealed {
                ShowWindow(window, SW_SHOWMINNOACTIVE);
            } else {
                if IsIconic(window) != 0 {
                    ShowWindow(window, SW_RESTORE);
                }
                still(0);
            }
        }
    }

    /// 去掉边框：GPUI 建的弹出窗口带着标题栏样式，系统会给它加阴影和顶上一条亮线。
    pub fn prepare(window: &Window, _: Option<isize>) {
        let Some(window) = handle(window) else {
            return;
        };
        let (mut area, mut origin) = (RECT::default(), POINT::default());
        // SAFETY: 句柄来自仍打开着的窗口。
        unsafe {
            if GetClientRect(window, &mut area) == 0 || ClientToScreen(window, &mut origin) == 0 {
                return;
            }
            let style = GetWindowLongPtrW(window, GWL_STYLE);
            let style = style & !(WS_CAPTION as isize) | WS_POPUP as isize;
            SetWindowLongPtrW(window, GWL_STYLE, style);
            // 边框没了，窗口缩到原来的内容那么大，内容不动。
            SetWindowPos(
                window,
                null_mut(),
                origin.x,
                origin.y,
                area.right,
                area.bottom,
                SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }
}

/// 测试和其他系统：不截图，也就没有变形动画。
#[cfg(any(test, not(any(target_os = "macos", windows))))]
mod sys {
    use std::sync::Arc;

    use gpui::{RenderImage, Window};

    pub fn number(_: &Window) -> Option<isize> {
        None
    }

    pub fn is_shown(_: &Window) -> bool {
        // 其他系统上还没有办法藏起主窗口。
        cfg!(test)
    }

    pub fn snapshot(_: &Window) -> Option<Arc<RenderImage>> {
        None
    }

    pub fn conceal(_: &Window, _: bool) {}

    pub fn prepare(_: &Window, _: Option<isize>) {}
}
