//! App-wide state shared by every screen. Screens read the fields, and change data through
//! `with_cli`, which runs `papercast-cli` off the UI thread and hands the result back.
// slot: the queue, top bar, library and settings screens (pc-xmi.8 to .11) use the rest.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::Context;
use papercast_service::{
    cli::{Cli, Error, Item, ListOptions, ProcessCli, Result, Status},
    event::EventLine,
};

use crate::{notify, sample::sample_cli, settings::Settings, theme::Theme};

const MAX_EVENTS: usize = 200;
const REFRESH_EVERY: Duration = Duration::from_secs(5);

type CliSlot = Box<dyn Cli + Send>;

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
    refreshing: bool,
    cli: Arc<Mutex<CliSlot>>,
}

/// The CLI the app starts with: sample data on request, otherwise the real binary.
fn choose_cli() -> (CliSlot, DataSource) {
    if std::env::var("PAPERCAST_DATA").is_ok_and(|value| value == "sample") {
        return (Box::new(sample_cli()), DataSource::Sample);
    }
    let cli = ProcessCli {
        binary: std::env::var_os("PAPERCAST_CLI")
            .map_or_else(|| "papercast-cli".into(), Into::into),
        home: std::env::var_os("PAPERCAST_HOME").map(PathBuf::from),
    };
    (Box::new(cli), DataSource::Real)
}

/// Swaps in sample data when the CLI cannot be run at all; returns whether it did.
/// A CLI that runs but reports an error is kept (the screens show that error).
fn fall_back_if_missing(slot: &mut CliSlot) -> bool {
    let missing = matches!(slot.status(), Err(Error::Io(_)));
    if missing {
        *slot = Box::new(sample_cli());
    }
    missing
}

fn snapshot(cli: &mut dyn Cli) -> Result<(Vec<Item>, Status)> {
    Ok((cli.list(&ListOptions::default())?, cli.status()?))
}

impl AppState {
    pub fn new(settings: Settings, cx: &mut Context<Self>) -> Self {
        let (cli, source) = choose_cli();
        let state = Self {
            items: Vec::new(),
            status: None,
            events: VecDeque::new(),
            error: None,
            settings,
            source,
            refreshing: false,
            cli: Arc::new(Mutex::new(cli)),
        };
        // The window opens first; probing the CLI and loading settings happen in the background.
        state.with_slot(
            cx,
            |slot| {
                let fell_back = fall_back_if_missing(slot);
                (fell_back, Settings::load(&mut **slot))
            },
            |this, (fell_back, loaded), cx| {
                if fell_back {
                    this.source = DataSource::Sample;
                }
                if loaded != this.settings {
                    this.settings = loaded;
                    Theme::set(cx, loaded.palette, loaded.mode);
                }
                this.refresh(cx);
                cx.notify();
            },
        );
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

    /// Reads the queue and status in the background; skipped while a refresh is still running.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.refreshing {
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
        job: impl FnOnce(&mut dyn Cli) -> R + Send + 'static,
        done: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
    ) {
        self.with_slot(cx, move |slot| job(&mut **slot), done);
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
            refreshing: false,
            cli: Arc::new(Mutex::new(Box::new(FakeCli::default()))),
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
    fn missing_binary_falls_back_to_sample_but_cli_errors_do_not() {
        let mut slot: CliSlot = Box::new(ProcessCli {
            binary: "/nonexistent/papercast-cli".into(),
            home: None,
        });
        assert!(fall_back_if_missing(&mut slot));
        assert_eq!(slot.list(&ListOptions::default()).unwrap().len(), 6);
        assert!(!fall_back_if_missing(&mut slot));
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
