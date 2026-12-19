//! App-wide state shared by every screen. Screens read the fields, and change data through
//! `with_cli`, which runs `papercast-cli` off the UI thread and hands the result back.
// slot: the queue, top bar, library and settings screens (pc-xmi.8 to .11) use the rest.
#![allow(dead_code)]

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, SystemTime};
use std::{fs, io};

use std::rc::Rc;

use gpui::{App, BackgroundExecutor, Context, Task};
use papercast_service::{
    Service, ServiceMessage,
    cli::{
        Cli, Error, Item, ListOptions, Listening, ProcessCli, Remaining, Result, Status, Target,
    },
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
const USAGE_EVERY: Duration = Duration::from_secs(300);

type CliSlot = Option<Box<dyn Cli + Send>>;

fn call_cli<R>(slot: &mut CliSlot, job: impl FnOnce(&mut dyn Cli) -> Result<R>) -> Result<R> {
    match slot.as_deref_mut() {
        Some(cli) => job(cli),
        None => Err(Error::Protocol(CLI_MISSING_MESSAGE.into())),
    }
}

pub const CLI_MISSING_MESSAGE: &str = "papercast-cli를 찾을 수 없어요";

pub struct CliMissing {
    pub tried: Vec<PathBuf>,
    pub selection_error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataSource {
    Real,
    Sample,
    /// A given in-memory CLI (`from_cli`, the design mockup): screens work as with real
    /// data, while folders, phone login and notifications go only to installed stand-ins.
    Memory,
}

/// Makes the CLI handle for one phone call. Each call gets its own, so a cancel never waits
/// behind a connect that holds another; a new link means the earlier calls are stale.
pub trait PhoneLink {
    fn session(&self) -> Box<dyn Cli + Send>;
}

impl PhoneLink for ProcessCli {
    fn session(&self) -> Box<dyn Cli + Send> {
        Box::new(self.clone())
    }
}

/// Moves a `from_cli` state's data folder (`None` = the default one): the CLI over the new
/// folder, or the message to show. It must not update the `AppState` it is called from.
pub type ChangeDataHome =
    Rc<dyn Fn(Option<&Path>, &mut App) -> std::result::Result<Box<dyn Cli + Send>, String>>;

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
    pub has_custom_data_home: bool,
    service: Option<Service>,
    run_messages: Option<Task<()>>,
    run_requested: bool,
    refreshing: bool,
    refreshing_usage: bool,
    usage: BTreeMap<String, Remaining>,
    usage_cli: Arc<Mutex<CliSlot>>,
    process_cli: Option<Arc<ProcessCli>>,
    phone_link: Option<Arc<dyn PhoneLink>>,
    change_data_home: Option<ChangeDataHome>,
    refresh_pending: bool,
    auto_run_pending: bool,
    saving_settings: bool,
    cli: Arc<Mutex<CliSlot>>,
    /// Built by `from_cli`: no CLI discovery, files, dialogs or services.
    isolated: bool,
}

fn app_config_path(home: Option<&Path>) -> Option<PathBuf> {
    Some(crate::profile::app_dir(home?).join("app.json"))
}

fn effective_data_home(config: &AppConfig, environment: Option<PathBuf>) -> Option<PathBuf> {
    config.data_home.clone().or(environment)
}

fn prepare_data_home(path: &Path) -> io::Result<()> {
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "절대 경로로 저장 폴더를 선택해 주세요.",
        ));
    }
    fs::create_dir_all(path)
}

