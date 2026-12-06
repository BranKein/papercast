use std::collections::VecDeque;
use std::ops::Range;

const HISTORY_LIMIT: usize = 100;

#[derive(Default)]
struct Snapshot {
    text: String,
    anchor: usize,
    cursor: usize,
}

pub(super) struct Buffer {
    current: Snapshot,
    marked: Option<Range<usize>>,
    before_composition: Option<Snapshot>,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    DocumentStart,
    DocumentEnd,
}

impl Buffer {
    pub(super) fn new(text: &str) -> Self {
        Self {
            current: Snapshot {
                text: text.to_owned(),
                ..Snapshot::default()
            },
            marked: None,
            before_composition: None,
            undo: VecDeque::new(),
            redo: Vec::new(),
        }
    }

    pub(super) fn text(&self) -> &str {
        &self.current.text
    }

    pub(super) fn cursor(&self) -> usize {
        self.current.cursor
    }

    pub(super) fn selection(&self) -> Range<usize> {
        let Snapshot { anchor, cursor, .. } = self.current;
        anchor.min(cursor)..anchor.max(cursor)
    }

    pub(super) fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    pub(super) fn select(&mut self, anchor: usize, cursor: usize) {
        debug_assert!(self.text().is_char_boundary(anchor));
        debug_assert!(self.text().is_char_boundary(cursor));
        self.current.anchor = anchor;
        self.current.cursor = cursor;
    }

    pub(super) fn move_to(&mut self, offset: usize, extend: bool) {
        self.select(if extend { self.current.anchor } else { offset }, offset);
    }

    pub(super) fn move_by(&mut self, motion: Motion, extend: bool) {
        let selected = self.selection();
        let offset = match motion {
            Motion::Left if !extend && !selected.is_empty() => selected.start,
            Motion::Right if !extend && !selected.is_empty() => selected.end,
            _ => self.destination(motion),
        };
        self.move_to(offset, extend);
    }

    fn destination(&self, motion: Motion) -> usize {
        let text = self.text();
        let cursor = self.cursor();
        match motion {
            // shortcut: move by Unicode scalars until grapheme segmentation is available.
            Motion::Left => text[..cursor]
                .char_indices()
                .next_back()
                .map_or(0, |(i, _)| i),
            Motion::Right => cursor + text[cursor..].chars().next().map_or(0, char::len_utf8),
            Motion::LineStart => text[..cursor].rfind('\n').map_or(0, |i| i + 1),
            Motion::LineEnd => text[cursor..].find('\n').map_or(text.len(), |i| cursor + i),
            Motion::DocumentStart => 0,
            Motion::DocumentEnd => text.len(),
            Motion::WordLeft => cursor - word_distance(text[..cursor].chars().rev()),
            Motion::WordRight => cursor + word_distance(text[cursor..].chars()),
        }
    }

    pub(super) fn select_word(&mut self, offset: usize) {
        let (left, right) = self.text().split_at(offset);
        let Some(ch) = right
            .chars()
            .next()
            .filter(|ch| *ch != '\n')
            .or_else(|| left.chars().next_back().filter(|ch| *ch != '\n'))
        else {
            self.move_to(offset, false);
            return;
        };
        let class = word_class(ch);
        let same = |ch: &char| *ch != '\n' && word_class(*ch) == class;
        let start = offset
            - left
                .chars()
                .rev()
                .take_while(same)
                .map(char::len_utf8)
                .sum::<usize>();
        let end = offset
            + right
                .chars()
                .take_while(same)
                .map(char::len_utf8)
                .sum::<usize>();
        self.select(start, end);
    }

    pub(super) fn delete(&mut self, motion: Motion) -> bool {
        let mut range = self.selection();
        if range.is_empty() {
            let destination = self.destination(motion);
            range = range.start.min(destination)..range.end.max(destination);
        }
        self.replace(Some(range), "")
    }

    pub(super) fn paste(&mut self, text: &str) -> bool {
        self.replace(None, &text.replace("\r\n", "\n").replace('\r', "\n"))
    }

