use std::{fs, io, path::PathBuf};

use gpui::{Context, Div, FontWeight, Task, div, prelude::*, px};
use papercast_service::cli::Item;

use super::{DetailTab, Library, paper_title};
use crate::{
    theme::{Colors, FS_2XL, FS_LG, FS_SM, FS_XL, SP_1, SP_2, SP_4, SP_5},
    widgets::{ButtonKind, button},
};

#[derive(Clone, Copy)]
pub(super) enum Document {
    Review,
    Script,
}

impl Document {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Review => "review",
            Self::Script => "script",
        }
    }
}

pub(super) struct Reader {
    document: Document,
    path: PathBuf,
    contents: Option<io::Result<String>>,
    _task: Task<()>,
}

impl Library {
    pub(super) fn open_document(
        &mut self,
        document: Document,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let file = path.clone();
        let task = cx.spawn(async move |view, cx| {
            let contents = cx
                .background_executor()
                .spawn(async move {
                    if matches!(document, Document::Script)
                        && file.file_name().is_some_and(|name| name == "script.json")
                    {
                        // The worker publishes Markdown alongside the canonical JSON script.
                        match fs::read_to_string(file.with_extension("md")) {
                            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                            result => return result,
                        }
                    }
                    fs::read_to_string(file)
                })
                .await;
            view.update(cx, |view, cx| {
                if let Some(reader) = &mut view.reader {
                    reader.contents = Some(contents);
                    cx.notify();
                }
            })
            .ok();
        });
        self.reader = Some(Reader {
            document,
            path,
            contents: None,
            _task: task,
        });
        cx.notify();
    }

    pub(super) fn document(
        &self,
        item: &Item,
        reader: &Reader,
        c: &Colors,
        cx: &Context<Self>,
    ) -> Div {
        let label = match reader.document {
            Document::Review => "리뷰",
            Document::Script => "대본",
        };
        let body = match &reader.contents {
            None => div().text_color(c.text_2).child("불러오는 중"),
            Some(Err(error)) => {
                let document = reader.document;
                let path = reader.path.clone();
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(SP_2)
                    .child(
                        div()
                            .w_full()
                            .text_ellipsis()
                            .text_color(c.fail_text)
                            .child(format!("{label} 파일을 읽을 수 없어요. {error}")),
                    )
                    .child(
                        button(
                            "retry-document",
                            "다시 시도",
                            ButtonKind::Secondary,
                            false,
                            c,
                        )
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.open_document(document, path.clone(), cx)
                        })),
                    )
            }
            Some(Ok(text)) if text.trim().is_empty() => {
                div().text_color(c.text_2).child("본문이 비어 있어요")
            }
            Some(Ok(text)) => div()
                .flex()
                .flex_col()
                .gap(SP_1)
                .line_height(SP_5)
                .children(text.lines().map(|line| {
                    match markdown_line(line) {
                        Line::Heading(level, text) => div()
                            .pt(SP_2)
                            .text_size(level.size())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text.to_owned()),
                        Line::Bullet(text) => div()
                            .flex()
                            .gap(SP_2)
                            .child("•")
                            .child(div().min_w_0().child(text.to_owned())),
                        Line::Blank => div().h(SP_2),
                        Line::Text(text) => div().child(text.to_owned()),
                    }
                })),
        };
        div()
            .max_w(px(720.))
            .w_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(SP_4)
            .child(
                button(
                    "document-back",
                    "항목 상세로",
                    ButtonKind::Secondary,
                    false,
                    c,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    view.reader = None;
                    cx.notify();
                })),
            )
            .child(self.tab_strip(
                item,
                match reader.document {
                    Document::Review => DetailTab::Review,
                    Document::Script => DetailTab::Script,
                },
                c,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SP_1)
                    .child(paper_title(item))
                    .child(div().text_size(FS_SM).text_color(c.text_2).child(label)),
            )
            .child(body.w_full().border_t_1().border_color(c.line).pt(SP_4))
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Heading {
    One,
    Two,
    Three,
}

impl Heading {
    fn size(&self) -> gpui::Pixels {
        match self {
            Self::One => FS_2XL,
            Self::Two => FS_XL,
            Self::Three => FS_LG,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Line<'a> {
    Heading(Heading, &'a str),
    Bullet(&'a str),
    Blank,
    Text(&'a str),
}

fn markdown_line(line: &str) -> Line<'_> {
    // shortcut: Inline Markdown remains literal until the reader needs richer formatting.
    for (prefix, level) in [
        ("# ", Heading::One),
        ("## ", Heading::Two),
        ("### ", Heading::Three),
    ] {
        if let Some(text) = line.strip_prefix(prefix) {
            return Line::Heading(level, text);
        }
    }
    if let Some(text) = line.strip_prefix("- ") {
        Line::Bullet(text)
    } else if line.trim().is_empty() {
        Line::Blank
    } else {
        Line::Text(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_supported_markdown_without_reinterpreting_plain_text() {
        for (input, expected) in [
            ("# 제목", Line::Heading(Heading::One, "제목")),
            ("## 요약", Line::Heading(Heading::Two, "요약")),
            ("### 근거", Line::Heading(Heading::Three, "근거")),
            ("- 목록", Line::Bullet("목록")),
            ("  ", Line::Blank),
            ("#### 그대로", Line::Text("#### 그대로")),
            ("논문 **본문**", Line::Text("논문 **본문**")),
        ] {
            assert_eq!(markdown_line(input), expected);
        }
    }
}
