use std::ffi::c_void;
use std::ptr::{NonNull, null};

use objc2_core_foundation::{CFRange, CFRetained, CFString, CGPoint};
use objc2_core_graphics::{CGPath, CGPathElement, CGPathElementType};
use objc2_core_text::CTFont;

use super::{Outline, SvgPath};

/// 按这个字号取轮廓，数值够大就不受提示和取整影响。
const EM: f64 = 1000.;

pub struct Font(CFRetained<CTFont>);

impl Font {
    pub fn system() -> Option<Self> {
        let name = CFString::from_static_str("PingFangSC-Semibold");
        // SAFETY: 变换矩阵允许为空，表示不变换。
        Some(Self(unsafe { CTFont::with_name(&name, EM, null()) }))
    }

    pub fn outline(&self, ch: char) -> Option<Outline> {
        let mut units = [0u16; 2];
        let count = ch.encode_utf16(&mut units).len() as isize;
        let text = CFString::from_str(ch.encode_utf8(&mut [0; 4]));
        let mut glyphs = [0u16; 2];
        // SAFETY: 两个缓冲区都至少有 `count` 项；矩阵允许为空。
        let path = unsafe {
            // 苹方没有的字（如韩文）由系统挑选后备字体。
            let font = self.0.for_string(
                &text,
                CFRange {
                    location: 0,
                    length: count,
                },
            );
            let found = font.glyphs_for_characters(
                NonNull::from(&mut units).cast(),
                NonNull::from(&mut glyphs).cast(),
                count,
            );
            if !found {
                return None;
            }
            font.path_for_glyph(glyphs[0], null())?
        };
        let bounds = CGPath::path_bounding_box(Some(&path));
        let mut svg = SvgPath::default();
        // SAFETY: `collect` 只在本次调用期间使用 `svg`，类型与传入的一致。
        unsafe { CGPath::apply(Some(&path), (&raw mut svg).cast(), Some(collect)) };
        let (x, y) = (bounds.origin.x, bounds.origin.y);
        Some(Outline {
            path: svg,
            bounds: [x, y, x + bounds.size.width, y + bounds.size.height].map(|v| v as f32),
            units_per_em: EM as f32,
            stroke: 0.,
        })
    }
}

unsafe extern "C-unwind" fn collect(svg: *mut c_void, element: NonNull<CGPathElement>) {
    // SAFETY: 由 `CGPath::apply` 回调，`svg` 是上面传入的 `SvgPath`。
    let (svg, element) = unsafe { (&mut *svg.cast::<SvgPath>(), element.as_ref()) };
    let (command, count) = match element.r#type {
        CGPathElementType::MoveToPoint => ('M', 1),
        CGPathElementType::AddLineToPoint => ('L', 1),
        CGPathElementType::AddQuadCurveToPoint => ('Q', 2),
        CGPathElementType::AddCurveToPoint => ('C', 3),
        _ => ('Z', 0),
    };
    let mut points = [(0., 0.); 3];
    for (i, point) in points.iter_mut().enumerate().take(count) {
        // SAFETY: 每种命令的点数由系统文档规定，与 `count` 一致。
        let CGPoint { x, y } = unsafe { element.points.add(i).read() };
        *point = (x as f32, y as f32);
    }
    svg.push(command, &points[..count]);
}
