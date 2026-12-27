//! 直接读系统字体文件。Windows 的微软雅黑是标准 TrueType，可以可靠解析。

use std::path::PathBuf;

use ttf_parser::{Face, OutlineBuilder};

use super::{Outline, SvgPath};

/// 雅黑没有半粗体，用粗体；缺失时退回常规体和宋体。
const FILES: &[&str] = &["msyhbd.ttc", "msyh.ttc", "simsun.ttc"];

pub struct Font(Vec<u8>);

impl Font {
    pub fn system() -> Option<Self> {
        let windows =
            std::env::var_os("WINDIR").map_or_else(|| "C:\\Windows".into(), PathBuf::from);
        FILES.iter().find_map(|file| {
            let data = std::fs::read(windows.join("Fonts").join(file)).ok()?;
            Face::parse(&data, 0).ok()?;
            Some(Self(data))
        })
    }

    pub fn outline(&self, ch: char) -> Option<Outline> {
        let face = Face::parse(&self.0, 0).ok()?;
        let mut path = SvgPath::default();
        let bounds = face.outline_glyph(face.glyph_index(ch)?, &mut path)?;
        Some(Outline {
            path,
            bounds: [bounds.x_min, bounds.y_min, bounds.x_max, bounds.y_max].map(f32::from),
            units_per_em: f32::from(face.units_per_em()),
        })
    }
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
