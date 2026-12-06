// Used by the prompt editor in pc-hp5.6c.
#![allow(dead_code)]

mod buffer;

use std::ops::Range;

use gpui::{
    Action, App, Bounds, ClipboardItem, ContentMask, Context, ElementInputHandler,
    EntityInputHandler, FocusHandle, Focusable, KeyBinding, MouseButton, MouseDownEvent,
    MouseMoveEvent, NoAction, Pixels, Point, Rgba, Role, ScrollEvent, TextAlign, TextRun,
    UTF16Selection, Window, WrappedLine, canvas, div, fill, font, point, prelude::*, px, size,
};

use crate::theme::{Colors, FONT_MONO, FS_SM, R_MD, SP_1, SP_2, Theme};
use buffer::{Buffer, Motion};

const LINE_HEIGHT: Pixels = px(20.0);
const KEY_CONTEXT: &str = "PapercastTextArea";

#[derive(Action, Clone, PartialEq)]
#[action(namespace = text_area, no_json)]
enum Edit {
    Move(Motion, bool),
    Vertical(isize, bool),
    SelectAll,
    Copy,
    Cut,
    Paste,
    Delete(Motion),
    Newline,
    Undo,
    Redo,
    Ignore,
}

pub(crate) fn bind_keys(cx: &mut App) {
    use Edit::*;
    cx.bind_keys([
        // Let the input handler receive spaces while the Shell context is active.
        KeyBinding::new("space", NoAction {}, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-a", SelectAll, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-c", Copy, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-x", Cut, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-v", Paste, Some(KEY_CONTEXT)),
        KeyBinding::new("backspace", Delete(Motion::Left), Some(KEY_CONTEXT)),
        KeyBinding::new("delete", Delete(Motion::Right), Some(KEY_CONTEXT)),
        KeyBinding::new("enter", Newline, Some(KEY_CONTEXT)),
        KeyBinding::new("tab", Ignore, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-z", Undo, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-shift-z", Redo, Some(KEY_CONTEXT)),
    ]);
    for (key, shifted, motion) in [
        ("left", "shift-left", Motion::Left),
        ("right", "shift-right", Motion::Right),
        ("alt-left", "alt-shift-left", Motion::WordLeft),
        ("alt-right", "alt-shift-right", Motion::WordRight),
        ("home", "shift-home", Motion::LineStart),
        ("end", "shift-end", Motion::LineEnd),
        ("cmd-left", "cmd-shift-left", Motion::LineStart),
        ("cmd-right", "cmd-shift-right", Motion::LineEnd),
        ("cmd-up", "cmd-shift-up", Motion::DocumentStart),
        ("cmd-down", "cmd-shift-down", Motion::DocumentEnd),
    ] {
        cx.bind_keys([
            KeyBinding::new(key, Move(motion, false), Some(KEY_CONTEXT)),
            KeyBinding::new(shifted, Move(motion, true), Some(KEY_CONTEXT)),
        ]);
    }
    cx.bind_keys([
        KeyBinding::new("up", Vertical(-1, false), Some(KEY_CONTEXT)),
        KeyBinding::new("down", Vertical(1, false), Some(KEY_CONTEXT)),
        KeyBinding::new("shift-up", Vertical(-1, true), Some(KEY_CONTEXT)),
        KeyBinding::new("shift-down", Vertical(1, true), Some(KEY_CONTEXT)),
    ]);
}

pub struct TextArea {
    buffer: Buffer,
    focus: FocusHandle,
    read_only: bool,
    layout: Option<Layout>,
    scroll: Pixels,
    reveal_caret: bool,
    cursor_row: Option<usize>,
    preferred_x: Option<Pixels>,
    dragging: bool,
}

impl TextArea {
    pub fn new(initial: &str, cx: &mut Context<Self>) -> Self {
        Self {
            buffer: Buffer::new(initial),
            focus: cx.focus_handle(),
            read_only: false,
            layout: None,
            scroll: Pixels::ZERO,
            reveal_caret: true,
            cursor_row: None,
            preferred_x: None,
            dragging: false,
        }
    }

