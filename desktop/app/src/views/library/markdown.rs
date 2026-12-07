use std::ops::Range;

use gpui::{
    Div, FontStyle, FontWeight, HighlightStyle, SharedString, StyledText, TextAlign,
    UnderlineStyle, div, prelude::*, px,
};
use pulldown_cmark::{Alignment, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::theme::{Colors, FONT_MONO, FS_2XL, FS_LG, FS_SM, FS_XL, R_SM, SP_1, SP_2, SP_3, SP_5};

#[derive(Debug, PartialEq)]
enum Block {
    Paragraph(Inline),
    Heading(HeadingLevel, Inline),
    List(Option<u64>, Vec<Vec<Block>>),
    Quote(Vec<Block>),
    Code(String),
    Table {
        alignments: Vec<Alignment>,
        header: Vec<Inline>,
        rows: Vec<Vec<Inline>>,
    },
    Rule,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Inline {
    text: String,
    spans: Vec<(Range<usize>, Marks)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Marks {
    bold: bool,
    italic: bool,
    code: bool,
}

#[derive(Default)]
struct InlineBuilder {
    content: Inline,
    strong: usize,
    emphasis: usize,
}

impl InlineBuilder {
    fn push(&mut self, event: Event<'_>) {
        let (text, code) = match event {
            Event::Start(Tag::Strong) => return self.strong += 1,
            Event::End(TagEnd::Strong) => return self.strong -= 1,
            Event::Start(Tag::Emphasis) => return self.emphasis += 1,
            Event::End(TagEnd::Emphasis) => return self.emphasis -= 1,
            Event::Code(text) => (text, true),
            Event::Text(text)
            | Event::Html(text)
            | Event::InlineHtml(text)
            | Event::InlineMath(text)
            | Event::DisplayMath(text)
            | Event::FootnoteReference(text) => (text, false),
            Event::SoftBreak | Event::HardBreak => ("\n".into(), false),
            Event::TaskListMarker(checked) => (if checked { "[x] " } else { "[ ] " }.into(), false),
            _ => return,
        };
        let start = self.content.text.len();
        self.content.text.push_str(&text);
        let marks = Marks {
            bold: self.strong > 0,
            italic: self.emphasis > 0,
            code,
        };
        if !text.is_empty() && marks != Marks::default() {
            self.content
                .spans
                .push((start..self.content.text.len(), marks));
        }
    }
}

fn parse(source: &str) -> Vec<Block> {
    let mut image_depth = 0;
    let mut events = Parser::new_ext(source, Options::ENABLE_TABLES)
        .into_offset_iter()
        .filter_map(|(event, range)| match event {
            Event::Start(Tag::Image { .. }) => {
                image_depth += 1;
                (image_depth == 1).then(|| Event::Text(source[range].into()))
            }
            Event::End(TagEnd::Image) => {
                image_depth -= 1;
                None
            }
            event => (image_depth == 0).then_some(event),
        });
    read_blocks(&mut events, None)
}

fn read_blocks<'a>(
    events: &mut impl Iterator<Item = Event<'a>>,
    end: Option<TagEnd>,
) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut inline = InlineBuilder::default();
    while let Some(event) = events.next() {
        let block = match event {
            Event::End(tag) if Some(tag) == end => break,
            Event::Start(Tag::Paragraph) => {
                Block::Paragraph(read_inline(events, TagEnd::Paragraph))
            }
            Event::Start(Tag::Heading { level, .. }) => {
                Block::Heading(level, read_inline(events, TagEnd::Heading(level)))
            }
            Event::Start(Tag::BlockQuote(kind)) => {
                Block::Quote(read_blocks(events, Some(TagEnd::BlockQuote(kind))))
            }
            Event::Start(Tag::CodeBlock(_)) => {
                Block::Code(read_inline(events, TagEnd::CodeBlock).text)
            }
            Event::Start(Tag::HtmlBlock) => {
                Block::Paragraph(read_inline(events, TagEnd::HtmlBlock))
            }
            Event::Start(Tag::List(start)) => {
                let mut items = Vec::new();
                while let Some(Event::Start(Tag::Item)) = events.next() {
                    items.push(read_blocks(events, Some(TagEnd::Item)));
                }
                Block::List(start, items)
            }
            Event::Start(Tag::Table(alignments)) => {
                let mut header = Vec::new();
                let mut rows = Vec::new();
                while let Some(event) = events.next() {
                    match event {
                        Event::Start(Tag::TableHead) => header = read_row(events),
                        Event::Start(Tag::TableRow) => rows.push(read_row(events)),
                        Event::End(TagEnd::Table) => break,
                        _ => {}
                    }
                }
                Block::Table {
                    alignments,
                    header,
                    rows,
                }
            }
            Event::Rule => Block::Rule,
            event => {
                inline.push(event);
                continue;
            }
        };
        // Tight list items emit inline events without a paragraph wrapper.
        if !inline.content.text.is_empty() {
            blocks.push(Block::Paragraph(std::mem::take(&mut inline.content)));
        }
        blocks.push(block);
    }
    if !inline.content.text.is_empty() {
        blocks.push(Block::Paragraph(inline.content));
    }
    blocks
}

fn read_row<'a>(events: &mut impl Iterator<Item = Event<'a>>) -> Vec<Inline> {
    let mut cells = Vec::new();
    while let Some(Event::Start(Tag::TableCell)) = events.next() {
        cells.push(read_inline(events, TagEnd::TableCell));
    }
    cells
}

