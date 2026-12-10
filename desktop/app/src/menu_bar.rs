//! The menu bar item (D10): a status symbol and a small menu that outlive the window.
//! The pure part (state to title and text) is here; the AppKit part is in `native`.

#[cfg(target_os = "macos")]
mod native;

use gpui::{App, Entity};
use papercast_service::{cli::Status, time::local_clock};

use crate::state::AppState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    OpenWindow,
    ToggleAutoRun,
    Stop,
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    /// A system-font symbol: idle, running, waiting for a limit, warning.
    pub title: &'static str,
    /// Greyed-out text lines at the top of the menu.
    pub lines: Vec<String>,
    pub auto_run: Option<bool>,
    pub can_stop: bool,
}

impl Model {
    fn auto_run_action(&self) -> Option<&'static str> {
        self.auto_run.map(|on| {
            if on {
                "자동 실행 끄기"
            } else {
                "자동 실행 켜기"
            }
        })
    }
}

// shortcut: same rules as `chip_state` in areas/top_bar.rs (private, another issue's file);
// share one function when top_bar is next touched.
pub fn model(status: Option<&Status>, error: Option<&str>, auto_run: Option<bool>) -> Model {
    let schedule = match auto_run {
        Some(true) => Some(
            status
                .and_then(|status| status.next_run_due_at.as_deref())
                .map_or_else(
                    || "자동 실행 켜짐".into(),
                    |time| format!("다음 실행 {}", local_clock(time)),
                ),
        ),
        Some(false) => Some("자동 실행 꺼짐".into()),
        None => None,
    };
    let Some(status) = status else {
        let mut lines = vec!["불러오는 중".into()];
        lines.extend(schedule);
        return Model {
            title: "○",
            lines,
            auto_run,
            can_stop: false,
        };
    };
    if let Some(running) = &status.running {
        let mut lines = vec![format!(
            "{} 만드는 중 · {}",
            stage_name(running.stage.as_deref()),
            running.item.as_deref().unwrap_or("항목 확인 중")
        )];
        lines.extend(schedule);
        return Model {
            title: "◐",
            lines,
            auto_run,
            can_stop: true,
        };
    }
    let warnings = status.warnings.len() + usize::from(error.is_some());
    if warnings > 0 {
        let mut lines = vec![format!("경고 {warnings}")];
        lines.extend(status.warnings.first().cloned().or(error.map(Into::into)));
        lines.extend(schedule);
        return Model {
            title: "!",
            lines,
            auto_run,
            can_stop: false,
        };
    }
    if status.engines.values().any(|engine| !engine.available) {
        let mut lines = vec!["한도 대기".into()];
        lines.extend(schedule);
        return Model {
            title: "⌛",
            lines,
            auto_run,
            can_stop: false,
        };
    }
    Model {
        title: "○",
        lines: vec![schedule.map_or("쉬는 중".into(), |schedule| {
            format!("쉬는 중 · {schedule}")
        })],
        auto_run,
        can_stop: false,
    }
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

/// Puts the item in the menu bar and keeps it in step with `state`.
/// `open_window` opens (or raises) the main window; the app keeps running without one.
pub fn install(state: Entity<AppState>, open_window: fn(&mut App), cx: &mut App) {
    #[cfg(target_os = "macos")]
    {
        let app = cx.to_async();
        let target = state.clone();
        let item = native::StatusItem::new(move |command| {
            let target = target.clone();
            let inner = app.clone();
            // Deferred so it never runs inside a borrow of the app that is already open.
            let task = async move {
                inner.update(|cx| match command {
                    Command::OpenWindow => open_window(cx),
                    Command::Quit => cx.quit(),
                    Command::ToggleAutoRun => target.update(cx, |state, cx| {
                        state.set_auto_run(!state.settings.auto_run, cx);
                    }),
                    Command::Stop => target.update(cx, |state, cx| {
                        state.with_cli(
                            cx,
                            |cli| cli.stop(),
                            |state, result, cx| {
                                if let Err(error) = result {
                                    state.error = Some(error.to_string());
                                }
                                state.refresh(cx);
                                cx.notify();
                            },
                        );
                    }),
                });
            };
            app.foreground_executor().spawn(task).detach();
        });
        let Some(item) = item else { return };
        let mut shown: Option<Model> = None;
        let mut refresh = move |state: &AppState| {
            let next = model(
                state.status.as_ref(),
                state.error.as_deref(),
                state.can_set_auto_run().then_some(state.settings.auto_run),
            );
            if shown.as_ref() != Some(&next) {
                item.apply(&next);
                shown = Some(next);
            }
        };
        refresh(state.read(cx));
        cx.observe(&state, move |state, cx| refresh(state.read(cx)))
            .detach();
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (state, open_window, cx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::sample_cli;

    #[test]
    fn running_shows_stage_and_allows_stop() {
        let status = sample_cli().status;
        let model = model(Some(&status), None, Some(false));
        assert_eq!(model.title, "◐");
        assert!(model.can_stop);
        assert!(model.lines[0].contains("만드는 중"));
        assert_eq!(&model.lines[1..], ["자동 실행 꺼짐"]);
    }

    #[test]
    fn idle_shows_next_run_and_cannot_stop() {
        let mut status = sample_cli().status;
        status.running = None;
        status.warnings.clear();
        status.engines.clear();
        status.next_run_due_at = Some("2026-12-06T19:00:00Z".into());
        let enabled = model(Some(&status), None, Some(true));
        assert_eq!(enabled.title, "○");
        assert!(!enabled.can_stop);
        let clock = local_clock("2026-12-06T19:00:00Z");
        assert_eq!(enabled.lines, [format!("쉬는 중 · 다음 실행 {clock}")]);
        assert_eq!(enabled.auto_run_action(), Some("자동 실행 끄기"));

        let disabled = model(Some(&status), None, Some(false));
        assert_eq!(disabled.lines, ["쉬는 중 · 자동 실행 꺼짐"]);
        assert_eq!(disabled.auto_run_action(), Some("자동 실행 켜기"));

        let unavailable = model(Some(&status), None, None);
        assert_eq!(unavailable.lines, ["쉬는 중"]);
        assert_eq!(unavailable.auto_run_action(), None);
    }

    #[test]
    fn enabled_without_a_next_run_still_shows_the_setting() {
        let model = model(None, None, Some(true));
        assert_eq!(model.lines, ["불러오는 중", "자동 실행 켜짐"]);
        assert_eq!(model.auto_run_action(), Some("자동 실행 끄기"));
    }

    #[test]
    fn warnings_win_over_waiting_and_error_counts() {
        let mut status = sample_cli().status;
        status.running = None;
        status.warnings = vec!["Codex 연결 끊김".into()];
        let model = model(Some(&status), Some("boom"), None);
        assert_eq!(model.title, "!");
        assert_eq!(model.lines[0], "경고 2");
        assert_eq!(model.lines[1], "Codex 연결 끊김");
        assert_eq!(
            super::model(None, Some("boom"), None).lines,
            ["불러오는 중"]
        );
    }

    #[test]
    fn unavailable_engine_means_waiting() {
        let mut status = sample_cli().status;
        status.running = None;
        status.warnings.clear();
        for engine in status.engines.values_mut() {
            engine.available = false;
        }
        assert_eq!(model(Some(&status), None, None).title, "⌛");
    }
}
