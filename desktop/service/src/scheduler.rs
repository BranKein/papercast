use std::time::{Duration, SystemTime};

pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Debug)]
pub struct Scheduler {
    interval: Duration,
    paused: bool,
    last_started: Option<SystemTime>,
    running: bool,
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new(DEFAULT_INTERVAL)
    }
}

impl Scheduler {
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            paused: false,
            last_started: None,
            running: false,
        }
    }

    pub fn due(&self, now: SystemTime) -> bool {
        self.next_due(now).is_some_and(|due| due <= now)
    }

    pub fn next_due(&self, now: SystemTime) -> Option<SystemTime> {
        if self.paused || self.running {
            return None;
        }
        match self.last_started {
            Some(last) => last.checked_add(self.interval).map(|due| due.max(now)),
            None => Some(now),
        }
    }

    pub fn mark_started(&mut self, now: SystemTime) {
        self.last_started = Some(now);
        self.running = true;
    }

    pub fn set_last_started(&mut self, started: SystemTime) {
        if self.last_started.is_none_or(|last| started > last) {
            self.last_started = Some(started);
        }
    }

    pub fn mark_finished(&mut self) {
        self.running = false;
    }

    pub fn pause(&mut self) {
        self.paused = true;
    }

    pub fn resume(&mut self) {
        self.paused = false;
    }

    /// A manual run can start while automatic scheduling is paused.
    pub fn run_now(&self) -> bool {
        !self.running
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_start_only_moves_the_next_run_forward() {
        let mut scheduler = Scheduler::default();
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(60);
        scheduler.set_last_started(start);
        scheduler.set_last_started(SystemTime::UNIX_EPOCH);
        assert_eq!(scheduler.next_due(start), Some(start + DEFAULT_INTERVAL));

        scheduler.mark_started(start + Duration::from_secs(1));
        scheduler.mark_finished();
        scheduler.set_last_started(start);
        assert_eq!(
            scheduler.next_due(start),
            Some(start + Duration::from_secs(1) + DEFAULT_INTERVAL)
        );
    }

    #[test]
    fn runs_immediately_then_every_six_hours_from_start() {
        let mut scheduler = Scheduler::default();
        let now = SystemTime::UNIX_EPOCH;
        let next = now + Duration::from_secs(21_600);
        assert!(scheduler.due(now));
        scheduler.mark_started(now);
        assert!(!scheduler.due(next));
        assert!(!scheduler.run_now());
        assert_eq!(scheduler.next_due(now), None);
        scheduler.mark_finished();
        assert!(!scheduler.due(next - Duration::from_secs(1)));
        assert!(scheduler.due(next));
        assert_eq!(scheduler.next_due(now), Some(next));
        assert!(scheduler.run_now());
    }

    #[test]
    fn pause_suppresses_automatic_runs_but_allows_manual_runs() {
        let mut scheduler = Scheduler::default();
        let now = SystemTime::UNIX_EPOCH;
        scheduler.pause();
        assert!(!scheduler.due(now));
        assert!(scheduler.run_now());
        assert_eq!(scheduler.next_due(now), None);
        scheduler.resume();
        assert!(scheduler.due(now));
    }
}
