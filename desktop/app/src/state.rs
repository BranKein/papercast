//! App-wide state shared by every screen. Screens read the fields, and change data through
//! `with_cli`, which runs `papercast-cli` off the UI thread and hands the result back.
// slot: the queue, top bar, library and settings screens (pc-xmi.8 to .11) use the rest.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use gpui::{Context, Task};
use papercast_service::{
    Service, ServiceMessage,
    cli::{Cli, Error, Item, ListOptions, ProcessCli, Result, Status, Target},
    event::{EventLine, WorkerEvent},
    locate::{AppConfig, Discovery, SearchPaths, is_usable},
    scheduler::DEFAULT_INTERVAL,
    time::parse_utc,
    worker::WorkerConfig,
};

use crate::{notify, run::RunState, sample::sample_cli, settings::Settings, theme::Theme};

const MAX_EVENTS: usize = 200;
const RUN_POLL_EVERY: Duration = Duration::from_millis(150);
const REFRESH_EVERY: Duration = Duration::from_secs(5);

type CliSlot = Option<Box<dyn Cli + Send>>;

pub const CLI_MISSING_MESSAGE: &str = "papercast-cli를 찾을 수 없어요";

pub struct CliMissing {
    pub tried: Vec<PathBuf>,
    pub selection_error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataSource {
    Real,
    Sample,
}

pub struct AppState {
    pub items: Vec<Item>,
    pub status: Option<Status>,
    /// Newest last; the oldest are dropped past `MAX_EVENTS`.
    pub events: VecDeque<EventLine>,
    /// Message of the last failed refresh; `None` once a refresh works.
    pub error: Option<String>,
    pub settings: Settings,
    pub source: DataSource,
    pub cli_missing: Option<CliMissing>,
    pub finding_cli: bool,
    pub run: RunState,
    pub run_notice: Option<&'static str>,
    cli_path: Option<PathBuf>,
    service: Option<Service>,
    run_messages: Option<Task<()>>,
    run_requested: bool,
    refreshing: bool,
    refresh_pending: bool,
    auto_run_pending: bool,
    saving_settings: bool,
    cli: Arc<Mutex<CliSlot>>,
}

fn app_config_path(home: Option<&Path>) -> Option<PathBuf> {
    Some(home?.join("Library/Application Support/PapercastApp/app.json"))
}

fn choose_cli(
    source: DataSource,
    locate: impl FnOnce() -> Discovery,
) -> std::result::Result<(Box<dyn Cli + Send>, Option<PathBuf>), CliMissing> {
    if source == DataSource::Sample {
        return Ok((Box::new(sample_cli()), None));
    }
    match locate() {
        Discovery::Located { path } => Ok((
            Box::new(ProcessCli {
                binary: path.clone(),
                home: std::env::var_os("PAPERCAST_HOME").map(PathBuf::from),
            }),
            Some(path),
        )),
        Discovery::NotFound { tried } => Err(CliMissing {
            tried,
            selection_error: None,
        }),
    }
}

fn snapshot(cli: &mut dyn Cli) -> Result<(Vec<Item>, Status)> {
    Ok((cli.list(&ListOptions::default())?, cli.status()?))
}

impl AppState {
    pub fn new(settings: Settings, cx: &mut Context<Self>) -> Self {
        let mut state = Self {
            source: if std::env::var("PAPERCAST_DATA").is_ok_and(|value| value == "sample") {
                DataSource::Sample
            } else {
                DataSource::Real
            },
            items: Vec::new(),
            status: None,
            events: VecDeque::new(),
            error: None,
            settings,
            cli_missing: None,
            finding_cli: false,
            run: RunState::Idle,
            run_notice: None,
            cli_path: None,
            service: None,
            run_messages: None,
            run_requested: false,
            refreshing: false,
            refresh_pending: false,
            auto_run_pending: false,
            saving_settings: false,
            cli: Arc::new(Mutex::new(None)),
        };
        state.find_cli(None, cx);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH_EVERY).await;
                if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        state
    }

