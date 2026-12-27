//! 把单个字的轮廓转成 SVG。
//!
//! GPUI 的 `paint_glyph` 不支持旋转，`paint_svg` 支持，所以文字山里的字都走 SVG。
//! macOS 用 CoreText 取轮廓：新版苹方的字形表无法靠读文件解析。

use std::fmt::Write as _;
use std::sync::Arc;

use crate::scene::PILE_SIZE;

#[cfg(target_os = "macos")]
#[path = "glyph/coretext.rs"]
mod platform;
#[cfg(not(target_os = "macos"))]
#[path = "glyph/font_file.rs"]
mod platform;

/// 一个字的轮廓。尺寸以 em 为单位，乘以字号就是像素。
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub ch: char,
    /// 正方形的 SVG，笔画居中，四周留白，见 `ui::sprite`。
    pub svg: Arc<str>,
    /// SVG 的边长。
    pub side: f32,
    pub width: f32,
    pub height: f32,
    /// 笔画左边缘到落笔点的距离。
    pub left: f32,
    /// 笔画上边缘到基线的距离，向上为正。
    pub top: f32,
}

/// 图块四周的余量，以 em 为单位：1.5 个像素，除以山里的字号。
const FRINGE: f32 = 1.5 / PILE_SIZE;

/// 山里的字：macOS 是苹方半粗体（600），Windows 是雅黑加粗到 500。
pub struct GlyphFont(platform::Font);

impl GlyphFont {
    pub fn system() -> Option<Self> {
        platform::Font::system().map(Self)
    }

    /// 取多个字的轮廓。空白和彩色 emoji 返回 `None`。
    pub fn glyphs(&self, text: &str) -> Vec<Option<Glyph>> {
        text.chars()
            .map(|ch| Glyph::new(ch, self.0.outline(ch)?))
            .collect()
    }
}

/// 图块边长至少要是多少，怎么转都不会露出边来：内容在半径 `radius` 的圆里，
/// 画的时候露出一个方框，四边比圆再宽 `fringe`。
pub const fn side_for(radius: f32, fringe: f32) -> f32 {
    2. * std::f32::consts::SQRT_2 * (radius + fringe)
}

/// 字体坐标系（y 向上）里的轮廓。
struct Outline {
    path: SvgPath,
    /// 左、下、右、上。
    bounds: [f32; 4],
    units_per_em: f32,
    /// 沿轮廓再描多粗的边，用来加粗；0 为不描。
    stroke: f32,
}

impl Glyph {
    fn new(ch: char, outline: Outline) -> Option<Self> {
        let half = outline.stroke / 2.;
        let [left, bottom, right, top] = outline.bounds;
        let [left, bottom, right, top] = [left - half, bottom - half, right + half, top + half];
        let (w, h) = (right - left, top - bottom);
        if !(w > 0. && h > 0.) {
            return None;
        }
        // 字体坐标 y 向上，SVG 向下，翻转后挪到正中。
        let em = outline.units_per_em;
        let side = side_for(w.hypot(h) / 2., FRINGE * em);
        let (x, y) = ((side - w) / 2. - left, (side - h) / 2. + top);
        let stroke = match outline.stroke {
            0. => String::new(),
            width => format!(r##" stroke="#000" stroke-width="{width}" stroke-linejoin="round""##),
        };
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="{side}" viewBox="0 0 {side} {side}"><path transform="matrix(1 0 0 -1 {x} {y})"{stroke} d="{}"/></svg>"#,
            outline.path.0
        );
        Some(Self {
            ch,
            svg: svg.into(),
            side: side / em,
            width: w / em,
            height: h / em,
            left: left / em,
            top: top / em,
        })
    }
}

#[derive(Default)]
struct SvgPath(String);

impl SvgPath {
    /// 追加一条路径命令，`points` 依次为控制点和终点。
    fn push(&mut self, command: char, points: &[(f32, f32)]) {
        self.0.push(command);
        for (i, (x, y)) in points.iter().enumerate() {
            let gap = if i == 0 { "" } else { " " };
            let _ = write!(self.0, "{gap}{x} {y}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese_and_latin_have_outlines() {
        let font = GlyphFont::system().expect("需要系统中文字体");
        for (ch, glyph) in "山A，g".chars().zip(font.glyphs("山A，g")) {
            let glyph = glyph.unwrap_or_else(|| panic!("{ch} 应有轮廓"));
            assert!(glyph.svg.contains(" d=\"M"), "{ch}");
            assert!(glyph.width > 0. && glyph.width < 1.5, "{ch}");
            assert!(glyph.height > 0. && glyph.height < 1.5, "{ch}");
        }
    }

    #[test]
    fn letters_sit_on_the_baseline() {
        let font = GlyphFont::system().expect("需要系统中文字体");
        let glyphs = font.glyphs("Hg");
        let bottom = |i: usize| {
            let glyph = glyphs[i].as_ref().unwrap();
            glyph.top - glyph.height
        };
        assert!(bottom(0).abs() < 0.02, "H 的底部应贴着基线");
        assert!(bottom(1) < -0.1, "g 应伸到基线以下");
    }

    #[test]
    fn blank_and_emoji_are_none() {
        let font = GlyphFont::system().expect("需要系统中文字体");
        assert_eq!(font.glyphs(" "), vec![None]);
        #[cfg(target_os = "macos")]
        assert_eq!(font.glyphs("🎉"), vec![None]);
    }
}
