//! Inline library form for bringing in files the user already has.

use std::path::PathBuf;

use gpui::{Context, Div, Entity, PathPromptOptions, Subscription, div, prelude::*, px};
use papercast_service::cli::ImportFields;

use super::{
    Library,
    edit::{parse_metadata, text_field},
    section_heading,
};
use crate::{
    files::{self, Picked},
    text_area::TextArea,
    theme::{Colors, FS_SM, SP_1, SP_2, SP_3},
    widgets::{ButtonKind, button},
};

/// One file of the import form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Audio,
    Review,
    Pdf,
}

impl FileKind {
    const ALL: [(Self, &'static str, &'static str); 3] = [
        (Self::Audio, "오디오 파일", ".m4a, .mp3, .wav"),
        (Self::Review, "리뷰 파일", ".md, .txt"),
        (Self::Pdf, "PDF 파일 (선택)", ".pdf"),
    ];

    fn accepts(self, extension: &str) -> bool {
        matches!(
            (self, extension.to_ascii_lowercase().as_str()),
            (Self::Audio, "m4a" | "mp3" | "wav")
                | (Self::Review, "md" | "txt")
                | (Self::Pdf, "pdf")
        )
    }
}

pub(super) struct Importer {
    title: Entity<TextArea>,
    authors: Entity<TextArea>,
    year: Entity<TextArea>,
    venue: Entity<TextArea>,
    paths: [Option<PathBuf>; 3],
    first_file: bool,
    picking: bool,
    error: Option<String>,
    _title_observer: Subscription,
}

impl Importer {
    fn new(cx: &mut Context<Library>) -> Self {
        let title = cx.new(|cx| TextArea::new("", cx));
        let title_observer = cx.observe(&title, |_, _, cx| cx.notify());
        Self {
            title,
            authors: cx.new(|cx| TextArea::new("", cx)),
            year: cx.new(|cx| TextArea::new("", cx)),
            venue: cx.new(|cx| TextArea::new("", cx)),
            paths: [None, None, None],
            first_file: true,
            picking: false,
            error: None,
            _title_observer: title_observer,
        }
    }

    fn fields(&self, cx: &gpui::App) -> Result<ImportFields, String> {
        parse_fields(
            &self.paths,
            self.title.read(cx).text(),
            self.authors.read(cx).text(),
            self.year.read(cx).text(),
            self.venue.read(cx).text(),
        )
    }

    fn set_read_only(&self, read_only: bool, cx: &mut Context<Library>) {
        for input in [&self.title, &self.authors, &self.year, &self.venue] {
            input.update(cx, |input, cx| {
                input.set_read_only(read_only);
                cx.notify();
            });
        }
    }

