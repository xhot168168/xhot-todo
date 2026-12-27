//! 把单个字的轮廓转成 SVG。
//!
//! GPUI 的 `paint_glyph` 不支持旋转，`paint_svg` 支持，所以字母山里的字都走 SVG。

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use ttf_parser::{Face, OutlineBuilder};

/// 一个字的轮廓。尺寸以 em 为单位，乘以字号就是像素。
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub ch: char,
    /// 只裹住笔画的 SVG，四周没有留白。
    pub svg: Arc<str>,
    pub width: f32,
    pub height: f32,
    /// 笔画左边缘到落笔点的距离。
    pub left: f32,
    /// 笔画上边缘到基线的距离，向上为正。
    pub top: f32,
}

pub struct GlyphFont {
    data: Vec<u8>,
    index: u32,
}

impl GlyphFont {
    pub fn from_bytes(data: Vec<u8>, index: u32) -> Option<Self> {
        Face::parse(&data, index).ok()?;
        Some(Self { data, index })
    }

    /// 取第一个能用的系统字体。正式版要改为跟随界面字体，这里只为验证。
    pub fn system() -> Option<Self> {
        const CANDIDATES: &[&str] = &[
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/System/Library/Fonts/STHeiti Light.ttc",
            "C:\\Windows\\Fonts\\msyh.ttc",
            "C:\\Windows\\Fonts\\simsun.ttc",
        ];
        CANDIDATES
            .iter()
            .filter(|path| Path::new(path).exists())
            .find_map(|path| Self::from_bytes(std::fs::read(path).ok()?, 0))
    }

    /// 取多个字的轮廓。空白、字体里没有的字返回 `None`。
    pub fn glyphs(&self, text: &str) -> Vec<Option<Glyph>> {
        let Ok(face) = Face::parse(&self.data, self.index) else {
            return Vec::new();
        };
        text.chars().map(|ch| glyph(&face, ch)).collect()
    }
}

fn glyph(face: &Face, ch: char) -> Option<Glyph> {
    let id = face.glyph_index(ch)?;
    let mut path = SvgPath::default();
    let bounds = face.outline_glyph(id, &mut path)?;
    let (w, h) = (
        f32::from(bounds.x_max) - f32::from(bounds.x_min),
        f32::from(bounds.y_max) - f32::from(bounds.y_min),
    );
    if w <= 0. || h <= 0. {
        return None;
    }
    // 字体坐标 y 向上，SVG 向下，翻转后把左上角挪到原点。
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><path transform="matrix(1 0 0 -1 {} {})" d="{}"/></svg>"#,
        -f32::from(bounds.x_min),
        bounds.y_max,
        path.0
    );
    let em = f32::from(face.units_per_em());
    Some(Glyph {
        ch,
        svg: svg.into(),
        width: w / em,
        height: h / em,
        left: f32::from(bounds.x_min) / em,
        top: f32::from(bounds.y_max) / em,
    })
}

#[derive(Default)]
struct SvgPath(String);

impl OutlineBuilder for SvgPath {
    fn move_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.0, "M{x} {y}");
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.0, "L{x} {y}");
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let _ = write!(self.0, "Q{x1} {y1} {x} {y}");
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let _ = write!(self.0, "C{x1} {y1} {x2} {y2} {x} {y}");
    }
    fn close(&mut self) {
        self.0.push('Z');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese_and_latin_have_outlines() {
        let font = GlyphFont::system().expect("需要系统中文字体");
        for glyph in font.glyphs("山A，g") {
            let glyph = glyph.expect("应有轮廓");
            assert!(glyph.svg.contains(" d=\"M"), "{}", glyph.ch);
            assert!(glyph.width > 0. && glyph.width < 1.5);
            assert!(glyph.height > 0. && glyph.height < 1.5);
        }
    }

    #[test]
    fn blank_and_missing_are_none() {
        let font = GlyphFont::system().expect("需要系统中文字体");
        assert_eq!(font.glyphs(" \u{10FFFF}"), vec![None, None]);
    }
}