    pub fn find_cli(&mut self, selected: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.finding_cli {
            return;
        }
        self.finding_cli = true;
        let source = self.source;
        if let Some(missing) = &mut self.cli_missing {
            missing.selection_error = None;
        }
        cx.notify();
        self.with_slot(
            cx,
            move |slot| {
                let paths = SearchPaths::from_env();
                let config_path = app_config_path(paths.home.as_deref());
                if let Some(path) = selected {
                    if !is_usable(&path) {
                        return Err(format!(
                            "선택한 파일을 실행할 수 없어요. {}",
                            path.display()
                        ));
                    }
                    let Some(file) = &config_path else {
                        return Err("CLI 위치를 저장할 폴더를 찾을 수 없어요.".to_owned());
                    };
                    AppConfig {
                        cli_path: Some(path),
                    }
                    .write(file)
                    .map_err(|error| format!("CLI 위치를 저장하지 못했어요. {error}"))?;
                }
                Ok(
                    match choose_cli(source, || {
                        let config = config_path
                            .as_deref()
                            .map(AppConfig::read)
                            .unwrap_or_default();
                        paths.locate(&config)
                    }) {
                        Ok((mut cli, path)) => {
                            let loaded = Settings::load(&mut *cli);
                            *slot = Some(cli);
                            Ok((loaded, path))
                        }
                        Err(missing) => {
                            *slot = None;
                            Err(missing)
                        }
                    },
                )
            },
            |this, result, cx| {
                this.finding_cli = false;
                match result {
                    Ok(chosen) => this.apply_cli(chosen, cx),
                    Err(message) => this.cli_selection_failed(message),
                }
                cx.notify();
            },
        );
    }

    fn apply_cli(
        &mut self,
        chosen: std::result::Result<(Settings, Option<PathBuf>), CliMissing>,
        cx: &mut Context<Self>,
    ) {
        match chosen {
            Ok((loaded, path)) => {
                self.cli_path = path;
                if let Some(rx) = self.replace_service() {
                    self.run_messages = Some(cx.spawn(async move |this, cx| {
                        loop {
                            cx.background_executor().timer(RUN_POLL_EVERY).await;
                            let result = this.update(cx, |state, cx| {
                                let mut refresh = false;
                                while let Ok(message) = rx.try_recv() {
                                    refresh |= state.apply_run_message(message);
                                    cx.notify();
                                }
                                if refresh {
                                    state.refresh(cx);
                                }
                            });
                            if result.is_err() {
                                break;
                            }
                        }
                    }));
                }
                self.cli_missing = None;
                self.error = None;
                self.status = None;
                if loaded != self.settings {
                    self.settings = loaded;
                    Theme::set(cx, loaded.palette, loaded.mode);
                }
                self.auto_run_pending = loaded.auto_run && self.service.is_some();
                self.refresh(cx);
            }
            Err(missing) => self.mark_cli_missing(missing),
        }
    }

    fn mark_cli_missing(&mut self, missing: CliMissing) {
        self.cli_path = None;
        self.replace_service();
        self.items.clear();
        self.status = None;
        self.error = Some(CLI_MISSING_MESSAGE.into());
        self.cli_missing = Some(missing);
    }

    pub fn cli_selection_failed(&mut self, message: String) {
        if let Some(missing) = &mut self.cli_missing {
            missing.selection_error = Some(message);
        }
    }

    fn replace_service(&mut self) -> Option<mpsc::Receiver<ServiceMessage>> {
        self.shutdown_service();
        self.run = RunState::Idle;
        self.run_notice = None;
        self.run_requested = false;
        if self.source == DataSource::Sample {
            return None;
        }
        let program = self.cli_path.clone()?;
        let (tx, rx) = mpsc::channel();
        let config = WorkerConfig {
            program,
            home: std::env::var_os("PAPERCAST_HOME").map(PathBuf::from),
            ..WorkerConfig::default()
        };
        self.service = Some(Service::start_paused(config, DEFAULT_INTERVAL, tx));
        Some(rx)
    }

    pub fn shutdown_service(&mut self) {
        self.auto_run_pending = false;
        self.run_messages.take();
        if let Some(mut service) = self.service.take() {
            service.shutdown();
        }
    }

    pub fn can_set_auto_run(&self) -> bool {
        self.service.is_some() && !self.finding_cli
    }

    pub fn set_auto_run(&mut self, on: bool, cx: &mut Context<Self>) {
        if !self.can_set_auto_run() || on == self.settings.auto_run {
            return;
        }
        self.auto_run_pending = false;
        self.apply_auto_run(on);
        self.update_settings(
            Settings {
                auto_run: on,
                ..self.settings
            },
            cx,
        );
    }

