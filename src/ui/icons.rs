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
pub const PLUS: &str = icon!(r#"<path d="M12 5.5v13M5.5 12h13"/>"#);
pub const PREVIOUS: &str = icon!(r#"<path d="M14.5 6 8.5 12l6 6"/>"#);
pub const NEXT: &str = icon!(r#"<path d="m9.5 6 6 6-6 6"/>"#);
pub const CLOSE: &str = icon!(r#"<path d="m6.5 6.5 11 11M17.5 6.5l-11 11"/>"#);
pub const CHECK: &str = icon!(r#"<path stroke-width="3.4" d="m5.5 12.6 4.4 4.4 8.6-9.6"/>"#);
pub const PENCIL: &str = icon!(
    r#"<path d="M4.5 19.5l1-4.2L16 4.8a1.8 1.8 0 0 1 2.5 0l.7.7a1.8 1.8 0 0 1 0 2.5L8.7 18.5zM14 6.8l3.2 3.2"/>"#
);
pub const UNDO: &str =
    icon!(r#"<path d="M8.5 4.5 4.5 8.5l4 4M4.5 8.5H14a5.5 5.5 0 0 1 0 11H8.5"/>"#);
#[cfg(not(target_os = "macos"))]
pub const MINIMIZE: &str = icon!(r#"<path d="M5.5 12h13"/>"#);
#[cfg(not(target_os = "macos"))]
pub const MAXIMIZE: &str = icon!(r#"<rect x="6" y="6" width="12" height="12" rx="1"/>"#);

macro_rules! empty {
    ($body:literal) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="132" height="108" viewBox="0 0 132 108" fill="none" stroke="#000" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">"##,
            $body,
            "</svg>"
        )
    };
}

/// 空列表的线条插图：一张还没写的清单。分两层，各用一种颜色。
pub const EMPTY_PAPER: &str = empty!(
    r#"<path d="M46 16H37a7 7 0 0 0-7 7v63a7 7 0 0 0 7 7h33M76 16h9a7 7 0 0 1 7 7v24"/><path d="M50 10.5h22a3 3 0 0 1 3 3v5a3 3 0 0 1-3 3H50a3 3 0 0 1-3-3v-5a3 3 0 0 1 3-3Z"/><circle cx="43.500" cy="37.500" r="4"/><path d="M54 37.500h24"/><circle cx="43.500" cy="54.500" r="4"/><path d="M54 54.500h17"/><circle cx="43.500" cy="71.500" r="4"/><path d="M54 71.500h9"/><path d="M12 93h11M100 93h20"/>"#
);
pub const EMPTY_PENCIL: &str = empty!(
    r#"<path d="M73 86.500l2.600-10.600L102 49.500a4.200 4.200 0 0 1 6 0l2.100 2.100a4.200 4.200 0 0 1 0 6L83.700 84ZM97.500 54l8.100 8.100M75.600 75.900l8.100 8.100"/><path d="M110 22v9M105.500 26.500h9M17 48v6M14 51h6"/><circle cx="118" cy="41" r="1.600"/><circle cx="20" cy="28" r="1.600"/>"#
);
