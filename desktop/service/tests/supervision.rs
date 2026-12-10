use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use papercast_service::event::{EventLine, WorkerEvent};
use papercast_service::scheduler::DEFAULT_INTERVAL;
use papercast_service::worker::{
    Job, RunOutcome, RunningWorker, WorkerConfig, command_args, spawn,
};
use papercast_service::{Service, ServiceMessage};

const TEST_TIMEOUT: Duration = Duration::from_secs(3);
const STARTED: &str = r#"printf '{"v":1,"ts":"2026-12-06T00:00:00Z","run_id":"test","event":"started","trigger":"app","mode":"%s","pid":%s}\n' "$1" "$$""#;
const FINISHED: &str = r#"printf '{"v":1,"ts":"2026-12-06T00:00:01Z","run_id":"test","event":"finished","exit_code":0,"summary":{}}'"#;

struct Fixture {
    directory: PathBuf,
    config: WorkerConfig,
}

impl Fixture {
    fn new(body: &str) -> Self {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "papercast-service-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let fixture = Self {
            config: WorkerConfig {
                program: directory.join("worker.sh"),
                grace: Duration::from_millis(200),
                max_run: Duration::from_secs(5),
                ..WorkerConfig::default()
            },
            directory,
        };
        fs::write(&fixture.config.program, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&fixture.config.program, fs::Permissions::from_mode(0o700)).unwrap();
        fixture
    }

    fn spawn(&self) -> (RunningWorker, Receiver<EventLine>) {
        let (tx, rx) = mpsc::channel();
        let worker = spawn(&self.config, Job::Tick, move |event| {
            let _ = tx.send(event);
        })
        .unwrap();
        (worker, rx)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn outcome(mut worker: RunningWorker, stop: bool) -> RunOutcome {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        if stop {
            worker.stop();
        }
        let _ = tx.send(worker.wait());
    });
    rx.recv_timeout(TEST_TIMEOUT).expect("worker did not exit")
}

#[test]
fn worker_streams_ordered_events_and_keeps_a_bounded_stderr_tail() {
    let fixture = Fixture::new(&format!(
        "{STARTED}\nprintf 'a non-JSON log\\n'\nprintf '%05000dEND' 0 >&2\n{FINISHED}"
    ));
    let (worker, events) = fixture.spawn();
    let result = outcome(worker, false);

    let events: Vec<_> = events.try_iter().collect();
    assert_eq!(events.len(), 2);
    assert!(matches!(&events[0].event, WorkerEvent::Started { mode, .. } if mode == "tick"));
    assert!(matches!(
        events[1].event,
        WorkerEvent::Finished { exit_code: 0, .. }
    ));
    assert!(events.iter().all(|event| event.run_id == "test"));
    assert_eq!(result.exit_code, Some(0));
    assert!(result.finished_event_seen);
    assert_eq!(result.stderr_tail.len(), 4096);
    assert!(result.stderr_tail.ends_with("END"));
}

#[test]
fn process_exit_without_finished_event_is_reported_even_with_exit_zero() {
    let fixture = Fixture::new(STARTED);
    let result = outcome(fixture.spawn().0, false);
    assert_eq!(result.exit_code, Some(0));
    assert!(!result.finished_event_seen);
    assert!(!result.busy());
}

#[test]
fn busy_exit_has_its_own_service_message() {
    let fixture = Fixture::new("exit 4");
    assert!(outcome(fixture.spawn().0, false).busy());
    let (tx, rx) = mpsc::channel();
    let mut service = Service::start(fixture.config.clone(), DEFAULT_INTERVAL, tx);
    assert!(matches!(
        rx.recv_timeout(TEST_TIMEOUT).unwrap(),
        ServiceMessage::Busy
    ));
    service.shutdown();
}

fn graceful_worker() -> String {
    format!(
        "finish() {{ {FINISHED}; exit 0; }}\ntrap finish TERM\n{STARTED}\nwhile :; do sleep 0.05; done"
    )
}

#[test]
fn sigterm_allows_graceful_exit() {
    let fixture = Fixture::new(&graceful_worker());
    let (worker, events) = fixture.spawn();
    events.recv_timeout(TEST_TIMEOUT).unwrap();
    let started = Instant::now();
    let result = outcome(worker, true);
    assert!(started.elapsed() < fixture.config.grace + Duration::from_millis(200));
    assert_eq!(result.exit_code, Some(0));
    assert!(result.finished_event_seen);
    assert!(result.stopped_by_user);
    assert!(!result.killed);
    assert!(!result.timed_out);
}

#[test]
fn sigkill_reaches_the_group_when_sigterm_is_ignored() {
    assert_group_cleaned("trap '' TERM", true);
}

#[test]
fn sigkill_reaches_a_descendant_after_the_leader_exits() {
    assert_group_cleaned("trap 'exit 0' TERM", true);
}

#[test]
fn drop_stops_the_group_with_a_bounded_wait() {
    assert_group_cleaned("trap '' TERM", false);
}