    fn apply_auto_run(&self, on: bool) {
        if let Some(service) = &self.service {
            if on {
                let last_started = self
                    .status
                    .as_ref()
                    .and_then(|status| status.next_run_due_at.as_deref())
                    .and_then(parse_utc)
                    .and_then(|due| due.checked_sub(DEFAULT_INTERVAL));
                service.resume_after(last_started);
            } else {
                service.pause();
            }
        }
    }

    pub fn can_run(&self) -> bool {
        self.service.is_some()
            && !self.finding_cli
            && !self.run_requested
            && self
                .status
                .as_ref()
                .is_none_or(|status| status.running.is_none())
    }

    pub fn can_stop(&self) -> bool {
        self.service.is_some() && self.run_requested
    }

    pub fn run_now(&mut self, cx: &mut Context<Self>) {
        self.request_run(Service::run_now, cx);
    }

    pub fn run_item(&mut self, item: String, until: Target, cx: &mut Context<Self>) {
        let until = match until {
            Target::Review => "review",
            Target::Script => "script",
            Target::Audio => "audio",
        };
        self.request_run(move |service| service.run_item(item, until.into()), cx);
    }

    fn request_run(&mut self, send: impl FnOnce(&Service), cx: &mut Context<Self>) {
        if self.can_run()
            && let Some(service) = &self.service
        {
            send(service);
            self.run_requested = true;
            self.run_notice = None;
            self.run = RunState::Idle;
            cx.notify();
        }
    }

    pub fn stop_run(&mut self, cx: &mut Context<Self>) {
        if self.can_stop()
            && self.run_notice.is_none()
            && let Some(service) = &self.service
        {
            service.stop_current();
            self.run_notice = Some("중지하는 중이에요");
            cx.notify();
        }
    }

    fn apply_run_message(&mut self, message: ServiceMessage) -> bool {
        self.run.apply(&message);
        match message {
            ServiceMessage::Event(line) => {
                let refresh = matches!(
                    line.event,
                    WorkerEvent::Item { .. }
                        | WorkerEvent::Stage { .. }
                        | WorkerEvent::Finished { .. }
                );
                self.push_event(line);
                refresh
            }
            ServiceMessage::RunFinished(_)
            | ServiceMessage::SpawnFailed(_)
            | ServiceMessage::Busy => {
                self.run_requested = false;
                self.run_notice = matches!(message, ServiceMessage::Busy)
                    .then_some("이미 다른 실행이 돌고 있어요");
                !matches!(message, ServiceMessage::SpawnFailed(_))
            }
        }
    }

