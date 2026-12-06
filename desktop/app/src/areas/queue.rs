//! D: queue sidebar (docked or opened from the edge tab).
use gpui::{
    Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::*,
};
use papercast_service::cli::{Cli, Item, Move, Result, Target};

use crate::{
    actions::ToggleQueue,
    layout::{QUEUE_EDGE_W, QUEUE_W, QueueMode},
    state::AppState,
    theme::{Colors, FS_SM, FS_XS, R_MD, SP_1, SP_2, SP_3, SP_4, SP_5, Theme},
    widgets::{ButtonKind, StageStatus, button, order_badge, status_chip, step_dots},
};

const SECTION_TITLES: [&str; 4] = ["지금 하는 중", "다음", "막힘·실패", "방금 끝남"];
const STAGES: [(&str, &str); 4] = [
    ("fetch", "PDF"),
    ("review", "리뷰"),
    ("script", "대본"),
    ("audio", "오디오"),
];

fn sections(items: &[Item]) -> [Vec<&Item>; 4] {
    let mut groups = [vec![], vec![], vec![], vec![]];
    // The CLI returns items in tier and position order.
    for item in items {
        let group = match item.status.as_str() {
            "in_progress" => 0,
            "blocked" | "failed" => 2,
            "ready" | "done" => 3,
            _ => 1,
        };
        groups[group].push(item);
    }
    groups[3].sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    groups[3].truncate(5);
    groups
}

fn stage_status(state: &str) -> StageStatus {
    match state {
        "done" => StageStatus::Done,
        "running" | "in_progress" => StageStatus::Running,
        "blocked" => StageStatus::Blocked,
        "failed" => StageStatus::Failed,
        "skipped" => StageStatus::Skip,
        _ => StageStatus::Todo,
    }
}

fn item_status(item: &Item) -> (&'static str, StageStatus) {
    match item.status.as_str() {
        "in_progress" => ("진행 중", StageStatus::Running),
        "blocked" => ("막힘", StageStatus::Blocked),
        "failed" => ("실패", StageStatus::Failed),
        "ready" | "done" => ("완료", StageStatus::Done),
        _ if item.tier == 0 => ("지금 바로", StageStatus::Todo),
        _ => ("대기", StageStatus::Todo),
    }
}

fn target_label(target: Target) -> &'static str {
    match target {
        Target::Review => "리뷰만",
        Target::Script => "대본까지",
        Target::Audio => "팟캐스트",
    }
}

#[derive(Clone, Copy)]
enum QueueAction {
    MoveTop,
    SetTarget(Target),
    Retry,
    Remove,
}

impl QueueAction {
    fn run(self, cli: &mut dyn Cli, id: &str) -> Result<()> {
        match self {
            Self::MoveTop => cli.move_item(id, Move::Top).map(drop),
            Self::SetTarget(target) => cli.set_target(id, target).map(drop),
            Self::Retry => cli.retry(id, None).map(drop),
            Self::Remove => cli.remove(id, false).map(drop),
        }
    }
}

pub struct QueuePanel {
    state: Entity<AppState>,
    open_menu: Option<String>,
    _state_observer: Subscription,
}

