use std::{cell::Cell, rc::Rc};

use gpui::{Bounds, Context, Div, MouseButton, Pixels, Role, canvas, div, prelude::*, px};
use papercast_service::{
    cli::{Item, Stage, StageModel},
    time::local_label,
};

use super::{
    Document, Library, STAGES, item_title, listening_label, recorded_model, recorded_text,
    section_heading, sync_label,
};
use crate::{
    areas::mini_player::{Snapshot, format_time},
    theme::{Colors, FS_SM, R_MD, SP_1, SP_2, SP_3, SP_4},
    widgets::{ButtonKind, StageStatus, button},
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

fn tab_visible(item: &Item, tab: DetailTab) -> bool {
    tab != DetailTab::Script
        || tab_available(item, tab)
        || !item.stages.get("audio").is_some_and(|stage| stage.imported)
}

pub(super) fn made_info(item: &Item) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for (key, label) in STAGES.iter().skip(1) {
        let Some(stage) = item.stages.get(*key) else {
            continue;
        };
        if let Some(status) = StageStatus::from_import(stage) {
            rows.push(((*label).into(), status.label().into()));
            continue;
        }

        if stage.models.is_empty() {
            let mut value = [recorded_text(&stage.engine), recorded_model(stage)]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
            if value.is_empty() {
                value = "엔진 기록 없음".into();
            }
            append_stage_timing(&mut value, stage);
            if stage.fallback_used {
                value.push_str(" · 폴백");
            }
            rows.push(((*label).into(), value));
            continue;
        }

        let mut parts: Vec<_> = stage.models.iter().collect();
        parts.sort_by_key(|(key, _)| match key.as_str() {
            "review" | "script_writer" => 0,
            "script_expander" => 1,
            "script_editor" => 2,
            _ => 3,
        });
        for (index, (key, part)) in parts.into_iter().enumerate() {
            let part_label = match key.as_str() {
                "review" => (*label).into(),
                "script_writer" => format!("{label} · 쓰기"),
                "script_expander" => format!("{label} · 늘리기"),
                "script_editor" => format!("{label} · 다듬기"),
                _ => format!("{label} · {key}"),
            };
            let mut value = part_model_label(part);
            if index == 0 {
                append_stage_timing(&mut value, stage);
            }
            if part.fallback_used {
                value.push_str(" · 폴백");
            }
            rows.push((part_label, value));
        }
    }
    rows
}

fn part_model_label(part: &StageModel) -> String {
    let engine = recorded_text(&part.engine).unwrap_or("엔진 기록 없음");
    let model = match (recorded_text(&part.model_used), recorded_text(&part.model)) {
        (Some(actual), _) => actual.to_owned(),
        (None, Some(requested)) => format!("{requested} (요청)"),
        (None, None) => "모델 모름(CLI 기본)".into(),
    };
    format!("{engine} · {model}")
}

fn append_stage_timing(value: &mut String, stage: &Stage) {
    // `attempts` counts failures only (worker queue.py), so 1 already means a retry.
    if stage.attempts >= 1 {
        value.push_str(&format!(" · 실패 {}회 뒤 성공", stage.attempts));
    }
    if let Some(started_at) = &stage.started_at {
        value.push_str(&format!(" · {}", local_label(started_at)));
    }
}

