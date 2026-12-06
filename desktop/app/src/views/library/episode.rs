use gpui::{Context, Div, div, prelude::*};
use papercast_service::cli::Item;

use super::{Document, Library, STAGES, section_heading};
use crate::{
    theme::{Colors, FS_SM, SP_1, SP_2},
    widgets::{ButtonKind, button},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DetailTab {
    Info,
    Script,
    Review,
}

pub(super) fn tab_available(item: &Item, tab: DetailTab) -> bool {
    match tab {
        DetailTab::Info => true,
        DetailTab::Script => matches!(item.files.get("script"), Some(Some(_))),
        DetailTab::Review => matches!(item.files.get("review"), Some(Some(_))),
    }
}

pub(super) fn made_info(item: &Item) -> Vec<(String, String)> {
    STAGES
        .iter()
        .skip(1)
        .filter_map(|(key, label)| {
            let stage = item.stages.get(*key)?;
            let mut value = match (&stage.engine, &stage.model) {
                (Some(engine), Some(model)) => format!("{engine} · {model}"),
                _ => "엔진 기록 없음".to_owned(),
            };
            if stage.attempts >= 2 {
                value.push_str(&format!(" · {}번 시도", stage.attempts));
            }
            if let Some(started_at) = &stage.started_at {
                value.push_str(&format!(" · {started_at}"));
            }
            Some(((*label).to_owned(), value))
        })
        .collect()
}

impl Library {
    pub(super) fn tab_strip(
        &self,
        item: &Item,
        active: DetailTab,
        c: &Colors,
        cx: &Context<Self>,
    ) -> Div {
        div().flex().gap(SP_2).children(
            [
                ("tab-info", "정보", DetailTab::Info, None),
                (
                    "tab-script",
                    "대본",
                    DetailTab::Script,
                    Some(Document::Script),
                ),
                (
                    "tab-review",
                    "리뷰",
                    DetailTab::Review,
                    Some(Document::Review),
                ),
            ]
            .into_iter()
            .map(|(id, label, tab, document)| {
                let path = document.and_then(|document| {
                    item.files
                        .get(document.key())
                        .and_then(Option::as_ref)
                        .map(|path| {
                            self.state
                                .read(cx)
                                .status
                                .as_ref()
                                .map_or_else(|| path.clone(), |status| status.home.join(path))
                        })
                });
                button(
                    id,
                    label,
                    if active == tab {
                        ButtonKind::Primary
                    } else {
                        ButtonKind::Secondary
                    },
                    !tab_available(item, tab),
                    c,
                )
                .on_click(cx.listener(move |view, _, _, cx| {
                    if active == tab {
                        return;
                    }
                    match (document, &path) {
                        (Some(document), Some(path)) => {
                            view.open_document(document, path.clone(), cx)
                        }
                        (None, _) => {
                            view.reader = None;
                            cx.notify();
                        }
                        _ => {}
                    }
                }))
            }),
        )
    }

    pub(super) fn made_info_block(&self, item: &Item, c: &Colors) -> Div {
        let rows = made_info(item);
        div().w_full().child(section_heading("만든 정보")).child(
            div()
                .flex()
                .flex_col()
                .gap(SP_1)
                .text_size(FS_SM)
                .text_color(c.text_2)
                .when(rows.is_empty(), |block| {
                    block.child("아직 만든 기록이 없어요")
                })
                .children(rows.into_iter().map(|(label, value)| {
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(SP_2)
                        .child(label)
                        .child(div().min_w_0().child(value))
                })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papercast_service::cli::Stage;

    #[test]
    fn enables_tabs_only_for_available_files() {
        let mut item = crate::sample::sample_cli().items.remove(0);
        for (script, review) in [(true, true), (true, false), (false, false)] {
            item.files = [
                ("script".into(), script.then(|| "script.json".into())),
                ("review".into(), review.then(|| "review.md".into())),
            ]
            .into();
            assert!(tab_available(&item, DetailTab::Info));
            assert_eq!(tab_available(&item, DetailTab::Script), script);
            assert_eq!(tab_available(&item, DetailTab::Review), review);
        }
        item.files.clear();
        assert!(tab_available(&item, DetailTab::Info));
        assert!(!tab_available(&item, DetailTab::Script));
        assert!(!tab_available(&item, DetailTab::Review));
    }

    #[test]
    fn orders_stages_and_preserves_recorded_metadata() {
        let mut item = crate::sample::sample_cli().items.remove(0);
        item.stages = ["audio", "fetch", "script", "review"]
            .map(|key| {
                (
                    key.to_owned(),
                    Stage {
                        engine: Some(format!("{key}-engine")),
                        model: Some(format!("{key}-model")),
                        attempts: 3,
                        started_at: Some("2026-12-06T09:12:34+09:00".into()),
                        ..Stage::default()
                    },
                )
            })
            .into();
        assert_eq!(
            made_info(&item),
            [("review", "리뷰"), ("script", "대본"), ("audio", "오디오")]
                .map(|(key, label)| (
                    label.to_owned(),
                    format!("{key}-engine · {key}-model · 3번 시도 · 2026-12-06T09:12:34+09:00"),
                ))
                .to_vec()
        );
    }

    #[test]
    fn omits_absent_stages() {
        let mut item = crate::sample::sample_cli().items.remove(0);
        item.stages.clear();
        assert!(made_info(&item).is_empty());
    }

    #[test]
    fn describes_missing_engine_or_model() {
        let mut item = crate::sample::sample_cli().items.remove(0);
        item.stages.clear();
        for (engine, model) in [(None, None), (Some("codex"), None), (None, Some("model"))] {
            item.stages.insert(
                "review".into(),
                Stage {
                    engine: engine.map(str::to_owned),
                    model: model.map(str::to_owned),
                    ..Stage::default()
                },
            );
            assert_eq!(
                made_info(&item),
                vec![("리뷰".into(), "엔진 기록 없음".into())]
            );
        }
    }

    #[test]
    fn shows_attempt_count_only_for_repeated_attempts() {
        let mut item = crate::sample::sample_cli().items.remove(0);
        item.stages.clear();
        for (attempts, expected) in [
            (0, "엔진 기록 없음"),
            (1, "엔진 기록 없음"),
            (2, "엔진 기록 없음 · 2번 시도"),
        ] {
            item.stages.insert(
                "audio".into(),
                Stage {
                    attempts,
                    ..Stage::default()
                },
            );
            assert_eq!(made_info(&item), vec![("오디오".into(), expected.into())]);
        }
    }
}
