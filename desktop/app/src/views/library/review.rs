use std::{
    io,
    path::{Path, PathBuf},
};

use gpui::{Context, Div, Task, Toggled, div, prelude::*, px};
use papercast_service::cli::Item;

use super::{DetailTab, Library, markdown, paper_title, subtitles::SubtitleScript};
use crate::{
    files,
    settings::SubtitleStyle,
    theme::{Colors, FS_SM, SP_1, SP_2, SP_4},
    widgets::{ButtonKind, button},
};

/// A document of the library reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Document {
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
    subtitles: Option<SubtitleScript>,
    _task: Task<()>,
}

impl Reader {
    pub(super) fn is_script(&self) -> bool {
        matches!(self.document, Document::Script)
    }

    pub(super) fn has_timings(&self) -> bool {
        self.subtitles
            .as_ref()
            .is_some_and(SubtitleScript::has_timings)
    }
}

impl Library {
    pub(super) fn open_document(
        &mut self,
        document: Document,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let timings = if matches!(document, Document::Script) {
            self.state
                .read(cx)
                .items
                .iter()
                .find(|item| self.selected.as_deref() == Some(item.id.as_str()))
                .and_then(|item| self.item_file(item, "timings", cx))
        } else {
            None
        };
        let file = path.clone();
        let read = files::reader(cx);
        let task = cx.spawn(async move |view, cx| {
            let (contents, subtitles) = cx
                .background_executor()
                .spawn(async move {
                    let subtitles = matches!(document, Document::Script)
                        .then(|| SubtitleScript::load(&*read, &file, timings.as_deref()))
                        .flatten();
                    (read_document(&*read, document, &file), subtitles)
                })
                .await;
            view.update(cx, |view, cx| {
                if let Some(reader) = &mut view.reader {
                    reader.contents = Some(contents);
                    reader.subtitles = subtitles;
                    cx.notify();
                }
            })
            .ok();
        });
        self.reader = Some(Reader {
            document,
            path,
            contents: None,
            subtitles: None,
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
        let player = self.player.read(cx);
        let enabled = player.subtitles();
        let subtitle_button = reader.is_script().then(|| {
            button("script-subtitles", "자막", ButtonKind::Secondary, false, c)
                .aria_toggled(if enabled {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .when(enabled, |button| {
                    button.bg(c.selection).border_color(c.accent)
                })
                .on_click(cx.listener(|view, _, _, cx| {
                    view.player
                        .update(cx, |player, cx| player.toggle_subtitles(cx));
                }))
        });
        let style = self.state.read(cx).settings.subtitle_style;
        let position = (enabled && player.current() == Some(item.id.as_str()))
            .then(|| player.snapshot().position);
        let subtitles = reader.subtitles.as_ref().filter(|script| {
            style == SubtitleStyle::Chat || (position.is_some() && script.has_timings())
        });
        let body = match (&reader.contents, subtitles) {
            (_, Some(script)) => script.render(position, style, c),
            (None, _) => div().text_color(c.text_2).child("불러오는 중"),
            (Some(Err(error)), _) => {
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
            (Some(Ok(text)), _) if text.trim().is_empty() => {
                div().text_color(c.text_2).child("본문이 비어 있어요")
            }
            (Some(Ok(text)), _) => markdown::render(text, c),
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
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(SP_2)
                            .child(div().text_size(FS_SM).text_color(c.text_2).child(label))
                            .children(subtitle_button),
                    ),
            )
            .child(body.w_full().border_t_1().border_color(c.line).pt(SP_4))
    }
}

fn read_document(
    read: &dyn Fn(&Path) -> io::Result<String>,
    document: Document,
    file: &Path,
) -> io::Result<String> {
    if matches!(document, Document::Script)
        && file.file_name().is_some_and(|name| name == "script.json")
    {
        // The worker publishes Markdown alongside the canonical JSON script.
        match read(&file.with_extension("md")) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            result => return result,
        }
    }
    read(file)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn reads_only_through_the_given_reader() {
        let asked = RefCell::new(Vec::new());
        let read = |path: &Path| {
            asked.borrow_mut().push(path.to_owned());
            match path.extension().and_then(|ext| ext.to_str()) {
                Some("md") => Err(io::ErrorKind::NotFound.into()),
                _ => Ok(format!("text of {}", path.display())),
            }
        };
        // Real files on this machine: the reader, not the disk, answers.
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let script = manifest.join("script.json");
        assert_eq!(
            read_document(&read, Document::Script, &script).unwrap(),
            format!("text of {}", script.display())
        );
        let review = manifest.join("Cargo.toml");
        assert!(read_document(&read, Document::Review, &review).is_ok());
        assert_eq!(
            *asked.borrow(),
            [script.with_extension("md"), script, review]
        );
    }
}
