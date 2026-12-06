//! App-wide state shared by every screen. Screens read the fields, and change data through
//! `with_cli`, which runs `papercast-cli` off the UI thread and hands the result back.
// slot: the queue, top bar, library and settings screens (pc-xmi.8 to .11) use the rest.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::Context;
use papercast_service::{
    cli::{Cli, Error, Item, ListOptions, ProcessCli, Result, Status},
    event::EventLine,
    locate::{AppConfig, Discovery, SearchPaths, is_usable},
};

use crate::{notify, sample::sample_cli, settings::Settings, theme::Theme};

const MAX_EVENTS: usize = 200;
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
    refreshing: bool,
    cli: Arc<Mutex<CliSlot>>,
}

fn app_config_path(home: Option<&Path>) -> Option<PathBuf> {
    Some(home?.join("Library/Application Support/PapercastApp/app.json"))
}

fn choose_cli(
    source: DataSource,
    locate: impl FnOnce() -> Discovery,
) -> std::result::Result<Box<dyn Cli + Send>, CliMissing> {
    if source == DataSource::Sample {
        return Ok(Box::new(sample_cli()));
    }
    match locate() {
        Discovery::Located { path } => Ok(Box::new(ProcessCli {
            binary: path,
            home: std::env::var_os("PAPERCAST_HOME").map(PathBuf::from),
        })),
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
            refreshing: false,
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
                        Ok(mut cli) => {
                            let loaded = Settings::load(&mut *cli);
                            *slot = Some(cli);
                            Ok(loaded)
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
        chosen: std::result::Result<Settings, CliMissing>,
        cx: &mut Context<Self>,
    ) {
        match chosen {
            Ok(loaded) => {
                self.cli_missing = None;
                self.error = None;
                if loaded != self.settings {
                    self.settings = loaded;
                    Theme::set(cx, loaded.palette, loaded.mode);
                }
                self.refresh(cx);
            }
            Err(missing) => self.mark_cli_missing(missing),
        }
    }

    fn mark_cli_missing(&mut self, missing: CliMissing) {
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

    /// Reads the queue and status in the background; skipped while a refresh is still running.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.refreshing || self.finding_cli || self.cli_missing.is_some() {
            return;
        }
        self.refreshing = true;
        self.with_cli(
            cx,
            |cli| snapshot(cli),
            |this, result, cx| {
                this.refreshing = false;
                this.apply_snapshot(result);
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
        self.with_cli(
            cx,
            move |cli| settings.save(cli),
            |this, saved, cx| {
                if let Err(error) = saved {
                    this.error = Some(error.to_string());
                    cx.notify();
                }
            },
        );
    }

    /// For the top bar to feed worker events in; callers notify.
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
    use papercast_service::{cli::FakeCli, event::WorkerEvent};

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
            refreshing: false,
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
        assert_eq!(state.cli_missing.unwrap().tried, tried);
        assert_eq!(state.error.as_deref(), Some(CLI_MISSING_MESSAGE));
        assert!(state.items.is_empty() && state.status.is_none());
    }

    #[test]
    fn explicit_sample_mode_skips_discovery() {
        let mut cli = choose_cli(DataSource::Sample, || panic!("Unexpected discovery"))
            .ok()
            .unwrap();
        assert_eq!(cli.list(&ListOptions::default()).unwrap().len(), 6);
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
