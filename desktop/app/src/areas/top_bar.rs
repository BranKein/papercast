//! A: logo, search (⌘K), status chip, engine usage, "+ 논문 넣기" (⌘N).
use gpui::{
    Context, Div, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Window, deferred, div, prelude::*, px, relative,
};

use papercast_service::{
    cli::{EngineStatus, Status},
    event::WorkerEvent,
    time::{local_clock, local_label},
};

use crate::{
    actions::{FocusSearch, NewPaper, OpenImport},
    layout::TOP_BAR_H,
    run::RunState,
    state::{AppState, DataSource},
    theme::{Colors, FONT_UI, FS_LG, FS_SM, FS_XS, R_MD, SP_1, SP_2, SP_3, Theme},
    widgets::{ButtonKind, StageStatus, audio_progress_text, button, status_chip},
};

/// The top bar. pc-xmi.9 owns this file: status chip, activity popover and usage go here.
pub struct TopBar {
    state: Entity<AppState>,
    popover_open: bool,
    run_detail_open: bool,
    show_import: bool,
}

impl TopBar {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        Self {
            state,
            popover_open: false,
            run_detail_open: false,
            show_import: false,
        }
    }

    pub fn set_show_import(&mut self, show_import: bool, cx: &mut Context<Self>) {
        if self.show_import != show_import {
            self.show_import = show_import;
            cx.notify();
        }
    }

    fn run_controls(&self, state: &AppState, c: &Colors, cx: &Context<Self>) -> Div {
        let stop = state.can_stop();
        let stopping = stop && state.run_notice.is_some();
        let mut controls = div().flex().flex_col().gap(SP_2).child(
            div().flex().child(
                button(
                    "activity-run",
                    if stop { "중지" } else { "지금 실행" },
                    if stop {
                        ButtonKind::Danger
                    } else {
                        ButtonKind::Secondary
                    },
                    if stop { stopping } else { !state.can_run() },
                    c,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.update(cx, |state, cx| {
                        if stop {
                            state.stop_run(cx);
                        } else {
                            state.run_now(cx);
                        }
                    });
                })),
            ),
        );
        if let Some(notice) = state.run_notice {
            controls = controls.child(div().text_color(c.text_2).child(notice));
        }
        match &state.run {
            RunState::Running {
                started,
                item,
                stage,
                pct,
            } => {
                let title = item.as_deref().map_or("논문 확인 중", |id| {
                    state
                        .items
                        .iter()
                        .find(|paper| paper.id == id)
                        .and_then(|paper| paper.title.as_deref())
                        .unwrap_or(id)
                });
                let stage = stage.as_deref();
                let progress = if stage == Some("audio") {
                    format!(" {}", audio_progress_text(*pct))
                } else {
                    pct.map_or_else(String::new, |pct| format!(" {pct}%"))
                };
                let stage = stage.map_or("실행", |stage| stage_name(Some(stage)));
                let elapsed = started.elapsed().as_secs() / 60;
                let time = if elapsed == 0 {
                    "1분 미만".into()
                } else {
                    format!("{elapsed}분째")
                };
                controls.child(detail(
                    "지금 하는 일",
                    format!("{stage}{progress} · {title} · {time}"),
                    c,
                ))
            }
            RunState::Failed { message, detail } => controls
                .child(div().text_color(c.fail_text).child(message.clone()))
                .when(!detail.trim().is_empty(), |el| {
                    el.child(
                        div().flex().child(
                            button(
                                "run-detail",
                                if self.run_detail_open {
                                    "자세히 닫기"
                                } else {
                                    "자세히"
                                },
                                ButtonKind::Secondary,
                                false,
                                c,
                            )
                            .aria_expanded(self.run_detail_open)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.run_detail_open = !this.run_detail_open;
                                cx.notify();
                            })),
                        ),
                    )
                    .when(self.run_detail_open, |el| {
                        let mut tail = detail.trim().chars().rev().take(600).collect::<Vec<_>>();
                        tail.reverse();
                        el.child(
                            div()
                                .text_size(FS_XS)
                                .text_color(c.text_2)
                                .child(tail.into_iter().collect::<String>()),
                        )
                    })
                }),
            RunState::Stopped {
                reason,
                engine,
                resets_at,
            } => {
                let text = match (reason.as_str(), engine.as_deref().map(engine_name)) {
                    ("usage_low" | "limit_reached", Some(engine)) => {
                        format!("{engine} 한도가 부족해서 멈췄어요")
                    }
                    ("not_installed", Some(engine)) => format!("{engine}을 찾을 수 없어 멈췄어요"),
                    ("사용자가 중지", _) => "실행을 중지했어요".into(),
                    _ => format!("실행이 멈췄어요 · {reason}"),
                };
                let text = match resets_at {
                    Some(reset) => format!("{text} — {} 이후 다시", local_label(reset)),
                    None => text,
                };
                controls.child(div().text_color(StageStatus::Blocked.color(c)).child(text))
            }
            RunState::Finished => {
                controls.child(div().text_color(c.text_2).child("실행이 끝났어요"))
            }
            RunState::Idle if stop && !stopping => {
                controls.child(div().text_color(c.text_2).child("실행을 시작하는 중이에요"))
            }
            RunState::Idle => controls,
        }
    }
}