    pub fn text(&self) -> &str {
        self.buffer.text()
    }

    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.buffer = Buffer::new(text);
        self.layout = None;
        self.scroll = Pixels::ZERO;
        self.reveal_caret = true;
        self.cursor_row = None;
        self.preferred_x = None;
        self.dragging = false;
        cx.notify();
    }

    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
        if read_only {
            self.buffer.unmark();
        }
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    fn edit(&mut self, command: &Edit, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.buffer.selection();
        match *command {
            Edit::Copy | Edit::Cut
                if !selection.is_empty() && (!matches!(command, Edit::Cut) || !self.read_only) =>
            {
                cx.write_to_clipboard(ClipboardItem::new_string(self.text()[selection].to_owned()));
                if matches!(command, Edit::Cut) {
                    self.replace(None, "", window, cx);
                }
            }
            Edit::Paste if !self.read_only => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.paste_text(&text, window, cx);
                }
            }
            Edit::Delete(motion) if !self.read_only => {
                self.buffer.unmark();
                let changed = self.buffer.delete(motion);
                self.after_edit(changed, window, cx);
            }
            Edit::Newline if !self.read_only => self.replace(None, "\n", window, cx),
            Edit::Undo if !self.read_only => {
                let changed = self.buffer.undo();
                self.after_edit(changed, window, cx);
            }
            Edit::Redo if !self.read_only => {
                let changed = self.buffer.redo();
                self.after_edit(changed, window, cx);
            }
            Edit::Move(motion, extend) => {
                self.buffer.move_by(motion, extend);
                self.after_selection(None, None, window, cx);
            }
            Edit::Vertical(direction, extend) => self.move_vertical(direction, extend, window, cx),
            Edit::SelectAll => {
                self.buffer.select(0, self.text().len());
                self.after_selection(None, None, window, cx);
            }
            _ => {}
        }
    }

    fn move_vertical(
        &mut self,
        direction: isize,
        extend: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(layout) = &self.layout else { return };
        let cursor = self.buffer.cursor();
        let row = layout.row_for(cursor, self.cursor_row);
        let x = self.preferred_x.unwrap_or_else(|| layout.x(row, cursor));
        let next = row
            .saturating_add_signed(direction)
            .min(layout.rows.len() - 1);
        if next != row {
            self.buffer.move_to(layout.closest(next, x), extend);
            self.after_selection(Some(next), Some(x), window, cx);
        }
    }

    fn after_selection(
        &mut self,
        row: Option<usize>,
        preferred_x: Option<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.cursor_row = row;
        self.preferred_x = preferred_x;
        self.reveal_caret = true;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn after_edit(&mut self, changed: bool, window: &Window, cx: &mut Context<Self>) {
        if changed {
            self.layout = None;
        }
        self.cursor_row = None;
        self.preferred_x = None;
        self.reveal_caret = true;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let changed = self.buffer.replace(range, text);
        self.after_edit(changed, window, cx);
    }

    fn paste_text(&mut self, text: &str, window: &Window, cx: &mut Context<Self>) {
        let changed = self.buffer.paste(text);
        self.after_edit(changed, window, cx);
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let Some(layout) = &self.layout else { return };
        let double_click = event.click_count == 2;
        let (row, index) = layout.hit(event.position, self.scroll, !double_click);
        if self.buffer.marked().is_some() {
            self.unmark_text(window, cx);
        }
        self.dragging = true;
        if double_click {
            self.buffer.select_word(index);
            self.after_selection(None, None, window, cx);
        } else {
            self.buffer.move_to(index, event.modifiers.shift);
            self.after_selection(Some(row), None, window, cx);
        }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(layout) = &self.layout else { return };
        if self.dragging && event.pressed_button == Some(MouseButton::Left) {
            let (row, index) = layout.hit(event.position, self.scroll, true);
            self.buffer.move_to(index, true);
            self.after_selection(Some(row), None, window, cx);
        }
    }

    fn prepare_layout(&mut self, bounds: Bounds<Pixels>, c: &Colors, window: &Window) {
        let needs_shape = self.layout.as_ref().is_none_or(|layout| {
            layout.bounds.size.width != bounds.size.width || layout.color != c.text
        });
        if self
            .layout
            .as_ref()
            .is_some_and(|layout| layout.bounds.size != bounds.size)
        {
            self.cursor_row = None;
            self.preferred_x = None;
            self.reveal_caret = true;
        }
        if needs_shape {
            self.layout = Layout::shape(self.text(), bounds, c, window);
        }
        let Some(layout) = &mut self.layout else {
            return;
        };
        layout.bounds = bounds;
        if std::mem::take(&mut self.reveal_caret) {
            let row = layout.row_for(self.buffer.cursor(), self.cursor_row);
            let top = LINE_HEIGHT * row;
            self.scroll = self
                .scroll
                .min(top)
                .max(top + LINE_HEIGHT - bounds.size.height);
        }
        self.scroll = self.scroll.clamp(Pixels::ZERO, layout.max_scroll());
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(layout) = &self.layout else { return };
        let scroll = self.scroll - event.delta.pixel_delta(LINE_HEIGHT).y;
        let scroll = scroll.clamp(Pixels::ZERO, layout.max_scroll());
        if scroll != self.scroll {
            self.scroll = scroll;
            self.reveal_caret = false;
            cx.stop_propagation();
            cx.notify();
        }
    }
}