    /// Reads the queue and status in the background, coalescing overlapping requests.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.finding_cli || self.cli_missing.is_some() {
            return;
        }
        if self.refreshing {
            self.refresh_pending = true;
            return;
        }
        self.refresh_pending = false;
        self.refreshing = true;
        let resume_auto_run = self.auto_run_pending;
        self.with_cli(
            cx,
            |cli| snapshot(cli),
            move |this, result, cx| {
                this.refreshing = false;
                if !this.finding_cli && this.cli_missing.is_none() {
                    this.apply_snapshot(result);
                    if resume_auto_run && std::mem::take(&mut this.auto_run_pending) {
                        this.apply_auto_run(true);
                    }
                }
                if this.refresh_pending {
                    this.refresh(cx);
                }
                cx.notify();
            },
        );
    }

    fn apply_snapshot(&mut self, result: Result<(Vec<Item>, Status)>) {
        match result {
            Ok((items, status)) => {
                if self.source == DataSource::Real {
                    for notice in notify::notices(&self.items, &items) {
                        notify::send(&notice);
                    }
                }
                self.items = items;
                self.status = Some(status);
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    /// Runs `job` on a background thread with the CLI, then `done` on the UI thread.
    /// Calls are serialized: a second job waits for the first.
    pub fn with_cli<R: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        job: impl FnOnce(&mut dyn Cli) -> Result<R> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<R>, &mut Context<Self>) + 'static,
    ) {
        self.with_slot(
            cx,
            move |slot| match slot.as_deref_mut() {
                Some(cli) => job(cli),
                None => Err(Error::Protocol(CLI_MISSING_MESSAGE.into())),
            },
            done,
        );
    }

    fn with_slot<R: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        job: impl FnOnce(&mut CliSlot) -> R + Send + 'static,
        done: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
    ) {
        let cli = self.cli.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    // A panicked earlier job must not wedge every later call.
                    let mut slot = cli.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    job(&mut slot)
                })
                .await;
            this.update(cx, |this, cx| done(this, result, cx)).ok();
        })
        .detach();
    }

    /// Applies the settings right away (theme included) and saves them in the background.
    pub fn update_settings(&mut self, settings: Settings, cx: &mut Context<Self>) {
        self.settings = settings;
        Theme::set(cx, settings.palette, settings.mode);
        cx.notify();
        if !self.saving_settings {
            self.save_settings(cx);
        }
    }

    fn save_settings(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings;
        self.saving_settings = true;
        self.with_cli(
            cx,
            move |cli| settings.save(cli),
            move |this, saved, cx| {
                this.saving_settings = false;
                if this.settings != settings {
                    this.save_settings(cx);
                } else if let Err(error) = saved {
                    this.error = Some(error.to_string());
                    cx.notify();
                }
            },
        );
    }

    /// Keeps a bounded history for the activity popover.
    pub fn push_event(&mut self, event: EventLine) {
        if self.events.len() == MAX_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    use papercast_service::cli::FakeCli;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new(body: &str) -> Self {
            let directory =
                std::env::temp_dir().join(format!("papercast-app-{}", std::process::id()));
            fs::create_dir(&directory).unwrap();
            let fixture = Self(directory);
            let program = fixture.program();
            fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(program, fs::Permissions::from_mode(0o700)).unwrap();
            fixture
        }

        fn program(&self) -> PathBuf {
            self.0.join("worker.sh")
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn paused_service_streams_manual_tick_and_item_outcomes_into_app_state() {
        let fixture = Fixture::new(
            r#"
            if [ "$1" = --home ]; then shift 2; fi
            printf '{"v":1,"ts":"start","run_id":"test","event":"started","trigger":"app","mode":"%s","pid":%s}\n' "$1" "$$"
            printf '{"v":1,"ts":"stage","run_id":"test","event":"stage","item":"paper","stage":"review","state":"running","pct":40}\n'
            case "$*" in
                "tick --trigger app --events jsonl")
                    printf '{"v":1,"ts":"finish","run_id":"test","event":"finished","exit_code":0,"summary":{}}\n'
                    ;;
                "run --item paper --until review --trigger app --events jsonl")
                    printf 'fake worker failure\n' >&2
                    exit 1
                    ;;
                "run --item wait --until review --trigger app --events jsonl")
                    exec /bin/sleep 30
                    ;;
                *) exit 99 ;;
            esac
        "#,
        );
        let mut state = state();
        state.source = DataSource::Real;
        state.cli_path = Some(fixture.program());
        assert!(!state.settings.auto_run);
        let rx = state.replace_service().unwrap();
        assert!(matches!(
            rx.recv_timeout(Duration::from_millis(200)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        assert!(state.can_run());

        for tick in [true, false] {
            let service = state.service.as_ref().unwrap();
            if tick {
                service.run_now();
            } else {
                service.run_item("paper".into(), "review".into());
            }
            state.run_requested = true;
            assert!(!state.can_run());
            while let Ok(message) = rx.recv_timeout(Duration::from_secs(3)) {
                let finished = matches!(message, ServiceMessage::RunFinished(_));
                state.apply_run_message(message);
                if finished {
                    break;
                }
            }
            if tick {
                assert_eq!(state.run, RunState::Finished);
                assert_eq!(state.events.len(), 3);
            } else {
                assert!(matches!(
                    state.run,
                    RunState::Failed { ref detail, .. } if detail.trim() == "fake worker failure"
                ));
                assert_eq!(state.events.len(), 5);
            }
            assert!(
                state
                    .events
                    .iter()
                    .any(|line| matches!(line.event, WorkerEvent::Stage { pct: Some(40), .. }))
            );
            assert!(state.can_run());
        }

        state.run_requested = true;
        state.apply_run_message(ServiceMessage::Busy);
        assert!(matches!(state.run, RunState::Failed { .. }));
        assert_eq!(state.run_notice, Some("이미 다른 실행이 돌고 있어요"));
        assert!(state.can_run());
        let start_waiting_worker = |service: &Service| {
            service.run_item("wait".into(), "review".into());
            let message = rx.recv_timeout(Duration::from_secs(3)).unwrap();
            match message {
                ServiceMessage::Event(EventLine {
                    event: WorkerEvent::Started { pid, .. },
                    ..
                }) => pid,
                other => panic!("Expected the worker to start, got {other:?}"),
            }
        };
        start_waiting_worker(state.service.as_ref().unwrap());
        state.service.as_ref().unwrap().stop_current();
        let stopped = (0..2)
            .map(|_| rx.recv_timeout(Duration::from_secs(3)).unwrap())
            .find(|message| matches!(message, ServiceMessage::RunFinished(_)))
            .unwrap();
        state.apply_run_message(stopped);
        assert!(matches!(state.run, RunState::Stopped { engine: None, .. }));

        let pid = start_waiting_worker(state.service.as_ref().unwrap());
        state.shutdown_service();
        assert!(!state.can_run());
        let alive = std::process::Command::new("/bin/kill")
            .args(["-0", &pid.to_string()])
            .output()
            .unwrap();
        assert!(!alive.status.success(), "Worker {pid} survived shutdown");
    }

    fn state() -> AppState {
        AppState {
            items: Vec::new(),
            status: None,
            events: VecDeque::new(),
            error: None,
            settings: Settings::default(),
            source: DataSource::Sample,
            cli_missing: None,
            finding_cli: false,
            run: RunState::Idle,
            run_notice: None,
            cli_path: None,
            service: None,
            run_messages: None,
            run_requested: false,
            refreshing: false,
            refresh_pending: false,
            auto_run_pending: false,
            saving_settings: false,
            cli: Arc::new(Mutex::new(Some(Box::new(FakeCli::default())))),
        }
    }

    #[test]
    fn snapshot_reads_items_and_status_from_sample_data() {
        let (items, status) = snapshot(&mut sample_cli()).unwrap();
        assert_eq!(items.len(), 6);
        assert_eq!(status.queue["failed"], 1);
        let mut state = state();
        state.error = Some("old".into());
        state.apply_snapshot(Ok((items, status)));
        assert_eq!(state.items.len(), 6);
        assert!(state.status.is_some() && state.error.is_none());
    }

    #[test]
    fn failed_refresh_keeps_old_data_and_records_the_error() {
        let mut state = state();
        state.apply_snapshot(snapshot(&mut sample_cli()));
        state.apply_snapshot(Err(Error::Protocol("boom".into())));
        assert_eq!(state.items.len(), 6);
        assert_eq!(state.error.as_deref(), Some("boom"));
    }

    #[test]
    fn missing_binary_keeps_real_mode_and_records_tried_paths() {
        let mut state = state();
        state.source = DataSource::Real;
        state.apply_snapshot(snapshot(&mut sample_cli()));
        let tried = vec![PathBuf::from("/nonexistent/papercast-cli")];
        let chosen = choose_cli(state.source, || Discovery::NotFound {
            tried: tried.clone(),
        });
        let Err(missing) = chosen else {
            panic!("Expected a missing CLI")
        };
        state.mark_cli_missing(missing);
        assert_eq!(state.source, DataSource::Real);
        assert_eq!(state.cli_missing.as_ref().unwrap().tried, tried);
        assert_eq!(state.error.as_deref(), Some(CLI_MISSING_MESSAGE));
        assert!(state.items.is_empty() && state.status.is_none());
        assert!(state.service.is_none() && !state.can_run());
        assert!(!state.can_set_auto_run());
    }

    #[test]
    fn explicit_sample_mode_skips_discovery() {
        let (mut cli, path) = choose_cli(DataSource::Sample, || panic!("Unexpected discovery"))
            .ok()
            .unwrap();
        assert_eq!(cli.list(&ListOptions::default()).unwrap().len(), 6);
        assert!(path.is_none());
        let mut state = state();
        state.cli_path = Some("/unused/papercast-cli".into());
        assert!(state.replace_service().is_none());
        assert!(state.service.is_none() && !state.can_run());
        assert!(!state.can_set_auto_run());
    }

    #[test]
    fn events_keep_only_the_newest_200() {
        let mut state = state();
        for n in 0..250 {
            state.push_event(EventLine {
                run_id: n.to_string(),
                ts: String::new(),
                event: WorkerEvent::Started {
                    trigger: "app".into(),
                    mode: "tick".into(),
                    pid: 0,
                },
            });
        }
        assert_eq!(state.events.len(), 200);
        assert_eq!(state.events[0].run_id, "50");
    }
}