impl Render for TopBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.global::<Theme>().colors();
        let state = self.state.read(cx);
        if !self.popover_open || !matches!(state.run, RunState::Failed { .. }) {
            self.run_detail_open = false;
        }
        let (label, stage) = match &state.run {
            RunState::Running { stage, pct, .. } if stage.as_deref() == Some("audio") => (
                format!("오디오 {}", audio_progress_text(*pct)),
                StageStatus::Running,
            ),
            RunState::Running { stage, .. } => (
                format!(
                    "{} 진행 중",
                    stage
                        .as_deref()
                        .map_or("실행", |stage| stage_name(Some(stage)))
                ),
                StageStatus::Running,
            ),
            RunState::Failed { .. } => ("실행 실패".into(), StageStatus::Failed),
            RunState::Stopped {
                engine: Some(_), ..
            } => ("실행 대기".into(), StageStatus::Blocked),
            RunState::Stopped { .. } => ("실행 중지".into(), StageStatus::Todo),
            _ => chip_state(state.status.as_ref(), state.error.as_deref()),
        };
        let was_open = self.popover_open;
        let chip = div()
            .relative()
            .flex_none()
            .max_w(px(if f32::from(window.viewport_size().width) < 1100.0 {
                160.0
            } else {
                280.0
            }))
            .child(
                div()
                    .id("activity-chip")
                    .role(Role::Button)
                    .aria_label(format!("활동 상태: {label}. 활동 상세 보기"))
                    .tab_index(0)
                    .cursor_pointer()
                    .rounded(R_MD)
                    .border_1()
                    .border_color(c.bar)
                    .focus_visible(|style| style.border_color(c.accent))
                    .on_key_down(cx.listener(
                        move |this, event: &gpui::KeyDownEvent, window, cx| {
                            match event.keystroke.key.as_str() {
                                "enter" | "space" => this.popover_open = !was_open,
                                "escape" => this.popover_open = false,
                                _ => return,
                            }
                            window.prevent_default();
                            cx.stop_propagation();
                            cx.notify();
                        },
                    ))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.popover_open = !was_open;
                            cx.notify();
                        }),
                    )
                    .child(div().overflow_hidden().child(status_chip(&label, stage, c))),
            )
            .when(was_open, |el| {
                el.child(
                    deferred(
                        activity_popover(state, self.run_controls(state, c, cx), c, window)
                            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                                this.popover_open = false;
                                cx.notify();
                            })),
                    )
                    .with_priority(1),
                )
            });
        render(c, window, chip, state, self.show_import)
    }
}