impl EntityInputHandler for TextArea {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.buffer.utf8_range(range);
        *actual = Some(self.buffer.to_utf16(range.clone()));
        Some(self.text()[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        ignore_disabled: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        if self.read_only && !ignore_disabled {
            return None;
        }
        let selection = self.buffer.selection();
        Some(UTF16Selection {
            reversed: self.buffer.cursor() < selection.end,
            range: self.buffer.to_utf16(selection),
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.buffer.utf8_range(range);
        self.buffer.select(range.start, range.end);
        self.after_selection(None, None, window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text().encode_utf16().count())
    }

    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        !self.read_only
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.buffer
            .marked()
            .map(|range| self.buffer.to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.unmark();
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        if !self.read_only
            && let Some(text) = item.text()
        {
            self.paste_text(&text, window, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.read_only {
            self.replace(
                range.map(|range| self.buffer.utf8_range(range)),
                text,
                window,
                cx,
            );
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.read_only {
            self.buffer.replace_and_mark(
                range.map(|range| self.buffer.utf8_range(range)),
                text,
                selected,
            );
            self.after_edit(true, window, cx);
        }
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.layout.as_ref()?;
        let range = self.buffer.utf8_range(range);
        let hint = (range.start == self.buffer.cursor())
            .then_some(self.cursor_row)
            .flatten();
        let row = layout.row_for(range.start, hint);
        Some(layout.range_bounds(row, range, self.scroll))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let layout = self.layout.as_ref()?;
        if !layout.bounds.contains(&position) {
            return None;
        }
        let (_, index) = layout.hit(position, self.scroll, false);
        Some(self.buffer.to_utf16(0..index).end)
    }
}

impl Focusable for TextArea {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle()
    }
}

impl Render for TextArea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.global::<Theme>().colors();
        let focused = self.focus.is_focused(window);
        let input = cx.entity();
        let painted_input = input.clone();
        div()
            .id("text-area")
            .key_context(KEY_CONTEXT)
            .role(Role::MultilineTextInput)
            .aria_value(self.text().to_owned())
            .track_focus(&self.focus)
            .tab_index(0)
            .cursor_text()
            .on_action(cx.listener(Self::edit))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_scroll(cx.listener(Self::scroll))
            .size_full()
            .min_h(LINE_HEIGHT + SP_2 * 2.0)
            .min_w_0()
            .overflow_hidden()
            .p(SP_2)
            .rounded(R_MD)
            .border_1()
            .border_color(if focused { c.accent } else { c.line })
            .bg(c.bg)
            .child(
                canvas(
                    move |bounds, window, cx| {
                        input.update(cx, |this, _| this.prepare_layout(bounds, c, window));
                    },
                    move |bounds, (), window, cx| {
                        let focus = painted_input.read(cx).focus_handle();
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, painted_input.clone()),
                            cx,
                        );
                        painted_input.update(cx, |this, cx| {
                            if let Some(layout) = &this.layout {
                                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                                    layout.paint(this, c, focused, window, cx);
                                });
                            }
                        });
                    },
                )
                .size_full(),
            )
    }
}

struct Layout {
    bounds: Bounds<Pixels>,
    color: Rgba,
    lines: Vec<WrappedLine>,
    rows: Vec<Row>,
}

struct Row {
    line: usize,
    line_start: usize,
    range: Range<usize>,
    hard_break: bool,
}