impl QueuePanel {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let state_observer = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            state,
            open_menu: None,
            _state_observer: state_observer,
        }
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        self.open_menu = None;
        cx.notify();
    }

    fn run_action(&mut self, id: String, action: QueueAction, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.state.update(cx, |state, cx| {
            state.with_cli(
                cx,
                move |cli| action.run(cli, &id),
                |state, result, cx| match result {
                    Ok(()) => state.refresh(cx),
                    Err(error) => {
                        state.error = Some(error.to_string());
                        cx.notify();
                    }
                },
            );
        });
    }

    fn row(
        &self,
        item: &Item,
        order: u32,
        c: &'static Colors,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let id = item.id.clone();
        let open = self.open_menu.as_deref() == Some(id.as_str());
        let title = item.title.as_ref().unwrap_or(&item.source.reference);
        let stages = STAGES.map(|(key, label)| {
            let status = item
                .stages
                .get(key)
                .map_or(StageStatus::Todo, |stage| stage_status(&stage.state));
            (label, status)
        });
        let (label, status) = item_status(item);
        let more = button("queue-more", "⋯", ButtonKind::Secondary, false, c)
            .aria_label(format!("{title} 메뉴"))
            .aria_expanded(open)
            .hover(|s| s.bg(c.selection))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_menu = (this.open_menu.as_deref() != Some(&id)).then(|| id.clone());
                cx.notify();
            }));

        div()
            .id(SharedString::from(item.id.clone()))
            .flex()
            .flex_col()
            .flex_none()
            .gap(SP_1)
            .py(SP_2)
            .border_b_1()
            .border_color(c.line)
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(SP_2)
                            .pr(SP_2)
                            .when(open, |el| {
                                el.on_any_mouse_down(
                                    cx.listener(|this, _, _, cx| this.close_menu(cx)),
                                )
                            })
                            .child(order_badge(order, c))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(title.clone()),
                            ),
                    )
                    .child(more),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(SP_2)
                    .pl(SP_5 + SP_2)
                    .text_size(FS_XS)
                    .text_color(c.text_2)
                    .when(open, |el| {
                        el.on_any_mouse_down(cx.listener(|this, _, _, cx| this.close_menu(cx)))
                    })
                    .child(step_dots(&stages, c))
                    .child(target_label(item.target))
                    .child(status_chip(label, status, c)),
            )
            .when(open, |el| {
                el.on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menu(cx)))
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                        if event.keystroke.key == "escape" {
                            this.close_menu(cx);
                            cx.stop_propagation();
                        }
                    }))
                    .child(self.menu(item, c, cx))
            })
    }

    fn menu(&self, item: &Item, c: &'static Colors, cx: &Context<Self>) -> impl IntoElement {
        let action_button = |name, label, action, kind| {
            let id = item.id.clone();
            button(name, label, kind, false, c)
                .justify_start()
                .hover(|s| s.bg(c.selection))
                .on_click(
                    cx.listener(move |this, _, _, cx| this.run_action(id.clone(), action, cx)),
                )
        };
        let secondary = ButtonKind::Secondary;
        div()
            .flex()
            .flex_col()
            .gap(SP_1)
            .p(SP_2)
            .rounded(R_MD)
            .bg(c.bg)
            .child(action_button(
                "top",
                "위로",
                QueueAction::MoveTop,
                secondary,
            ))
            .child(
                div()
                    .pt(SP_1)
                    .px(SP_2)
                    .text_size(FS_XS)
                    .text_color(c.text_2)
                    .child("대상 변경"),
            )
            .children(
                [Target::Review, Target::Script, Target::Audio]
                    .into_iter()
                    .filter(|&target| target != item.target)
                    .map(|target| {
                        action_button(
                            target_label(target),
                            target_label(target),
                            QueueAction::SetTarget(target),
                            secondary,
                        )
                    }),
            )
            .when(matches!(item.status.as_str(), "failed" | "blocked"), |el| {
                el.child(action_button(
                    "retry",
                    "다시 시도",
                    QueueAction::Retry,
                    secondary,
                ))
            })
            .child(action_button(
                "remove",
                "빼기",
                QueueAction::Remove,
                ButtonKind::Danger,
            ))
    }
}

impl Render for QueuePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.global::<Theme>().colors();
        let state = self.state.read(cx);
        let groups = sections(&state.items);
        let mut order = 0;
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(QUEUE_W)
            .h_full()
            .p(SP_4)
            .bg(c.side)
            .border_l_1()
            .border_color(c.line)
            .when_some(state.error.as_ref(), |el, error| {
                el.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(SP_2)
                        .pb(SP_2)
                        .child(
                            div()
                                .id("queue-error")
                                .aria_label(error.clone())
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(c.fail_text)
                                .child(error.clone()),
                        )
                        .child(
                            button(
                                "queue-refresh",
                                "다시 시도",
                                ButtonKind::Secondary,
                                false,
                                c,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |state, cx| state.refresh(cx));
                            })),
                        ),
                )
            })
            .child(
                div()
                    .id("queue-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(state.items.is_empty(), |el| {
                        el.child(div().text_color(c.text_2).child("큐가 비었어요"))
                    })
                    .children(SECTION_TITLES.into_iter().zip(groups).filter_map(
                        |(title, items)| {
                            (!items.is_empty()).then(|| {
                                div()
                                    .pb(SP_3)
                                    .child(
                                        div()
                                            .text_size(FS_SM)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(title),
                                    )
                                    .children(items.into_iter().map(|item| {
                                        order += 1;
                                        self.row(item, order, c, cx)
                                    }))
                            })
                        },
                    )),
            )
            .when_some(
                state
                    .status
                    .as_ref()
                    .and_then(|status| status.next_run_due_at.as_deref()),
                |el, due| {
                    el.child(
                        div()
                            .flex_none()
                            .pt(SP_2)
                            .border_t_1()
                            .border_color(c.line)
                            .text_size(FS_XS)
                            .text_color(c.text_2)
                            .child(format!("다음 실행 {}", due.get(11..16).unwrap_or(due))),
                    )
                },
            )
    }
}

