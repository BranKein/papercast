//! Synchronous queue commands. Run these off the UI thread; streaming jobs use `worker`.
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
/// Re-exported so other `Cli` implementations can name `config_get`'s value type.
pub use serde_json::Value;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Json(serde_json::Error),
    Protocol(String),
    Command(Box<CommandFailure>),
}

/// Boxed in `Error` so every `Result` stays small.
#[derive(Debug)]
pub struct CommandFailure {
    pub exit_code: Option<i32>,
    pub error: Option<CliError>,
    pub data: Option<Value>,
    pub stderr: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Json(error) => error.fmt(f),
            Self::Protocol(message) => f.write_str(message),
            Self::Command(failure) => {
                write!(f, "CLI exited with {:?}: ", failure.exit_code)?;
                if let Some(error) = &failure.error {
                    write!(f, "{}: {}", error.code, error.message)
                } else {
                    f.write_str(&failure.stderr)
                }
            }
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct CliError {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Review,
    Script,
    Audio,
}

impl Target {
    fn as_str(self) -> &'static str {
        match self {
            Self::Review => "review",
            Self::Script => "script",
            Self::Audio => "audio",
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct Stage {
    pub state: String,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub imported: bool,
    #[serde(default)]
    pub skipped: bool,
    pub engine: Option<String>,
    pub model: Option<String>,
    pub model_used: Option<String>,
    #[serde(default)]
    pub fallback_used: bool,
    #[serde(default)]
    pub models: BTreeMap<String, StageModel>,
    pub started_at: Option<String>,
    pub error: Option<String>,
    pub resets_at: Option<String>,
}

impl Stage {
    /// Whether the pending stage last stopped because of its engine's usage limit.
    pub fn paused_for_quota(&self) -> bool {
        self.state == "pending"
            && matches!(self.error.as_deref(), Some("usage_low" | "limit_reached"))
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct StageModel {
    pub engine: Option<String>,
    pub model: Option<String>,
    pub model_used: Option<String>,
    #[serde(default)]
    pub fallback_used: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct EngineInfo {
    pub installed: bool,
    pub default_model: Option<String>,
    pub default_source: Option<String>,
    pub models: Vec<String>,
    pub model_prefixes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Source {
    pub kind: String,
    #[serde(rename = "ref")]
    pub reference: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Listening {
    pub state: String,
    pub position_s: f64,
    pub duration_s: Option<f64>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SyncState {
    pub state: String,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub uploaded_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Progress {
    Position {
        position_s: f64,
        duration_s: Option<f64>,
        finished: bool,
    },
    Reset,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Item {
    pub id: String,
    pub title: Option<String>,
    /// Unknown values stay empty or `None`; the app never guesses them.
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub year: Option<u16>,
    #[serde(default)]
    pub venue: Option<String>,
    pub source: Source,
    pub target: Target,
    pub status: String,
    pub stages: BTreeMap<String, Stage>,
    pub position: f64,
    pub tier: u32,
    pub note: Option<String>,
    #[serde(default)]
    pub files: BTreeMap<String, Option<PathBuf>>,
    #[serde(default)]
    pub listening: Option<Listening>,
    #[serde(default)]
    pub sync: Option<SyncState>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Status {
    pub home: PathBuf,
    pub worker_version: String,
    pub running: Option<Running>,
    #[serde(default)]
    pub queue: BTreeMap<String, usize>,
    pub last_run: Option<LastRun>,
    pub next_run_due_at: Option<String>,
    #[serde(default)]
    pub engines: BTreeMap<String, EngineStatus>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Running {
    pub run_id: String,
    pub pid: u32,
    pub trigger: String,
    pub started_at: String,
    pub item: Option<String>,
    pub stage: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct LastRun {
    pub run_id: String,
    pub finished_at: Option<String>,
    /// `None` while the run is still going.
    pub exit_code: Option<i32>,
    pub trigger: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct EngineStatus {
    pub installed: bool,
    pub path: Option<PathBuf>,
    pub remaining: Option<Remaining>,
    /// Filled only by `status --usage`; `None` when unknown.
    #[serde(default)]
    pub logged_in: Option<bool>,
    pub min_remaining_pct: f64,
    pub available: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Remaining {
    pub five_hour_pct: Option<f64>,
    pub weekly_pct: Option<f64>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Run {
    pub run_id: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub trigger: String,
    pub result: Value,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct ShowResult {
    pub item: Item,
    #[serde(default)]
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct AddResult {
    pub items: Vec<Item>,
    pub created: Vec<bool>,
    #[serde(default)]
    pub errors: Vec<AddError>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct ImportResult {
    pub item: Item,
    pub created: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct AddError {
    #[serde(rename = "ref")]
    pub reference: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct RemoveResult {
    pub removed: String,
    pub files_deleted: bool,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct StopResult {
    pub stopped: bool,
    pub pid: Option<u32>,
    #[serde(default)]
    pub killed: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListOptions {
    pub status: Option<String>,
    pub target: Option<Target>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AddOptions {
    pub target: Option<Target>,
    /// Tier zero is the CLI's `--now` behavior.
    pub tier: Option<u32>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportFields {
    pub title: String,
    pub audio: Option<PathBuf>,
    pub review: Option<PathBuf>,
    pub pdf: Option<PathBuf>,
    pub authors: Vec<String>,
    pub year: Option<u16>,
    pub venue: Option<String>,
}

/// Metadata fields to change; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EditFields {
    pub title: Option<String>,
    pub authors: Option<Vec<String>>,
    pub year: Option<u16>,
    pub venue: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RemakeChoice {
    pub engine: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RemakeOptions {
    pub as_new: bool,
    pub review: RemakeChoice,
    pub script: RemakeChoice,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Move {
    Top,
    After(String),
    Tier(u32),
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct PromptInfo {
    pub kind: String,
    pub overridden: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct PromptDetail {
    pub kind: String,
    pub text: String,
    pub default_text: String,
    pub overridden: bool,
    pub placeholders: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct TtsSample {
    pub path: PathBuf,
    pub duration_s: f64,
    pub backend: String,
    pub speed: f64,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct PhoneStatus {
    pub api_base_url_set: bool,
    pub client_id_set: bool,
    pub client_secret_set: bool,
    pub connected: bool,
    pub source: Option<String>,
    pub device_id: Option<String>,
}

pub trait Cli {
    fn list(&mut self, options: &ListOptions) -> Result<Vec<Item>>;
    fn status(&mut self) -> Result<Status>;
    fn status_with_usage(&mut self) -> Result<Status> {
        self.status()
    }
    fn show(&mut self, id: &str) -> Result<ShowResult>;
    fn add(&mut self, references: &[String], options: &AddOptions) -> Result<AddResult>;
    fn import_item(&mut self, fields: &ImportFields) -> Result<ImportResult>;
    fn move_item(&mut self, id: &str, position: Move) -> Result<Item>;
    fn set_target(&mut self, id: &str, target: Target) -> Result<Item>;
    fn edit_item(&mut self, id: &str, fields: &EditFields) -> Result<Item>;
    fn set_progress(&mut self, id: &str, progress: &Progress) -> Result<Item>;
    fn tts_sample(&mut self, backend: Option<&str>, speed: Option<f32>) -> Result<TtsSample>;
    fn retry(&mut self, id: &str, stage: Option<&str>) -> Result<Item>;
    fn remake(&mut self, id: &str, from: &str, options: &RemakeOptions) -> Result<Item>;
    fn remove(&mut self, id: &str, delete_files: bool) -> Result<RemoveResult>;
    fn stop(&mut self) -> Result<StopResult>;
    fn engines(&mut self) -> Result<BTreeMap<String, EngineInfo>>;
    /// One key gives `{key: value}`; `None` gives every flattened setting.
    fn config_get(&mut self, key: Option<&str>) -> Result<BTreeMap<String, Value>>;
    fn config_set(&mut self, key: &str, value: &str) -> Result<()>;
    fn phone_status(&mut self) -> Result<PhoneStatus>;
    fn phone_connect(&mut self) -> Result<()>;
    fn phone_cancel(&mut self) -> Result<()>;
    fn phone_disconnect(&mut self) -> Result<()>;
    fn prompt_list(&mut self) -> Result<Vec<PromptInfo>>;
    fn prompt_get(&mut self, kind: &str) -> Result<PromptDetail>;
    fn prompt_set(&mut self, kind: &str, text: &str) -> Result<()>;
    fn prompt_reset(&mut self, kind: &str) -> Result<()>;
}

#[derive(Debug, Clone)]
pub struct ProcessCli {
    pub binary: PathBuf,
    pub home: Option<PathBuf>,
}

impl Default for ProcessCli {
    fn default() -> Self {
        Self {
            binary: "papercast-cli".into(),
            home: None,
        }
    }
}

#[derive(Deserialize)]
struct Envelope {
    v: u32,
    ok: bool,
    data: Option<Value>,
    error: Option<CliError>,
}

impl ProcessCli {
    fn request<T: DeserializeOwned>(&self, args: &[OsString]) -> Result<T> {
        let mut command = Command::new(&self.binary);
        command.arg("--json");
        if let Some(home) = &self.home {
            command.arg("--home").arg(home);
        }
        let output = command
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(Error::Io)?;
        let parsed = serde_json::from_slice::<Envelope>(&output.stdout);
        if !output.status.success() {
            let envelope = parsed.ok();
            return Err(Error::Command(Box::new(CommandFailure {
                exit_code: output.status.code(),
                error: envelope.as_ref().and_then(|value| value.error.clone()),
                data: envelope.and_then(|value| value.data),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            })));
        }
        let envelope = parsed.map_err(Error::Json)?;
        if envelope.v != 1 || !envelope.ok || envelope.error.is_some() {
            return Err(Error::Protocol(
                "Expected a successful v1 CLI envelope".into(),
            ));
        }
        let data = envelope
            .data
            .ok_or_else(|| Error::Protocol("Missing CLI data".into()))?;
        serde_json::from_value(data).map_err(Error::Json)
    }
}

#[derive(Deserialize)]
struct Prompts {
    prompts: Vec<PromptInfo>,
}

#[derive(Deserialize)]
struct Items {
    items: Vec<Item>,
}
#[derive(Deserialize)]
struct ConfigAll {
    config: BTreeMap<String, Value>,
}
#[derive(Deserialize)]
struct ConfigOne {
    key: String,
    value: Value,
}
#[derive(Deserialize)]
struct OneItem {
    item: Item,
}

impl Cli for ProcessCli {
    fn phone_status(&mut self) -> Result<PhoneStatus> {
        self.request(&["phone".into(), "status".into()])
    }

    fn phone_connect(&mut self) -> Result<()> {
        self.request::<Value>(&["phone".into(), "connect".into()])
            .map(drop)
    }

    fn phone_cancel(&mut self) -> Result<()> {
        self.request::<Value>(&["phone".into(), "cancel".into()])
            .map(drop)
    }

    fn phone_disconnect(&mut self) -> Result<()> {
        self.request::<Value>(&["phone".into(), "disconnect".into()])
            .map(drop)
    }

    fn list(&mut self, options: &ListOptions) -> Result<Vec<Item>> {
        let mut args = vec!["list".into()];
        if let Some(status) = &options.status {
            args.extend(["--status".into(), status.into()]);
        }
        if let Some(target) = options.target {
            args.extend(["--target".into(), target.as_str().into()]);
        }
        if let Some(limit) = options.limit {
            args.extend(["--limit".into(), limit.to_string().into()]);
        }
        self.request::<Items>(&args).map(|result| result.items)
    }

    fn status(&mut self) -> Result<Status> {
        self.request(&["status".into()])
    }
    fn status_with_usage(&mut self) -> Result<Status> {
        self.request(&["status".into(), "--usage".into()])
    }
    fn show(&mut self, id: &str) -> Result<ShowResult> {
        self.request(&["show".into(), id.into()])
    }

    fn add(&mut self, references: &[String], options: &AddOptions) -> Result<AddResult> {
        let mut args = vec!["add".into()];
        if let Some(target) = options.target {
            args.extend(["--target".into(), target.as_str().into()]);
        }
        if let Some(tier) = options.tier {
            args.extend(["--tier".into(), tier.to_string().into()]);
        }
        if let Some(note) = &options.note {
            args.extend(["--note".into(), note.into()]);
        }
        args.push("--".into());
        args.extend(references.iter().map(OsString::from));
        self.request(&args)
    }

    fn import_item(&mut self, fields: &ImportFields) -> Result<ImportResult> {
        let mut args = vec!["import".into(), format!("--title={}", fields.title).into()];
        for (flag, path) in [
            ("--audio=", &fields.audio),
            ("--review=", &fields.review),
            ("--pdf=", &fields.pdf),
        ] {
            if let Some(path) = path {
                let mut arg = OsString::from(flag);
                arg.push(path);
                args.push(arg);
            }
        }
        if !fields.authors.is_empty() {
            args.push(format!("--authors={}", fields.authors.join(";")).into());
        }
        if let Some(year) = fields.year {
            args.push(format!("--year={year}").into());
        }
        if let Some(venue) = &fields.venue {
            args.push(format!("--venue={venue}").into());
        }
        self.request(&args)
    }

    fn move_item(&mut self, id: &str, position: Move) -> Result<Item> {
        let mut args = vec!["move".into(), id.into()];
        match position {
            Move::Top => args.push("--top".into()),
            Move::After(after) => args.extend(["--after".into(), after.into()]),
            Move::Tier(tier) => args.extend(["--tier".into(), tier.to_string().into()]),
        }
        self.request::<OneItem>(&args).map(|result| result.item)
    }

    fn set_target(&mut self, id: &str, target: Target) -> Result<Item> {
        self.request::<OneItem>(&["target".into(), id.into(), target.as_str().into()])
            .map(|result| result.item)
    }

    fn edit_item(&mut self, id: &str, fields: &EditFields) -> Result<Item> {
        let mut args: Vec<OsString> = vec!["edit".into(), id.into()];
        if let Some(title) = &fields.title {
            args.push(format!("--title={title}").into());
        }
        if let Some(authors) = &fields.authors {
            args.push(format!("--authors={}", authors.join(";")).into());
        }
        if let Some(year) = fields.year {
            args.push(format!("--year={year}").into());
        }
        if let Some(venue) = &fields.venue {
            // `--venue=-X` keeps a value starting with a dash from being read as an option.
            args.push(format!("--venue={venue}").into());
        }
        self.request::<OneItem>(&args).map(|result| result.item)
    }
    fn set_progress(&mut self, id: &str, progress: &Progress) -> Result<Item> {
        let mut args = vec!["progress".into(), id.into()];
        match *progress {
            Progress::Position {
                position_s,
                duration_s,
                finished,
            } => {
                args.push(format!("--position={position_s}").into());
                if let Some(duration) = duration_s {
                    args.push(format!("--duration={duration}").into());
                }
                if finished {
                    args.push("--state=finished".into());
                }
            }
            Progress::Reset => args.push("--reset".into()),
        }
        self.request::<OneItem>(&args).map(|result| result.item)
    }
    fn tts_sample(&mut self, backend: Option<&str>, speed: Option<f32>) -> Result<TtsSample> {
        let mut args = vec!["tts-sample".into()];
        if let Some(backend) = backend {
            args.push(format!("--backend={backend}").into());
        }
        if let Some(speed) = speed {
            args.push(format!("--speed={speed}").into());
        }
        self.request(&args)
    }
    fn retry(&mut self, id: &str, stage: Option<&str>) -> Result<Item> {
        let mut args = vec!["retry".into(), id.into()];
        if let Some(stage) = stage {
            args.extend(["--stage".into(), stage.into()]);
        }
        self.request::<OneItem>(&args).map(|result| result.item)
    }
    fn remake(&mut self, id: &str, from: &str, options: &RemakeOptions) -> Result<Item> {
        let mut args = vec!["remake".into(), id.into(), "--from".into(), from.into()];
        if options.as_new {
            args.push("--as-new".into());
        }
        for (stage, choice) in [("review", &options.review), ("script", &options.script)] {
            if let Some(engine) = &choice.engine {
                args.push(format!("--{stage}-engine={engine}").into());
            }
            if let Some(model) = &choice.model {
                args.push(format!("--{stage}-model={model}").into());
            }
        }
        self.request::<OneItem>(&args).map(|result| result.item)
    }
    fn remove(&mut self, id: &str, delete_files: bool) -> Result<RemoveResult> {
        let mut args = vec!["remove".into(), id.into()];
        if delete_files {
            args.push("--delete-files".into());
        }
        self.request(&args)
    }
    fn stop(&mut self) -> Result<StopResult> {
        self.request(&["stop".into()])
    }
    fn engines(&mut self) -> Result<BTreeMap<String, EngineInfo>> {
        #[derive(Deserialize)]
        struct Engines {
            engines: BTreeMap<String, EngineInfo>,
        }

        self.request::<Engines>(&["engines".into()])
            .map(|result| result.engines)
    }
    fn config_get(&mut self, key: Option<&str>) -> Result<BTreeMap<String, Value>> {
        let mut args = vec!["config".into(), "get".into()];
        match key {
            Some(key) => {
                args.push(key.into());
                let one: ConfigOne = self.request(&args)?;
                Ok(BTreeMap::from([(one.key, one.value)]))
            }
            None => self.request::<ConfigAll>(&args).map(|all| all.config),
        }
    }
    fn config_set(&mut self, key: &str, value: &str) -> Result<()> {
        self.request::<Value>(&["config".into(), "set".into(), key.into(), value.into()])
            .map(drop)
    }
    fn prompt_list(&mut self) -> Result<Vec<PromptInfo>> {
        self.request::<Prompts>(&["prompt".into(), "list".into()])
            .map(|result| result.prompts)
    }
    fn prompt_get(&mut self, kind: &str) -> Result<PromptDetail> {
        self.request(&["prompt".into(), "get".into(), kind.into()])
    }
    fn prompt_set(&mut self, kind: &str, text: &str) -> Result<()> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let (path, mut file) = loop {
            let path = std::env::temp_dir().join(format!(
                "papercast-prompt-{}-{}.md",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
            {
                Ok(file) => break (path, file),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(Error::Io(error)),
            }
        };
        let result = file
            .write_all(text.as_bytes())
            .map_err(Error::Io)
            .and_then(|()| {
                self.request::<Value>(&[
                    "prompt".into(),
                    "set".into(),
                    kind.into(),
                    "--file".into(),
                    path.as_os_str().into(),
                ])
                .map(drop)
            });
        drop(file);
        let cleanup = fs::remove_file(path).map_err(Error::Io);
        result.and(cleanup)
    }
    fn prompt_reset(&mut self, kind: &str) -> Result<()> {
        self.request::<Value>(&["prompt".into(), "reset".into(), kind.into()])
            .map(drop)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Call {
    List(ListOptions),
    Status,
    Show(String),
    Add(Vec<String>, AddOptions),
    Import(ImportFields),
    Move(String, Move),
    Target(String, Target),
    Edit(String, EditFields),
    Progress(String, Progress),
    TtsSample(Option<String>, Option<f32>),
    Retry(String, Option<String>),
    Remake(String, String, RemakeOptions),
    Remove(String, bool),
    Stop,
    Engines,
    ConfigGet(Option<String>),
    ConfigSet(String, String),
    PhoneStatus,
    PhoneConnect,
    PhoneCancel,
    PhoneDisconnect,
    PromptList,
    PromptGet(String),
    PromptSet(String, String),
    PromptReset(String),
}

/// In-memory UI fixture; never reads or writes paper files.
/// shortcut: references are IDs unless `check_refs` is on; it still resolves nothing online.
#[derive(Debug, Default)]
pub struct FakeCli {
    pub items: Vec<Item>,
    pub status: Status,
    pub calls: Vec<Call>,
    pub config: BTreeMap<String, Value>,
    pub prompts: BTreeMap<String, String>,
    pub phone: PhoneStatus,
    pub phone_connect_error: Option<&'static str>,
    /// `add` reads arXiv IDs, DOIs and http(s) URLs like the CLI and reports anything else
    /// in `AddResult.errors`; off, every reference is taken as given.
    pub check_refs: bool,
}

/// The source of an `add` reference: arXiv `YYMM.NNNNN` (optionally `arXiv:`), a DOI
/// starting with `10.`, or an http(s) URL. Anything else is a paper the fake cannot find.
fn fake_source(reference: &str) -> Option<Source> {
    let reference = reference.trim();
    let lower = reference.to_ascii_lowercase();
    let arxiv = lower.strip_prefix("arxiv:").unwrap_or(&lower);
    let (kind, reference) = if arxiv.split_once('.').is_some_and(|(month, serial)| {
        month.len() == 4
            && matches!(serial.len(), 4 | 5)
            && (month.to_owned() + serial)
                .bytes()
                .all(|byte| byte.is_ascii_digit())
    }) {
        ("arxiv", arxiv.to_owned())
    } else if lower.len() > 3 && lower.starts_with("10.") {
        ("doi", lower)
    } else if lower.starts_with("http://") || lower.starts_with("https://") {
        ("url", reference.to_owned())
    } else {
        return None;
    };
    Some(Source {
        kind: kind.into(),
        reference,
    })
}

const PROMPT_KINDS: [&str; 4] = ["review", "review_rules", "script_writer", "script_editor"];

fn fake_prompt(kind: &str) -> Result<PromptDetail> {
    let extra: &[&str] = match kind {
        "review" => &[],
        "review_rules" => &["review_guide", "paper_text"],
        "script_writer" => &["paper_text", "review"],
        "script_editor" => &["paper_text", "review", "script_json", "check_report"],
        _ => {
            return Err(fake_error(
                1,
                "error",
                &format!("unknown prompt kind: {kind}"),
            ));
        }
    };
    let mut placeholders: Vec<String> = ["research_profile", "paper_meta"]
        .iter()
        .chain(extra)
        .map(|name| (*name).into())
        .collect();
    placeholders.sort();
    let text = format!("Default {kind} prompt");
    Ok(PromptDetail {
        kind: kind.into(),
        text: text.clone(),
        default_text: text,
        overridden: false,
        placeholders,
    })
}

/// Split the numeric version suffix assigned by `remake --as-new`.
pub fn split_version_id(id: &str) -> (&str, Option<u64>) {
    if let Some((base, digits)) = id.rsplit_once("-v")
        && digits.bytes().all(|digit| digit.is_ascii_digit())
        && let Ok(version) = digits.parse()
    {
        return (base, Some(version));
    }
    (id, None)
}

const STAGES: [&str; 4] = ["fetch", "review", "script", "audio"];

impl FakeCli {
    fn index(&self, id: &str) -> Result<usize> {
        self.items
            .iter()
            .position(|item| item.id == id)
            .ok_or_else(|| fake_error(3, "not_found", "Item does not exist"))
    }

    /// Sets `item.status` from its stages up to the target, as the CLI reports it.
    pub fn refresh(item: &mut Item) {
        let target = match item.target {
            Target::Review => 2,
            Target::Script => 3,
            Target::Audio => 4,
        };
        let states: Vec<_> = STAGES[..target]
            .iter()
            .filter_map(|name| item.stages.get(*name))
            .map(|stage| stage.state.as_str())
            .collect();
        item.status = if states.contains(&"running") {
            "in_progress"
        } else if states.iter().all(|state| *state == "done") {
            "ready"
        } else if states.contains(&"failed") {
            "failed"
        } else if states.iter().all(|state| *state == "pending") {
            "queued"
        } else {
            "in_progress"
        }
        .into();
    }
}

fn fake_error(exit_code: i32, code: &str, message: &str) -> Error {
    Error::Command(Box::new(CommandFailure {
        exit_code: Some(exit_code),
        error: Some(CliError {
            code: code.into(),
            message: message.into(),
        }),
        data: None,
        stderr: String::new(),
    }))
}

impl Cli for FakeCli {
    fn phone_status(&mut self) -> Result<PhoneStatus> {
        self.calls.push(Call::PhoneStatus);
        Ok(self.phone.clone())
    }

    fn phone_connect(&mut self) -> Result<()> {
        self.calls.push(Call::PhoneConnect);
        for (configured, code) in [
            (self.phone.api_base_url_set, "missing_api_base_url"),
            (self.phone.client_id_set, "missing_client_id"),
            (self.phone.client_secret_set, "missing_client_secret"),
        ] {
            if !configured {
                return Err(fake_error(1, "error", code));
            }
        }
        if let Some(code) = self.phone_connect_error {
            return Err(fake_error(1, "error", code));
        }
        self.phone.connected = true;
        self.phone.source = Some("keychain".into());
        self.phone.device_id = Some("fake-device-id".into());
        Ok(())
    }

    fn phone_cancel(&mut self) -> Result<()> {
        self.calls.push(Call::PhoneCancel);
        Ok(())
    }

    fn phone_disconnect(&mut self) -> Result<()> {
        self.calls.push(Call::PhoneDisconnect);
        if self.phone.source.as_deref() != Some("env") {
            self.phone.connected = false;
            self.phone.source = None;
            self.phone.device_id = None;
        }
        Ok(())
    }

    fn list(&mut self, options: &ListOptions) -> Result<Vec<Item>> {
        self.calls.push(Call::List(options.clone()));
        let mut items: Vec<_> = self
            .items
            .iter()
            .filter(|item| {
                options
                    .status
                    .as_ref()
                    .is_none_or(|status| item.status == *status)
                    && options.target.is_none_or(|target| item.target == target)
            })
            .cloned()
            .collect();
        items.sort_by(|a, b| a.tier.cmp(&b.tier).then(a.position.total_cmp(&b.position)));
        items.truncate(options.limit.unwrap_or(items.len()));
        Ok(items)
    }
    fn status(&mut self) -> Result<Status> {
        self.calls.push(Call::Status);
        let mut status = self.status.clone();
        status.queue = ["queued", "in_progress", "ready", "failed"]
            .map(|state| {
                (
                    state.into(),
                    self.items
                        .iter()
                        .filter(|item| item.status == state)
                        .count(),
                )
            })
            .into();
        Ok(status)
    }
    fn show(&mut self, id: &str) -> Result<ShowResult> {
        self.calls.push(Call::Show(id.into()));
        Ok(ShowResult {
            item: self.items[self.index(id)?].clone(),
            runs: Vec::new(),
        })
    }
    fn add(&mut self, references: &[String], options: &AddOptions) -> Result<AddResult> {
        self.calls
            .push(Call::Add(references.to_vec(), options.clone()));
        if references.is_empty() {
            return Err(fake_error(2, "usage", "At least one reference is required"));
        }
        let mut result = AddResult {
            items: Vec::new(),
            created: Vec::new(),
            errors: Vec::new(),
        };
        for reference in references {
            let source = if self.check_refs {
                let Some(source) = fake_source(reference) else {
                    result.errors.push(AddError {
                        reference: reference.clone(),
                        code: "not_found".into(),
                        message: "논문을 찾지 못했어요".into(),
                    });
                    continue;
                };
                source
            } else {
                Source {
                    kind: "fake".into(),
                    reference: reference.clone(),
                }
            };
            let existing = self.items.iter().position(|item| {
                item.source.reference == source.reference
                    || (self.check_refs
                        && fake_source(&item.source.reference)
                            .is_some_and(|known| known.reference == source.reference))
            });
            let created = existing.is_none();
            let index = existing.unwrap_or(self.items.len());
            if created {
                let position = self
                    .items
                    .iter()
                    .map(|item| item.position)
                    .fold(0.0, f64::max)
                    + 1.0;
                let id = if self.check_refs {
                    format!("{}-{}", source.kind, source.reference)
                } else {
                    reference.clone()
                };
                self.items.push(Item {
                    id,
                    title: None,
                    authors: Vec::new(),
                    year: None,
                    venue: None,
                    source,
                    target: options.target.unwrap_or(Target::Review),
                    status: "queued".into(),
                    stages: STAGES
                        .map(|name| {
                            (
                                name.into(),
                                Stage {
                                    state: "pending".into(),
                                    ..Stage::default()
                                },
                            )
                        })
                        .into(),
                    position,
                    tier: options.tier.unwrap_or(1),
                    note: options.note.clone(),
                    files: BTreeMap::new(),
                    listening: None,
                    sync: None,
                    created_at: None,
                    updated_at: None,
                });
            } else if let Some(target) = options.target {
                self.items[index].target = self.items[index].target.max(target);
                Self::refresh(&mut self.items[index]);
            }
            result.items.push(self.items[index].clone());
            result.created.push(created);
        }
        Ok(result)
    }
    fn import_item(&mut self, fields: &ImportFields) -> Result<ImportResult> {
        self.calls.push(Call::Import(fields.clone()));
        let title = fields.title.trim();
        if title.is_empty() || (fields.audio.is_none() && fields.review.is_none()) {
            return Err(fake_error(
                2,
                "usage",
                "Provide a title and audio or review",
            ));
        }
        // The fixture uses selected paths for identity since it does not open files.
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        (title, &fields.audio, &fields.review, &fields.pdf).hash(&mut hash);
        let id = format!("import-{:012x}", hash.finish() & 0xffff_ffff_ffff);
        if let Ok(index) = self.index(&id) {
            return Ok(ImportResult {
                item: self.items[index].clone(),
                created: false,
                warnings: Vec::new(),
            });
        }
        let audio = fields.audio.is_some();
        let review = fields.review.is_some();
        let stages = [
            ("fetch", true, false),
            ("review", audio || review, audio && !review),
            ("script", audio, audio),
            ("audio", audio, false),
        ]
        .map(|(key, imported, skipped)| {
            (
                key.into(),
                Stage {
                    state: if imported { "done" } else { "pending" }.into(),
                    imported,
                    skipped,
                    ..Stage::default()
                },
            )
        });
        let item = Item {
            id,
            title: Some(title.into()),
            authors: fields.authors.clone(),
            year: fields.year,
            venue: fields.venue.clone(),
            source: Source {
                kind: "import".into(),
                reference: title.into(),
            },
            target: if audio { Target::Audio } else { Target::Review },
            status: "ready".into(),
            stages: stages.into(),
            position: self
                .items
                .iter()
                .map(|item| item.position)
                .fold(0.0, f64::max)
                + 1.0,
            tier: 1,
            note: None,
            files: [
                ("audio".into(), fields.audio.clone()),
                ("review".into(), fields.review.clone()),
                ("pdf".into(), fields.pdf.clone()),
                ("script".into(), None),
                ("timings".into(), None),
            ]
            .into(),
            listening: None,
            sync: None,
            created_at: None,
            updated_at: None,
        };
        self.items.push(item.clone());
        Ok(ImportResult {
            item,
            created: true,
            warnings: Vec::new(),
        })
    }

    fn move_item(&mut self, id: &str, position: Move) -> Result<Item> {
        self.calls.push(Call::Move(id.into(), position.clone()));
        let index = self.index(id)?;
        match position {
            Move::Tier(tier) => self.items[index].tier = tier,
            Move::Top => {
                self.items[index].tier = 0;
                self.items[index].position = self
                    .items
                    .iter()
                    .filter(|item| item.id != id && item.tier == 0)
                    .map(|item| item.position)
                    .fold(0.0, f64::min)
                    - 1.0;
            }
            Move::After(after) => {
                let other = self.index(&after)?;
                if index != other {
                    let tier = self.items[other].tier;
                    let base = self.items[other].position;
                    let next = self
                        .items
                        .iter()
                        .filter(|item| item.id != id && item.tier == tier && item.position > base)
                        .map(|item| item.position)
                        .min_by(f64::total_cmp)
                        .unwrap_or(base + 2.0);
                    self.items[index].tier = tier;
                    self.items[index].position = base + (next - base) / 2.0;
                }
            }
        }
        Ok(self.items[index].clone())
    }
    fn set_target(&mut self, id: &str, target: Target) -> Result<Item> {
        self.calls.push(Call::Target(id.into(), target));
        let index = self.index(id)?;
        self.items[index].target = target;
        Self::refresh(&mut self.items[index]);
        Ok(self.items[index].clone())
    }
    fn edit_item(&mut self, id: &str, fields: &EditFields) -> Result<Item> {
        self.calls.push(Call::Edit(id.into(), fields.clone()));
        let index = self.index(id)?;
        let item = &mut self.items[index];
        if let Some(title) = &fields.title {
            item.title = Some(title.clone());
        }
        if let Some(authors) = &fields.authors {
            item.authors = authors.clone();
        }
        if let Some(year) = fields.year {
            item.year = Some(year);
        }
        if let Some(venue) = &fields.venue {
            item.venue = Some(venue.clone()).filter(|venue| !venue.is_empty());
        }
        Ok(item.clone())
    }
    fn set_progress(&mut self, id: &str, progress: &Progress) -> Result<Item> {
        self.calls.push(Call::Progress(id.into(), *progress));
        let index = self.index(id)?;
        let item = &mut self.items[index];
        item.listening = match *progress {
            Progress::Position {
                position_s,
                duration_s,
                finished,
            } => {
                if !position_s.is_finite()
                    || position_s < 0.0
                    || duration_s.is_some_and(|duration| !duration.is_finite() || duration <= 0.0)
                {
                    return Err(fake_error(2, "usage", "Invalid listening progress"));
                }
                Some(Listening {
                    state: if finished { "finished" } else { "in_progress" }.into(),
                    position_s: duration_s.map_or(position_s, |duration| position_s.min(duration)),
                    duration_s,
                    updated_at: None,
                })
            }
            Progress::Reset => None,
        };
        Ok(item.clone())
    }
    fn tts_sample(&mut self, backend: Option<&str>, speed: Option<f32>) -> Result<TtsSample> {
        self.calls
            .push(Call::TtsSample(backend.map(str::to_owned), speed));
        Ok(TtsSample {
            path: "/tmp/tts-sample.m4a".into(),
            duration_s: 2.0,
            backend: backend.unwrap_or("qwen3").into(),
            speed: f64::from(speed.unwrap_or(1.0)),
        })
    }
    fn retry(&mut self, id: &str, stage: Option<&str>) -> Result<Item> {
        self.calls
            .push(Call::Retry(id.into(), stage.map(str::to_owned)));
        let index = self.index(id)?;
        let item = &mut self.items[index];
        let stage = stage.or_else(|| {
            STAGES.into_iter().find(|name| {
                item.stages
                    .get(*name)
                    .is_some_and(|stage| stage.state == "failed")
            })
        });
        if let Some(name) = stage {
            let stage = item
                .stages
                .get_mut(name)
                .ok_or_else(|| fake_error(3, "not_found", "Stage does not exist"))?;
            if stage.state == "failed" {
                *stage = Stage {
                    state: "pending".into(),
                    ..Stage::default()
                };
            }
        }
        Self::refresh(item);
        Ok(item.clone())
    }
    fn remake(&mut self, id: &str, from: &str, options: &RemakeOptions) -> Result<Item> {
        self.calls
            .push(Call::Remake(id.into(), from.into(), options.clone()));
        let index = self.index(id)?;
        let start = STAGES
            .iter()
            .position(|name| *name == from)
            .filter(|start| *start > 0 && (!options.as_new || *start < 3))
            .ok_or_else(|| fake_error(2, "usage", "Invalid remake stage"))?;
        let original = &self.items[index];
        if !options.as_new
            && original
                .stages
                .values()
                .any(|stage| stage.state == "running")
        {
            return Err(fake_error(4, "busy", "Item is running"));
        }
        let mut item = original.clone();
        if options.as_new {
            let (base, _) = split_version_id(id);
            item.id = (2..)
                .map(|version| format!("{base}-v{version}"))
                .find(|candidate| self.items.iter().all(|item| &item.id != candidate))
                .expect("an unused version number");
            item.position = self
                .items
                .iter()
                .filter(|other| other.tier == item.tier)
                .map(|other| other.position)
                .fold(0.0, f64::max)
                + 1.0;
            item.listening = None;
            item.sync = None;
            item.created_at = None;
            item.updated_at = None;
            item.files.retain(|key, _| {
                matches!(key.as_str(), "pdf" | "text") || (from == "script" && key == "review")
            });
            if from == "script" {
                item.target = item.target.max(Target::Script);
            }
            for name in &STAGES[..start] {
                item.stages.entry((*name).into()).or_default().state = "done".into();
            }
        }
        for name in &STAGES[start..] {
            item.stages.insert(
                (*name).into(),
                Stage {
                    state: "pending".into(),
                    ..Stage::default()
                },
            );
        }
        Self::refresh(&mut item);
        if options.as_new {
            self.items.push(item.clone());
        } else {
            self.items[index] = item.clone();
        }
        Ok(item)
    }
    fn remove(&mut self, id: &str, delete_files: bool) -> Result<RemoveResult> {
        self.calls.push(Call::Remove(id.into(), delete_files));
        let index = self.index(id)?;
        if self
            .status
            .running
            .as_ref()
            .is_some_and(|running| running.item.as_deref() == Some(id))
        {
            return Err(fake_error(4, "busy", "Item is running"));
        }
        self.items.remove(index);
        Ok(RemoveResult {
            removed: id.into(),
            files_deleted: delete_files,
        })
    }
    fn stop(&mut self) -> Result<StopResult> {
        self.calls.push(Call::Stop);
        let running = self.status.running.take();
        for item in &mut self.items {
            for stage in item
                .stages
                .values_mut()
                .filter(|stage| stage.state == "running")
            {
                stage.state = "pending".into();
            }
            Self::refresh(item);
        }
        Ok(StopResult {
            stopped: running.is_some(),
            pid: running.map(|running| running.pid),
            killed: false,
        })
    }
    fn engines(&mut self) -> Result<BTreeMap<String, EngineInfo>> {
        self.calls.push(Call::Engines);
        Ok(BTreeMap::from([
            (
                "claude".into(),
                EngineInfo {
                    installed: true,
                    default_model: Some("claude-sonnet-5-5".into()),
                    default_source: Some("observed".into()),
                    models: ["opus", "sonnet", "haiku"].map(str::to_owned).to_vec(),
                    model_prefixes: vec!["claude-".into()],
                },
            ),
            (
                "codex".into(),
                EngineInfo {
                    installed: true,
                    default_model: Some("gpt-6.2-sol".into()),
                    default_source: Some("catalog".into()),
                    models: vec!["gpt-6.2-sol".into()],
                    model_prefixes: Vec::new(),
                },
            ),
        ]))
    }
    fn config_get(&mut self, key: Option<&str>) -> Result<BTreeMap<String, Value>> {
        self.calls.push(Call::ConfigGet(key.map(str::to_owned)));
        match key {
            None => Ok(self.config.clone()),
            Some(key) => self
                .config
                .get(key)
                .map(|value| BTreeMap::from([(key.to_owned(), value.clone())]))
                .ok_or_else(|| fake_error(1, "error", "Unknown config key")),
        }
    }
    fn config_set(&mut self, key: &str, value: &str) -> Result<()> {
        self.calls
            .push(Call::ConfigSet(key.to_owned(), value.to_owned()));
        self.config.insert(key.to_owned(), Value::from(value));
        Ok(())
    }
    fn prompt_list(&mut self) -> Result<Vec<PromptInfo>> {
        self.calls.push(Call::PromptList);
        Ok(PROMPT_KINDS
            .iter()
            .map(|kind| PromptInfo {
                kind: (*kind).into(),
                overridden: self.prompts.contains_key(*kind),
            })
            .collect())
    }
    fn prompt_get(&mut self, kind: &str) -> Result<PromptDetail> {
        self.calls.push(Call::PromptGet(kind.into()));
        let mut detail = fake_prompt(kind)?;
        if let Some(text) = self.prompts.get(kind) {
            detail.text = text.clone();
            detail.overridden = true;
        }
        Ok(detail)
    }
    fn prompt_set(&mut self, kind: &str, text: &str) -> Result<()> {
        self.calls.push(Call::PromptSet(kind.into(), text.into()));
        let detail = fake_prompt(kind)?;
        if text.trim().is_empty() {
            return Err(fake_error(1, "error", "Prompt text must not be empty"));
        }
        let mut rest = text;
        while let Some((_, after)) = rest.split_once("{{") {
            let Some((name, tail)) = after.split_once("}}") else {
                return Err(fake_error(1, "error", "Unclosed placeholder"));
            };
            if !detail.placeholders.iter().any(|allowed| allowed == name) {
                return Err(fake_error(1, "error", "Unknown placeholder"));
            }
            rest = tail;
        }
        self.prompts.insert(kind.into(), text.into());
        Ok(())
    }
    fn prompt_reset(&mut self, kind: &str) -> Result<()> {
        self.calls.push(Call::PromptReset(kind.into()));
        fake_prompt(kind)?;
        self.prompts.remove(kind);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn fake_prompts_follow_override_lifecycle() {
        let mut cli = FakeCli::default();
        let list = cli.prompt_list().unwrap();
        assert_eq!(
            list.iter()
                .map(|info| info.kind.as_str())
                .collect::<Vec<_>>(),
            PROMPT_KINDS
        );
        assert!(list.iter().all(|info| !info.overridden));
        for kind in PROMPT_KINDS {
            let default = cli.prompt_get(kind).unwrap();
            assert_eq!(default.text, default.default_text);
            assert!(!default.overridden);
            assert!(
                default
                    .placeholders
                    .windows(2)
                    .all(|pair| pair[0] < pair[1])
            );
            let text = "한글 prompt\n{{research_profile}} {{paper_meta}}";
            cli.prompt_set(kind, text).unwrap();
            let updated = cli.prompt_get(kind).unwrap();
            assert_eq!(updated.text, text);
            assert_eq!(updated.default_text, default.default_text);
            assert!(updated.overridden);
            assert!(
                cli.prompt_list()
                    .unwrap()
                    .iter()
                    .find(|info| info.kind == kind)
                    .unwrap()
                    .overridden
            );
            cli.prompt_reset(kind).unwrap();
            cli.prompt_reset(kind).unwrap();
            assert_eq!(cli.prompt_get(kind).unwrap(), default);
            assert!(
                cli.prompt_list()
                    .unwrap()
                    .iter()
                    .all(|info| !info.overridden)
            );
        }
        for (kind, placeholder) in [
            ("review_rules", "review_guide"),
            ("script_writer", "review"),
            ("script_editor", "check_report"),
        ] {
            cli.prompt_set(kind, &format!("{{{{{placeholder}}}}}"))
                .unwrap();
        }
    }

    #[test]
    fn fake_rejects_invalid_prompts_without_losing_override() {
        let mut cli = FakeCli::default();
        cli.prompt_set("review", "Saved text").unwrap();
        for text in [
            "",
            " \n\t",
            "{{unknown}}",
            "{{paper_text}}",
            "{{paper_meta",
            "{{ paper_meta }}",
        ] {
            let Error::Command(error) = cli.prompt_set("review", text).unwrap_err() else {
                panic!("Expected CLI error");
            };
            assert_eq!(error.exit_code, Some(1));
            assert_eq!(error.error.unwrap().code, "error");
            assert_eq!(cli.prompt_get("review").unwrap().text, "Saved text");
        }
        assert!(cli.prompt_get("unknown").is_err());
        assert!(cli.prompt_set("unknown", "text").is_err());
        assert!(cli.prompt_reset("unknown").is_err());
    }

    struct PromptFixture {
        directory: PathBuf,
        cli: ProcessCli,
    }
    impl PromptFixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let directory = std::env::temp_dir().join(format!(
                "papercast-prompt-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&directory).unwrap();
            let binary = directory.join("fake cli.sh");
            fs::write(
                &binary,
                r#"#!/bin/sh
cd -- "$(dirname -- "$0")" || exit 1
printf '%s\n' "$@" > args
if [ "$3" = set ]; then
    [ "$5" = --file ] || exit 2
    printf '%s' "$6" > input-path
    cp "$6" received || exit 1
fi
cat response
if [ -f fail ]; then exit 1; fi
"#,
            )
            .unwrap();
            fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
            Self {
                cli: ProcessCli { binary, home: None },
                directory,
            }
        }
        fn response(&self, data: Value) {
            fs::write(
                self.directory.join("response"),
                json!({"v": 1, "ok": true, "data": data}).to_string(),
            )
            .unwrap();
        }
        fn args(&self) -> Vec<String> {
            fs::read_to_string(self.directory.join("args"))
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect()
        }
        fn assert_set_input(&self, text: &str) {
            assert_eq!(
                fs::read_to_string(self.directory.join("received")).unwrap(),
                text
            );
            let path =
                PathBuf::from(fs::read_to_string(self.directory.join("input-path")).unwrap());
            assert!(!path.exists(), "Temporary prompt file was not removed");
            assert_eq!(
                self.args(),
                [
                    "--json",
                    "prompt",
                    "set",
                    "review",
                    "--file",
                    path.to_str().unwrap()
                ]
            );
        }
    }
    impl Drop for PromptFixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.directory);
        }
    }

    #[test]
    fn process_prompt_commands_parse_json_and_pass_arguments() {
        let mut fixture = PromptFixture::new();
        fixture.response(json!({"prompts": [{"kind": "review", "overridden": false}]}));
        assert_eq!(
            fixture.cli.prompt_list().unwrap(),
            vec![PromptInfo {
                kind: "review".into(),
                overridden: false
            }]
        );
        assert_eq!(fixture.args(), ["--json", "prompt", "list"]);
        fixture.response(json!({"kind": "review", "text": "한글", "default_text": "Default", "overridden": true, "placeholders": ["paper_meta", "research_profile"]}));
        assert_eq!(
            fixture.cli.prompt_get("review").unwrap(),
            PromptDetail {
                kind: "review".into(),
                text: "한글".into(),
                default_text: "Default".into(),
                overridden: true,
                placeholders: vec!["paper_meta".into(), "research_profile".into()],
            }
        );
        assert_eq!(fixture.args(), ["--json", "prompt", "get", "review"]);
        fixture.response(json!({"kind": "review", "overridden": false}));
        fixture.cli.prompt_reset("review").unwrap();
        assert_eq!(fixture.args(), ["--json", "prompt", "reset", "review"]);
    }

    #[test]
    fn remake_passes_only_the_options_given() {
        let mut fixture = PromptFixture::new();
        let mut fake = FakeCli::default();
        fake.add(&["paper".into()], &AddOptions::default()).unwrap();
        fixture.response(json!({"item": fake.items[0]}));
        fixture
            .cli
            .remake("paper", "review", &RemakeOptions::default())
            .unwrap();
        assert_eq!(
            fixture.args(),
            ["--json", "remake", "paper", "--from", "review"]
        );
        let options = RemakeOptions {
            as_new: true,
            review: RemakeChoice {
                engine: Some("codex".into()),
                model: Some(String::new()),
            },
            script: RemakeChoice {
                engine: Some("claude".into()),
                model: Some("-model".into()),
            },
        };
        fixture.cli.remake("paper", "review", &options).unwrap();
        assert_eq!(
            fixture.args(),
            [
                "--json",
                "remake",
                "paper",
                "--from",
                "review",
                "--as-new",
                "--review-engine=codex",
                "--review-model=",
                "--script-engine=claude",
                "--script-model=-model"
            ]
        );
    }

    #[test]
    fn fake_remake_resets_only_selected_and_later_stages() {
        let mut cli = FakeCli::default();
        cli.add(&["paper".into()], &AddOptions::default()).unwrap();
        for name in STAGES {
            cli.items[0].stages.insert(
                name.into(),
                Stage {
                    state: "done".into(),
                    ..Stage::default()
                },
            );
        }
        let item = cli.items[0].clone();
        cli.calls.clear();
        let options = RemakeOptions::default();
        let result = cli.remake("paper", "script", &options).unwrap();
        assert_eq!(result.stages["fetch"], item.stages["fetch"]);
        assert_eq!(result.stages["review"], item.stages["review"]);
        for name in ["script", "audio"] {
            assert_eq!(
                result.stages[name],
                Stage {
                    state: "pending".into(),
                    ..Stage::default()
                }
            );
        }
        assert_eq!(
            cli.calls,
            vec![Call::Remake(
                "paper".into(),
                "script".into(),
                options.clone()
            )]
        );
        for from in ["fetch", "invalid"] {
            let Error::Command(error) = cli.remake("paper", from, &options).unwrap_err() else {
                panic!("expected command error")
            };
            assert_eq!(error.exit_code, Some(2));
            assert_eq!(cli.items[0], result);
        }
        cli.items[0].stages.get_mut("fetch").unwrap().state = "running".into();
        let before = cli.items[0].clone();
        let Error::Command(error) = cli.remake("paper", "review", &options).unwrap_err() else {
            panic!("expected command error")
        };
        assert_eq!(error.exit_code, Some(4));
        assert_eq!(cli.items[0], before);
        let Error::Command(error) = cli.remake("missing", "review", &options).unwrap_err() else {
            panic!("expected command error")
        };
        assert_eq!(error.exit_code, Some(3));
    }

    #[test]
    fn fake_remake_as_new_preserves_source_and_uses_the_next_free_version() {
        let mut cli = FakeCli::default();
        cli.add(&["paper".into()], &AddOptions::default()).unwrap();
        let source = &mut cli.items[0];
        source.stages.get_mut("review").unwrap().state = "done".into();
        source.stages.get_mut("review").unwrap().engine = Some("codex".into());
        source.stages.get_mut("script").unwrap().state = "running".into();
        let original = source.clone();
        let options = RemakeOptions {
            as_new: true,
            ..RemakeOptions::default()
        };

        let second = cli.remake("paper", "script", &options).unwrap();
        assert_eq!(second.id, "paper-v2");
        assert_eq!(second.stages["fetch"].state, "done");
        assert_eq!(second.stages["review"], original.stages["review"]);
        assert_eq!(
            second.stages["script"],
            Stage {
                state: "pending".into(),
                ..Stage::default()
            }
        );
        assert_eq!(second.stages["audio"], second.stages["script"]);
        assert!(second.position > original.position);
        let third = cli.remake("paper-v2", "review", &options).unwrap();
        assert_eq!(third.id, "paper-v3");
        assert_eq!(cli.items, [original, second, third]);
        let Error::Command(error) = cli.remake("paper", "audio", &options).unwrap_err() else {
            panic!("expected command error")
        };
        assert_eq!(error.exit_code, Some(2));
        assert_eq!(cli.items.len(), 3);
    }

    #[test]
    fn tts_sample_passes_only_the_options_given() {
        let mut fixture = PromptFixture::new();
        fixture.response(json!({
            "path": "/tmp/tts-sample.m4a",
            "duration_s": 2.5,
            "backend": "supertonic",
            "speed": 1.25
        }));
        let sample = fixture
            .cli
            .tts_sample(Some("supertonic"), Some(1.25))
            .unwrap();
        assert_eq!(sample.path, PathBuf::from("/tmp/tts-sample.m4a"));
        assert_eq!(sample.duration_s, 2.5);
        assert_eq!(sample.backend, "supertonic");
        assert_eq!(sample.speed, 1.25);
        assert_eq!(
            fixture.args(),
            [
                "--json",
                "tts-sample",
                "--backend=supertonic",
                "--speed=1.25"
            ]
        );

        fixture.cli.tts_sample(None, None).unwrap();
        assert_eq!(fixture.args(), ["--json", "tts-sample"]);
    }

    #[test]
    fn phone_commands_pass_home_and_parse_status() {
        let mut fixture = PromptFixture::new();
        let home = fixture.directory.join("data home");
        fixture.cli.home = Some(home.clone());
        fixture.response(json!({
            "api_base_url_set": true,
            "client_id_set": false,
            "client_secret_set": true,
            "connected": true,
            "source": "env",
            "device_id": "12345678-abcd"
        }));
        assert_eq!(
            fixture.cli.phone_status().unwrap(),
            PhoneStatus {
                api_base_url_set: true,
                client_secret_set: true,
                connected: true,
                source: Some("env".into()),
                device_id: Some("12345678-abcd".into()),
                ..PhoneStatus::default()
            }
        );
        let args = |action| ["--json", "--home", home.to_str().unwrap(), "phone", action];
        assert_eq!(fixture.args(), args("status"));

        fixture.response(json!({"connected": true, "device_id": "12345678-abcd"}));
        fixture.cli.phone_connect().unwrap();
        assert_eq!(fixture.args(), args("connect"));

        for cancelled in [true, false] {
            fixture.response(json!({"cancelled": cancelled}));
            fixture.cli.phone_cancel().unwrap();
            assert_eq!(fixture.args(), args("cancel"));
        }

        fixture.response(json!({"disconnected": true, "server_device_kept": true}));
        fixture.cli.phone_disconnect().unwrap();
        assert_eq!(fixture.args(), args("disconnect"));
    }

    #[test]
    fn edit_item_passes_only_the_fields_given() {
        let mut fake = FakeCli::default();
        fake.add(&["2611.00001".into()], &AddOptions::default())
            .unwrap();
        let item = fake.items[0].clone();
        let mut fixture = PromptFixture::new();
        fixture.response(json!({"item": item}));
        let fields = EditFields {
            title: Some("A New Title".into()),
            authors: Some(vec!["Ada Kim".into(), "Bo Lee".into()]),
            year: None,
            venue: Some(String::new()),
        };
        fixture.cli.edit_item(&item.id, &fields).unwrap();
        assert_eq!(
            fixture.args(),
            [
                "--json",
                "edit",
                "2611.00001",
                "--title=A New Title",
                "--authors=Ada Kim;Bo Lee",
                "--venue="
            ]
        );
        let edited = fake.edit_item(&item.id, &fields).unwrap();
        assert_eq!(edited.title.as_deref(), Some("A New Title"));
        assert_eq!(edited.authors, ["Ada Kim", "Bo Lee"]);
        assert_eq!(edited.venue, None);
    }

    #[test]
    fn item_sync_accepts_current_and_legacy_json() {
        let mut fake = FakeCli::default();
        fake.add(&["episode".into()], &AddOptions::default())
            .unwrap();
        let mut item = serde_json::to_value(&fake.items[0]).unwrap();
        assert_eq!(
            serde_json::from_value::<Item>(item.clone()).unwrap().sync,
            None
        );
        item.as_object_mut().unwrap().remove("sync");
        assert_eq!(
            serde_json::from_value::<Item>(item.clone()).unwrap().sync,
            None
        );
        item["sync"] = json!({
            "state": "uploaded",
            "error": null,
            "uploaded_at": "2026-12-11T00:00:00Z"
        });
        assert_eq!(
            serde_json::from_value::<Item>(item.clone()).unwrap().sync,
            Some(SyncState {
                state: "uploaded".into(),
                error: None,
                uploaded_at: Some("2026-12-11T00:00:00Z".into()),
            })
        );
        item["sync"] = json!({"state": "pending"});
        assert_eq!(
            serde_json::from_value::<Item>(item).unwrap().sync,
            Some(SyncState {
                state: "pending".into(),
                error: None,
                uploaded_at: None,
            })
        );
    }

    #[test]
    fn process_progress_passes_exact_args_and_reads_the_stored_item() {
        let mut fake = FakeCli::default();
        let id = "episode";
        fake.add(&[id.into()], &AddOptions::default()).unwrap();
        let mut item = serde_json::to_value(&fake.items[0]).unwrap();
        item.as_object_mut().unwrap().remove("listening");
        assert_eq!(
            serde_json::from_value::<Item>(item.clone())
                .unwrap()
                .listening,
            None
        );
        item["listening"] = json!({
            "state": "finished",
            "position_s": 12.5,
            "duration_s": 20.0,
            "updated_at": "2026-12-10T00:00:00Z"
        });
        let mut fixture = PromptFixture::new();
        fixture.response(json!({"item": item, "applied": false}));
        let stored = fixture
            .cli
            .set_progress(
                id,
                &Progress::Position {
                    position_s: 12.5,
                    duration_s: Some(20.0),
                    finished: true,
                },
            )
            .unwrap();
        assert_eq!(
            stored.listening.unwrap(),
            Listening {
                state: "finished".into(),
                position_s: 12.5,
                duration_s: Some(20.0),
                updated_at: Some("2026-12-10T00:00:00Z".into()),
            }
        );
        assert_eq!(
            fixture.args(),
            [
                "--json",
                "progress",
                id,
                "--position=12.5",
                "--duration=20",
                "--state=finished"
            ]
        );
        fixture
            .cli
            .set_progress(
                id,
                &Progress::Position {
                    position_s: 5.0,
                    duration_s: None,
                    finished: false,
                },
            )
            .unwrap();
        assert_eq!(fixture.args(), ["--json", "progress", id, "--position=5"]);
        fixture.response(json!({"item": fake.items[0], "applied": true}));
        assert_eq!(
            fixture
                .cli
                .set_progress(id, &Progress::Reset)
                .unwrap()
                .listening,
            None
        );
        assert_eq!(fixture.args(), ["--json", "progress", id, "--reset"]);
    }

    #[test]
    fn fake_progress_records_positions_finish_and_reset() {
        let mut cli = FakeCli::default();
        let id = "episode";
        cli.add(&[id.into()], &AddOptions::default()).unwrap();
        let partial = Progress::Position {
            position_s: 12.5,
            duration_s: None,
            finished: false,
        };
        let finished = Progress::Position {
            position_s: 25.0,
            duration_s: Some(20.0),
            finished: true,
        };

        let saved = cli.set_progress(id, &partial).unwrap();
        let listening = saved.listening.unwrap();
        assert_eq!(listening.state, "in_progress");
        assert_eq!(listening.position_s, 12.5);
        assert_eq!(listening.duration_s, None);
        let saved = cli.set_progress(id, &finished).unwrap();
        let listening = saved.listening.unwrap();
        assert_eq!(listening.state, "finished");
        assert_eq!(listening.position_s, 20.0);
        assert_eq!(listening.duration_s, Some(20.0));
        assert_eq!(
            cli.set_progress(id, &Progress::Reset).unwrap().listening,
            None
        );
        assert_eq!(cli.items[0].listening, None);
        assert_eq!(
            &cli.calls[1..],
            [
                Call::Progress(id.into(), partial),
                Call::Progress(id.into(), finished),
                Call::Progress(id.into(), Progress::Reset),
            ]
        );
    }

    #[test]
    fn import_item_passes_only_the_fields_given() {
        let fields = ImportFields {
            title: "-A title with spaces".into(),
            audio: Some("-episode with spaces.mp3".into()),
            review: Some("notes.md".into()),
            pdf: Some("paper.pdf".into()),
            authors: vec!["Ada Kim".into(), "Bo Lee".into()],
            year: Some(2024),
            venue: Some("-Venue".into()),
        };
        let mut fake = FakeCli::default();
        let imported = fake.import_item(&fields).unwrap();
        assert_eq!(fake.calls, [Call::Import(fields.clone())]);
        assert!(imported.created && imported.item.stages["review"].imported);
        assert!(imported.item.stages["script"].skipped);
        assert!(!fake.import_item(&fields).unwrap().created);

        let mut fixture = PromptFixture::new();
        fixture
            .response(json!({"item": imported.item, "created": true, "warnings": ["PDF warning"]}));
        let result = fixture.cli.import_item(&fields).unwrap();
        assert_eq!(result.item, imported.item);
        assert!(result.created);
        assert_eq!(result.warnings, ["PDF warning"]);
        assert_eq!(
            fixture.args(),
            [
                "--json",
                "import",
                "--title=-A title with spaces",
                "--audio=-episode with spaces.mp3",
                "--review=notes.md",
                "--pdf=paper.pdf",
                "--authors=Ada Kim;Bo Lee",
                "--year=2024",
                "--venue=-Venue",
            ],
        );

        fixture
            .cli
            .import_item(&ImportFields {
                title: "T".into(),
                review: Some("notes.txt".into()),
                ..ImportFields::default()
            })
            .unwrap();
        assert_eq!(
            fixture.args(),
            ["--json", "import", "--title=T", "--review=notes.txt"]
        );
    }

    #[test]
    fn process_prompt_set_uses_file_and_cleans_up_on_success_and_failure() {
        let mut fixture = PromptFixture::new();
        let text = "한글\n{{paper_meta}} 'quoted' $literal";
        fixture.response(json!({"kind": "review", "overridden": true}));
        fixture.cli.prompt_set("review", text).unwrap();
        fixture.assert_set_input(text);
        fs::write(fixture.directory.join("fail"), "").unwrap();
        fs::write(fixture.directory.join("response"), json!({"v": 1, "ok": false, "error": {"code": "error", "message": "Unknown placeholder"}}).to_string()).unwrap();
        let Error::Command(error) = fixture.cli.prompt_set("review", "{{unknown}}").unwrap_err()
        else {
            panic!("Expected CLI error");
        };
        assert_eq!(error.exit_code, Some(1));
        assert_eq!(error.error.unwrap().message, "Unknown placeholder");
        fixture.assert_set_input("{{unknown}}");
    }

    fn checked_fake() -> FakeCli {
        let mut fake = FakeCli {
            check_refs: true,
            ..FakeCli::default()
        };
        fake.add(
            &["2611.01234".into(), "10.5555/done".into()],
            &AddOptions::default(),
        )
        .unwrap();
        let done = &mut fake.items[1];
        for stage in done.stages.values_mut() {
            stage.state = "done".into();
        }
        FakeCli::refresh(done);
        fake
    }

    #[test]
    fn checked_add_tells_new_queued_finished_and_unknown_references_apart() {
        let mut fake = checked_fake();
        let asked: Vec<String> = [
            "https://example.org/new.pdf",
            "arXiv:2611.01234",
            "10.5555/DONE",
            "attention paper",
        ]
        .map(str::to_owned)
        .to_vec();
        let result = fake.add(&asked, &AddOptions::default()).unwrap();
        assert_eq!(result.created, [true, false, false]);
        let statuses: Vec<_> = result
            .items
            .iter()
            .map(|item| item.status.as_str())
            .collect();
        assert_eq!(statuses, ["queued", "queued", "ready"]);
        assert_eq!(result.items[0].id, "url-https://example.org/new.pdf");
        assert_eq!(result.items[0].source.kind, "url");
        assert_eq!(result.items[1].id, "arxiv-2611.01234");
        assert_eq!(
            result.errors,
            [AddError {
                reference: "attention paper".into(),
                code: "not_found".into(),
                message: "논문을 찾지 못했어요".into(),
            }]
        );
        // The new item waits at the bottom of the queue.
        let queue = fake.list(&ListOptions::default()).unwrap();
        assert_eq!(queue.last().unwrap().id, "url-https://example.org/new.pdf");
        assert_eq!(fake.items.len(), 3);
    }

    #[test]
    fn unchecked_add_still_takes_any_reference_as_its_id() {
        let mut fake = FakeCli::default();
        let result = fake.add(&["paper".into()], &AddOptions::default()).unwrap();
        assert_eq!(
            (result.items[0].id.as_str(), result.created[0]),
            ("paper", true)
        );
        assert!(result.errors.is_empty());
    }

    #[test]
    fn remove_and_retry_change_the_counts_status_reports() {
        let mut fake = checked_fake();
        let failed = &mut fake.items[0];
        failed.stages.get_mut("fetch").unwrap().state = "failed".into();
        FakeCli::refresh(failed);
        assert_eq!(fake.status().unwrap().queue["failed"], 1);
        fake.retry("arxiv-2611.01234", None).unwrap();
        let queue = fake.status().unwrap().queue;
        assert_eq!((queue["failed"], queue["queued"]), (0, 1));
        fake.remove("doi-10.5555/done", false).unwrap();
        let queue = fake.status().unwrap().queue;
        assert_eq!((queue["ready"], fake.items.len()), (0, 1));
    }
}