impl Library {
    pub(super) fn episode_player(&self, item: &Item, c: &Colors, cx: &Context<Self>) -> Div {
        let section = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(SP_2)
            .p(SP_4)
            .border_1()
            .border_color(c.line)
            .rounded(R_MD)
            .child(section_heading("듣기"));
        let Some(path) = self.item_file(item, "audio", cx) else {
            return section.child(div().text_color(c.text_2).child("오디오가 아직 없어요"));
        };
        let player = self.player.read(cx);
        let controls = if player.current() == Some(item.id.as_str()) {
            self.playback_controls(&player.snapshot(), c, cx)
        } else {
            let resume = player.resume_point(item, cx);
            let has_script = tab_available(item, DetailTab::Script);
            let mut starts = vec![("episode-play", "재생".to_owned(), ButtonKind::Primary, None)];
            if let Some(position) = resume {
                starts[0] = (
                    "episode-resume",
                    format!("이어서 듣기 {}", format_time(position)),
                    ButtonKind::Primary,
                    Some(position),
                );
                starts.push((
                    "episode-restart",
                    "처음부터".to_owned(),
                    ButtonKind::Secondary,
                    None,
                ));
            }
            div()
                .flex()
                .flex_wrap()
                .gap(SP_2)
                .children(starts.into_iter().map(|(key, label, kind, start)| {
                    let id = item.id.clone();
                    let path = path.clone();
                    let title = item_title(item).to_owned();
                    button(key, &label, kind, false, c).on_click(cx.listener(
                        move |view, _, _, cx| {
                            view.player.update(cx, |player, cx| {
                                player.play(
                                    id.clone(),
                                    path.clone(),
                                    title.clone(),
                                    start,
                                    has_script,
                                    cx,
                                );
                            });
                        },
                    ))
                }))
        };
        section
            .children(
                listening_label(item)
                    .map(|label| div().text_size(FS_SM).text_color(c.text_2).child(label)),
            )
            .children(
                sync_label(item)
                    .map(|label| div().text_size(FS_SM).text_color(c.text_2).child(label)),
            )
            .child(controls)
            .children(player.error_for(&item.id).map(|error| {
                div()
                    .text_size(FS_SM)
                    .text_color(c.fail_text)
                    .child(error.to_owned())
            }))
    }