    pub(super) fn form(&self, changing: bool, c: &Colors, cx: &Context<Library>) -> Div {
        let busy = changing || self.picking;
        let [audio, review, _] = &self.paths;
        let hint = match (audio.is_some(), review.is_some()) {
            (true, false) => Some("듣기 전용이에요(대본·자막은 만들지 않아요)"),
            (false, true) => Some("리뷰만 가져오면 나중에 대본과 오디오를 이어서 만들 수 있어요"),
            (false, false) => Some("오디오나 리뷰 파일을 하나 이상 골라 주세요"),
            (true, true) => None,
        };
        let can_submit =
            (audio.is_some() || review.is_some()) && !self.title.read(cx).text().trim().is_empty();
        div()
            .flex()
            .flex_col()
            .gap(SP_3)
            .w_full()
            .max_w(px(520.0))
            .child(section_heading("가져오기"))
            .child(text_field("import-title", "제목", &self.title, px(44.0), c))
            .children(FileKind::ALL.map(|(kind, label, formats)| {
                let path = self.paths[kind as usize].as_ref();
                let name = path
                    .and_then(|path| path.file_name())
                    .map(|name| name.to_string_lossy().into_owned());
                div()
                    .flex()
                    .flex_col()
                    .gap(SP_1)
                    .child(div().text_size(FS_SM).text_color(c.text_2).child(label))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(SP_2)
                            .child(
                                button(
                                    ("import-pick", kind as usize),
                                    "파일 고르기",
                                    ButtonKind::Secondary,
                                    busy,
                                    c,
                                )
                                .aria_label(format!("{label} 고르기"))
                                .on_click(cx.listener(
                                    move |view, _, _, cx| {
                                        view.pick_import_file(kind, label, formats, cx)
                                    },
                                )),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(FS_SM)
                                    .text_color(c.text_2)
                                    .child(name.unwrap_or_else(|| formats.to_owned())),
                            )
                            .when(path.is_some(), |row| {
                                row.child(
                                    button(
                                        ("import-clear", kind as usize),
                                        "지우기",
                                        ButtonKind::Secondary,
                                        busy,
                                        c,
                                    )
                                    .aria_label(format!("{label} 선택 지우기"))
                                    .on_click(cx.listener(
                                        move |view, _, _, cx| {
                                            if let Some(importer) = view.importing.as_mut() {
                                                importer.paths[kind as usize] = None;
                                                importer.error = None;
                                                cx.notify();
                                            }
                                        },
                                    )),
                                )
                            }),
                    )
            }))
            .child(text_field(
                "import-authors",
                "저자 (선택, 한 줄에 한 명)",
                &self.authors,
                px(96.0),
                c,
            ))
            .child(text_field(
                "import-year",
                "연도 (선택)",
                &self.year,
                px(44.0),
                c,
            ))
            .child(text_field(
                "import-venue",
                "학회·저널 (선택)",
                &self.venue,
                px(44.0),
                c,
            ))
            .children(hint.map(|text| div().text_size(FS_SM).text_color(c.text_2).child(text)))
            .children(self.error.as_ref().map(|error| {
                div()
                    .text_size(FS_SM)
                    .text_color(c.fail_text)
                    .child(error.clone())
            }))
            .child(
                div()
                    .flex()
                    .gap(SP_2)
                    .child(
                        button(
                            "import-submit",
                            if changing {
                                "가져오는 중"
                            } else {
                                "가져오기"
                            },
                            ButtonKind::Primary,
                            busy || !can_submit,
                            c,
                        )
                        .on_click(cx.listener(|view, _, _, cx| view.submit_import(cx))),
                    )
                    .child(
                        button("import-cancel", "취소", ButtonKind::Secondary, busy, c).on_click(
                            cx.listener(|view, _, _, cx| {
                                view.importing = None;
                                cx.notify();
                            }),
                        ),
                    ),
            )
    }
}

impl Library {
    pub(in crate::views) fn start_import(&mut self, cx: &mut Context<Self>) {
        if self.changing || self.importing.is_some() {
            return;
        }
        self.importing = Some(Importer::new(cx));
        cx.notify();
    }

