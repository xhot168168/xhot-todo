//! 任务标题：逐字上色，并记下每个字排在哪，供掉落和归位使用。

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, Hsla, IndentAdjustment,
    InspectorElementId, LayoutId, LineFragment, Pixels, ShapedLine, SharedString, Style, TextRun,
    TextStyle, Window, fill, point, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::scene::{Line, Row};

const ELLIPSIS: &str = "…";
const MAX_LINES: usize = 2;

pub type Rows = Rc<RefCell<HashMap<u64, Row>>>;

/// 单色文字、彩色 emoji 和删除线分层画：emoji 不受文字颜色影响，只能靠整层透明度变淡。
#[derive(Clone, Copy, PartialEq)]
pub enum Layer {
    Text,
    Emoji,
    /// 删除线，从左边起画到整行文字的这个比例。
    Strike(f32),
}

/// 标题，最多两行，还放不下时末尾显示省略号。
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

/// 用什么字体、多大的字。
struct Face {
    style: TextStyle,
    size: Pixels,
}

impl Face {
    fn current(window: &Window) -> Self {
        let style = window.text_style();
        let size = style.font_size.to_pixels(window.rem_size());
        Self { style, size }
    }
}

fn shape(text: SharedString, face: &Face, window: &Window) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: face.style.font(),
        color: face.style.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text, face.size, &[run], None)
}

/// 折行后的一行。
pub struct Piece {
    /// 从第几个字节开始。
    start: usize,
    /// 这一行显示到第几个字节，之后的都藏在省略号里。
    kept: usize,
    line: ShapedLine,
    cut: bool,
}

/// 放得下就原样返回，否则截短并加省略号。返回排版结果和保留了多少字节。
fn fit(text: &str, width: Pixels, face: &Face, window: &Window) -> (ShapedLine, usize) {
    let whole = shape(text.to_owned().into(), face, window);
    if whole.width <= width {
        return (whole, text.len());
    }
    let room = width - shape(ELLIPSIS.into(), face, window).width;
    let kept = text
        .grapheme_indices(true)
        .map(|(at, _)| at)
        .take_while(|at| whole.x_for_index(*at) <= room)
        .last()
        .unwrap_or(0);
    let cut = text[..kept].trim_end();
    let kept = cut.len();
    (shape(format!("{cut}{ELLIPSIS}").into(), face, window), kept)
}

/// 折成最多 [`MAX_LINES`] 行。
fn wrap(text: &str, width: Pixels, face: &Face, window: &Window) -> Vec<Piece> {
    let whole = shape(text.to_owned().into(), face, window);
    let mut starts = vec![0];
    if whole.width > width {
        let font = face.style.font();
        let mut wrapper = window.text_system().line_wrapper(font, face.size);
        let text = [LineFragment::text(text)];
        let breaks = wrapper.wrap_line(&text, width, IndentAdjustment::NoIndent);
        starts.extend(breaks.take(MAX_LINES - 1).map(|at| at.ix));
    }
    let mut pieces = Vec::new();
    for (i, start) in starts.iter().copied().enumerate() {
        let next = starts.get(i + 1).copied();
        let part = text[start..next.unwrap_or(text.len())].trim_end();
        let (line, kept) = fit(part, width, face, window);
        pieces.push(Piece {
            start,
            kept: start + kept,
            line,
            cut: kept < part.len(),
        });
    }
    pieces
}

impl Element for Title {
    type RequestLayoutState = ();
    type PrepaintState = Vec<Piece>;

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
        if self.layer != Layer::Text {
            // 叠在文字层上面，大小跟着它。
            style.size.height = relative(1.).into();
            return (window.request_layout(style, [], cx), ());
        }
        let text = self.text.clone();
        let face = Face::current(window);
        let line_height = window.line_height();
        let layout = window.request_measured_layout(style, move |known, room, window, _| {
            let width = known.width.or(match room.width {
                AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            let lines = width.map_or(1, |width| wrap(&text, width, &face, window).len());
            size(width.unwrap_or_default(), line_height * lines as f32)
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Vec<Piece> {
        let pieces = wrap(
            &self.text,
            bounds.size.width,
            &Face::current(window),
            window,
        );
        if self.layer == Layer::Text {
            let piece_at = |at: usize| pieces.iter().rfind(|piece| piece.start <= at);
            // 没显示出来的字都算在省略号的位置。
            let pens = self.text.char_indices().filter_map(|(at, _)| {
                let piece = piece_at(at)?;
                let x = piece.line.x_for_index(at.min(piece.kept) - piece.start);
                Some(f32::from(bounds.left() + x))
            });
            let lines = pieces.iter().enumerate().map(|(i, piece)| Line {
                first: self.text[..piece.start].chars().count(),
                left: bounds.left().into(),
                end: (bounds.left() + piece.line.width).into(),
                baseline: baseline_at(i, &piece.line, bounds, window).into(),
            });
            let row = Row {
                pens: pens.collect(),
                lines: lines.collect(),
                cut: pieces.iter().any(|piece| piece.cut),
            };
            self.rows.borrow_mut().insert(self.task, row);
        }
        pieces
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        pieces: &mut Vec<Piece>,
        window: &mut Window,
        _: &mut App,
    ) {
        if let Layer::Strike(length) = self.layer {
            let whole: Pixels = pieces.iter().map(|piece| piece.line.width).sum();
            let mut left = whole * length;
            for (i, Piece { line, .. }) in pieces.iter().enumerate() {
                let top = baseline_at(i, line, bounds, window);
                let area = Bounds::new(
                    point(bounds.left(), top - line.font_size * 0.36),
                    size(left.min(line.width), px(1.5)),
                );
                window.paint_quad(fill(area, self.color(0)).corner_radii(px(0.75)));
                left -= line.width;
                if left <= px(0.) {
                    break;
                }
            }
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
        for (i, piece) in pieces.iter().enumerate() {
            let line = &piece.line;
            let top = baseline_at(i, line, bounds, window);
            let glyphs = line
                .runs
                .iter()
                .flat_map(|run| run.glyphs.iter().map(move |glyph| (run.font_id, glyph)));
            for (font, glyph) in glyphs {
                let at = point(bounds.left() + glyph.position.x, top + glyph.position.y);
                let size = line.font_size;
                let index = char_at[(piece.start + glyph.index).min(self.text.len())];
                let painted = match (glyph.is_emoji, self.layer) {
                    (true, Layer::Emoji) => window.paint_emoji(at, font, glyph.id, size),
                    (false, Layer::Text) => {
                        window.paint_glyph(at, font, glyph.id, size, self.color(index))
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

/// 第 `index` 行文字的基线在窗口里的高度。
fn baseline_at(index: usize, line: &ShapedLine, bounds: Bounds<Pixels>, window: &Window) -> Pixels {
    let height = window.line_height();
    bounds.top() + height * index as f32 + baseline(line, height)
}

pub fn baseline(line: &ShapedLine, height: Pixels) -> Pixels {
    let gap = (height - line.ascent - line.descent) / 2.;
    gap.max(px(0.)) + line.ascent
}