    fn playback_controls(&self, snapshot: &Snapshot, c: &Colors, cx: &Context<Self>) -> Div {
        let time = format!(
            "{} / {}",
            format_time(snapshot.position),
            snapshot
                .duration
                .map_or_else(|| "--:--".to_owned(), format_time),
        );
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let layout_bounds = bounds.clone();
        let progress = div()
            .id("episode-progress")
            .role(Role::Slider)
            .aria_label("재생 위치")
            .aria_value(time.clone())
            .relative()
            .w_full()
            .h(SP_4)
            .flex()
            .items_center()
            .child(
                canvas(
                    move |bounds, _, _| layout_bounds.set(bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                div().w_full().h(px(8.0)).rounded(R_MD).bg(c.line).child(
                    div()
                        .h_full()
                        .rounded(R_MD)
                        .bg(c.accent)
                        .w(gpui::relative(snapshot.fraction())),
                ),
            )
            .when(snapshot.duration.is_some(), |bar| {
                bar.tab_index(0)
                    .cursor_pointer()
                    .focus_visible(|style| style.border_b_1().border_color(c.accent))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, event, _, cx| {
                            view.player
                                .update(cx, |player, cx| player.click_bar(event, bounds.get(), cx));
                        }),
                    )
                    .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, _, cx| {
                        let forward = match event.keystroke.key.as_str() {
                            "left" => false,
                            "right" => true,
                            _ => return,
                        };
                        view.player
                            .update(cx, |player, cx| player.skip(forward, cx));
                        cx.stop_propagation();
                    }))
            });
        let toggle = if snapshot.playing {
            "일시정지"
        } else {
            "재생"
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(SP_3)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(SP_2)
                    .child(
                        button("episode-toggle", toggle, ButtonKind::Primary, false, c).on_click(
                            cx.listener(|view, _, _, cx| {
                                view.player.update(cx, |player, cx| player.toggle(cx));
                            }),
                        ),
                    )
                    .children(
                        [
                            ("episode-back", "15초 뒤로", false),
                            ("episode-forward", "15초 앞으로", true),
                        ]
                        .map(|(id, label, forward)| {
                            button(id, label, ButtonKind::Secondary, false, c).on_click(
                                cx.listener(move |view, _, _, cx| {
                                    view.player
                                        .update(cx, |player, cx| player.skip(forward, cx));
                                }),
                            )
                        }),
                    )
                    .child(
                        button(
                            "episode-speed",
                            &format!("{}×", snapshot.speed),
                            ButtonKind::Secondary,
                            false,
                            c,
                        )
                        .aria_label(format!("배속 바꾸기, 현재 {}배", snapshot.speed))
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.player.update(cx, |player, cx| player.cycle_speed(cx));
                        })),
                    ),
            )
            .child(progress)
            .child(div().text_size(FS_SM).text_color(c.text_2).child(time))
    }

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
            .filter(|(_, _, tab, _)| tab_visible(item, *tab))
            .map(|(id, label, tab, document)| {
                let path = document.and_then(|document| self.item_file(item, document.key(), cx));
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
    use papercast_service::cli::{Cli, FakeCli, ImportFields};

    #[test]
    fn imported_audio_without_script_has_no_script_tab_or_subtitle_control() {
        let item = FakeCli::default()
            .import_item(&ImportFields {
                title: "Audio only".into(),
                audio: Some("episode.m4a".into()),
                ..ImportFields::default()
            })
            .unwrap()
            .item;
        assert!(!tab_visible(&item, DetailTab::Script));
        // The same availability check is passed to the mini player for its subtitle button.
        assert!(!tab_available(&item, DetailTab::Script));
        assert!(tab_visible(&item, DetailTab::Info));
        assert!(item.files["audio"].is_some());
    }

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
                    format!(
                        "{key}-engine · {key}-model · 실패 3회 뒤 성공 · 2026-12-06T09:12:34+09:00"
                    ),
                ))
                .to_vec()
        );
    }

    #[test]
    fn shows_each_part_in_execution_order_with_its_own_model_and_fallback() {
        let mut item = crate::sample::sample_cli().items.remove(0);
        item.stages = serde_json::from_value(serde_json::json!({
            "review": {
                "state": "done",
                "models": {"review": {"engine": "claude", "model_used": "claude-opus-5-5"}}
            },
            "script": {
                "state": "done", "attempts": 2, "started_at": "2026-12-07",
                "models": {
                    "script_writer": {
                        "engine": "codex", "model": "requested", "model_used": "gpt-6.2-sol",
                        "fallback_used": true
                    },
                    "script_expander": {"engine": "claude", "model": "sonnet"},
                    "script_editor": {"engine": "codex"}
                }
            },
            "audio": {
                "state": "done", "engine": "legacy", "model": "requested", "model_used": "actual"
            }
        }))
        .unwrap();
        assert_eq!(
            made_info(&item),
            [
                ("리뷰", "claude · claude-opus-5-5"),
                (
                    "대본 · 쓰기",
                    "codex · gpt-6.2-sol · 실패 2회 뒤 성공 · 2026-12-07 · 폴백"
                ),
                ("대본 · 늘리기", "claude · sonnet (요청)"),
                ("대본 · 다듬기", "codex · 모델 모름(CLI 기본)"),
                ("오디오", "legacy · actual"),
            ]
            .map(|(label, value)| (label.into(), value.into()))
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
        for (engine, model, expected) in [
            (None, None, "엔진 기록 없음"),
            (Some("codex"), None, "codex"),
            (Some("claude"), Some(""), "claude"),
            (None, Some("model"), "model"),
        ] {
            item.stages.insert(
                "review".into(),
                Stage {
                    engine: engine.map(str::to_owned),
                    model: model.map(str::to_owned),
                    ..Stage::default()
                },
            );
            assert_eq!(made_info(&item), vec![("리뷰".into(), expected.into())]);
        }
    }

    #[test]
    fn shows_failure_count_only_when_there_was_a_failure() {
        let mut item = crate::sample::sample_cli().items.remove(0);
        item.stages.clear();
        for (attempts, expected) in [
            (0, "엔진 기록 없음"),
            (1, "엔진 기록 없음 · 실패 1회 뒤 성공"),
            (2, "엔진 기록 없음 · 실패 2회 뒤 성공"),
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
