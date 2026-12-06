use std::cmp::Reverse;

use gpui::{
    Context, Div, Entity, FontWeight, IntoElement, Render, Role, Subscription, Window, div,
    prelude::*,
};
use papercast_service::cli::{Item, Stage, Target};

use crate::{
    state::AppState,
    theme::{Colors, FONT_SERIF, FS_2XL, FS_LG, FS_MD, FS_SM, SP_1, SP_2, SP_3, SP_4, SP_5, Theme},
    widgets::{ButtonKind, StageStatus, button, status_chip, step_dots},
};

mod review;
use review::{Document, Reader};

const STAGES: [(&str, &str); 4] = [
    ("fetch", "PDF"),
    ("review", "리뷰"),
    ("script", "대본"),
    ("audio", "오디오"),
];

pub struct Library {
    state: Entity<AppState>,
    selected: Option<String>,
    show_all: bool,
    reader: Option<Reader>,
    changing: bool,
    _state_observer: Subscription,
}

impl Library {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let observer = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            state,
            selected: None,
            show_all: false,
            reader: None,
            changing: false,
            _state_observer: observer,
        }
    }

    fn list(&self, items: &[Item], c: &Colors, cx: &Context<Self>) -> Div {
        let items = visible_items(items, self.show_all);
        let tabs = div().flex().gap(SP_2).children(
            [
                ("library-completed", "끝난 것", false),
                ("library-all", "전부", true),
            ]
            .map(|(id, label, all)| {
                let active = self.show_all == all;
                button(id, label, ButtonKind::Secondary, false, c)
                    .aria_selected(active)
                    .when(active, |tab| tab.bg(c.selection))
                    .hover(|style| style.border_color(c.accent))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.show_all = all;
                        cx.notify();
                    }))
            }),
        );

        div()
            .flex()
            .flex_col()
            .gap(SP_4)
            .child(
                div()
                    .text_size(FS_2XL)
                    .font_weight(FontWeight::BOLD)
                    .child("라이브러리"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(SP_3)
                    .child(tabs)
                    .child(
                        div()
                            .text_size(FS_SM)
                            .text_color(c.text_2)
                            .child("검색은 다음에"),
                    ),
            )
            .when(items.is_empty(), |list| {
                list.child(
                    div()
                        .py(SP_5)
                        .text_color(c.text_2)
                        .child("아직 끝난 논문이 없어요. 큐에서 진행 상태를 볼 수 있어요"),
                )
            })
            .child(div().children(items.into_iter().map(|item| {
                let id = item.id.clone();
                let title = item_title(item);
                let status = stage_status(&item.status);
                let date = item
                    .updated_at
                    .as_deref()
                    .unwrap_or("")
                    .chars()
                    .take(10)
                    .collect::<String>();
                div()
                    .id(gpui::SharedString::from(format!("library-item-{id}")))
                    .role(Role::Button)
                    .aria_label(format!("{title}, {}", status.label()))
                    .tab_index(0)
                    .cursor_pointer()
                    .border_t_1()
                    .border_color(c.line)
                    .hover(|style| style.bg(c.selection))
                    .focus_visible(|style| style.border_1().border_color(c.accent))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.selected = Some(id.clone());
                        cx.notify();
                    }))
                    .flex()
                    .flex_col()
                    .gap(SP_2)
                    .p(SP_3)
                    .child(
                        div()
                            .font_family(FONT_SERIF)
                            .text_size(FS_LG)
                            .child(title.to_owned()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(SP_3)
                            .text_color(c.text_2)
                            .text_size(FS_SM)
                            .child(step_dots(&stage_dots(item), c))
                            .child(target_label(item.target))
                            .child(date)
                            .child(status_chip(status.label(), status, c)),
                    )
            })))
    }

    fn detail(&self, item: &Item, c: &Colors, cx: &Context<Self>) -> Div {
        let mut results = div().flex().flex_wrap().items_center().gap(SP_2);
        for kind in [Document::Review, Document::Script] {
            if let Some(path) = item.files.get(kind.key()).and_then(Option::as_ref) {
                let path = self
                    .state
                    .read(cx)
                    .status
                    .as_ref()
                    .map_or_else(|| path.clone(), |status| status.home.join(path));
                results = results.child(
                    button(kind.key(), kind.action(), ButtonKind::Primary, false, c).on_click(
                        cx.listener(move |view, _, _, cx| {
                            view.open_document(kind, path.clone(), cx);
                        }),
                    ),
                );
            }
        }
        let audio = item
            .files
            .get("audio")
            .and_then(Option::as_ref)
            .map(|path| {
                self.state
                    .read(cx)
                    .status
                    .as_ref()
                    .map_or_else(|| path.clone(), |status| status.home.join(path))
            });
        let audio_title = item_title(item).to_owned();
        if let Some(path) = audio {
            results = results.child(
                button("listen", "들어보기", ButtonKind::Primary, false, c).on_click(cx.listener(
                    move |_, _, _, cx| {
                        let (path, title) = (path.clone(), audio_title.clone());
                        let player = cx.global::<crate::areas::mini_player::Handle>().0.clone();
                        player.update(cx, |player, cx| player.play(path, title, cx));
                    },
                )),
            );
        }
        let retry_id = item.id.clone();
        let remove_id = item.id.clone();

        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(SP_4)
            .child(
                button(
                    "library-back",
                    "라이브러리로",
                    ButtonKind::Secondary,
                    false,
                    c,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    view.selected = None;
                    cx.notify();
                })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SP_1)
                    .child(paper_title(item))
                    .child(div().text_color(c.text_2).child(format!(
                        "출처 · {} · {}",
                        item.source.kind, item.source.reference
                    )))
                    .child(
                        div()
                            .text_color(c.text_2)
                            .child(format!("목표 · {}", target_label(item.target))),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .child(section_heading("단계 타임라인"))
                    .children(
                        STAGES
                            .into_iter()
                            .map(|(key, label)| timeline_step(key, label, item, c)),
                    ),
            )
            .child(
                div()
                    .child(section_heading("메모"))
                    .child(item.note.as_deref().unwrap_or("메모가 없어요").to_owned()),
            )
            .child(
                div().child(section_heading("결과")).child(
                    results
                        .child(button(
                            "episode",
                            "에피소드 듣기",
                            ButtonKind::Secondary,
                            true,
                            c,
                        ))
                        .child(
                            div()
                                .text_size(FS_SM)
                                .text_color(c.text_2)
                                .child("곧 지원(pc-xmi.13)"),
                        ),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(SP_2)
                    .when(
                        matches!(item.status.as_str(), "failed" | "blocked"),
                        |actions| {
                            actions.child(
                                button(
                                    "retry-item",
                                    "다시 시도",
                                    ButtonKind::Secondary,
                                    self.changing,
                                    c,
                                )
                                .on_click(cx.listener(
                                    move |view, _, _, cx| {
                                        view.change_item(retry_id.clone(), false, cx)
                                    },
                                )),
                            )
                        },
                    )
                    .child(
                        button("remove-item", "빼기", ButtonKind::Danger, self.changing, c)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.change_item(remove_id.clone(), true, cx)
                            })),
                    ),
            )
    }

    fn change_item(&mut self, id: String, remove: bool, cx: &mut Context<Self>) {
        if self.changing {
            return;
        }
        self.changing = true;
        cx.notify();
        let library = cx.weak_entity();
        let job_id = id.clone();
        self.state.update(cx, |state, cx| {
            state.with_cli(
                cx,
                move |cli| {
                    if remove {
                        cli.remove(&job_id, false).map(|_| ())
                    } else {
                        cli.retry(&job_id, None).map(|_| ())
                    }
                },
                move |state, result, cx| {
                    let removed = remove && result.is_ok();
                    match result {
                        Ok(()) => state.refresh(cx),
                        Err(error) => {
                            state.error = Some(error.to_string());
                            cx.notify();
                        }
                    }
                    library
                        .update(cx, |view, cx| {
                            view.changing = false;
                            if removed && view.selected.as_deref() == Some(&id) {
                                view.selected = None;
                                view.reader = None;
                            }
                            cx.notify();
                        })
                        .ok();
                },
            );
        });
    }
}

