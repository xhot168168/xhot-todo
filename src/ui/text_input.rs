//! 单行输入框，支持输入法。GPUI 不带现成的输入控件。

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, Hsla, InspectorElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ShapedLine, SharedString, Style, TextAlign,
    TextRun, UTF16Selection, UnderlineStyle, Window, actions, div, fill, point, prelude::*, px,
    relative, size,
};
use unicode_segmentation::UnicodeSegmentation as _;

use super::title::baseline;
use crate::scene::{Line, Row};

const CONTEXT: &str = "TextInput";
const CARET: Pixels = px(1.5);

actions!(
    text_input,
    [
        Backspace,
        DeleteForward,
        DeleteWord,
        DeleteToStart,
        Left,
        Right,
        WordLeft,
        WordRight,
        Home,
        End,
        SelectLeft,
        SelectRight,
        SelectWordLeft,
        SelectWordRight,
        SelectHome,
        SelectEnd,
        SelectAll,
        Cut,
        Copy,
        Paste,
        Submit,
        Cancel,
    ]
);

pub fn bind_keys(cx: &mut App) {
    let context = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("shift-backspace", Backspace, context),
        KeyBinding::new("delete", DeleteForward, context),
        KeyBinding::new("left", Left, context),
        KeyBinding::new("right", Right, context),
        KeyBinding::new("home", Home, context),
        KeyBinding::new("end", End, context),
        KeyBinding::new("shift-left", SelectLeft, context),
        KeyBinding::new("shift-right", SelectRight, context),
        KeyBinding::new("shift-home", SelectHome, context),
        KeyBinding::new("shift-end", SelectEnd, context),
        KeyBinding::new(shortcut!("a"), SelectAll, context),
        KeyBinding::new(shortcut!("x"), Cut, context),
        KeyBinding::new(shortcut!("c"), Copy, context),
        KeyBinding::new(shortcut!("v"), Paste, context),
        KeyBinding::new("enter", Submit, context),
        KeyBinding::new("escape", Cancel, context),
    ]);
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("alt-backspace", DeleteWord, context),
        KeyBinding::new("alt-left", WordLeft, context),
        KeyBinding::new("alt-right", WordRight, context),
        KeyBinding::new("shift-alt-left", SelectWordLeft, context),
        KeyBinding::new("shift-alt-right", SelectWordRight, context),
        KeyBinding::new("cmd-backspace", DeleteToStart, context),
        KeyBinding::new("cmd-left", Home, context),
        KeyBinding::new("cmd-right", End, context),
        KeyBinding::new("shift-cmd-left", SelectHome, context),
        KeyBinding::new("shift-cmd-right", SelectEnd, context),
        KeyBinding::new("up", Home, context),
        KeyBinding::new("down", End, context),
        KeyBinding::new("ctrl-a", Home, context),
        KeyBinding::new("ctrl-e", End, context),
    ]);
    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-backspace", DeleteWord, context),
        KeyBinding::new("ctrl-left", WordLeft, context),
        KeyBinding::new("ctrl-right", WordRight, context),
        KeyBinding::new("shift-ctrl-left", SelectWordLeft, context),
        KeyBinding::new("shift-ctrl-right", SelectWordRight, context),
    ]);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InputEvent {
    Change,
    /// 一个词写定了：输入法选中了候选字，或直接打字后按了空格、回车。
    /// 从第几个字开始，一共几个字。
    Commit {
        from: usize,
        count: usize,
    },
    /// 回车。输入法选字时的回车不算。
    Submit,
    /// Esc。
    Cancel,
}

pub struct TextInput {
    focus: FocusHandle,
    text: String,
    placeholder: SharedString,
    /// 最多多少个字。
    limit: usize,
    /// 选区，字节下标。
    selection: Range<usize>,
    /// 光标在选区的起点一侧。
    reversed: bool,
    /// 输入法还没确认的部分。
    composing: Option<Range<usize>>,
    /// 直接打进来、还没写定的那个词。
    fresh: Range<usize>,
    /// 为了让光标可见而向左移动的距离。
    scroll: Pixels,
    line: Option<ShapedLine>,
    bounds: Option<Bounds<Pixels>>,
    selecting: bool,
    caret_color: Hsla,
    placeholder_color: Hsla,
}

