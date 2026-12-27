//! 任务标题：逐字上色，并记下每个字排在哪，供掉落和归位使用。

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, LayoutId, Pixels,
    ShapedLine, SharedString, Style, TextRun, Window, fill, point, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::scene::Row;

const ELLIPSIS: &str = "…";

pub type Rows = Rc<RefCell<HashMap<u64, Row>>>;

/// 单色文字、彩色 emoji 和删除线分层画：emoji 不受文字颜色影响，只能靠整层透明度变淡。
#[derive(Clone, Copy, PartialEq)]
pub enum Layer {
    Text,
    Emoji,
    /// 删除线，从左边起画到整行文字的这个比例。
    Strike(f32),
}

/// 单行标题，放不下时末尾显示省略号。
pub struct Title {
    pub task: u64,
    pub text: SharedString,
    pub layer: Layer,
    /// 每个字的颜色；比字少时，其余的用最后一个。
    pub colors: Vec<Hsla>,
    pub rows: Rows,
}

impl Title {
    fn color(&self, index: usize) -> Hsla {
        let last = self.colors.len().saturating_sub(1);
        self.colors
            .get(index.min(last))
            .copied()
            .unwrap_or_default()
    }
}

fn shape(text: SharedString, window: &Window) -> ShapedLine {
    let style = window.text_style();
    let run = TextRun {
        len: text.len(),
        font: style.font(),
        color: style.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = style.font_size.to_pixels(window.rem_size());
    window.text_system().shape_line(text, size, &[run], None)
}

/// 放得下就原样返回，否则截短并加省略号。返回排版结果和保留了多少字节。
fn fit(text: &SharedString, width: Pixels, window: &Window) -> (ShapedLine, usize) {
    let whole = shape(text.clone(), window);
    if whole.width <= width {
        return (whole, text.len());
    }
    let room = width - shape(ELLIPSIS.into(), window).width;
    let kept = text
        .grapheme_indices(true)
        .map(|(at, _)| at)
        .take_while(|at| whole.x_for_index(*at) <= room)
        .last()
        .unwrap_or(0);
    let cut = text[..kept].trim_end();
    let kept = cut.len();
    (shape(format!("{cut}{ELLIPSIS}").into(), window), kept)
}

impl Element for Title {
    type RequestLayoutState = ();
    type PrepaintState = ShapedLine;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> ShapedLine {
        let (line, kept) = fit(&self.text, bounds.size.width, window);
        if self.layer == Layer::Text {
            // 没显示出来的字都算在省略号的位置。
            let pens = self
                .text
                .char_indices()
                .map(|(at, _)| f32::from(bounds.left() + line.x_for_index(at.min(kept))))
                .collect();
            let baseline = bounds.top() + baseline(&line, bounds.size.height);
            let row = Row {
                pens,
                end: f32::from(bounds.left() + line.width),
                baseline: baseline.into(),
            };
            self.rows.borrow_mut().insert(self.task, row);
        }
        line
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        line: &mut ShapedLine,
        window: &mut Window,
        _: &mut App,
    ) {
        let top = bounds.top() + baseline(line, bounds.size.height);
        if let Layer::Strike(length) = self.layer {
            let line = Bounds::new(
                point(bounds.left(), top - line.font_size * 0.36),
                size(line.width * length, px(1.5)),
            );
            window.paint_quad(fill(line, self.color(0)).corner_radii(px(0.75)));
            return;
        }
        // 字形编号按字节，颜色按字，这里换算。
        let mut char_at = vec![0; self.text.len() + 1];
        let mut count = 0;
        for (at, ch) in self.text.char_indices() {
            char_at[at..at + ch.len_utf8()].fill(count);
            count += 1;
        }
        char_at[self.text.len()] = count;
        for run in &line.runs {
            for glyph in &run.glyphs {
                let at = point(bounds.left() + glyph.position.x, top + glyph.position.y);
                let size = line.font_size;
                let index = char_at[glyph.index.min(self.text.len())];
                let painted = match (glyph.is_emoji, self.layer) {
                    (true, Layer::Emoji) => window.paint_emoji(at, run.font_id, glyph.id, size),
                    (false, Layer::Text) => {
                        window.paint_glyph(at, run.font_id, glyph.id, size, self.color(index))
                    }
                    _ => Ok(()),
                };
                if let Err(error) = painted {
                    eprintln!("画标题失败：{error}");
                }
            }
        }
    }
}

pub fn baseline(line: &ShapedLine, height: Pixels) -> Pixels {
    let gap = (height - line.ascent - line.descent) / 2.;
    gap.max(px(0.)) + line.ascent
}