/// Below this width the usage readout is dropped to keep search usable.
const COMPACT_W: f32 = 800.0;

fn render(
    c: &Colors,
    window: &Window,
    chip: Div,
    state: &AppState,
    show_import: bool,
) -> impl IntoElement {
    let compact = f32::from(window.viewport_size().width) < COMPACT_W;
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(SP_3)
        .h(TOP_BAR_H)
        .px(SP_3)
        .bg(c.bar)
        .border_b_1()
        .border_color(c.line)
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(FS_LG)
                .text_color(c.accent)
                .child("Papercast"),
        )
        .child(search(c))
        .child(chip)
        .when(state.source == DataSource::Sample, |el| {
            el.child(
                div()
                    .text_size(FS_XS)
                    .text_color(c.text_2)
                    .child("샘플 데이터"),
            )
        })
        .when(!compact, |el| {
            el.child(usage_slot(state.status.as_ref(), c))
        })
        .child(
            button("new-paper", "+ 논문 넣기", ButtonKind::Primary, false, c)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(NewPaper), cx)),
        )
        .when(show_import, |el| {
            el.child(
                button(
                    "open-import",
                    "가져오기",
                    ButtonKind::Secondary,
                    state.cli_missing.is_some(),
                    c,
                )
                .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenImport), cx)),
            )
        })
}

fn search(c: &Colors) -> impl IntoElement {
    use gpui::Action as _;
    div()
        .id("search")
        .role(Role::Button)
        .aria_label("논문 찾기, arXiv·DOI 붙여넣기 (⌘K)")
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(SP_2)
        .px(SP_2)
        .h(TOP_BAR_H - SP_3 - SP_1)
        .rounded(R_MD)
        .border_1()
        .border_color(c.line)
        .bg(c.bg)
        .text_size(FS_SM)
        .text_color(c.text_2)
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(|s| s.border_color(c.accent))
        .on_click(|_, window, cx| window.dispatch_action(FocusSearch.boxed_clone(), cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child("논문 찾기 · arXiv/DOI 붙여넣기"),
        )
        .child(div().flex_none().text_size(FS_XS).child("⌘K"))
}

fn stage_name(stage: Option<&str>) -> &str {
    match stage {
        Some("fetch") => "PDF",
        Some("review") => "리뷰",
        Some("script") => "대본",
        Some("audio") => "오디오",
        Some(stage) => stage,
        None => "결과",
    }
}

fn chip_state(status: Option<&Status>, error: Option<&str>) -> (String, StageStatus) {
    let Some(status) = status else {
        return ("불러오는 중".into(), StageStatus::Todo);
    };
    if let Some(running) = &status.running {
        return (
            format!(
                "{} 만드는 중 · {}",
                stage_name(running.stage.as_deref()),
                running.item.as_deref().unwrap_or("항목 확인 중")
            ),
            StageStatus::Running,
        );
    }
    let warnings = status.warnings.len() + usize::from(error.is_some());
    if warnings > 0 {
        return (format!("경고 {warnings}"), StageStatus::Failed);
    }
    if status.engines.values().any(|engine| !engine.available) {
        return ("한도 대기".into(), StageStatus::Blocked);
    }
    let next = status
        .next_run_due_at
        .as_deref()
        .map(|time| format!(" · 다음 실행 {}", local_clock(time)))
        .unwrap_or_default();
    (format!("쉬는 중{next}"), StageStatus::Todo)
}

fn usage_state(remaining: Option<f64>, minimum: f64) -> StageStatus {
    match remaining {
        Some(value) if value < minimum => StageStatus::Failed,
        Some(value) if value <= minimum + 10.0 => StageStatus::Blocked,
        Some(_) => StageStatus::Done,
        None => StageStatus::Todo,
    }
}

fn percent(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.0}%"))
        .unwrap_or_else(|| "–".into())
}