impl EventEmitter<InputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextInput {
    pub fn new(text: &str, limit: usize, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            text: text.to_owned(),
            placeholder: SharedString::default(),
            limit,
            selection: text.len()..text.len(),
            reversed: false,
            composing: None,
            fresh: 0..0,
            scroll: px(0.),
            line: None,
            bounds: None,
            selecting: false,
            caret_color: gpui::black(),
            placeholder_color: gpui::black(),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_composing(&self) -> bool {
        self.composing.is_some()
    }

    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.text != text {
            self.text = text.to_owned();
            self.selection = text.len()..text.len();
            self.reversed = false;
            self.composing = None;
            self.fresh = 0..0;
            cx.notify();
        }
    }

    /// 每个字此刻排在哪；滚出输入框的按边缘算。
    pub fn row(&self) -> Option<Row> {
        let (line, bounds) = (self.line.as_ref()?, self.bounds?);
        let x = |at: usize| {
            let x = bounds.left() + line.x_for_index(at) - self.scroll;
            f32::from(x.clamp(bounds.left(), bounds.right()))
        };
        Some(Row {
            pens: self.text.char_indices().map(|(at, _)| x(at)).collect(),
            lines: vec![Line {
                first: 0,
                left: bounds.left().into(),
                end: x(self.text.len()),
                baseline: (bounds.top() + baseline(line, bounds.size.height)).into(),
            }],
            cut: false,
        })
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>) {
        self.placeholder = placeholder.into();
    }

    pub fn set_colors(&mut self, caret: Hsla, placeholder: Hsla) {
        self.caret_color = caret;
        self.placeholder_color = placeholder;
    }

    pub fn select_everything(&mut self, cx: &mut Context<Self>) {
        self.selection = 0..self.text.len();
        self.reversed = false;
        cx.notify();
    }

    fn caret(&self) -> usize {
        if self.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.selection = offset..offset;
        self.reversed = false;
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let anchor = if self.reversed {
            self.selection.end
        } else {
            self.selection.start
        };
        self.reversed = offset < anchor;
        self.selection = offset.min(anchor)..offset.max(anchor);
        cx.notify();
    }

    /// 用户的编辑操作：替换选区。
    fn replace_selection(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.replace_text_in_range(None, text, window, cx);
    }

