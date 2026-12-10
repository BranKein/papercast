pub mod cli;
pub mod event;
pub mod locate;
pub mod scheduler;
pub mod time;
pub mod worker;

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use event::EventLine;
use scheduler::Scheduler;
use worker::{Job, RunOutcome, RunningWorker, WorkerConfig};

#[derive(Debug)]
pub enum ServiceMessage {
    Event(EventLine),
    RunFinished(RunOutcome),
    Busy,
    SpawnFailed(String),
}

enum Command {
    Run(Job),
    Pause,
    Resume(Option<SystemTime>),
    Stop,
    Shutdown,
}

pub struct Service {
    commands: Sender<Command>,
    thread: Option<JoinHandle<()>>,
}

impl Service {
    pub fn start(config: WorkerConfig, interval: Duration, tx: Sender<ServiceMessage>) -> Self {
        Self::spawn(config, interval, tx, false)
    }

    /// Like `start`, but automatic runs stay off until `resume`; only `run_now`/`run_item` run work.
    pub fn start_paused(
        config: WorkerConfig,
        interval: Duration,
        tx: Sender<ServiceMessage>,
    ) -> Self {
        Self::spawn(config, interval, tx, true)
    }

    fn spawn(
        config: WorkerConfig,
        interval: Duration,
        tx: Sender<ServiceMessage>,
        paused: bool,
    ) -> Self {
        let (commands, rx) = mpsc::channel();
        if paused {
            // Queued before the thread exists, so the first loop turn reads Pause before any tick.
            let _ = commands.send(Command::Pause);
        }
        let thread = thread::spawn(move || run_service(config, interval, rx, tx));
        Self {
            commands,
            thread: Some(thread),
        }
    }

    pub fn run_now(&self) {
        let _ = self.commands.send(Command::Run(Job::Tick));
    }

    pub fn run_item(&self, item: String, until: Option<String>) {
        let _ = self
            .commands
            .send(Command::Run(Job::RunItem { item, until }));
    }

    pub fn pause(&self) {
        let _ = self.commands.send(Command::Pause);
    }

    pub fn resume(&self) {
        self.resume_after(None);
    }

    pub fn resume_after(&self, last_started: Option<SystemTime>) {
        let _ = self.commands.send(Command::Resume(last_started));
    }

    pub fn stop_current(&self) {
        let _ = self.commands.send(Command::Stop);
    }

    pub fn shutdown(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = self.commands.send(Command::Shutdown);
            let _ = thread.join();
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run_service(
    config: WorkerConfig,
    interval: Duration,
    commands: Receiver<Command>,
    messages: Sender<ServiceMessage>,
) {
    let mut scheduler = Scheduler::new(interval);
    let mut running: Option<RunningWorker> = None;

    loop {
        if let Some(outcome) = running.as_mut().and_then(RunningWorker::try_wait) {
            running = None;
            scheduler.mark_finished();
            send_outcome(&messages, outcome);
        }

        let now = SystemTime::now();
        let command = if running.is_some() {
            // shortcut: poll the active worker result, multiplex messages if more sources are added.
            commands.recv_timeout(Duration::from_millis(100))
        } else if let Some(next) = scheduler.next_due(now) {
            commands.recv_timeout(next.duration_since(now).unwrap_or_default())
        } else {
            commands.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };

        let job = match command {
            Ok(Command::Run(job)) if scheduler.run_now() => job,
            Err(RecvTimeoutError::Timeout) if scheduler.due(SystemTime::now()) => Job::Tick,
            Ok(Command::Pause) => {
                scheduler.pause();
                continue;
            }
            Ok(Command::Resume(last_started)) => {
                if let Some(last_started) = last_started {
                    scheduler.set_last_started(last_started);
                }
                scheduler.resume();
                continue;
            }
            Ok(Command::Stop) => {
                if let Some(worker) = &running {
                    worker.request_stop();
                }
                continue;
            }
            Ok(Command::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Command::Run(_)) | Err(RecvTimeoutError::Timeout) => continue,
        };

        scheduler.mark_started(SystemTime::now());
        let events = messages.clone();
        match worker::spawn(&config, job, move |event| {
            let _ = events.send(ServiceMessage::Event(event));
        }) {
            Ok(worker) => running = Some(worker),
            Err(error) => {
                scheduler.mark_finished();
                let _ = messages.send(ServiceMessage::SpawnFailed(error.to_string()));
            }
        }
    }

    if let Some(mut worker) = running {
        worker.stop();
        send_outcome(&messages, worker.wait());
    }
}

fn send_outcome(messages: &Sender<ServiceMessage>, outcome: RunOutcome) {
    let message = if outcome.busy() {
        ServiceMessage::Busy
    } else {
        ServiceMessage::RunFinished(outcome)
    };
    let _ = messages.send(message);
}