impl Render for Library {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.global::<Theme>().colors();
        let state = self.state.read(cx);
        let selected = self
            .selected
            .as_ref()
            .and_then(|id| state.items.iter().find(|item| &item.id == id));
        let (page, content) = match (selected, &self.reader) {
            (Some(item), Some(reader)) => ("library-reader", self.document(item, reader, c, cx)),
            (Some(item), None) => ("library-detail", self.detail(item, c, cx)),
            (None, _) => {
                self.selected = None;
                self.reader = None;
                ("library-list", self.list(&state.items, c, cx))
            }
        };

        div()
            .id(page)
            .size_full()
            .overflow_y_scroll()
            .text_size(FS_MD)
            .text_color(c.text)
            .child(
                div()
                    .p(SP_5)
                    .flex()
                    .flex_col()
                    .gap(SP_3)
                    .children(self.state.read(cx).error.as_ref().map(|error| {
                        div()
                            .text_size(FS_SM)
                            .text_color(c.fail_text)
                            .child(error.clone())
                    }))
                    .child(content),
            )
    }
}

fn timeline_step(key: &str, label: &'static str, item: &Item, c: &Colors) -> Div {
    let stage = item.stages.get(key);
    let status = item_stage_status(key, stage, item.target);
    let mut metadata = vec![format!(
        "시도 {}회",
        stage.map_or(0, |stage| stage.attempts)
    )];
    if let Some(stage) = stage {
        metadata.extend(stage.engine.iter().chain(stage.model.iter()).cloned());
        metadata.extend(stage.started_at.iter().map(|date| format!("시작 {date}")));
    }
    div()
        .flex()
        .flex_col()
        .gap(SP_1)
        .border_t_1()
        .border_color(c.line)
        .py(SP_2)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(SP_2)
                .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
                .child(status_chip(status.label(), status, c)),
        )
        .child(
            div()
                .text_size(FS_SM)
                .text_color(c.text_2)
                .child(metadata.join(" · ")),
        )
        .children(stage.and_then(|stage| stage.error.as_deref()).map(|error| {
            div()
                .min_w_0()
                .text_size(FS_SM)
                .text_color(c.fail_text)
                .text_ellipsis()
                .child(error.lines().next().unwrap_or("").to_owned())
        }))
}