    fn delete_to(&mut self, offset: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            self.select_to(offset, cx);
        }
        self.replace_selection("", window, cx);
    }

    fn offset_at(&self, position: Point<Pixels>) -> usize {
        let (Some(line), Some(bounds)) = (&self.line, &self.bounds) else {
            return 0;
        };
        // 布局可能比文字旧一帧，不能越界，也不能落在字符中间。
        let offset = line.closest_index_for_x(position.x - bounds.left() + self.scroll);
        self.text.floor_char_boundary(offset)
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.selecting = true;
        let offset = self.offset_at(event.position);
        match event.click_count {
            1 if event.modifiers.shift => self.select_to(offset, cx),
            1 => self.move_to(offset, cx),
            2 => {
                self.selection = word_at(&self.text, offset);
                self.reversed = false;
                self.selecting = false;
                cx.notify();
            }
            _ => {
                self.selecting = false;
                self.select_everything(cx);
            }
        }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.selecting && event.pressed_button == Some(MouseButton::Left) {
            self.select_to(self.offset_at(event.position), cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            let text = self.text[self.selection.clone()].to_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            self.copy(&Copy, window, cx);
            self.replace_selection("", window, cx);
        }
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_selection(&text, window, cx);
            self.fresh = 0..0;
        }
    }

    fn submit(&mut self, _: &Submit, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_composing() {
            let word = std::mem::take(&mut self.fresh);
            self.commit(word, cx);
            cx.emit(InputEvent::Submit);
        }
    }

    fn cancel(&mut self, _: &Cancel, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_composing() {
            cx.emit(InputEvent::Cancel);
        }
    }

    fn commit(&self, word: Range<usize>, cx: &mut Context<Self>) {
        // 光标移走后又改过前面的字，记下的位置可能已经对不上。
        if let Some(text) = self.text.get(word.clone())
            && !text.trim().is_empty()
        {
            cx.emit(InputEvent::Commit {
                from: self.text[..word.start].chars().count(),
                count: text.chars().count(),
            });
        }
    }

    /// `range` 刚换成了到 `end` 为止的新文字，看看有没有哪个词写定了。
    fn follow_word(
        &mut self,
        range: Range<usize>,
        end: usize,
        composed: bool,
        cx: &mut Context<Self>,
    ) {
        let word = std::mem::take(&mut self.fresh);
        let joined = !word.is_empty() && word.end == range.start;
        let from = if joined { word.start } else { range.start };
        if end == range.start {
            // 删字：删的是这个词的末尾就缩短它；取消组字则不影响它。
            if joined {
                self.fresh = word;
            } else if range.end == word.end && range.start > word.start {
                self.fresh = word.start..range.start;
            }
        } else if composed {
            self.commit(from..end, cx);
        } else if self.text[range.start..end].trim().is_empty() {
            if joined {
                self.commit(word, cx);
            }
        } else {
            self.fresh = from..end;
        }
    }

    /// 把 `text` 放到 `range`，返回新文字结束的位置。
    fn splice(&mut self, range: Range<usize>, text: &str, limited: bool) -> usize {
        let text = text.replace(['\r', '\n', '\t'], " ");
        let text: String = if limited {
            let count = |text: &str| text.graphemes(true).count();
            let kept = count(&self.text[..range.start]) + count(&self.text[range.end..]);
            text.graphemes(true)
                .take(self.limit.saturating_sub(kept))
                .collect()
        } else {
            text
        };
        let end = range.start + text.len();
        self.text.replace_range(range, &text);
        end
    }

    fn target(&self, range: Option<Range<usize>>) -> Range<usize> {
        range
            .map(|range| range_from_utf16(&self.text, range))
            .or_else(|| self.composing.clone())
            .unwrap_or_else(|| self.selection.clone())
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = range_from_utf16(&self.text, range);
        *adjusted = Some(range_to_utf16(&self.text, range.clone()));
        Some(self.text[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: range_to_utf16(&self.text, self.selection.clone()),
            reversed: self.reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.composing
            .clone()
            .map(|range| range_to_utf16(&self.text, range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composing = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.target(range);
        let end = self.splice(range.clone(), text, true);
        self.selection = end..end;
        self.reversed = false;
        let composed = self.composing.take().is_some();
        self.follow_word(range, end, composed, cx);
        window.notify_text_input_changed(&self.focus);
        cx.emit(InputEvent::Change);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.target(range);
        let start = range.start;
        // 拼音比最后上屏的字长，组字时不限长度，确认时再截。
        let end = self.splice(range, text, false);
        self.composing = (end > start).then_some(start..end);
        self.selection = selected.map_or(end..end, |selected| {
            let inner = range_from_utf16(&self.text[start..end], selected);
            start + inner.start..start + inner.end
        });
        self.reversed = false;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = self.line.as_ref()?;
        let range = range_from_utf16(&self.text, range);
        let x = |offset| bounds.left() + line.x_for_index(offset) - self.scroll;
        Some(Bounds::from_corners(
            point(x(range.start), bounds.top()),
            point(x(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(range_to_utf16(&self.text, 0..self.offset_at(position)).end)
    }
}

impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(|this, _: &Backspace, window, cx| {
                this.delete_to(previous(&this.text, this.caret()), window, cx);
            }))
            .on_action(cx.listener(|this, _: &DeleteForward, window, cx| {
                this.delete_to(next(&this.text, this.caret()), window, cx);
            }))
            .on_action(cx.listener(|this, _: &DeleteWord, window, cx| {
                this.delete_to(previous_word(&this.text, this.caret()), window, cx);
            }))
            .on_action(cx.listener(|this, _: &DeleteToStart, window, cx| {
                this.delete_to(0, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Left, _, cx| {
                let to = if this.selection.is_empty() {
                    previous(&this.text, this.caret())
                } else {
                    this.selection.start
                };
                this.move_to(to, cx);
            }))
            .on_action(cx.listener(|this, _: &Right, _, cx| {
                let to = if this.selection.is_empty() {
                    next(&this.text, this.caret())
                } else {
                    this.selection.end
                };
                this.move_to(to, cx);
            }))
            .on_action(cx.listener(|this, _: &WordLeft, _, cx| {
                this.move_to(previous_word(&this.text, this.caret()), cx);
            }))
            .on_action(cx.listener(|this, _: &WordRight, _, cx| {
                this.move_to(next_word(&this.text, this.caret()), cx);
            }))
            .on_action(cx.listener(|this, _: &Home, _, cx| this.move_to(0, cx)))
            .on_action(cx.listener(|this, _: &End, _, cx| this.move_to(this.text.len(), cx)))
            .on_action(cx.listener(|this, _: &SelectLeft, _, cx| {
                this.select_to(previous(&this.text, this.caret()), cx);
            }))
            .on_action(cx.listener(|this, _: &SelectRight, _, cx| {
                this.select_to(next(&this.text, this.caret()), cx);
            }))
            .on_action(cx.listener(|this, _: &SelectWordLeft, _, cx| {
                this.select_to(previous_word(&this.text, this.caret()), cx);
            }))
            .on_action(cx.listener(|this, _: &SelectWordRight, _, cx| {
                this.select_to(next_word(&this.text, this.caret()), cx);
            }))
            .on_action(cx.listener(|this, _: &SelectHome, _, cx| this.select_to(0, cx)))
            .on_action(cx.listener(|this, _: &SelectEnd, _, cx| {
                this.select_to(this.text.len(), cx);
            }))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_everything(cx)))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::cancel))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| this.selecting = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| this.selecting = false),
            )
            .child(TextLine { input: cx.entity() })
    }
}