fn assert_group_cleaned(leader_trap: &str, explicit_stop: bool) {
    let mut fixture = Fixture::new(&format!(
        "{leader_trap}\nsh -c 'trap \"\" TERM; echo $$ > \"$1/child.pid\"; exec sleep 60' child \"$2\" &\n\
         while [ ! -s \"$2/child.pid\" ]; do sleep 0.05; done\n{STARTED}\nwait"
    ));
    fixture.config.home = Some(fixture.directory.clone());
    let (worker, events) = fixture.spawn();
    events.recv_timeout(TEST_TIMEOUT).unwrap();
    let pid = fs::read_to_string(fixture.directory.join("child.pid")).unwrap();
    let pid = pid.trim();
    assert!(process_running(pid));

    if explicit_stop {
        let result = outcome(worker, true);
        assert!(result.stopped_by_user);
        assert!(result.killed);
    } else {
        let started = Instant::now();
        drop(worker);
        assert!(started.elapsed() < fixture.config.grace + Duration::from_millis(200));
    }

    let started = Instant::now();
    while process_running(pid) {
        assert!(
            started.elapsed() < TEST_TIMEOUT,
            "descendant {pid} is still running"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

fn process_running(pid: &str) -> bool {
    // A killed orphan can still appear in the process table while awaiting reaping.
    let output = Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .output()
        .unwrap();
    let state = String::from_utf8(output.stdout).unwrap();
    let state = state.trim();
    !state.is_empty() && !state.starts_with('Z')
}

#[test]
fn max_run_applies_even_before_wait_is_called() {
    let mut fixture = Fixture::new(&graceful_worker());
    fixture.config.max_run = Duration::from_secs(1);
    let (worker, events) = fixture.spawn();
    assert!(matches!(
        events.recv_timeout(TEST_TIMEOUT).unwrap().event,
        WorkerEvent::Started { .. }
    ));
    assert!(matches!(
        events.recv_timeout(TEST_TIMEOUT).unwrap().event,
        WorkerEvent::Finished { .. }
    ));
    let result = outcome(worker, false);
    assert!(result.timed_out);
    assert!(!result.stopped_by_user);
    assert!(!result.killed);
}

#[test]
fn service_ignores_overlapping_requests_and_runs_manually_while_paused() {
    let fixture = Fixture::new(&graceful_worker());
    let (tx, rx) = mpsc::channel();
    let mut service = Service::start(fixture.config.clone(), DEFAULT_INTERVAL, tx);
    assert_started(&rx, "tick");
    service.pause();
    service.run_now();
    service.run_item("paper".into(), Some("review".into()));
    service.stop_current();
    assert_stopped(&rx);
    assert!(matches!(
        rx.recv_timeout(Duration::from_millis(150)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));

    service.run_item("paper".into(), Some("review".into()));
    assert_started(&rx, "run");
    service.shutdown();
    assert_stopped(&rx);
    assert!(matches!(
        rx.recv_timeout(TEST_TIMEOUT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}

#[test]
fn paused_start_runs_nothing_until_asked() {
    let fixture = Fixture::new(&graceful_worker());
    let (tx, rx) = mpsc::channel();
    let mut service = Service::start_paused(fixture.config.clone(), DEFAULT_INTERVAL, tx);
    assert!(matches!(
        rx.recv_timeout(Duration::from_millis(300)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    service.run_now();
    assert_started(&rx, "tick");
    service.shutdown();
    assert_stopped(&rx);
}

#[test]
fn resuming_respects_the_previous_start_time() {
    let fixture = Fixture::new(&graceful_worker());
    let interval = Duration::from_secs(1);
    for age in [Duration::ZERO, interval] {
        let (tx, rx) = mpsc::channel();
        let mut service = Service::start_paused(fixture.config.clone(), interval, tx);
        service.resume_after(Some(SystemTime::now() - age));
        if age.is_zero() {
            assert!(matches!(
                rx.recv_timeout(Duration::from_millis(150)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ));
        } else {
            assert!(matches!(
                rx.recv_timeout(Duration::from_millis(750)),
                Ok(ServiceMessage::Event(EventLine {
                    event: WorkerEvent::Started { mode, .. },
                    ..
                })) if mode == "tick"
            ));
        }
        service.shutdown();
    }
}

#[test]
fn service_launches_another_tick_when_the_interval_elapses() {
    let fixture = Fixture::new(&format!("{STARTED}\n{FINISHED}"));
    let (tx, rx) = mpsc::channel();
    let mut service = Service::start(fixture.config.clone(), Duration::from_millis(200), tx);

    for _ in 0..2 {
        assert_started(&rx, "tick");
        assert!(matches!(
            rx.recv_timeout(TEST_TIMEOUT).unwrap(),
            ServiceMessage::Event(_)
        ));
        assert!(matches!(
            rx.recv_timeout(TEST_TIMEOUT).unwrap(),
            ServiceMessage::RunFinished(RunOutcome {
                finished_event_seen: true,
                ..
            })
        ));
    }
    service.shutdown();
}

fn assert_started(rx: &Receiver<ServiceMessage>, expected_mode: &str) {
    assert!(matches!(
        rx.recv_timeout(TEST_TIMEOUT).unwrap(),
        ServiceMessage::Event(EventLine { event: WorkerEvent::Started { mode, .. }, .. })
            if mode == expected_mode
    ));
}

fn assert_stopped(rx: &Receiver<ServiceMessage>) {
    assert!(matches!(
        rx.recv_timeout(TEST_TIMEOUT).unwrap(),
        ServiceMessage::Event(EventLine {
            event: WorkerEvent::Finished { .. },
            ..
        })
    ));
    assert!(matches!(
        rx.recv_timeout(TEST_TIMEOUT).unwrap(),
        ServiceMessage::RunFinished(RunOutcome {
            stopped_by_user: true,
            finished_event_seen: true,
            ..
        })
    ));
}

#[test]
fn command_args_keep_home_global_and_leave_scheduling_to_the_service() {
    let mut config = WorkerConfig::default();
    assert_eq!(
        command_args(&config, &Job::Tick),
        ["tick", "--trigger", "app", "--events", "jsonl"]
    );
    config.home = Some("some home".into());
    let job = Job::RunItem {
        item: "paper".into(),
        until: Some("review".into()),
    };
    assert_eq!(
        command_args(&config, &job),
        [
            "--home",
            "some home",
            "run",
            "--item",
            "paper",
            "--until",
            "review",
            "--trigger",
            "app",
            "--events",
            "jsonl"
        ]
    );
}