    fn pick_import_file(
        &mut self,
        kind: FileKind,
        label: &'static str,
        formats: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(importer) = self.importing.as_mut() else {
            return;
        };
        let picker = files::picker(cx);
        // An isolated state (the design mockup) without its own picker treats the system file
        // dialog as cancelled.
        if self.changing || importer.picking || (picker.is_none() && self.state.read(cx).isolated())
        {
            return;
        }
        importer.picking = true;
        cx.notify();
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("파일 고르기".into()),
        };
        if let Some(pick) = picker {
            let picked = pick(&options);
            self.finish_pick(kind, label, formats, picked, cx);
            return;
        }
        let picked = cx.prompt_for_paths(options);
        cx.spawn(async move |view, cx| {
            let picked = Picked::from_dialog(picked.await);
            view.update(cx, |view, cx| {
                view.finish_pick(kind, label, formats, picked, cx)
            })
            .ok();
        })
        .detach();
    }

    fn finish_pick(
        &mut self,
        kind: FileKind,
        label: &'static str,
        formats: &'static str,
        picked: Picked,
        cx: &mut Context<Self>,
    ) {
        let Some(importer) = self.importing.as_mut() else {
            return;
        };
        importer.picking = false;
        match picked {
            Picked::Paths(paths) => {
                if let Some(path) = paths.into_iter().next() {
                    let extension = path.extension().and_then(|ext| ext.to_str());
                    if extension.is_some_and(|ext| kind.accepts(ext)) {
                        if importer.first_file
                            && importer.title.read(cx).text().trim().is_empty()
                            && let Some(title) = path.file_stem()
                        {
                            importer.title.update(cx, |input, cx| {
                                input.set_text(&title.to_string_lossy(), cx);
                            });
                        }
                        importer.first_file = false;
                        importer.paths[kind as usize] = Some(path);
                        importer.error = None;
                    } else {
                        importer.error = Some(format!("{label}은 {formats} 형식으로 골라 주세요"));
                    }
                }
            }
            Picked::Cancelled => {}
            Picked::Failed => importer.error = Some("파일 선택 창을 열지 못했어요".into()),
        }
        cx.notify();
    }

    /// What 파일 고르기 of `kind` does.
    pub(in crate::views) fn pick_import(&mut self, kind: FileKind, cx: &mut Context<Self>) {
        let (_, label, formats) = FileKind::ALL[kind as usize];
        self.pick_import_file(kind, label, formats, cx);
    }

    pub(in crate::views) fn submit_import(&mut self, cx: &mut Context<Self>) {
        let Some(importer) = self.importing.as_mut() else {
            return;
        };
        if self.changing || importer.picking {
            return;
        }
        let fields = match importer.fields(cx) {
            Ok(fields) => fields,
            Err(message) => {
                importer.error = Some(message);
                cx.notify();
                return;
            }
        };
        importer.error = None;
        importer.set_read_only(true, cx);
        self.changing = true;
        cx.notify();
        let library = cx.weak_entity();
        self.state.update(cx, |state, cx| {
            state.with_cli(
                cx,
                move |cli| cli.import_item(&fields),
                move |state, result, cx| {
                    if result.is_ok() {
                        state.refresh(cx);
                    }
                    library
                        .update(cx, |view, cx| {
                            view.changing = false;
                            match result {
                                Ok(result) => {
                                    view.importing = None;
                                    view.editing = None;
                                    view.reader = None;
                                    view.selected = Some(result.item.id.clone());
                                    view.imported_item = Some(result.item);
                                    view.import_warnings = result.warnings;
                                }
                                Err(error) => {
                                    if let Some(importer) = view.importing.as_mut() {
                                        importer.error = Some(error.to_string());
                                        importer.set_read_only(false, cx);
                                    }
                                }
                            }
                            cx.notify();
                        })
                        .ok();
                },
            );
        });
    }
}

fn parse_fields(
    paths: &[Option<PathBuf>; 3],
    title: &str,
    authors: &str,
    year: &str,
    venue: &str,
) -> Result<ImportFields, String> {
    let [audio, review, pdf] = paths;
    if audio.is_none() && review.is_none() {
        return Err("오디오나 리뷰 파일을 하나 이상 골라 주세요".into());
    }
    let metadata = parse_metadata(title, authors, year, venue)?;
    Ok(ImportFields {
        title: metadata.title,
        audio: audio.clone(),
        review: review.clone(),
        pdf: pdf.clone(),
        authors: metadata.authors,
        year: metadata.year,
        venue: Some(metadata.venue).filter(|venue| !venue.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_selected_files_and_optional_metadata() {
        let audio = [Some("episode.MP3".into()), None, None];
        let fields = parse_fields(&audio, " My Paper ", "", "", "").unwrap();
        assert_eq!(
            fields,
            ImportFields {
                title: "My Paper".into(),
                audio: audio[0].clone(),
                ..ImportFields::default()
            }
        );
        let review = [None, Some("review.txt".into()), Some("paper.pdf".into())];
        let fields = parse_fields(&review, "T", " Ada  Kim\nBo Lee ", "2024", "  ICML ").unwrap();
        assert_eq!(fields.review, review[1]);
        assert_eq!(fields.pdf, review[2]);
        assert_eq!(fields.authors, ["Ada Kim", "Bo Lee"]);
        assert_eq!(fields.year, Some(2024));
        assert_eq!(fields.venue.as_deref(), Some("ICML"));
    }

    #[test]
    fn requires_content_and_valid_metadata() {
        assert!(parse_fields(&[None, None, Some("paper.pdf".into())], "T", "", "", "").is_err());
        let audio = [Some("episode.wav".into()), None, None];
        for (title, authors, year) in [(" ", "", ""), ("T", "A;B", ""), ("T", "", "3000")] {
            assert!(parse_fields(&audio, title, authors, year, "").is_err());
        }
        assert!(FileKind::Audio.accepts("MP3"));
        assert!(!FileKind::Review.accepts("pdf"));
    }
}