/// 画文字、选区和光标的那一行。
struct TextLine {
    input: Entity<TextInput>,
}

impl Element for TextLine {
    type RequestLayoutState = ();
    type PrepaintState = Option<ShapedLine>;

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
        cx: &mut App,
    ) -> Option<ShapedLine> {
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let input = self.input.read(cx);
        let (text, color) = if input.text.is_empty() {
            (input.placeholder.clone(), input.placeholder_color)
        } else {
            (SharedString::from(input.text.clone()), style.color)
        };
        let run = |len, underline| TextRun {
            len,
            font: style.font(),
            color,
            background_color: None,
            underline,
            strikethrough: None,
        };
        let composing = input.composing.clone().unwrap_or(0..0);
        let underline = UnderlineStyle {
            color: Some(color),
            thickness: px(1.),
            wavy: false,
        };
        let runs: Vec<TextRun> = [
            run(composing.start, None),
            run(composing.len(), Some(underline)),
            run(text.len() - composing.end, None),
        ]
        .into_iter()
        .filter(|run| run.len > 0)
        .collect();
        let line = window
            .text_system()
            .shape_line(text, font_size, &runs, None);

        let caret = line.x_for_index(input.caret());
        let end = line.x_for_index(input.text.len()) + CARET;
        let width = bounds.size.width;
        let scroll = input
            .scroll
            .min(caret)
            .max(caret + CARET - width)
            .min((end - width).max(px(0.)));
        self.input.update(cx, |input, _| {
            input.scroll = scroll;
            input.bounds = Some(bounds);
        });
        Some(line)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        line: &mut Option<ShapedLine>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(line) = line.take() else { return };
        let input = self.input.read(cx);
        let focus = input.focus.clone();
        let (selection, caret) = (input.selection.clone(), input.caret());
        let (scroll, color) = (input.scroll, input.caret_color);
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        let x = |offset| bounds.left() + line.x_for_index(offset) - scroll;
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if !selection.is_empty() {
                let area = Bounds::from_corners(
                    point(x(selection.start), bounds.top()),
                    point(x(selection.end), bounds.bottom()),
                );
                window.paint_quad(fill(area, color.opacity(0.22)));
            }
            let origin = point(bounds.left() - scroll, bounds.top());
            if let Err(error) = line.paint(
                origin,
                window.line_height(),
                TextAlign::Left,
                None,
                window,
                cx,
            ) {
                eprintln!("画输入框文字失败：{error}");
            }
            if selection.is_empty() && focus.is_focused(window) {
                let at = point(x(caret), bounds.top() + px(1.));
                let caret = Bounds::new(at, size(CARET, bounds.size.height - px(2.)));
                window.paint_quad(fill(caret, color));
            }
        });
        self.input.update(cx, |input, _| input.line = Some(line));
    }
}

