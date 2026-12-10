use std::time::Instant;

use papercast_service::{ServiceMessage, event::WorkerEvent};

#[derive(Debug, Default, PartialEq, Eq)]
pub enum RunState {
    #[default]
    Idle,
    Running {
        started: Instant,
        item: Option<String>,
        stage: Option<String>,
        pct: Option<u8>,
    },
    Failed {
        message: String,
        detail: String,
    },
    Stopped {
        reason: String,
        engine: Option<String>,
        resets_at: Option<String>,
    },
    Finished,
}

impl RunState {
    /// The outer option identifies active audio; the inner percent may not have arrived yet.
    pub fn audio_progress(&self, item_id: &str, stage: &str) -> Option<Option<u8>> {
        match self {
            Self::Running {
                item: Some(current_item),
                stage: Some(current_stage),
                pct,
                ..
            } if stage == "audio" && current_stage == stage && current_item == item_id => {
                Some(*pct)
            }
            _ => None,
        }
    }

    pub fn apply(&mut self, message: &ServiceMessage) {
        match message {
            ServiceMessage::Event(line) => match &line.event {
                WorkerEvent::Started { .. } => {
                    *self = Self::Running {
                        started: Instant::now(),
                        item: None,
                        stage: None,
                        pct: None,
                    };
                }
                WorkerEvent::Item { item, state, .. } => {
                    if let Self::Running {
                        item: current,
                        stage,
                        pct,
                        ..
                    } = self
                    {
                        *current = Some(item.clone());
                        if state == "started" {
                            *stage = None;
                            *pct = None;
                        }
                    }
                }
                WorkerEvent::Stage {
                    item,
                    stage,
                    state,
                    pct,
                    ..
                } => {
                    if let Self::Running {
                        item: current,
                        stage: current_stage,
                        pct: progress,
                        ..
                    } = self
                    {
                        *current = Some(item.clone());
                        // A terminal audio event has no percent, but audio is no longer preparing.
                        if stage == "audio" && state != "running" {
                            *current_stage = None;
                            *progress = None;
                        } else {
                            *current_stage = Some(stage.clone());
                            *progress = *pct;
                        }
                    }
                }
                WorkerEvent::Stopped {
                    reason,
                    engine,
                    resets_at,
                    ..
                } => {
                    *self = Self::Stopped {
                        reason: reason.clone(),
                        engine: Some(engine.clone()),
                        resets_at: resets_at.clone(),
                    };
                }
                WorkerEvent::Warning { .. }
                | WorkerEvent::Finished { .. }
                | WorkerEvent::Unknown(_) => {}
            },
            ServiceMessage::RunFinished(outcome) => {
                *self = if outcome.stopped_by_user {
                    Self::Stopped {
                        reason: "사용자가 중지".into(),
                        engine: None,
                        resets_at: None,
                    }
                } else if outcome.timed_out || outcome.killed {
                    Self::Failed {
                        message: if outcome.timed_out {
                            "실행 시간이 초과됐어요"
                        } else {
                            "실행이 강제 종료됐어요"
                        }
                        .into(),
                        detail: outcome.stderr_tail.clone(),
                    }
                } else {
                    match outcome.exit_code {
                        // The worker returns 5 for a quota stop and emits the reason before exiting.
                        Some(5) if matches!(self, Self::Stopped { .. }) => return,
                        Some(0) => Self::Finished,
                        _ => Self::Failed {
                            message: "실행에 실패했어요".into(),
                            detail: outcome.stderr_tail.clone(),
                        },
                    }
                };
            }
            ServiceMessage::SpawnFailed(error) => {
                *self = Self::Failed {
                    message: "실행을 시작하지 못했어요".into(),
                    detail: error.clone(),
                };
            }
            ServiceMessage::Busy => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papercast_service::{event::parse_line, worker::RunOutcome};

    fn event(fields: &str) -> ServiceMessage {
        let line = format!(r#"{{"v":1,"run_id":"test","ts":"now",{fields}}}"#);
        ServiceMessage::Event(parse_line(&line).unwrap())
    }

    #[test]
    fn audio_progress_belongs_to_the_active_audio_stage_and_item() {
        let mut state = RunState::Idle;
        assert_eq!(state.audio_progress("paper", "audio"), None);
        state.apply(&event(
            r#""event":"started","trigger":"app","mode":"tick","pid":1"#,
        ));
        state.apply(&event(
            r#""event":"stage","item":"paper","stage":"review","state":"running","pct":40"#,
        ));
        assert_eq!(state.audio_progress("paper", "audio"), None);
        state.apply(&event(
            r#""event":"stage","item":"paper","stage":"audio","state":"running""#,
        ));
        assert_eq!(state.audio_progress("paper", "audio"), Some(None));
        assert_eq!(state.audio_progress("other", "audio"), None);
        assert_eq!(state.audio_progress("paper", "review"), None);
        state.apply(&event(
            r#""event":"stage","item":"paper","stage":"audio","state":"running","pct":40"#,
        ));
        assert_eq!(state.audio_progress("paper", "audio"), Some(Some(40)));
        state.apply(&event(
            r#""event":"stage","item":"paper","stage":"audio","state":"done""#,
        ));
        assert_eq!(state.audio_progress("paper", "audio"), None);
    }

    #[test]
    fn tracks_item_stage_and_progress_until_the_process_exits() {
        let mut state = RunState::default();
        state.apply(&event(
            r#""event":"started","trigger":"app","mode":"tick","pid":1"#,
        ));
        assert!(matches!(
            state,
            RunState::Running {
                item: None,
                stage: None,
                pct: None,
                ..
            }
        ));
        state.apply(&event(r#""event":"item","item":"paper","state":"started""#));
        assert!(
            matches!(state, RunState::Running { ref item, .. } if item.as_deref() == Some("paper"))
        );
        state.apply(&event(
            r#""event":"stage","item":"paper","stage":"review","state":"running","pct":40"#,
        ));
        assert!(
            matches!(state, RunState::Running { ref stage, pct: Some(40), .. } if stage.as_deref() == Some("review"))
        );
        state.apply(&event(
            r#""event":"stage","item":"paper","stage":"script","state":"running""#,
        ));
        assert!(
            matches!(state, RunState::Running { ref stage, pct: None, .. } if stage.as_deref() == Some("script"))
        );
        state.apply(&event(r#""event":"item","item":"next","state":"started""#));
        for message in [
            event(r#""event":"warning","code":"test","message":"warning""#),
            event(r#""event":"future""#),
            event(r#""event":"finished","exit_code":0,"summary":{}"#),
            ServiceMessage::Busy,
        ] {
            state.apply(&message);
            assert!(matches!(
                state,
                RunState::Running { ref item, stage: None, pct: None, .. } if item.as_deref() == Some("next")
            ));
        }
        state.apply(&ServiceMessage::RunFinished(RunOutcome {
            exit_code: Some(0),
            ..RunOutcome::default()
        }));
        assert_eq!(state, RunState::Finished);
    }

    #[test]
    fn remembers_the_quota_stop_and_prefers_an_explicit_user_stop() {
        let mut state = RunState::Idle;
        state.apply(&event(r#""event":"stopped","reason":"usage_low","engine":"claude","remaining_pct":10,"threshold_pct":15,"resets_at":"later""#));
        state.apply(&ServiceMessage::RunFinished(RunOutcome {
            exit_code: Some(5),
            ..RunOutcome::default()
        }));
        assert_eq!(
            state,
            RunState::Stopped {
                reason: "usage_low".into(),
                engine: Some("claude".into()),
                resets_at: Some("later".into()),
            }
        );
        state.apply(&ServiceMessage::RunFinished(RunOutcome {
            exit_code: Some(0),
            killed: true,
            stopped_by_user: true,
            ..RunOutcome::default()
        }));
        assert_eq!(
            state,
            RunState::Stopped {
                reason: "사용자가 중지".into(),
                engine: None,
                resets_at: None,
            }
        );
    }

    #[test]
    fn reports_exit_failures_timeouts_kills_and_spawn_errors() {
        let mut state = RunState::Idle;
        for (exit_code, timed_out, killed, message) in [
            (Some(1), false, false, "실행에 실패했어요"),
            (None, false, false, "실행에 실패했어요"),
            (Some(0), true, true, "실행 시간이 초과됐어요"),
            (None, false, true, "실행이 강제 종료됐어요"),
        ] {
            state.apply(&ServiceMessage::RunFinished(RunOutcome {
                exit_code,
                timed_out,
                killed,
                stderr_tail: "last line".into(),
                ..RunOutcome::default()
            }));
            assert_eq!(
                state,
                RunState::Failed {
                    message: message.into(),
                    detail: "last line".into()
                }
            );
        }
        state.apply(&ServiceMessage::SpawnFailed("missing file".into()));
        assert_eq!(
            state,
            RunState::Failed {
                message: "실행을 시작하지 못했어요".into(),
                detail: "missing file".into(),
            }
        );
    }
}
