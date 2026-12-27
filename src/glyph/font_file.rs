//! 直接读系统字体文件。Windows 的微软雅黑是标准 TrueType，可以可靠解析。

use std::path::PathBuf;

use ttf_parser::{Face, OutlineBuilder};

use super::{Outline, SvgPath};

/// 雅黑常规体，缺失时退回宋体。
const FILES: &[&str] = &["msyh.ttc", "simsun.ttc"];
const BOLD: &str = "msyhbd.ttc";

pub struct Font {
    data: Vec<u8>,
    stroke: f32,
}

impl Font {
    pub fn system() -> Option<Self> {
        let windows =
            std::env::var_os("WINDIR").map_or_else(|| "C:\\Windows".into(), PathBuf::from);
        let read = |file: &str| {
            let data = std::fs::read(windows.join("Fonts").join(file)).ok()?;
            Face::parse(&data, 0).ok()?;
            Some(data)
        };
        let data = FILES.iter().find_map(|file| read(file))?;
        // 雅黑只有 400 和 700，要的 500 在两者之间三分之一处：沿常规体的轮廓描边补足。
        let stroke = (|| {
            let (regular, em) = stem(&data)?;
            let (bold, bold_em) = stem(&read(BOLD)?)?;
            Some(((bold / bold_em - regular / em) / 3.).clamp(0., 0.04) * em)
        })();
        Some(Self {
            data,
            stroke: stroke.unwrap_or(0.),
        })
    }

    pub fn outline(&self, ch: char) -> Option<Outline> {
        let face = Face::parse(&self.data, 0).ok()?;
        let mut path = SvgPath::default();
        let bounds = face.outline_glyph(face.glyph_index(ch)?, &mut path)?;
        Some(Outline {
            path,
            bounds: [bounds.x_min, bounds.y_min, bounds.x_max, bounds.y_max].map(f32::from),
            units_per_em: f32::from(face.units_per_em()),
            stroke: self.stroke,
        })
    }
}

/// 竖笔有多粗：小写 l 就是一根竖笔，量它的宽度。同时返回每 em 多少单位。
fn stem(data: &[u8]) -> Option<(f32, f32)> {
    let face = Face::parse(data, 0).ok()?;
    let bounds = face.glyph_bounding_box(face.glyph_index('l')?)?;
    let width = f32::from(bounds.x_max) - f32::from(bounds.x_min);
    Some((width, f32::from(face.units_per_em())))
}

impl OutlineBuilder for SvgPath {
    fn move_to(&mut self, x: f32, y: f32) {
        self.push('M', &[(x, y)]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.push('L', &[(x, y)]);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.push('Q', &[(x1, y1), (x, y)]);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.push('C', &[(x1, y1), (x2, y2), (x, y)]);
    }
    fn close(&mut self) {
        self.push('Z', &[]);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn strokes_are_a_third_of_the_way_to_bold() {
        let font = Font::system().unwrap();
        let (width, em) = stem(&font.data).unwrap();
        println!("竖笔 {}，描边 {}", width / em, font.stroke / em);
        assert!((0.005..0.03).contains(&(font.stroke / em)));
    }
}
