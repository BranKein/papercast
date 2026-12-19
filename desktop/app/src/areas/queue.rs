//! D: queue sidebar (docked or opened from the edge tab).
use std::{path::PathBuf, rc::Rc};

use gpui::{
    Context, Entity, ExternalPaths, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::*,
};
use papercast_service::{
    cli::{AddOptions, Cli, Item, Move, Result, Target},
    time::local_clock,
};

use crate::{
    actions::ToggleQueue,
    layout::{QUEUE_EDGE_W, QUEUE_W, QueueMode},
    state::{AppState, ItemDisplay},
    theme::{Colors, FS_SM, FS_XS, R_MD, SP_1, SP_2, SP_3, SP_4, SP_5, Theme},
    widgets::{
        ButtonKind, StageStatus, audio_progress_text, button, order_badge, stage_flow, status_chip,
    },
};

const SECTION_TITLES: [&str; 4] = ["지금 하는 중", "다음", "실패", "방금 끝남"];
const STAGES: [(&str, &str); 4] = [
    ("fetch", "PDF"),
    ("review", "리뷰"),
    ("script", "대본"),
    ("audio", "오디오"),
];

fn sections<'a>(
    items: &'a [Item],
    display: impl Fn(&'a Item) -> ItemDisplay<'a>,
) -> [Vec<&'a Item>; 4] {
    let mut groups = [vec![], vec![], vec![], vec![]];
    // The CLI returns items in tier and position order.
    for item in items {
        let group = match display(item) {
            ItemDisplay::Running { .. } => 0,
            ItemDisplay::Queued => 1,
            ItemDisplay::Failed => 2,
            ItemDisplay::Finished => 3,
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
        "failed" => StageStatus::Failed,
        "skipped" => StageStatus::Skip,
        _ => StageStatus::Todo,
    }
}

fn item_status(item: &Item, display: ItemDisplay<'_>) -> (&'static str, StageStatus) {
    match display {
        ItemDisplay::Running { last: true, .. } => ("진행 중 (마지막 단계)", StageStatus::Running),
        ItemDisplay::Running { .. } => ("진행 중", StageStatus::Running),
        ItemDisplay::Failed => ("실패", StageStatus::Failed),
        ItemDisplay::Finished => ("완료", StageStatus::Done),
        _ if item.tier == 0 && !item.stages.values().any(|stage| stage.paused_for_quota()) => {
            ("지금 바로", StageStatus::Todo)
        }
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

#[derive(Clone)]
enum QueueAction {
    MoveTop,
    MoveAfter(String),
    SetTarget(Target),
    Retry,
    Remove,
}

impl QueueAction {
    fn run(self, cli: &mut dyn Cli, id: &str) -> Result<()> {
        match self {
            Self::MoveTop => cli.move_item(id, Move::Top).map(drop),
            Self::MoveAfter(target) => cli.move_item(id, Move::After(target)).map(drop),
            Self::SetTarget(target) => cli.set_target(id, target).map(drop),
            Self::Retry => cli.retry(id, None).map(drop),
            Self::Remove => cli.remove(id, false).map(drop),
        }
    }
}

/// Payload of a row drag; also the small preview that follows the pointer.
#[derive(Clone)]
struct DragItem {
    id: String,
    title: SharedString,
}

impl Render for DragItem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.global::<Theme>().colors();
        div()
            .max_w(QUEUE_W)
            .px(SP_3)
            .py(SP_1)
            .truncate()
            .rounded(R_MD)
            .bg(c.accent)
            .text_color(c.accent_ink)
            .text_size(FS_SM)
            .child(self.title.clone())
    }
}

/// Only rows in the waiting section move, and never onto themselves.
fn can_drop(waiting: &[String], dragged: &str, target: &str) -> bool {
    dragged != target
        && [dragged, target]
            .iter()
            .all(|id| waiting.iter().any(|w| w == id))
}

/// Finder drops reach the CLI as plain path strings; anything but a PDF is skipped.
fn pdf_refs(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        })
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