fn choose_cli(
    source: DataSource,
    home: Option<PathBuf>,
    locate: impl FnOnce() -> Discovery,
) -> std::result::Result<(Box<dyn Cli + Send>, Option<WorkerConfig>), CliMissing> {
    if source == DataSource::Sample {
        return Ok((Box::new(sample_cli()), None));
    }
    match locate() {
        Discovery::Located { path } => Ok((
            Box::new(ProcessCli {
                binary: path.clone(),
                home: home.clone(),
            }),
            Some(WorkerConfig {
                program: path,
                home,
                ..WorkerConfig::default()
            }),
        )),
        Discovery::NotFound { tried } => Err(CliMissing {
            tried,
            selection_error: None,
        }),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemDisplay<'a> {
    Running { stage: &'a str, last: bool },
    Queued,
    Failed,
    Finished,
}

pub(crate) fn item_display<'a>(
    item: &'a Item,
    run: &'a RunState,
    external_run: bool,
) -> ItemDisplay<'a> {
    const STAGES: [&str; 4] = ["fetch", "review", "script", "audio"];
    let target = match item.target {
        Target::Review => 1,
        Target::Script => 2,
        Target::Audio => 3,
    };
    let active_stage = match run {
        RunState::Running {
            item: current,
            stage,
            ..
        } => stage.as_deref().filter(|key| {
            current.as_deref() == Some(&item.id)
                && item
                    .stages
                    .get(*key)
                    .is_none_or(|stage| stage.state != "done")
        }),
        _ if external_run => STAGES.into_iter().find(|key| {
            item.stages
                .get(*key)
                .is_some_and(|stage| stage.state == "running")
        }),
        _ => None,
    };
    if let Some(stage) = active_stage {
        return ItemDisplay::Running {
            stage,
            last: STAGES[target..].contains(&stage),
        };
    }
    if item
        .stages
        .get(STAGES[target])
        .is_some_and(|stage| stage.state == "done")
    {
        return ItemDisplay::Finished;
    }
    match item.status.as_str() {
        "ready" | "done" => ItemDisplay::Finished,
        "failed" => ItemDisplay::Failed,
        _ => ItemDisplay::Queued,
    }
}

/// A stopped worker can leave a stage marked `running` in the database.
fn settle(items: &mut [Item], run: &RunState, external_run: bool) {
    for item in items {
        let running = matches!(
            item_display(item, run, external_run),
            ItemDisplay::Running { .. }
        );
        if !running {
            for stage in item
                .stages
                .values_mut()
                .filter(|stage| stage.state == "running")
            {
                stage.state = "pending".into();
            }
        }
        if matches!(item.status.as_str(), "queued" | "in_progress") {
            item.status = if running { "in_progress" } else { "queued" }.into();
        }
    }
}

fn snapshot(cli: &mut dyn Cli) -> Result<(Vec<Item>, Status)> {
    Ok((cli.list(&ListOptions::default())?, cli.status()?))
}

fn listening_time(listening: Option<&Listening>) -> Option<SystemTime> {
    parse_utc(listening?.updated_at.as_deref()?)
}

impl AppState {
    pub fn new(settings: Settings, cx: &mut Context<Self>) -> Self {
        let source = if std::env::var("PAPERCAST_DATA").is_ok_and(|value| value == "sample") {
            DataSource::Sample
        } else {
            DataSource::Real
        };
        let mut state = Self::empty(source, settings);
        state.find_cli(None, cx);
        Self::refresh_periodically(cx);
        state
    }

    /// State over a given CLI (the design mockup's in-memory one). It reads no environment,
    /// app profile, keychain or files, and starts no worker service, so run, stop and auto
    /// run stay unavailable. `DataSource::Memory` sends no notifications; phone login and
    /// data folder changes stay off until `set_phone_link` and `set_change_data_home`.
    pub fn from_cli(settings: Settings, cli: Box<dyn Cli + Send>, cx: &mut Context<Self>) -> Self {
        let mut state = Self::empty(DataSource::Memory, settings);
        state.isolated = true;
        state.cli = Arc::new(Mutex::new(Some(cli)));
        state.refresh(cx);
        Self::refresh_periodically(cx);
        state
    }

    /// Swaps the CLI of a `from_cli` state (the mockup's data reset) and reads it again.
    /// Jobs already queued finish on the old CLI, and a refresh that read the old one is
    /// dropped, so nothing written before the swap reaches the new data.
    pub fn replace_cli(&mut self, cli: Box<dyn Cli + Send>, cx: &mut Context<Self>) {
        if self.isolated {
            self.cli = Arc::new(Mutex::new(Some(cli)));
            self.refresh(cx);
        }
    }

    /// The phone login calls of a `from_cli` state. Replacing it drops a pending login and
    /// any answer still coming from the earlier link.
    pub fn set_phone_link(&mut self, link: Option<Arc<dyn PhoneLink>>, cx: &mut Context<Self>) {
        if self.isolated {
            self.phone_link = link;
            cx.notify();
        }
    }

    /// Lets a `from_cli` state change its data folder through `change`.
    pub fn set_change_data_home(&mut self, change: Option<ChangeDataHome>) {
        if self.isolated {
            self.change_data_home = change;
        }
    }

    /// Whether file dialogs and CLI discovery must stay closed (see `from_cli`).
    pub fn isolated(&self) -> bool {
        self.isolated
    }

