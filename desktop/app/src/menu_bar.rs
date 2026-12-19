//! The menu bar item (D10): a status symbol and a small menu that outlive the window.
//! The pure part (state to title, rows and commands) is here; the AppKit part is in
//! `native`. The design mockup draws the same rows in its window without an `NSStatusItem`.

#[cfg(target_os = "macos")]
mod native;

use gpui::{App, Entity};
use papercast_service::{cli::Status, time::local_clock};

use crate::state::AppState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    OpenWindow,
    ToggleAutoRun,
    TogglePlayback,
    SkipBack,
    SkipForward,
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
    pub playback: Option<PlaybackModel>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaybackModel {
    pub title: String,
    pub playing: bool,
}

impl PlaybackModel {
    fn toggle_action(&self) -> &'static str {
        if self.playing {
            "일시정지"
        } else {
            "재생"
        }
    }
}

/// One row of the menu, top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// A plain, greyed-out text line.
    Line(String),
    Action(&'static str, Command),
    Separator,
}

impl Model {
    /// The rows of the menu: status lines, the player, then window, auto run, stop, quit.
    pub fn entries(&self) -> Vec<Entry> {
        let mut entries: Vec<Entry> = self.lines.iter().cloned().map(Entry::Line).collect();
        if let Some(playback) = &self.playback {
            entries.push(Entry::Line(playback.title.clone()));
            entries.push(Entry::Action(
                playback.toggle_action(),
                Command::TogglePlayback,
            ));
            entries.push(Entry::Action("15초 뒤로", Command::SkipBack));
            entries.push(Entry::Action("15초 앞으로", Command::SkipForward));
        }
        entries.push(Entry::Separator);
        entries.push(Entry::Action("창 열기", Command::OpenWindow));
        if let Some(title) = self.auto_run_action() {
            entries.push(Entry::Action(title, Command::ToggleAutoRun));
        }
        if self.can_stop {
            entries.push(Entry::Action("중지", Command::Stop));
        }
        entries.push(Entry::Separator);
        entries.push(Entry::Action("종료", Command::Quit));
        entries
    }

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
pub fn model(
    status: Option<&Status>,
    error: Option<&str>,
    auto_run: Option<bool>,
    playback: Option<(&str, bool)>,
) -> Model {
    let playback = playback.map(|(title, playing)| {
        let mut chars = title.chars();
        let mut title: String = chars.by_ref().take(40).collect();
        if chars.next().is_some() {
            title.pop();
            title.push('…');
        }
        PlaybackModel { title, playing }
    });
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
            playback,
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
            playback,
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
            playback,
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
            playback,
        };
    }
    Model {
        title: "○",
        lines: vec![schedule.map_or("쉬는 중".into(), |schedule| {
            format!("쉬는 중 · {schedule}")
        })],
        auto_run,
        can_stop: false,
        playback,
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

/// The auto run switch the menu offers: only while the worker service can take it.
pub fn auto_run_shown(state: &AppState) -> Option<bool> {
    state.can_set_auto_run().then_some(state.settings.auto_run)
}

/// The menu for the app state and the shared player now, with `auto_run` as the switch.
pub fn current(state: &Entity<AppState>, auto_run: Option<bool>, cx: &App) -> Model {
    let state = state.read(cx);
    let player = cx.global::<crate::areas::mini_player::Handle>().0.read(cx);
    model(
        state.status.as_ref(),
        state.error.as_deref(),
        auto_run,
        player
            .title()
            .map(|title| (title, player.snapshot().playing)),
    )
}

/// Does what a menu row asks. `open_window` opens (or raises) the main window.
pub fn run(command: Command, state: &Entity<AppState>, open_window: fn(&mut App), cx: &mut App) {
    use crate::areas::mini_player::Handle;

    match command {
        Command::OpenWindow => open_window(cx),
        Command::Quit => cx.quit(),
        Command::ToggleAutoRun => state.update(cx, |state, cx| {
            state.set_auto_run(!state.settings.auto_run, cx);
        }),
        Command::TogglePlayback => {
            let player = cx.global::<Handle>().0.clone();
            player.update(cx, |player, cx| player.toggle(cx));
        }
        Command::SkipBack | Command::SkipForward => {
            let player = cx.global::<Handle>().0.clone();
            player.update(cx, |player, cx| {
                player.skip(command == Command::SkipForward, cx)
            });
        }
        Command::Stop => state.update(cx, |state, cx| {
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
    }
}

/// Puts the item in the menu bar and keeps it in step with the app and player.
/// `open_window` opens (or raises) the main window; the app keeps running without one.
pub fn install(state: Entity<AppState>, open_window: fn(&mut App), cx: &mut App) {
    #[cfg(target_os = "macos")]
    {
        use std::{cell::RefCell, rc::Rc};

        use crate::areas::mini_player::Handle;

        let app = cx.to_async();
        let target = state.clone();
        let item = native::StatusItem::new(move |command| {
            let target = target.clone();
            let inner = app.clone();
            // Deferred so it never runs inside a borrow of the app that is already open.
            let task = async move {
                inner.update(|cx| run(command, &target, open_window, cx));
            };
            app.foreground_executor().spawn(task).detach();
        });
        let Some(item) = item else { return };
        let player = cx.global::<Handle>().0.clone();
        let app_state = state.clone();
        let shown = RefCell::new(None);
        let refresh = Rc::new(move |cx: &App| {
            let next = current(&app_state, auto_run_shown(app_state.read(cx)), cx);
            let mut shown = shown.borrow_mut();
            if shown.as_ref() != Some(&next) {
                item.apply(&next);
                *shown = Some(next);
            }
        });
        refresh(cx);
        cx.observe(&state, {
            let refresh = refresh.clone();
            move |_, cx| refresh(cx)
        })
        .detach();
        cx.observe(&player, move |_, cx| refresh(cx)).detach();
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
        let model = model(Some(&status), None, Some(false), None);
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
        let enabled = model(Some(&status), None, Some(true), None);
        assert_eq!(enabled.title, "○");
        assert!(!enabled.can_stop);
        let clock = local_clock("2026-12-06T19:00:00Z");
        assert_eq!(enabled.lines, [format!("쉬는 중 · 다음 실행 {clock}")]);
        assert_eq!(enabled.auto_run_action(), Some("자동 실행 끄기"));

        let disabled = model(Some(&status), None, Some(false), None);
        assert_eq!(disabled.lines, ["쉬는 중 · 자동 실행 꺼짐"]);
        assert_eq!(disabled.auto_run_action(), Some("자동 실행 켜기"));

        let unavailable = model(Some(&status), None, None, None);
        assert_eq!(unavailable.lines, ["쉬는 중"]);
        assert_eq!(unavailable.auto_run_action(), None);
    }

    #[test]
    fn enabled_without_a_next_run_still_shows_the_setting() {
        let model = model(None, None, Some(true), None);
        assert_eq!(model.lines, ["불러오는 중", "자동 실행 켜짐"]);
        assert_eq!(model.auto_run_action(), Some("자동 실행 끄기"));
    }

    #[test]
    fn warnings_win_over_waiting_and_error_counts() {
        let mut status = sample_cli().status;
        status.running = None;
        status.warnings = vec!["Codex 연결 끊김".into()];
        let model = model(Some(&status), Some("boom"), None, None);
        assert_eq!(model.title, "!");
        assert_eq!(model.lines[0], "경고 2");
        assert_eq!(model.lines[1], "Codex 연결 끊김");
        assert_eq!(
            super::model(None, Some("boom"), None, None).lines,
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
        assert_eq!(model(Some(&status), None, None, None).title, "⌛");
    }

    #[test]
    fn playback_controls_follow_the_loaded_episode() {
        assert!(model(None, None, None, None).playback.is_none());

        let playing = model(None, None, None, Some(("논문 제목", true)));
        let paused = model(None, None, None, Some(("논문 제목", false)));
        assert_ne!(playing, paused);

        let playing = playing.playback.unwrap();
        assert_eq!(playing.title, "논문 제목");
        assert_eq!(playing.toggle_action(), "일시정지");
        assert_eq!(paused.playback.unwrap().toggle_action(), "재생");
    }

    #[test]
    fn long_playback_titles_fit_in_forty_characters() {
        let exact = "논".repeat(40);
        let playback = model(None, None, None, Some((&exact, true)))
            .playback
            .unwrap();
        assert_eq!(playback.title, exact);

        let long = "논".repeat(41);
        let playback = model(None, None, None, Some((&long, true)))
            .playback
            .unwrap();
        assert_eq!(playback.title, format!("{}…", "논".repeat(39)));
    }

    #[test]
    fn entries_follow_the_model_in_menu_order() {
        let mut status = sample_cli().status;
        let running = model(Some(&status), None, Some(true), Some(("논문 제목", true)));
        let entries = running.entries();
        assert_eq!(entries[0], Entry::Line(running.lines[0].clone()));
        assert!(entries.contains(&Entry::Line("논문 제목".into())));
        let actions: Vec<Command> = entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Action(_, command) => Some(*command),
                _ => None,
            })
            .collect();
        assert_eq!(
            actions,
            [
                Command::TogglePlayback,
                Command::SkipBack,
                Command::SkipForward,
                Command::OpenWindow,
                Command::ToggleAutoRun,
                Command::Stop,
                Command::Quit,
            ]
        );
        status.running = None;
        let idle = model(Some(&status), None, None, None).entries();
        assert_eq!(
            idle.iter()
                .filter(|entry| matches!(entry, Entry::Action(..)))
                .count(),
            2
        );
        assert_eq!(idle.last(), Some(&Entry::Action("종료", Command::Quit)));
    }

    #[test]
    fn unrelated_status_fields_do_not_change_the_menu() {
        let mut status = sample_cli().status;
        let playback = Some(("논문 제목", true));
        let before = model(Some(&status), None, Some(true), playback);
        status.queue.insert("queued".into(), 42);
        assert_eq!(before, model(Some(&status), None, Some(true), playback));
    }
}