fn finish(state: &mut AppState, result: Result<()>, cx: &mut Context<AppState>) {
    match result {
        Ok(()) => state.refresh(cx),
        Err(error) => {
            state.error = Some(error.to_string());
            cx.notify();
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

    /// Opens the ⋯ menu of the row `id` (`None` closes it), as a click on ⋯ does.
    pub(crate) fn set_open_menu(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.open_menu = id;
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        self.open_menu = None;
        cx.notify();
    }

    fn run_action(&mut self, id: String, action: QueueAction, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.state.update(cx, |state, cx| {
            state.with_cli(cx, move |cli| action.run(cli, &id), finish);
        });
    }

    fn add_pdfs(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let refs = pdf_refs(paths);
        self.state.update(cx, |state, cx| {
            if refs.is_empty() {
                state.error = Some("PDF만 넣을 수 있어요".into());
                cx.notify();
                return;
            }
            let job = move |cli: &mut dyn Cli| cli.add(&refs, &AddOptions::default()).map(drop);
            state.with_cli(cx, job, finish);
        });
    }

    fn row(
        &self,
        item: &Item,
        order: u32,
        waiting: Option<&Rc<Vec<String>>>,
        c: &'static Colors,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let id = item.id.clone();
        let target = item.id.clone();
        let open = self.open_menu.as_deref() == Some(id.as_str());
        let title = item.title.as_ref().unwrap_or(&item.source.reference);
        let state = self.state.read(cx);
        let display = state.item_display(item);
        let stages = STAGES.map(|(key, label)| {
            let status = if matches!(display, ItemDisplay::Running { stage, .. } if stage == key) {
                StageStatus::Running
            } else {
                item.stages
                    .get(key)
                    .filter(|stage| !matches!(stage.state.as_str(), "running" | "in_progress"))
                    .map_or(StageStatus::Todo, |stage| {
                        StageStatus::from_import(stage)
                            .unwrap_or_else(|| stage_status(&stage.state))
                    })
            };
            (label, status)
        });
        let (label, status) = item_status(item, display);
        let run_id = item.id.clone();
        let stop = matches!(display, ItemDisplay::Running { .. });
        let can_stop = state.can_stop()
            && state.run_notice.is_none()
            && matches!(&state.run, crate::run::RunState::Running { item: Some(current), .. } if current == &item.id);
        let disabled = if stop { !can_stop } else { !state.can_run() };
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
            .when_some(waiting, |el, waiting| {
                let allowed = waiting.clone();
                let dragged = target.clone();
                el.can_drop(move |value, _, _| {
                    value
                        .downcast_ref::<DragItem>()
                        .is_none_or(|drag| can_drop(&allowed, &drag.id, &dragged))
                })
                .drag_over::<DragItem>(|s, _, _, _| s.border_b_2().border_color(c.accent))
                .on_drop(cx.listener(move |this, drag: &DragItem, _, cx| {
                    let action = QueueAction::MoveAfter(target.clone());
                    this.run_action(drag.id.clone(), action, cx);
                }))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .id(SharedString::from(format!("grip-{}", item.id)))
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(SP_2)
                            .pr(SP_2)
                            .when(waiting.is_some(), |el| {
                                let drag = DragItem {
                                    id: item.id.clone(),
                                    title: title.clone().into(),
                                };
                                el.cursor_move()
                                    .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                            })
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
                    .when_some(state.run.audio_progress(&item.id, "audio"), |el, pct| {
                        el.child(
                            div()
                                .flex_none()
                                .pr(SP_2)
                                .text_size(FS_XS)
                                .text_color(c.text_2)
                                .child(format!("오디오 {}", audio_progress_text(pct))),
                        )
                    })
                    .child(more),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap(SP_2)
                    .pl(SP_5 + SP_2)
                    .text_size(FS_XS)
                    .text_color(c.text_2)
                    .when(open, |el| {
                        el.on_any_mouse_down(cx.listener(|this, _, _, cx| this.close_menu(cx)))
                    })
                    .children(stage_flow(&stages, c))
                    .child(target_label(item.target))
                    .child(status_chip(label, status, c)),
            )
            .when(stop || display == ItemDisplay::Queued, |el| {
                el.child(
                    div().flex().justify_end().child(
                        button(
                            "queue-run",
                            if stop {
                                "중지"
                            } else {
                                "여기까지 실행"
                            },
                            if stop {
                                ButtonKind::Danger
                            } else {
                                ButtonKind::Secondary
                            },
                            disabled,
                            c,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.close_menu(cx);
                            this.state.update(cx, |state, cx| {
                                if stop {
                                    state.stop_run(cx);
                                } else {
                                    state.run_item(run_id.clone(), cx);
                                }
                            });
                        })),
                    ),
                )
            })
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

    /// A thin drop spot above the first waiting row: "move to the very front".
    fn top_slot(
        &self,
        waiting: &Rc<Vec<String>>,
        c: &'static Colors,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let allowed = waiting.clone();
        div()
            .id("queue-drop-top")
            .group("queue-drop-top")
            .h(SP_3)
            .text_size(FS_XS)
            .text_color(c.accent_ink)
            .can_drop(move |value, _, _| {
                value
                    .downcast_ref::<DragItem>()
                    .is_some_and(|drag| allowed.contains(&drag.id))
            })
            .drag_over::<DragItem>(|s, _, _, _| s.bg(c.accent))
            .on_drop(cx.listener(|this, drag: &DragItem, _, cx| {
                this.run_action(drag.id.clone(), QueueAction::MoveTop, cx);
            }))
            .child(
                div()
                    .hidden()
                    .group_drag_over::<DragItem>("queue-drop-top", |s| s.block())
                    .child("맨 앞으로"),
            )
    }

    fn menu(&self, item: &Item, c: &'static Colors, cx: &Context<Self>) -> impl IntoElement {
        let action_button = |name, label, action: QueueAction, kind| {
            let id = item.id.clone();
            button(name, label, kind, false, c)
                .justify_start()
                .hover(|s| s.bg(c.selection))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.run_action(id.clone(), action.clone(), cx)
                }))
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
            .when(item.status == "failed", |el| {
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
        let groups = sections(&state.items, |item| state.item_display(item));
        let waiting = Rc::new(
            groups[1]
                .iter()
                .map(|item| item.id.clone())
                .collect::<Vec<_>>(),
        );
        let mut order = 0;
        div()
            .group("queue-panel")
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(QUEUE_W)
            .h_full()
            .p(SP_4)
            .bg(c.side)
            .border_l_1()
            .border_color(c.line)
            .drag_over::<ExternalPaths>(|s, _, _, _| s.border_2().border_color(c.accent))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.add_pdfs(paths.paths(), cx);
            }))
            .child(
                div()
                    .absolute()
                    .bottom(SP_4)
                    .left(SP_4)
                    .right(SP_4)
                    .hidden()
                    .group_drag_over::<ExternalPaths>("queue-panel", |s| s.flex())
                    .justify_center()
                    .p(SP_2)
                    .rounded(R_MD)
                    .bg(c.accent)
                    .text_color(c.accent_ink)
                    .text_size(FS_SM)
                    .child("PDF를 놓으면 큐에 넣어요"),
            )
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
                    .children(
                        SECTION_TITLES
                            .into_iter()
                            .zip(groups)
                            .enumerate()
                            .filter_map(|(index, (title, items))| {
                                // Only the waiting section ("다음") reorders.
                                let waiting = (index == 1).then_some(&waiting);
                                (!items.is_empty()).then(|| {
                                    div()
                                        .pb(SP_3)
                                        .child(
                                            div()
                                                .text_size(FS_SM)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(title),
                                        )
                                        .when_some(waiting, |el, waiting| {
                                            el.child(self.top_slot(waiting, c, cx))
                                        })
                                        .children(items.into_iter().map(|item| {
                                            order += 1;
                                            self.row(item, order, waiting, c, cx)
                                        }))
                                })
                            }),
                    ),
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
                            .child(format!("다음 실행 {}", local_clock(due))),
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

    fn sample_display(item: &Item) -> ItemDisplay<'_> {
        crate::state::item_display(item, &crate::run::RunState::Idle, true)
    }

    #[test]
    fn groups_sample_items_and_promotes_the_last_waiting_paper() {
        let mut cli = sample_cli();
        let items = cli.list(&ListOptions::default()).unwrap();
        let [running, waiting, failed, finished] = sections(&items, sample_display);
        assert_eq!(
            [running.len(), waiting.len(), failed.len(), finished.len()],
            [1, 3, 1, 1]
        );

        assert_eq!(waiting[0].stages["review"].state, "pending");
        assert!(waiting[0].stages["review"].paused_for_quota());
        assert_eq!(
            item_status(waiting[0], sample_display(waiting[0])).0,
            "대기"
        );
        assert_eq!(item_status(failed[0], sample_display(failed[0])).0, "실패");

        let id = &waiting[1].id;
        QueueAction::MoveTop.run(&mut cli, id).unwrap();
        let updated = cli.list(&ListOptions::default()).unwrap();
        let next = sections(&updated, sample_display)[1][0];
        assert_eq!(&next.id, id);
        assert_eq!(item_status(next, sample_display(next)).0, "지금 바로");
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
            sections(&items, sample_display)[3]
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

    #[test]
    fn move_after_sends_the_target_and_only_waiting_rows_can_drop() {
        let mut cli = sample_cli();
        let items = cli.list(&ListOptions::default()).unwrap();
        let [running, waiting, _, _] = sections(&items, sample_display);
        let waiting: Vec<String> = waiting.iter().map(|i| i.id.clone()).collect();
        let running = running[0].id.clone();
        let [first, second] = [&waiting[0], &waiting[1]];

        assert!(can_drop(&waiting, first, second));
        assert!(!can_drop(&waiting, first, first));
        assert!(!can_drop(&waiting, &running, second));
        assert!(!can_drop(&waiting, first, &running));

        cli.calls.clear();
        QueueAction::MoveAfter(second.clone())
            .run(&mut cli, first)
            .unwrap();
        assert_eq!(
            cli.calls,
            [Call::Move(first.clone(), Move::After(second.clone()))]
        );
    }

    #[test]
    fn dropped_files_keep_only_pdfs() {
        let paths: Vec<PathBuf> = ["/a/one.pdf", "/a/two.PDF", "/a/note.txt", "/a/pdf"]
            .into_iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(pdf_refs(&paths), ["/a/one.pdf", "/a/two.PDF"]);
        assert!(pdf_refs(&paths[2..]).is_empty());
    }
}