    pub(super) fn replace(&mut self, range: Option<Range<usize>>, text: &str) -> bool {
        let range = self.replacement_range(range);
        let changed = self.text()[range.clone()] != *text;
        if changed && self.before_composition.is_none() {
            self.push_undo(self.snapshot());
            self.redo.clear();
        }
        self.splice(range, text);
        self.unmark();
        changed
    }

    pub(super) fn replace_and_mark(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection_utf16: Option<Range<usize>>,
    ) {
        let range = self.replacement_range(range);
        if self.before_composition.is_none() {
            self.before_composition = Some(self.snapshot());
        }
        let start = range.start;
        self.splice(range, text);
        self.marked = (!text.is_empty()).then_some(start..start + text.len());
        if let Some(selection) = selection_utf16 {
            let relative = utf8_range(text, selection);
            self.select(start + relative.start, start + relative.end);
        }
        if self.marked.is_none() {
            self.unmark();
        }
    }

    pub(super) fn unmark(&mut self) {
        self.marked = None;
        if let Some(before) = self.before_composition.take()
            && before.text != self.current.text
        {
            self.push_undo(before);
            self.redo.clear();
        }
    }

    pub(super) fn undo(&mut self) -> bool {
        self.unmark();
        let Some(before) = self.undo.pop_back() else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.current, before));
        true
    }

    pub(super) fn redo(&mut self) -> bool {
        self.unmark();
        let Some(after) = self.redo.pop() else {
            return false;
        };
        let before = std::mem::replace(&mut self.current, after);
        self.push_undo(before);
        true
    }

    pub(super) fn utf8_range(&self, range: Range<usize>) -> Range<usize> {
        utf8_range(self.text(), range)
    }

    pub(super) fn to_utf16(&self, range: Range<usize>) -> Range<usize> {
        self.text()[..range.start].encode_utf16().count()
            ..self.text()[..range.end].encode_utf16().count()
    }

    fn replacement_range(&self, range: Option<Range<usize>>) -> Range<usize> {
        range
            .or_else(|| self.marked())
            .unwrap_or_else(|| self.selection())
    }

    fn splice(&mut self, range: Range<usize>, text: &str) {
        let end = range.start + text.len();
        self.current.text.replace_range(range, text);
        self.select(end, end);
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text().to_owned(),
            anchor: self.current.anchor,
            cursor: self.cursor(),
        }
    }

    fn push_undo(&mut self, snapshot: Snapshot) {
        if self.undo.len() == HISTORY_LIMIT {
            self.undo.pop_front();
        }
        self.undo.push_back(snapshot);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum WordClass {
    Space,
    Word,
    Punctuation,
}

fn word_class(ch: char) -> WordClass {
    if ch.is_whitespace() {
        WordClass::Space
    } else if ch.is_alphanumeric() || ch == '_' {
        WordClass::Word
    } else {
        WordClass::Punctuation
    }
}

fn word_distance(chars: impl Iterator<Item = char>) -> usize {
    let mut class = WordClass::Space;
    chars
        .take_while(|&ch| {
            let next = word_class(ch);
            if class == WordClass::Space {
                class = next;
            }
            class == next
        })
        .map(char::len_utf8)
        .sum()
}

fn utf8_range(text: &str, range: Range<usize>) -> Range<usize> {
    let mut units = 0;
    let mut start = None;
    for (index, ch) in text.char_indices() {
        // Match GPUI's example by rounding a split surrogate pair to the next scalar.
        if units >= range.start {
            let start = *start.get_or_insert(index);
            if units >= range.end {
                return start..index;
            }
        }
        units += ch.len_utf16();
    }
    start.unwrap_or(text.len())..text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_offsets_cover_korean_jamo_and_surrogate_pairs() {
        let buffer = Buffer::new("가나다가🙂Z");
        assert_eq!(buffer.utf8_range(0..3), 0..9);
        assert_eq!(buffer.utf8_range(3..5), 9..15);
        assert_eq!(buffer.utf8_range(5..7), 15..19);
        assert_eq!(buffer.to_utf16(15..19), 5..7);
        assert_eq!(buffer.utf8_range(6..6), 19..19);
        assert_eq!(buffer.utf8_range(8..99), 20..20);
    }

    #[test]
    fn moves_by_line_word_and_utf8_boundary() {
        let mut buffer = Buffer::new("가나다 word\n🙂 다음");
        buffer.move_by(Motion::WordRight, false);
        assert_eq!(buffer.cursor(), "가나다".len());
        buffer.move_by(Motion::LineEnd, false);
        assert_eq!(buffer.cursor(), "가나다 word".len());
        buffer.move_by(Motion::Right, false);
        buffer.move_by(Motion::Right, true);
        assert_eq!(&buffer.text()[buffer.selection()], "🙂");
        buffer.move_by(Motion::LineStart, false);
        assert_eq!(buffer.cursor(), "가나다 word\n".len());
        buffer.move_by(Motion::WordLeft, false);
        assert_eq!(&buffer.text()[buffer.cursor()..], "word\n🙂 다음");
        buffer.select_word(3);
        assert_eq!(&buffer.text()[buffer.selection()], "가나다");
    }

    #[test]
    fn deletes_reversed_selection_and_pastes_multiple_lines() {
        let mut buffer = Buffer::new("앞가나다뒤");
        buffer.select(12, 3);
        buffer.delete(Motion::Left);
        assert_eq!(buffer.text(), "앞뒤");
        buffer.paste("한글\r\nword\r");
        assert_eq!(buffer.text(), "앞한글\nword\n뒤");
        buffer.undo();
        assert_eq!(buffer.text(), "앞뒤");
        buffer.undo();
        assert_eq!(buffer.text(), "앞가나다뒤");
        assert_eq!(buffer.cursor(), 3);
        assert_eq!(buffer.selection(), 3..12);
        buffer.redo();
        buffer.redo();
        assert_eq!(buffer.text(), "앞한글\nword\n뒤");
        buffer.undo();
        buffer.replace(None, "새");
        assert!(!buffer.redo());
    }

    #[test]
    fn ime_replaces_marker_and_undoes_as_one_edit() {
        let mut buffer = Buffer::new("🙂ABC");
        buffer.select(4, 5);
        buffer.replace_and_mark(None, "가🙂", Some(2..4));
        assert_eq!(buffer.text(), "🙂가🙂BC");
        assert_eq!(buffer.marked(), Some(4..14));
        assert_eq!(buffer.selection(), 10..14);
        buffer.replace_and_mark(None, "가", Some(1..1));
        assert_eq!(buffer.text(), "🙂가BC");
        assert_eq!(buffer.marked(), Some(4..7));
        assert_eq!(buffer.selection(), 7..7);
        buffer.replace(None, "각");
        assert_eq!(buffer.text(), "🙂각BC");
        assert_eq!(buffer.marked(), None);
        assert!(buffer.undo());
        assert_eq!(buffer.text(), "🙂ABC");
        assert_eq!(buffer.selection(), 4..5);
        assert!(!buffer.undo());
        assert!(buffer.redo());
        assert_eq!(buffer.text(), "🙂각BC");
    }

    #[test]
    fn redo_during_changed_composition_cannot_restore_a_stale_marker() {
        let mut buffer = Buffer::new("");
        buffer.replace(None, "가");
        buffer.undo();
        buffer.replace_and_mark(None, "가", None);
        assert!(!buffer.redo());
        assert_eq!(buffer.marked(), None);
        assert_eq!(buffer.text(), "가");
        assert!(buffer.undo());
        assert_eq!(buffer.text(), "");
    }

    #[test]
    fn cancelled_composition_keeps_redo_and_history_is_bounded() {
        let mut buffer = Buffer::new("");
        for _ in 0..101 {
            buffer.replace(None, "가");
        }
        for _ in 0..100 {
            assert!(buffer.undo());
        }
        assert!(!buffer.undo());
        assert_eq!(buffer.text(), "가");
        buffer.replace_and_mark(None, "ㄱ", None);
        buffer.replace_and_mark(None, "", Some(0..0));
        assert_eq!(buffer.marked(), None);
        assert!(buffer.redo());
        assert_eq!(buffer.text(), "가가");
    }
}