fn read_inline<'a>(events: &mut impl Iterator<Item = Event<'a>>, end: TagEnd) -> Inline {
    let mut inline = InlineBuilder::default();
    for event in events {
        if event == Event::End(end) {
            break;
        }
        inline.push(event);
    }
    inline.content
}

pub(super) fn render(source: &str, colors: &Colors) -> Div {
    render_blocks(parse(source), colors).line_height(SP_5)
}

fn render_blocks(blocks: Vec<Block>, colors: &Colors) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(SP_2)
        .children(blocks.into_iter().map(|block| render_block(block, colors)))
}

fn render_block(block: Block, colors: &Colors) -> Div {
    match block {
        Block::Paragraph(inline) => div().child(render_inline(inline, colors)),
        Block::Heading(level, inline) => div()
            .pt(SP_2)
            .text_size(match level {
                HeadingLevel::H1 => FS_2XL,
                HeadingLevel::H2 => FS_XL,
                _ => FS_LG,
            })
            .font_weight(FontWeight::SEMIBOLD)
            .child(render_inline(inline, colors)),
        Block::List(start, items) => {
            div()
                .flex()
                .flex_col()
                .gap(SP_1)
                .children(items.into_iter().enumerate().map(|(index, blocks)| {
                    let marker = match start {
                        Some(start) => format!("{}.", u128::from(start) + index as u128),
                        None => "•".into(),
                    };
                    div()
                        .flex()
                        .gap(SP_2)
                        .child(div().flex_none().text_color(colors.text_2).child(marker))
                        .child(render_blocks(blocks, colors).flex_1().min_w_0())
                }))
        }
        Block::Quote(blocks) => render_blocks(blocks, colors)
            .bg(colors.side)
            .rounded(R_SM)
            .px(SP_3)
            .py(SP_2),
        Block::Code(text) => div()
            .bg(colors.side)
            .rounded(R_SM)
            .px(SP_3)
            .py(SP_2)
            .font_family(FONT_MONO)
            .text_size(FS_SM)
            .child(text.strip_suffix('\n').unwrap_or(&text).to_owned()),
        Block::Rule => div().my(SP_1).border_t_1().border_color(colors.line),
        Block::Table {
            alignments,
            header,
            rows,
        } => div()
            .flex()
            .flex_col()
            .border_1()
            .border_color(colors.line)
            .child(
                render_row(header, &alignments, colors)
                    .bg(colors.side)
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .children(rows.into_iter().map(|cells| {
                render_row(cells, &alignments, colors)
                    .border_t_1()
                    .border_color(colors.line)
            })),
    }
}

fn render_row(cells: Vec<Inline>, alignments: &[Alignment], colors: &Colors) -> Div {
    div()
        .flex()
        .text_size(FS_SM)
        .children(cells.into_iter().zip(alignments).map(|(cell, alignment)| {
            div().flex_1().min_w_0().child(
                div()
                    .px(SP_2)
                    .py(SP_1)
                    .text_align(match alignment {
                        Alignment::Center => TextAlign::Center,
                        Alignment::Right => TextAlign::Right,
                        _ => TextAlign::Left,
                    })
                    .child(render_inline(cell, colors)),
            )
        }))
}

fn render_inline(inline: Inline, colors: &Colors) -> StyledText {
    let text: SharedString = inline.text.into();
    let highlights = inline.spans.iter().map(|(range, marks)| {
        // shortcut: macOS Hangul fallback has no italic face, so underline until GPUI can synthesize it.
        let hangul_emphasis = marks.italic
            && text[range.clone()].chars().any(|ch| {
                matches!(
                    ch,
                    '\u{1100}'..='\u{11ff}'
                        | '\u{3130}'..='\u{318f}'
                        | '\u{a960}'..='\u{a97f}'
                        | '\u{ac00}'..='\u{d7ff}'
                        | '\u{ffa0}'..='\u{ffdc}'
                )
            });
        (
            range.clone(),
            HighlightStyle {
                font_weight: marks.bold.then_some(FontWeight::BOLD),
                font_style: marks.italic.then_some(FontStyle::Italic),
                background_color: marks.code.then(|| colors.side.into()),
                underline: hangul_emphasis.then_some(UnderlineStyle {
                    thickness: px(1.),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
    });
    let code_fonts = inline
        .spans
        .iter()
        .filter(|(_, marks)| marks.code)
        .map(|(range, _)| (range.clone(), FONT_MONO.into()));
    StyledText::new(text.clone())
        .with_highlights(highlights)
        .with_font_family_overrides(code_fonts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paragraph(text: &str) -> Block {
        Block::Paragraph(Inline {
            text: text.into(),
            spans: Vec::new(),
        })
    }

    #[test]
    fn preserves_list_nesting_and_ordered_start_numbers() {
        assert_eq!(
            parse("3. 첫 항목\n   - 하위 항목\n\n     7. 번호 하위 항목\n4. 다음 항목"),
            vec![Block::List(
                Some(3),
                vec![
                    vec![
                        paragraph("첫 항목"),
                        Block::List(
                            None,
                            vec![vec![
                                paragraph("하위 항목"),
                                Block::List(Some(7), vec![vec![paragraph("번호 하위 항목")]]),
                            ]],
                        )
                    ],
                    vec![paragraph("다음 항목")],
                ],
            )],
        );
    }

    #[test]
    fn preserves_table_header_rows_and_alignment() {
        let blocks =
            parse("| 이름 | 설명 | 점수 |\n| :--- | :---: | ---: |\n| **봄** | 첫해 | 5 |");
        let [
            Block::Table {
                alignments,
                header,
                rows,
            },
        ] = blocks.as_slice()
        else {
            panic!("expected a table, got {blocks:?}");
        };
        assert_eq!(
            alignments,
            &[Alignment::Left, Alignment::Center, Alignment::Right]
        );
        assert_eq!(
            header
                .iter()
                .map(|cell| cell.text.as_str())
                .collect::<Vec<_>>(),
            ["이름", "설명", "점수"]
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0][0].text, "봄");
        assert!(rows[0][0].spans[0].1.bold);
        assert_eq!(rows[0][2].text, "5");
    }

    #[test]
    fn preserves_code_whitespace_quotes_and_rules() {
        assert_eq!(
            parse("> 인용\n>\n> > 안쪽\n\n---\n\n```text\n  공백  \n\n\t탭\n```"),
            vec![
                Block::Quote(vec![
                    paragraph("인용"),
                    Block::Quote(vec![paragraph("안쪽")]),
                ]),
                Block::Rule,
                Block::Code("  공백  \n\n\t탭\n".into()),
            ],
        );
    }

    #[test]
    fn combines_inline_styles_on_utf8_boundaries() {
        let blocks = parse("앞 **굵게 *기울임 `코드`*** 뒤");
        let [Block::Paragraph(inline)] = blocks.as_slice() else {
            panic!("expected a paragraph, got {blocks:?}");
        };
        assert_eq!(inline.text, "앞 굵게 기울임 코드 뒤");
        let spans: Vec<_> = inline
            .spans
            .iter()
            .map(|(range, marks)| {
                (
                    &inline.text[range.clone()],
                    (marks.bold, marks.italic, marks.code),
                )
            })
            .collect();
        assert_eq!(
            spans,
            [
                ("굵게 ", (true, false, false)),
                ("기울임 ", (true, true, false)),
                ("코드", (true, true, true)),
            ],
        );
    }

    #[test]
    fn preserves_soft_and_hard_breaks_in_metadata() {
        assert_eq!(
            parse("Title : 가상의 논문\nVenue : 작은 학회  \nOne line summary: 요약"),
            vec![paragraph(
                "Title : 가상의 논문\nVenue : 작은 학회\nOne line summary: 요약"
            )],
        );
    }

    #[test]
    fn keeps_html_and_unsupported_markup_visible_and_shows_link_labels() {
        assert_eq!(
            parse(
                "본문 <i>글자</i> [참고](https://example.com) ~~취소선~~ ![](chart.png)\n\n<div>\n  원문\n</div>\n"
            ),
            vec![
                paragraph("본문 <i>글자</i> 참고 ~~취소선~~ ![](chart.png)"),
                paragraph("<div>\n  원문\n</div>\n"),
            ],
        );
    }

    #[test]
    fn parses_all_heading_levels() {
        let levels = [
            HeadingLevel::H1,
            HeadingLevel::H2,
            HeadingLevel::H3,
            HeadingLevel::H4,
            HeadingLevel::H5,
            HeadingLevel::H6,
        ];
        for (index, level) in levels.into_iter().enumerate() {
            assert_eq!(
                parse(&format!("{} 제목", "#".repeat(index + 1))),
                vec![Block::Heading(
                    level,
                    Inline {
                        text: "제목".into(),
                        spans: Vec::new(),
                    }
                )],
            );
        }
    }
}