impl Layout {
    fn shape(text: &str, bounds: Bounds<Pixels>, c: &Colors, window: &Window) -> Option<Self> {
        let run = TextRun {
            len: text.len(),
            font: font(FONT_MONO),
            color: c.text.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        // Reserve the caret at the right edge of a full row.
        let width = (bounds.size.width - px(1.0)).max(px(1.0));
        let lines = window
            .text_system()
            .shape_text(text.into(), FS_SM, &[run], Some(width), None)
            .ok()?;
        let mut rows = Vec::new();
        let mut line_start = 0;
        for (i, line) in lines.iter().enumerate() {
            let line_end = line_start + line.len();
            let mut start = line_start;
            for end in line.wrap_boundaries().iter().map(|boundary| {
                line_start + line.runs()[boundary.run_ix].glyphs[boundary.glyph_ix].index
            }) {
                rows.push(Row {
                    line: i,
                    line_start,
                    range: start..end,
                    hard_break: false,
                });
                start = end;
            }
            rows.push(Row {
                line: i,
                line_start,
                range: start..line_end,
                hard_break: line_end < text.len(),
            });
            line_start = line_end + 1;
        }
        Some(Self {
            bounds,
            color: c.text,
            lines: lines.into_vec(),
            rows,
        })
    }

    fn max_scroll(&self) -> Pixels {
        (LINE_HEIGHT * self.rows.len() - self.bounds.size.height).max(Pixels::ZERO)
    }

    fn row_for(&self, index: usize, hint: Option<usize>) -> usize {
        if let Some(row) = hint
            && let Some(candidate) = self.rows.get(row)
            && (candidate.range.start..=candidate.range.end).contains(&index)
        {
            return row;
        }
        self.rows
            .partition_point(|row| row.range.start <= index)
            .saturating_sub(1)
    }

    fn x(&self, row: usize, index: usize) -> Pixels {
        let row = &self.rows[row];
        let line = &self.lines[row.line].unwrapped_layout;
        line.x_for_index(index - row.line_start)
            - line.x_for_index(row.range.start - row.line_start)
    }

    fn closest(&self, row: usize, x: Pixels) -> usize {
        let row = &self.rows[row];
        let line = &self.lines[row.line].unwrapped_layout;
        let start_x = line.x_for_index(row.range.start - row.line_start);
        let index = row.line_start + line.closest_index_for_x(x + start_x);
        index.clamp(row.range.start, row.range.end)
    }

    fn hit(&self, position: Point<Pixels>, scroll: Pixels, nearest: bool) -> (usize, usize) {
        let y = position.y - self.bounds.top() + scroll;
        let row = ((y / LINE_HEIGHT) as usize).min(self.rows.len() - 1);
        let fragment = &self.rows[row];
        if y < Pixels::ZERO {
            return (row, fragment.range.start);
        }
        if y >= LINE_HEIGHT * self.rows.len() {
            return (row, fragment.range.end);
        }
        let x = position.x - self.bounds.left();
        if nearest {
            return (row, self.closest(row, x));
        }
        let line = &self.lines[fragment.line].unwrapped_layout;
        let start_x = line.x_for_index(fragment.range.start - fragment.line_start);
        let index = line.index_for_x(x + start_x).unwrap_or(line.len) + fragment.line_start;
        (row, index.clamp(fragment.range.start, fragment.range.end))
    }

    fn range_bounds(&self, row: usize, range: Range<usize>, scroll: Pixels) -> Bounds<Pixels> {
        let limits = &self.rows[row].range;
        let start = self.x(row, range.start.clamp(limits.start, limits.end));
        let end = self.x(row, range.end.clamp(limits.start, limits.end));
        Bounds::new(
            point(
                self.bounds.left() + start.min(end),
                self.bounds.top() + LINE_HEIGHT * row - scroll,
            ),
            size((end - start).abs().max(px(1.0)), LINE_HEIGHT),
        )
    }

    fn paint(
        &self,
        input: &TextArea,
        c: &Colors,
        focused: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let scroll = input.scroll;
        let selection = input.buffer.selection();
        let marked = input.buffer.marked();
        let first = (scroll / LINE_HEIGHT) as usize;
        let end = (((scroll + self.bounds.size.height) / LINE_HEIGHT).ceil() as usize)
            .min(self.rows.len());
        for row in first..end {
            let fragment = &self.rows[row];
            let end = fragment.range.end + usize::from(fragment.hard_break);
            if !selection.is_empty()
                && selection.start < end
                && fragment.range.start < selection.end
            {
                let mut bounds = self.range_bounds(row, selection.clone(), scroll);
                if fragment.hard_break && selection.end > fragment.range.end {
                    bounds.size.width =
                        (bounds.size.width + SP_1).min(self.bounds.right() - bounds.left());
                }
                window.paint_quad(fill(bounds, c.selection));
            }
        }
        let mut y = self.bounds.top() - scroll;
        for line in &self.lines {
            let height = line.size(LINE_HEIGHT).height;
            if y + height > self.bounds.top() && y < self.bounds.bottom() {
                let _ = line.paint(
                    point(self.bounds.left(), y),
                    LINE_HEIGHT,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            y += height;
        }
        for row in first..end {
            let fragment = &self.rows[row];
            if let Some(marked) = &marked
                && marked.start < fragment.range.end
                && fragment.range.start < marked.end
            {
                let mut bounds = self.range_bounds(row, marked.clone(), scroll);
                bounds.origin.y = bounds.bottom() - px(2.0);
                bounds.size.height = px(1.0);
                window.paint_quad(fill(bounds, c.accent));
            }
        }
        if focused && selection.is_empty() {
            let row = self.row_for(input.buffer.cursor(), input.cursor_row);
            window.paint_quad(fill(self.range_bounds(row, selection, scroll), c.accent));
        }
    }
}
