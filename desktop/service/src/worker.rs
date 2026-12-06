use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use crate::event::{EventLine, WorkerEvent, parse_line};

const CHECK_INTERVAL: Duration = Duration::from_millis(25);
const OUTPUT_DRAIN_TIMEOUT: Duration = Duration::from_millis(250);
const STDERR_LIMIT: usize = 4096;

#[derive(Debug, Clone)]
pub struct WorkerConfig {
    pub program: PathBuf,
    pub home: Option<PathBuf>,
    pub grace: Duration,
    pub max_run: Duration,
}

impl Default for WorkerConfig {
    fn default() -> Self {
        Self {
            program: "papercast-cli".into(),
            home: None,
            grace: Duration::from_secs(10),
            max_run: Duration::from_secs(3 * 60 * 60),
        }
    }
}

#[derive(Debug)]
pub enum Job {
    Tick,
    RunItem { item: String, until: String },
}

pub fn command_args(config: &WorkerConfig, job: &Job) -> Vec<OsString> {
    let mut args = Vec::new();
    if let Some(home) = &config.home {
        args.extend(["--home".into(), home.as_os_str().into()]);
    }
    match job {
        Job::Tick => args.push("tick".into()),
        Job::RunItem { item, until } => {
            args.extend([
                "run".into(),
                "--item".into(),
                item.into(),
                "--until".into(),
                until.into(),
            ]);
        }
    }
    args.extend(["--trigger", "app", "--events", "jsonl"].map(OsString::from));
    args
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunOutcome {
    pub exit_code: Option<i32>,
    pub finished_event_seen: bool,
    pub killed: bool,
    pub timed_out: bool,
    pub stopped_by_user: bool,
    pub stderr_tail: String,
}

impl RunOutcome {
    pub fn busy(&self) -> bool {
        self.exit_code == Some(4)
    }
}

pub struct RunningWorker {
    stop_tx: Sender<Instant>,
    outcome_rx: Receiver<RunOutcome>,
    outcome: Option<RunOutcome>,
    grace: Duration,
}

/// The event callback runs on the stdout reader thread and should return promptly.
pub fn spawn(
    config: &WorkerConfig,
    job: Job,
    mut on_event: impl FnMut(EventLine) + Send + 'static,
) -> io::Result<RunningWorker> {
    let mut child = Command::new(&config.program)
        .args(command_args(config, &job))
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let started = Instant::now();
    let stdout = child.stdout.take().expect("stdout is piped");
    let stderr = child.stderr.take().expect("stderr is piped");
    let (stdout_tx, stdout_rx) = mpsc::channel();
    let (stderr_tx, stderr_rx) = mpsc::channel();
    let (stop_tx, stop_rx) = mpsc::channel();
    let (outcome_tx, outcome_rx) = mpsc::channel();
    let WorkerConfig { grace, max_run, .. } = *config;

    thread::spawn(move || {
        for line in BufReader::new(stdout).split(b'\n').map_while(Result::ok) {
            if let Some(event) = std::str::from_utf8(&line).ok().and_then(parse_line) {
                if matches!(event.event, WorkerEvent::Finished { .. }) {
                    let _ = stdout_tx.send(());
                }
                on_event(event);
            }
        }
    });
    thread::spawn(move || {
        let _ = stderr_tx.send(stderr_tail(stderr));
    });
    thread::spawn(move || {
        let mut outcome = supervise(&mut child, &stop_rx, started, max_run, grace);

        // shortcut: allow a bounded drain after exit, make pipes cancellable if descendants retain them.
        let drain_started = Instant::now();
        while stdout_rx
            .recv_timeout(OUTPUT_DRAIN_TIMEOUT.saturating_sub(drain_started.elapsed()))
            .is_ok()
        {
            outcome.finished_event_seen = true;
        }
        let remaining = OUTPUT_DRAIN_TIMEOUT.saturating_sub(drain_started.elapsed());
        outcome.stderr_tail = stderr_rx.recv_timeout(remaining).unwrap_or_default();
        let _ = outcome_tx.send(outcome);
    });

    Ok(RunningWorker {
        stop_tx,
        outcome_rx,
        outcome: None,
        grace,
    })
}

impl RunningWorker {
    pub fn stop(&mut self) {
        if self.outcome.is_none() {
            self.request_stop();
            self.outcome = Some(self.outcome_rx.recv().unwrap_or_default());
        }
    }

    pub fn wait(mut self) -> RunOutcome {
        self.outcome
            .get_or_insert_with(|| self.outcome_rx.recv().unwrap_or_default())
            .clone()
    }

    pub(crate) fn try_wait(&mut self) -> Option<RunOutcome> {
        if self.outcome.is_none() {
            self.outcome = match self.outcome_rx.try_recv() {
                Ok(outcome) => Some(outcome),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(RunOutcome::default()),
            };
        }
        self.outcome.clone()
    }

    pub(crate) fn request_stop(&self) {
        let _ = self.stop_tx.send(Instant::now());
    }
}

impl Drop for RunningWorker {
    fn drop(&mut self) {
        if self.outcome.is_none() {
            self.request_stop();
            let _ = self.outcome_rx.recv_timeout(self.grace);
        }
    }
}

fn supervise(
    child: &mut Child,
    stop_rx: &Receiver<Instant>,
    started: Instant,
    max_run: Duration,
    grace: Duration,
) -> RunOutcome {
    let mut outcome = RunOutcome::default();
    let stop_started = loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                outcome.exit_code = status.code();
                return outcome;
            }
            Ok(None) => {}
            Err(_) => break Instant::now(),
        }

        // shortcut: poll child exit while running, replace if process checks become costly.
        let remaining = max_run.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            outcome.timed_out = true;
            break Instant::now();
        }
        match stop_rx.recv_timeout(remaining.min(CHECK_INTERVAL)) {
            Ok(requested) => {
                outcome.stopped_by_user = true;
                break requested;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break Instant::now(),
        }
    };

    outcome.killed = terminate(child, stop_started, grace);
    outcome.exit_code = child.wait().ok().and_then(|status| status.code());
    outcome
}

fn terminate(child: &mut Child, started: Instant, grace: Duration) -> bool {
    let group = child.id() as libc::pid_t;
    if !signal_group(group, libc::SIGTERM) {
        return false;
    }

    loop {
        // Reap the leader, then check whether any other group members remain.
        let _ = child.try_wait();
        if !signal_group(group, 0) {
            return false;
        }

        let remaining = grace.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return signal_group(group, libc::SIGKILL);
        }
        thread::sleep(remaining.min(CHECK_INTERVAL));
    }
}

fn signal_group(group: libc::pid_t, signal: libc::c_int) -> bool {
    // The child was started as the leader of its own group.
    unsafe { libc::killpg(group, signal) == 0 }
}

fn stderr_tail(mut stderr: impl Read) -> String {
    let mut buffer = [0; STDERR_LIMIT];
    let mut tail = Vec::with_capacity(STDERR_LIMIT);
    while let Ok(n) = stderr.read(&mut buffer) {
        if n == 0 {
            break;
        }
        let excess = (tail.len() + n).saturating_sub(STDERR_LIMIT);
        tail.drain(..excess);
        tail.extend_from_slice(&buffer[..n]);
    }
    String::from_utf8_lossy(&tail).into_owned()
}