/// The thin tab shown while the queue is not docked; it opens and closes the overlay.
pub fn edge_tab(c: &Colors, mode: QueueMode) -> impl IntoElement {
    use gpui::Action as _;
    let open = mode == QueueMode::Overlay;
    div()
        .id("queue-edge-tab")
        .role(Role::Button)
        .aria_label(if open { "큐 닫기" } else { "큐 열기" })
        .aria_expanded(open)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(QUEUE_EDGE_W)
        .h_full()
        .bg(c.side)
        .border_l_1()
        .border_color(c.line)
        .text_size(FS_XS)
        .text_color(c.text_2)
        .cursor_pointer()
        .tab_index(0)
        .hover(|s| s.bg(c.selection))
        .focus_visible(|s| s.border_1().border_color(c.accent))
        .on_click(|_, window, cx| window.dispatch_action(ToggleQueue.boxed_clone(), cx))
        .child(if open { "›" } else { "‹" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::sample_cli;
    use papercast_service::cli::{Call, ListOptions};

    #[test]
    fn groups_sample_items_and_promotes_the_last_waiting_paper() {
        let mut cli = sample_cli();
        let items = cli.list(&ListOptions::default()).unwrap();
        let [running, waiting, interrupted, finished] = sections(&items);
        assert_eq!(
            [
                running.len(),
                waiting.len(),
                interrupted.len(),
                finished.len()
            ],
            [1, 2, 2, 1]
        );

        let id = &waiting[1].id;
        QueueAction::MoveTop.run(&mut cli, id).unwrap();
        let updated = cli.list(&ListOptions::default()).unwrap();
        let next = sections(&updated)[1][0];
        assert_eq!(&next.id, id);
        assert_eq!(item_status(next).0, "지금 바로");
    }

    #[test]
    fn finished_includes_ready_and_done_and_keeps_only_the_five_newest() {
        let mut cli = sample_cli();
        let item = cli.items.pop().unwrap();
        let items: Vec<_> = (1..=7)
            .map(|day| Item {
                status: if day % 2 == 0 { "done" } else { "ready" }.into(),
                updated_at: Some(format!("2026-12-{day:02}T10:00:00Z")),
                id: day.to_string(),
                ..item.clone()
            })
            .collect();
        assert_eq!(
            sections(&items)[3]
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            ["7", "6", "5", "4", "3"]
        );
    }

    #[test]
    fn converts_stage_states() {
        for (state, expected) in [
            ("done", StageStatus::Done),
            ("running", StageStatus::Running),
            ("in_progress", StageStatus::Running),
            ("blocked", StageStatus::Blocked),
            ("failed", StageStatus::Failed),
            ("skipped", StageStatus::Skip),
            ("pending", StageStatus::Todo),
            ("unknown", StageStatus::Todo),
        ] {
            assert_eq!(stage_status(state), expected, "{state}");
        }
    }

    #[test]
    fn actions_send_the_selected_target_default_retry_and_keep_files() {
        let mut cli = sample_cli();
        let id = cli
            .items
            .iter()
            .find(|item| item.status == "failed")
            .unwrap()
            .id
            .clone();
        QueueAction::SetTarget(Target::Script)
            .run(&mut cli, &id)
            .unwrap();
        QueueAction::Retry.run(&mut cli, &id).unwrap();
        QueueAction::Remove.run(&mut cli, &id).unwrap();
        assert_eq!(
            cli.calls,
            [
                Call::Target(id.clone(), Target::Script),
                Call::Retry(id.clone(), None),
                Call::Remove(id, false),
            ]
        );
    }
}