fn engine_name(name: &str) -> &str {
    match name {
        "claude" => "Claude",
        "codex" => "Codex",
        _ => name,
    }
}

fn usage_meter(label: &str, value: Option<f64>, minimum: f64, c: &Colors) -> Div {
    div()
        .flex()
        .items_center()
        .gap(SP_1)
        .child(format!("{label} {}", percent(value)))
        .child(
            div().w(px(32.0)).h(px(3.0)).bg(c.line).rounded(R_MD).child(
                div()
                    .h_full()
                    .w(relative(
                        (value.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0) as f32,
                    ))
                    .bg(usage_state(value, minimum).color(c))
                    .rounded(R_MD),
            ),
        )
}

fn engine_usage(name: &str, engine: &EngineStatus, c: &Colors) -> Div {
    let remaining = engine.remaining.as_ref();
    div()
        .flex()
        .items_center()
        .gap(SP_2)
        .child(engine_name(name).to_owned())
        .child(usage_meter(
            "5시간",
            remaining.and_then(|r| r.five_hour_pct),
            engine.min_remaining_pct,
            c,
        ))
        .child(usage_meter(
            "주간",
            remaining.and_then(|r| r.weekly_pct),
            engine.min_remaining_pct,
            c,
        ))
}

fn usage_slot(status: Option<&Status>, c: &Colors) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(SP_1)
        .font_family(FONT_UI)
        .text_size(FS_XS)
        .text_color(c.text_2)
        .children(["claude", "codex"].into_iter().map(|name| {
            match status.and_then(|status| status.engines.get(name)) {
                Some(engine) => engine_usage(name, engine, c),
                None => div().child(format!("{} 5시간 – · 주간 –", engine_name(name))),
            }
        }))
}

fn detail(title: &str, content: impl Into<String>, c: &Colors) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(SP_1)
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_owned()),
        )
        .child(div().text_color(c.text_2).child(content.into()))
}