fn previous(text: &str, offset: usize) -> usize {
    text[..offset]
        .grapheme_indices(true)
        .next_back()
        .map_or(0, |(i, _)| i)
}

fn next(text: &str, offset: usize) -> usize {
    text[offset..]
        .graphemes(true)
        .next()
        .map_or(text.len(), |grapheme| offset + grapheme.len())
}

fn previous_word(text: &str, offset: usize) -> usize {
    text[..offset]
        .unicode_word_indices()
        .next_back()
        .map_or(0, |(i, _)| i)
}

fn next_word(text: &str, offset: usize) -> usize {
    text[offset..]
        .unicode_word_indices()
        .next()
        .map_or(text.len(), |(i, word)| offset + i + word.len())
}

fn word_at(text: &str, offset: usize) -> Range<usize> {
    text.split_word_bound_indices()
        .map(|(i, word)| i..i + word.len())
        .find(|range| offset < range.end)
        .unwrap_or(text.len()..text.len())
}

/// 输入法用 UTF-16 计数，这里用字节。越界时停在末尾。
fn from_utf16(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (i, ch) in text.char_indices() {
        if units >= offset {
            return i;
        }
        units += ch.len_utf16();
    }
    text.len()
}

fn range_from_utf16(text: &str, range: Range<usize>) -> Range<usize> {
    let start = from_utf16(text, range.start);
    start..from_utf16(text, range.end).max(start)
}

fn range_to_utf16(text: &str, range: Range<usize>) -> Range<usize> {
    let units = |offset: usize| text[..offset].encode_utf16().count();
    units(range.start)..units(range.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_steps_over_whole_characters() {
        let text = "a山👨‍👩‍👧b";
        let family = "👨‍👩‍👧".len();
        assert_eq!(next(text, 0), 1);
        assert_eq!(next(text, 1), 4);
        assert_eq!(next(text, 4), 4 + family);
        assert_eq!(previous(text, 4 + family), 4);
        assert_eq!(previous(text, 0), 0);
        assert_eq!(next(text, text.len()), text.len());
    }

    #[test]
    fn moving_by_word() {
        let text = "Design review，下周";
        assert_eq!(next_word(text, 0), "Design".len());
        assert_eq!(previous_word(text, "Design rev".len()), "Design ".len());
        assert_eq!(previous_word(text, 3), 0);
        assert_eq!(word_at(text, 8), 7..13);
        assert_eq!(word_at(text, text.len()), text.len()..text.len());
    }

    #[test]
    fn utf16_ranges_round_trip() {
        let text = "a山🎉b";
        assert_eq!(range_from_utf16(text, 1..2), 1..4);
        assert_eq!(range_from_utf16(text, 2..4), 4..8);
        assert_eq!(range_to_utf16(text, 4..8), 2..4);
        assert_eq!(range_from_utf16(text, 3..99), 8..9);
    }
}