    fn empty(source: DataSource, settings: Settings) -> Self {
        Self {
            source,
            items: Vec::new(),
            status: None,
            events: VecDeque::new(),
            error: None,
            settings,
            cli_missing: None,
            finding_cli: false,
            run: RunState::Idle,
            run_notice: None,
            has_custom_data_home: false,
            service: None,
            run_messages: None,
            run_requested: false,
            refreshing: false,
            refreshing_usage: false,
            usage: BTreeMap::new(),
            usage_cli: Arc::new(Mutex::new(None)),
            process_cli: None,
            phone_link: None,
            change_data_home: None,
            refresh_pending: false,
            auto_run_pending: false,
            saving_settings: false,
            cli: Arc::new(Mutex::new(None)),
            isolated: false,
        }
    }

    fn refresh_periodically(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH_EVERY).await;
                if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(USAGE_EVERY).await;
                if this.update(cx, |this, cx| this.refresh_usage(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn find_cli(&mut self, selected: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.finding_cli || self.isolated {
            return;
        }
        self.finding_cli = true;
        let source = self.source;
        if let Some(missing) = &mut self.cli_missing {
            missing.selection_error = None;
        }
        cx.notify();
        Self::with_slot(
            self.cli.clone(),
            cx,
            move |slot| {
                let paths = SearchPaths::from_env();
                let config_path = app_config_path(paths.home.as_deref());
                let mut config = config_path
                    .as_deref()
                    .map(AppConfig::read)
                    .unwrap_or_default();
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
                    config.cli_path = Some(path);
                    config
                        .write(file)
                        .map_err(|error| format!("CLI 위치를 저장하지 못했어요. {error}"))?;
                }
                let home = effective_data_home(
                    &config,
                    std::env::var_os("PAPERCAST_HOME")
                        .filter(|value| !value.is_empty())
                        .map(PathBuf::from),
                )
                .or_else(|| crate::profile::default_data_home(paths.home.as_deref()));
                let chosen = match choose_cli(source, home, || paths.locate(&config)) {
                    Ok((mut cli, worker)) => {
                        let loaded = Settings::load(&mut *cli);
                        *slot = Some(cli);
                        Ok((loaded, worker))
                    }
                    Err(missing) => {
                        *slot = None;
                        Err(missing)
                    }
                };
                Ok((chosen, config.data_home.is_some()))
            },
            |this, result, cx| {
                this.finding_cli = false;
                match result {
                    Ok((chosen, has_custom_data_home)) => {
                        this.has_custom_data_home = has_custom_data_home;
                        this.apply_cli(chosen, cx);
                    }
                    Err(message) => this.cli_selection_failed(message),
                }
                cx.notify();
            },
        );
    }

    fn apply_cli(
        &mut self,
        chosen: std::result::Result<(Settings, Option<WorkerConfig>), CliMissing>,
        cx: &mut Context<Self>,
    ) {
        match chosen {
            Ok((loaded, worker)) => {
                self.process_cli = worker.as_ref().map(|worker| {
                    Arc::new(ProcessCli {
                        binary: worker.program.clone(),
                        home: worker.home.clone(),
                    })
                });
                // Slow usage reads must not hold the normal refresh/settings CLI lock.
                let usage_cli: CliSlot = if self.source == DataSource::Sample {
                    Some(Box::new(sample_cli()))
                } else {
                    self.process_cli
                        .as_deref()
                        .map(|cli| Box::new(cli.clone()) as Box<dyn Cli + Send>)
                };
                self.usage_cli = Arc::new(Mutex::new(usage_cli));
                self.usage.clear();
                if let Some(rx) = self.replace_service(worker) {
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
                self.refresh_usage(cx);
            }
            Err(missing) => self.mark_cli_missing(missing),
        }
    }

    fn mark_cli_missing(&mut self, missing: CliMissing) {
        self.replace_service(None);
        self.items.clear();
        self.status = None;
        self.usage.clear();
        self.usage_cli = Arc::new(Mutex::new(None));
        self.process_cli = None;
        self.error = Some(CLI_MISSING_MESSAGE.into());
        self.cli_missing = Some(missing);
    }

    pub fn cli_selection_failed(&mut self, message: String) {
        if let Some(missing) = &mut self.cli_missing {
            missing.selection_error = Some(message);
        }
    }

    fn replace_service(
        &mut self,
        config: Option<WorkerConfig>,
    ) -> Option<mpsc::Receiver<ServiceMessage>> {
        self.shutdown_service();
        self.run = RunState::Idle;
        self.run_notice = None;
        self.run_requested = false;
        if self.source != DataSource::Real {
            return None;
        }
        let config = config?;
        let (tx, rx) = mpsc::channel();
        self.service = Some(Service::start_paused(config, DEFAULT_INTERVAL, tx));
        Some(rx)
    }

    pub fn data_home(&self) -> Option<PathBuf> {
        self.status.as_ref().map(|status| status.home.clone())
    }

    pub fn can_change_data_home(&self) -> bool {
        (self.source == DataSource::Real
            || (self.source == DataSource::Memory && self.change_data_home.is_some()))
            && !self.finding_cli
            && !self.run_requested
            && self.run == RunState::Idle
            && self
                .status
                .as_ref()
                .is_none_or(|status| status.running.is_none())
    }

    pub fn set_data_home(&mut self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        if !self.can_change_data_home() {
            return;
        }
        if let Some(change) = self.change_data_home.clone() {
            match change(path.as_deref(), cx) {
                Ok(cli) => {
                    self.has_custom_data_home = path.is_some();
                    self.items.clear();
                    self.status = None;
                    self.events.clear();
                    // A new slot: writes and refreshes queued on the old folder are dropped.
                    self.cli = Arc::new(Mutex::new(Some(cli)));
                    self.refresh(cx);
                }
                Err(message) => self.error = Some(message),
            }
            cx.notify();
            return;
        }
        let result = (|| {
            let home = std::env::var_os("HOME").filter(|value| !value.is_empty());
            let file = app_config_path(home.as_deref().map(Path::new))
                .ok_or_else(|| "설정을 저장할 폴더를 찾을 수 없어요.".to_owned())?;
            if let Some(path) = &path {
                prepare_data_home(path).map_err(|error| {
                    format!("저장 폴더를 사용할 수 없어요. {} ({error})", path.display())
                })?;
            }
            let mut config = AppConfig::read(&file);
            config.data_home = path;
            config
                .write(&file)
                .map_err(|error| format!("저장 폴더 설정을 저장하지 못했어요. {error}"))
        })();
        if let Err(message) = result {
            self.error = Some(message);
            cx.notify();
            return;
        }
        self.shutdown_service();
        self.items.clear();
        self.status = None;
        self.events.clear();
        // Pending playback writes keep the old slot and its data folder.
        self.cli = Arc::new(Mutex::new(None));
        self.find_cli(None, cx);
    }

    pub fn open_data_home(&self, cx: &App) -> io::Result<()> {
        if self.source == DataSource::Memory {
            return match (crate::files::folder_opener(cx), self.data_home()) {
                (Some(open), Some(path)) => open(&path),
                _ => Ok(()),
            };
        }
        if self.source == DataSource::Real
            && !self.finding_cli
            && let Some(path) = self.data_home()
        {
            prepare_data_home(&path)?;
            std::process::Command::new("/usr/bin/open")
                .arg(path)
                .spawn()?;
        }
        Ok(())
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

    /// Google login can wait for five minutes without holding either shared CLI lock.
    pub fn phone_cli(&self) -> Option<Arc<dyn PhoneLink>> {
        if self.finding_cli {
            return None;
        }
        match self.source {
            DataSource::Real => self
                .process_cli
                .clone()
                .map(|cli| cli as Arc<dyn PhoneLink>),
            DataSource::Memory => self.phone_link.clone(),
            DataSource::Sample => None,
        }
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

    pub fn external_run(&self, status: &Status) -> bool {
        status.running.as_ref().is_some_and(|running| {
            self.events
                .back()
                .is_none_or(|line| line.run_id != running.run_id)
        })
    }

    pub fn item_display<'a>(&'a self, item: &'a Item) -> ItemDisplay<'a> {
        item_display(
            item,
            &self.run,
            self.status
                .as_ref()
                .is_some_and(|status| self.external_run(status)),
        )
    }

    pub fn active_stage(&self) -> Option<(&Item, &str, bool)> {
        self.items
            .iter()
            .find_map(|item| match self.item_display(item) {
                ItemDisplay::Running { stage, last } => Some((item, stage, last)),
                _ => None,
            })
    }

    pub fn run_now(&mut self, cx: &mut Context<Self>) {
        self.request_run(Service::run_now, cx);
    }

    pub fn run_item(&mut self, item: String, cx: &mut Context<Self>) {
        self.request_run(move |service| service.run_item(item, None), cx);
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
                        | WorkerEvent::Stopped { .. }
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
        let slot = self.cli.clone();
        self.with_cli(
            cx,
            |cli| snapshot(cli),
            move |this, result, cx| {
                this.refreshing = false;
                if !Arc::ptr_eq(&slot, &this.cli) {
                    this.refresh_pending = true;
                } else if !this.finding_cli && this.cli_missing.is_none() {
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

    fn begin_usage_refresh(&mut self) -> bool {
        if self.finding_cli
            || self.cli_missing.is_some()
            || self.refreshing_usage
            || !self.usage_cli.try_lock().is_ok_and(|slot| slot.is_some())
        {
            return false;
        }
        self.refreshing_usage = true;
        true
    }

    fn refresh_usage(&mut self, cx: &mut Context<Self>) {
        if !self.begin_usage_refresh() {
            return;
        }
        let slot = self.usage_cli.clone();
        Self::with_cli_slot(
            slot.clone(),
            cx,
            |cli| cli.status_with_usage(),
            move |this, result, cx| {
                this.refreshing_usage = false;
                if Arc::ptr_eq(&slot, &this.usage_cli) && !this.finding_cli {
                    this.apply_usage(result);
                    cx.notify();
                } else if !Arc::ptr_eq(&slot, &this.usage_cli) {
                    this.refresh_usage(cx);
                }
            },
        );
    }

    fn apply_usage(&mut self, result: Result<Status>) {
        if let Ok(status) = result {
            let logins: BTreeMap<_, _> = status
                .engines
                .iter()
                .filter_map(|(name, engine)| Some((name.clone(), engine.logged_in?)))
                .collect();
            self.usage = status
                .engines
                .into_iter()
                .filter_map(|(name, engine)| engine.remaining.map(|remaining| (name, remaining)))
                .collect();
            if let Some(status) = &mut self.status {
                let before = status.engines.clone();
                for (name, engine) in &mut status.engines {
                    engine.remaining = self.usage.get(name).cloned();
                    if let Some(login) = logins.get(name) {
                        engine.logged_in = Some(*login);
                    }
                }
                if self.source == DataSource::Real {
                    for notice in notify::engine_notices(&before, &status.engines) {
                        notify::send(&notice);
                    }
                }
            }
        }
    }

    fn apply_snapshot(&mut self, result: Result<(Vec<Item>, Status)>) {
        match result {
            Ok((mut items, mut status)) => {
                for (name, engine) in &mut status.engines {
                    if engine.remaining.is_none() {
                        engine.remaining = self.usage.get(name).cloned();
                    }
                    if engine.logged_in.is_none() {
                        engine.logged_in = self
                            .status
                            .as_ref()
                            .and_then(|old| old.engines.get(name)?.logged_in);
                    }
                }
                settle(&mut items, &self.run, self.external_run(&status));
                if self.source == DataSource::Real {
                    for notice in notify::notices(&self.items, &items) {
                        notify::send(&notice);
                    }
                    if let Some(old) = &self.status {
                        for notice in notify::engine_notices(&old.engines, &status.engines) {
                            notify::send(&notice);
                        }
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
        Self::with_cli_slot(self.cli.clone(), cx, job, done);
    }

    /// The quit hook can await this job without a foreground completion callback.
    pub fn start_cli_task<R: Send + 'static>(
        &self,
        cx: &App,
        job: impl FnOnce(&mut dyn Cli) -> Result<R> + Send + 'static,
    ) -> Task<Result<R>> {
        Self::start_slot_task(self.cli.clone(), cx.background_executor(), move |slot| {
            call_cli(slot, job)
        })
    }

    pub fn apply_listening(&mut self, saved: Vec<Item>, cx: &mut Context<Self>) {
        if self.finding_cli || saved.is_empty() {
            return;
        }
        for update in saved {
            if let Some(item) = self.items.iter_mut().find(|item| item.id == update.id)
                && listening_time(item.listening.as_ref())
                    <= listening_time(update.listening.as_ref())
            {
                item.listening = update.listening;
            }
        }
        // A refresh that read the list before the write can still have a callback pending.
        self.refresh_pending |= self.refreshing;
        cx.notify();
    }

    fn with_cli_slot<R: Send + 'static>(
        slot: Arc<Mutex<CliSlot>>,
        cx: &mut Context<Self>,
        job: impl FnOnce(&mut dyn Cli) -> Result<R> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<R>, &mut Context<Self>) + 'static,
    ) {
        Self::with_slot(slot, cx, move |slot| call_cli(slot, job), done);
    }

    fn start_slot_task<R: Send + 'static>(
        cli: Arc<Mutex<CliSlot>>,
        executor: &BackgroundExecutor,
        job: impl FnOnce(&mut CliSlot) -> R + Send + 'static,
    ) -> Task<R> {
        executor.spawn(async move {
            // A panicked earlier job must not wedge every later call.
            let mut slot = cli.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            job(&mut slot)
        })
    }

    fn with_slot<R: Send + 'static>(
        cli: Arc<Mutex<CliSlot>>,
        cx: &mut Context<Self>,
        job: impl FnOnce(&mut CliSlot) -> R + Send + 'static,
        done: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
    ) {
        cx.spawn(async move |this, cx| {
            let result = Self::start_slot_task(cli, cx.background_executor(), job).await;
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

    #[test]
    fn only_a_live_run_makes_an_item_in_progress() {
        let view = |external_run, run: &RunState| {
            let mut items = sample_cli().items;
            assert_eq!(items[0].status, "in_progress");
            settle(&mut items, run, external_run);
            let running = items[0]
                .stages
                .values()
                .any(|stage| stage.state == "running");
            (items[0].status.clone(), running)
        };
        assert_eq!(view(false, &RunState::Idle), ("queued".into(), false));
        assert_eq!(view(true, &RunState::Idle), ("in_progress".into(), true));

        let running = |item| RunState::Running {
            started: std::time::Instant::now(),
            item: Some(item),
            stage: Some("review".into()),
            pct: None,
        };
        assert_eq!(
            view(false, &running(sample_cli().items.remove(0).id)),
            ("in_progress".into(), true)
        );
        assert_eq!(
            view(true, &running("another item".into())),
            ("queued".into(), false)
        );
    }

    #[test]
    fn lowered_target_keeps_the_active_stage_visible_until_it_ends() {
        use papercast_service::{event::parse_line, worker::RunOutcome};

        let mut cli = sample_cli();
        let id = cli.items[0].id.clone();
        let mut state = state();
        let send = |state: &mut AppState, fields: &str| {
            let line =
                format!(r#"{{"v":1,"ts":"now","run_id":"sample-run","item":"{id}",{fields}}}"#);
            state.apply_run_message(ServiceMessage::Event(parse_line(&line).unwrap()))
        };

        send(
            &mut state,
            r#""event":"started","trigger":"app","mode":"tick","pid":1"#,
        );
        assert!(send(
            &mut state,
            r#""event":"stage","stage":"review","state":"running""#
        ));
        state.apply_snapshot(snapshot(&mut cli));
        assert_eq!(
            state.active_stage().map(|(_, stage, last)| (stage, last)),
            Some(("review", false))
        );

        cli.set_target(&id, Target::Review).unwrap();
        state.apply_snapshot(snapshot(&mut cli));
        assert_eq!(
            state.active_stage().map(|(_, stage, last)| (stage, last)),
            Some(("review", true))
        );

        cli.items[0].stages.get_mut("review").unwrap().state = "done".into();
        cli.items[0].stages.get_mut("script").unwrap().state = "running".into();
        let item = cli.set_target(&id, Target::Review).unwrap();
        assert_eq!(item.status, "ready");
        state.apply_snapshot(snapshot(&mut cli));
        assert_eq!(state.item_display(&state.items[0]), ItemDisplay::Finished);
        assert!(state.active_stage().is_none());
        send(
            &mut state,
            r#""event":"stage","stage":"script","state":"running""#,
        );
        state.apply_snapshot(snapshot(&mut cli));
        assert_eq!(
            state.item_display(&state.items[0]),
            ItemDisplay::Running {
                stage: "script",
                last: true
            }
        );

        assert!(send(
            &mut state,
            r#""event":"stage","stage":"script","state":"done""#
        ));
        assert_eq!(state.item_display(&state.items[0]), ItemDisplay::Finished);
        assert!(state.active_stage().is_none());
        assert!(send(
            &mut state,
            r#""event":"item","state":"finished","status":"ready""#
        ));
        assert!(
            state.apply_run_message(ServiceMessage::RunFinished(RunOutcome {
                exit_code: Some(0),
                ..RunOutcome::default()
            }))
        );
        assert!(state.active_stage().is_none());
    }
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
                "run --item paper --trigger app --events jsonl")
                    printf 'fake worker failure\n' >&2
                    exit 1
                    ;;
                "run --item wait --trigger app --events jsonl")
                    exec /bin/sleep 30
                    ;;
                *) exit 99 ;;
            esac
        "#,
        );
        let mut state = state();
        state.source = DataSource::Real;
        assert!(!state.settings.auto_run);
        let rx = state
            .replace_service(Some(WorkerConfig {
                program: fixture.program(),
                ..WorkerConfig::default()
            }))
            .unwrap();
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
                service.run_item("paper".into(), None);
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
            service.run_item("wait".into(), None);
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
        let mut state = AppState::empty(DataSource::Sample, Settings::default());
        state.cli = Arc::new(Mutex::new(Some(Box::new(FakeCli::default()))));
        state
    }

    #[test]
    fn an_isolated_state_offers_no_service_folder_or_phone_paths() {
        let mut state = state();
        state.isolated = true;
        assert!(state.isolated());
        assert!(!state.can_run());
        assert!(!state.can_stop());
        assert!(!state.can_set_auto_run());
        assert!(!state.can_change_data_home());
        assert!(state.phone_cli().is_none());
        assert!(
            state
                .replace_service(Some(WorkerConfig::default()))
                .is_none()
        );
        assert!(state.service.is_none());
    }

    #[test]
    fn a_memory_state_reaches_only_its_installed_phone_link_and_folder_change() {
        let mut state = state();
        state.isolated = true;
        state.source = DataSource::Memory;
        // A process CLI never serves a memory state.
        state.process_cli = Some(Arc::new(ProcessCli::default()));
        assert!(state.phone_cli().is_none());
        assert!(!state.can_change_data_home());
        let link: Arc<dyn PhoneLink> = Arc::new(ProcessCli::default());
        state.phone_link = Some(link.clone());
        assert!(Arc::ptr_eq(&state.phone_cli().unwrap(), &link));
        state.finding_cli = true;
        assert!(state.phone_cli().is_none());
        state.finding_cli = false;
        state.change_data_home = Some(Rc::new(|_, _| Err("no".into())));
        assert!(state.can_change_data_home());
        assert!(
            state
                .replace_service(Some(WorkerConfig::default()))
                .is_none()
        );
    }

    #[test]
    fn phone_cli_requires_a_discovered_cli_in_real_mode() {
        let mut state = state();
        assert!(state.phone_cli().is_none());
        state.source = DataSource::Real;
        assert!(state.phone_cli().is_none());
        let cli = Arc::new(ProcessCli::default());
        state.process_cli = Some(cli.clone());
        assert!(Arc::ptr_eq(
            &state.phone_cli().unwrap(),
            &(cli as Arc<dyn PhoneLink>)
        ));
        state.finding_cli = true;
        assert!(state.phone_cli().is_none());
        state.finding_cli = false;
        state.source = DataSource::Sample;
        assert!(state.phone_cli().is_none());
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
    fn plain_refresh_preserves_last_usage_per_engine() {
        let mut state = state();
        let usage = sample_cli().status_with_usage().unwrap();
        let expected = usage.engines["claude"].remaining.clone();
        assert!(expected.is_some());
        state.apply_usage(Ok(usage));
        let (items, mut status) = snapshot(&mut sample_cli()).unwrap();
        for engine in status.engines.values_mut() {
            engine.remaining = None;
        }
        state.apply_snapshot(Ok((items, status)));
        assert_eq!(
            state.status.as_ref().unwrap().engines["claude"].remaining,
            expected
        );
    }

    #[test]
    fn plain_refresh_keeps_the_last_known_login() {
        let mut state = state();
        state.apply_snapshot(snapshot(&mut sample_cli()));
        let mut usage = sample_cli().status_with_usage().unwrap();
        usage.engines.get_mut("codex").unwrap().logged_in = Some(false);
        usage.engines.get_mut("claude").unwrap().logged_in = None;
        state.apply_usage(Ok(usage));
        let mut plain = snapshot(&mut sample_cli());
        for engine in plain.as_mut().unwrap().1.engines.values_mut() {
            engine.logged_in = None;
        }
        state.apply_snapshot(plain);
        let engines = &state.status.as_ref().unwrap().engines;
        assert_eq!(engines["codex"].logged_in, Some(false));
        assert_eq!(engines["claude"].logged_in, Some(true));
    }

    #[test]
    fn failed_usage_refresh_keeps_values_and_global_error() {
        let mut state = state();
        state.apply_snapshot(snapshot(&mut sample_cli()));
        state.apply_usage(sample_cli().status_with_usage());
        let expected = state.status.clone();
        state.error = Some("existing error".into());
        state.apply_usage(Err(Error::Protocol("usage failed".into())));
        assert_eq!(state.status, expected);
        assert_eq!(state.error.as_deref(), Some("existing error"));
    }

    #[test]
    fn unavailable_usage_clears_only_that_engines_reading() {
        let mut state = state();
        state.apply_snapshot(snapshot(&mut sample_cli()));
        state.apply_usage(sample_cli().status_with_usage());
        let mut usage = sample_cli().status_with_usage().unwrap();
        let other = usage.engines["codex"].remaining.clone();
        usage.engines.get_mut("claude").unwrap().remaining = None;
        state.apply_usage(Ok(usage));
        let status = state.status.as_ref().unwrap();
        assert!(status.engines["claude"].remaining.is_none());
        assert_eq!(status.engines["codex"].remaining, other);
        let (items, mut plain) = snapshot(&mut sample_cli()).unwrap();
        for engine in plain.engines.values_mut() {
            engine.remaining = None;
        }
        state.apply_snapshot(Ok((items, plain)));
        assert!(
            state.status.as_ref().unwrap().engines["claude"]
                .remaining
                .is_none()
        );
        assert_eq!(
            state.status.as_ref().unwrap().engines["codex"].remaining,
            other
        );
    }

    #[test]
    fn usage_refresh_requires_a_cli_and_never_overlaps() {
        let mut state = state();
        assert!(!state.begin_usage_refresh());
        state.usage_cli = Arc::new(Mutex::new(Some(Box::new(sample_cli()))));
        state.finding_cli = true;
        assert!(!state.begin_usage_refresh());
        state.finding_cli = false;
        assert!(state.begin_usage_refresh());
        assert!(!state.begin_usage_refresh());
        state.refreshing_usage = false;
        assert!(state.begin_usage_refresh());
        // Usage holds its own lock, so normal refreshes can still access the CLI.
        let _usage = state.usage_cli.lock().unwrap();
        assert!(state.cli.try_lock().is_ok());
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
        let chosen = choose_cli(state.source, None, || Discovery::NotFound {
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
        let (mut cli, worker) =
            choose_cli(DataSource::Sample, None, || panic!("Unexpected discovery"))
                .ok()
                .unwrap();
        assert_eq!(cli.list(&ListOptions::default()).unwrap().len(), 6);
        assert!(worker.is_none());
        let mut state = state();
        assert!(
            state
                .replace_service(Some(WorkerConfig::default()))
                .is_none()
        );
        assert!(state.service.is_none() && !state.can_run());
        assert!(!state.can_set_auto_run());
    }

    #[test]
    fn prefers_the_app_override_then_the_environment_then_the_worker_default() {
        let mut config = AppConfig {
            data_home: Some("/configured".into()),
            ..AppConfig::default()
        };
        let environment = Some(PathBuf::from("/environment"));
        assert_eq!(
            effective_data_home(&config, environment.clone()),
            config.data_home
        );
        config.data_home = None;
        assert_eq!(
            effective_data_home(&config, environment.clone()),
            environment
        );
        assert_eq!(effective_data_home(&config, None), None);
    }

    #[test]
    fn requires_an_absolute_directory_for_the_data_home() {
        assert_eq!(
            prepare_data_home(Path::new("relative")).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        let file = std::env::current_exe().unwrap();
        assert!(prepare_data_home(&file).is_err());
        assert!(prepare_data_home(file.parent().unwrap()).is_ok());
    }

    #[test]
    fn locks_data_home_changes_unless_the_real_worker_is_idle() {
        let mut state = state();
        assert!(!state.can_change_data_home());
        state.source = DataSource::Real;
        assert!(state.can_change_data_home());
        state.finding_cli = true;
        assert!(!state.can_change_data_home());
        state.finding_cli = false;
        state.run_requested = true;
        assert!(!state.can_change_data_home());
        state.run_requested = false;
        state.run = RunState::Finished;
        assert!(!state.can_change_data_home());
        state.run = RunState::Idle;
        state.status = Some(Status {
            running: Some(
                serde_json::from_str(
                    r#"{"run_id":"test","pid":1,"trigger":"cli","started_at":"now"}"#,
                )
                .unwrap(),
            ),
            ..Status::default()
        });
        assert!(!state.can_change_data_home());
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