fn activity_popover(
    state: &AppState,
    controls: Div,
    c: &Colors,
    window: &Window,
) -> gpui::Stateful<Div> {
    let mut panel = div()
        .id("activity-popover")
        .role(Role::Group)
        .aria_label("활동 상세")
        .absolute()
        .top_full()
        .right_0()
        .mt(SP_2)
        .w(px(440.0))
        .max_w(window.viewport_size().width - SP_3 * 2.0)
        .max_h(window.viewport_size().height - TOP_BAR_H - SP_3 * 2.0)
        .overflow_y_scroll()
        .occlude()
        .flex()
        .flex_col()
        .gap(SP_3)
        .p(SP_3)
        .rounded(R_MD)
        .border_1()
        .border_color(c.line)
        .bg(c.bg)
        .font_family(FONT_UI)
        .text_size(FS_SM)
        .text_color(c.text)
        .child(div().font_weight(FontWeight::SEMIBOLD).child("활동"))
        .child(controls);
    if let Some(status) = &state.status {
        panel = panel
            .when(
                matches!(state.run, RunState::Idle) && !state.can_stop(),
                |el| {
                    el.child(match &status.running {
                        Some(running) => detail(
                            "지금 하는 일",
                            format!(
                                "{} · {}\n시작 {}",
                                stage_name(running.stage.as_deref()),
                                running.item.as_deref().unwrap_or("항목 확인 중"),
                                local_label(&running.started_at)
                            ),
                            c,
                        ),
                        None => detail("지금 하는 일", "지금 하는 일 없음", c),
                    })
                },
            )
            .child(detail(
                "다음 실행",
                status
                    .next_run_due_at
                    .as_deref()
                    .map_or_else(|| "예약 없음".into(), local_label),
                c,
            ));
        for name in ["claude", "codex"] {
            panel = panel.child(match status.engines.get(name) {
                Some(engine) => div()
                    .flex()
                    .flex_col()
                    .gap(SP_1)
                    .child(engine_usage(name, engine, c))
                    .child(div().text_color(c.text_2).child(format!(
                        "기준선 {} · {}",
                        percent(Some(engine.min_remaining_pct)),
                        if engine.available {
                            "사용 가능"
                        } else {
                            "한도 대기"
                        }
                    ))),
                None => detail(engine_name(name), "사용량 정보 없음", c),
            });
        }
        panel = panel.child(detail(
            "최근 실행",
            status
                .last_run
                .as_ref()
                .map(|run| match run.exit_code {
                    Some(code) => format!(
                        "{} · 종료 코드 {code}",
                        run.finished_at
                            .as_deref()
                            .map_or_else(|| "시각 없음".into(), local_label)
                    ),
                    None => "실행 중".into(),
                })
                .unwrap_or_else(|| "최근 실행 없음".into()),
            c,
        ));
        if !status.warnings.is_empty() {
            panel = panel.child(detail("경고", status.warnings.join("\n"), c));
        }
    } else {
        panel = panel.child("상태를 불러오는 중이에요");
    }
    if let Some(error) = &state.error {
        panel = panel.child(detail("상태 갱신 오류", error, c));
    }
    if !state.events.is_empty() {
        panel = panel.child(div().font_weight(FontWeight::SEMIBOLD).child("최근 이벤트"));
        for event in state
            .events
            .iter()
            .skip(state.events.len().saturating_sub(5))
        {
            let text = match &event.event {
                WorkerEvent::Started { .. } => "실행 시작".into(),
                WorkerEvent::Item { item, state, .. } => format!("{item} · {state}"),
                WorkerEvent::Stage {
                    item, stage, state, ..
                } => format!("{item} · {} · {state}", stage_name(Some(stage))),
                WorkerEvent::Stopped { reason, .. } => format!("중지 · {reason}"),
                WorkerEvent::Warning { message, .. } => format!("경고 · {message}"),
                WorkerEvent::Finished { exit_code, .. } => {
                    format!("실행 종료 · 종료 코드 {exit_code}")
                }
                WorkerEvent::Unknown(_) => "알 수 없는 이벤트".into(),
            };
            panel = panel.child(
                div()
                    .text_color(c.text_2)
                    .child(format!("{} · {text}", event.ts)),
            );
        }
    }
    panel
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::sample_cli;

    #[test]
    fn chip_priority_and_idle_schedule() {
        assert_eq!(
            chip_state(None, Some("error")),
            ("불러오는 중".into(), StageStatus::Todo)
        );
        let mut status = sample_cli().status;
        assert_eq!(
            chip_state(Some(&status), Some("error")).1,
            StageStatus::Running
        );
        assert!(
            chip_state(Some(&status), None)
                .0
                .starts_with("리뷰 만드는 중 · arxiv-")
        );
        status.running = None;
        assert_eq!(
            chip_state(Some(&status), Some("error")),
            ("경고 2".into(), StageStatus::Failed)
        );
        status.warnings.clear();
        status.engines.get_mut("codex").unwrap().available = false;
        assert_eq!(
            chip_state(Some(&status), None),
            ("한도 대기".into(), StageStatus::Blocked)
        );
        status.engines.clear();
        assert_eq!(
            chip_state(Some(&status), None),
            (
                format!(
                    "쉬는 중 · 다음 실행 {}",
                    local_clock("2026-12-06T15:00:00Z")
                ),
                StageStatus::Todo
            )
        );
        status.next_run_due_at = None;
        assert_eq!(chip_state(Some(&status), None).0, "쉬는 중");
    }

    #[test]
    fn usage_colors_follow_threshold_boundaries() {
        for (value, expected) in [
            (None, StageStatus::Todo),
            (Some(14.9), StageStatus::Failed),
            (Some(15.0), StageStatus::Blocked),
            (Some(25.0), StageStatus::Blocked),
            (Some(25.1), StageStatus::Done),
        ] {
            assert_eq!(usage_state(value, 15.0), expected);
        }
    }
}
