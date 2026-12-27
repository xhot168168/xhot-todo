//! 界面图标，24×24 线条，颜色由使用处决定。

macro_rules! icon {
    ($body:literal) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"##,
            $body,
            "</svg>"
        )
    };
}

pub const PIN: &str =
    icon!(r#"<path d="M9 3.5h6M10 3.5v5.2L7 13v1.8h10V13l-3-4.3V3.5M12 14.8v6"/>"#);
pub const SETTINGS: &str = icon!(
    r#"<path d="M4 7.5h7M17 7.5h3M4 16.5h3M13 16.5h7"/><circle cx="14" cy="7.5" r="2.7"/><circle cx="10" cy="16.5" r="2.7"/>"#
);
pub const PLUS: &str = icon!(r#"<path d="M12 5.5v13M5.5 12h13"/>"#);
pub const PREVIOUS: &str = icon!(r#"<path d="M14.5 6 8.5 12l6 6"/>"#);
pub const NEXT: &str = icon!(r#"<path d="m9.5 6 6 6-6 6"/>"#);
pub const CLOSE: &str = icon!(r#"<path d="m6.5 6.5 11 11M17.5 6.5l-11 11"/>"#);
pub const CHECK: &str = icon!(r#"<path stroke-width="3.4" d="m5.5 12.6 4.4 4.4 8.6-9.6"/>"#);
pub const UNDO: &str =
    icon!(r#"<path d="M8.5 4.5 4.5 8.5l4 4M4.5 8.5H14a5.5 5.5 0 0 1 0 11H8.5"/>"#);
#[cfg(not(target_os = "macos"))]
pub const MINIMIZE: &str = icon!(r#"<path d="M5.5 12h13"/>"#);
#[cfg(not(target_os = "macos"))]
pub const MAXIMIZE: &str = icon!(r#"<rect x="6" y="6" width="12" height="12" rx="1"/>"#);