fn section_heading(text: &'static str) -> Div {
    div()
        .pb(SP_2)
        .text_size(FS_LG)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

fn paper_title(item: &Item) -> Div {
    div()
        .font_family(FONT_SERIF)
        .text_size(FS_2XL)
        .child(item_title(item).to_owned())
}

fn item_title(item: &Item) -> &str {
    item.title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or(&item.id)
}

fn visible_items(items: &[Item], show_all: bool) -> Vec<&Item> {
    let mut items: Vec<_> = items
        .iter()
        .filter(|item| show_all || matches!(item.status.as_str(), "ready" | "done"))
        .collect();
    items.sort_by_key(|item| Reverse(item.updated_at.as_deref()));
    items
}

fn target_label(target: Target) -> &'static str {
    match target {
        Target::Review => "리뷰만",
        Target::Script => "대본까지",
        Target::Audio => "팟캐스트",
    }
}

fn stage_status(state: &str) -> StageStatus {
    match state {
        "running" | "in_progress" => StageStatus::Running,
        "done" | "ready" => StageStatus::Done,
        "blocked" | "waiting_quota" | "needs_pdf" => StageStatus::Blocked,
        "failed" => StageStatus::Failed,
        "skip" | "skipped" => StageStatus::Skip,
        _ => StageStatus::Todo,
    }
}

fn item_stage_status(key: &str, stage: Option<&Stage>, target: Target) -> StageStatus {
    let status = stage_status(stage.map_or("", |stage| &stage.state));
    match (key, status) {
        ("script", StageStatus::Todo) if target < Target::Script => StageStatus::Skip,
        ("audio", StageStatus::Todo) if target < Target::Audio => StageStatus::Skip,
        _ => status,
    }
}

fn stage_dots(item: &Item) -> [(&'static str, StageStatus); 4] {
    STAGES.map(|(key, label)| {
        (
            label,
            item_stage_status(key, item.stages.get(key), item.target),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_completed_items_first_by_recency_and_can_include_unfinished_items() {
        let mut items = crate::sample::sample_cli().items;
        items[2].status = "done".into();
        items[2].updated_at = Some("2026-12-07T00:00:00Z".into());
        items[0].updated_at = Some("2026-12-08T00:00:00Z".into());
        items[5].updated_at = None;
        assert_eq!(visible_items(&items, false), vec![&items[2], &items[1]]);
        let all = visible_items(&items, true);
        assert_eq!(all.len(), items.len());
        assert_eq!(&all[..2], &[&items[0], &items[2]]);
        assert_eq!(all.last(), Some(&&items[5]));
        assert_eq!(item_title(&items[5]), items[5].id);
    }

    #[test]
    fn maps_worker_stages_and_preserves_recorded_stage_results_beyond_target() {
        use StageStatus::*;
        for (state, expected) in [
            ("pending", Todo),
            ("running", Running),
            ("done", Done),
            ("waiting_quota", Blocked),
            ("needs_pdf", Blocked),
            ("failed", Failed),
            ("skipped", Skip),
            ("ready", Done),
            ("in_progress", Running),
        ] {
            assert_eq!(stage_status(state), expected);
        }
        let stage = Stage {
            state: "done".into(),
            ..Stage::default()
        };
        assert_eq!(
            item_stage_status("script", Some(&stage), Target::Review),
            Done
        );
        assert_eq!(item_stage_status("script", None, Target::Review), Skip);
        assert_eq!(item_stage_status("audio", None, Target::Script), Skip);
        assert_eq!(item_stage_status("fetch", None, Target::Review), Todo);
    }
}
