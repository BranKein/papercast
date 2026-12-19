//! E: mini player. Hidden until something has been played.
use std::{
    cell::Cell,
    collections::VecDeque,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use gpui::{
    App, Bounds, Context, Entity, FontWeight, Global, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Render, Role, StatefulInteractiveElement, Styled, Task,
    Toggled, Window, canvas, div, prelude::FluentBuilder, px,
};
use papercast_audio::Error as AudioError;
use papercast_service::cli::{Cli, Item, Listening, Progress};

use crate::{
    layout::MINI_PLAYER_H,
    playback::{self, PlaybackStore, SPEEDS, Session, store_path},
    state::AppState,
    theme::{Colors, FS_SM, FS_XS, R_MD, SP_2, SP_3, SP_4, Theme},
};

const BACK: Duration = Duration::from_secs(15);
const FORWARD: Duration = Duration::from_secs(15);
const TICK: Duration = Duration::from_millis(400);
const SAVE_INTERVAL: Duration = Duration::from_secs(10);
const FINISH_MARGIN: Duration = Duration::from_secs(10);
const RESUME_MARGIN: Duration = Duration::from_secs(5);
const SAVE_ERROR: &str = "재생 기록을 저장하지 못했어요";

/// Lets other views start playback without owning the player.
pub struct Handle(pub Entity<MiniPlayer>);
impl Global for Handle {}

pub struct Snapshot {
    pub playing: bool,
    pub position: Duration,
    pub duration: Option<Duration>,
    pub speed: f32,
}

impl Snapshot {
    pub fn fraction(&self) -> f32 {
        self.duration
            .filter(|duration| !duration.is_zero())
            .map_or(0.0, |duration| {
                (self.position.as_secs_f32() / duration.as_secs_f32()).min(1.0)
            })
    }
}

type ProgressWrite = (String, Progress);

#[derive(Default)]
struct ProgressQueue {
    pending: VecDeque<ProgressWrite>,
    writing: Option<ProgressWrite>,
    scheduled: bool,
}

impl ProgressQueue {
    fn push(&mut self, id: &str, progress: Progress) -> bool {
        self.pending.retain(|(item, _)| item != id);
        self.pending.push_back((id.to_owned(), progress));
        !std::mem::replace(&mut self.scheduled, true)
    }

    fn next(&mut self) -> Option<ProgressWrite> {
        self.writing = self.pending.pop_front();
        self.scheduled = self.writing.is_some();
        self.writing.clone()
    }

    fn latest(&self, id: &str) -> Option<Progress> {
        self.pending
            .iter()
            .chain(self.writing.iter())
            .find(|(item, _)| item == id)
            .map(|(_, progress)| *progress)
    }
}

fn write_progress(cli: &mut dyn Cli, writes: &Mutex<ProgressQueue>) -> Vec<Item> {
    let mut saved = Vec::new();
    let mut error = None;
    loop {
        let next = writes.lock().unwrap().next();
        let Some((id, progress)) = next else { break };
        match cli.set_progress(&id, &progress) {
            Ok(item) => saved.push(item),
            Err(failure) => {
                error.get_or_insert(failure);
            }
        }
    }
    if let Some(error) = error {
        eprintln!("listening progress: {error}");
    }
    saved
}

pub struct MiniPlayer {
    player: Option<Box<dyn Session>>,
    item: Option<String>,
    title: String,
    store: PlaybackStore,
    state: Entity<AppState>,
    playback_home: Option<PathBuf>,
    progress: Arc<Mutex<ProgressQueue>>,
    last_progress: Instant,
    playing: bool,
    has_script: bool,
    subtitles: bool,
    error: Option<String>,
    /// Alive only while playing, so a paused player runs no timer.
    ticker: Option<Task<()>>,
    bar: Rc<Cell<Bounds<Pixels>>>,
}

impl MiniPlayer {
    pub fn new(state: Entity<AppState>) -> Self {
        Self::with_store(state, PlaybackStore::load(store_path()))
    }

    /// Speed and positions live only in memory; `playback.json` is never read or written.
    pub fn in_memory(state: Entity<AppState>) -> Self {
        Self::with_store(state, PlaybackStore::load(None))
    }

    fn with_store(state: Entity<AppState>, store: PlaybackStore) -> Self {
        Self {
            player: None,
            item: None,
            title: String::new(),
            store,
            state,
            playback_home: None,
            progress: Arc::default(),
            last_progress: Instant::now(),
            playing: false,
            has_script: false,
            subtitles: false,
            error: None,
            ticker: None,
            bar: Rc::default(),
        }
    }

    pub fn visible(&self) -> bool {
        self.player.is_some() || self.error.is_some()
    }

    pub fn current(&self) -> Option<&str> {
        self.player.as_ref()?;
        self.item.as_deref()
    }

    pub fn title(&self) -> Option<&str> {
        self.current().map(|_| self.title.as_str())
    }

    pub fn subtitles(&self) -> bool {
        self.subtitles
    }

    pub fn toggle_subtitles(&mut self, cx: &mut Context<Self>) {
        self.subtitles = !self.subtitles;
        cx.notify();
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            playing: self.playing,
            position: self
                .player
                .as_ref()
                .map_or(Duration::ZERO, |player| player.position()),
            duration: self.player.as_ref().and_then(|player| player.duration()),
            speed: self.store.speed,
        }
    }

    pub fn resume_point(&self, item: &Item, cx: &App) -> Option<Duration> {
        let pending = if self.playback_home == self.state.read(cx).data_home() {
            self.progress.lock().unwrap().latest(&item.id)
        } else {
            None
        };
        resume_point(
            item.listening.as_ref(),
            pending,
            self.store.position(&item.id),
        )
    }

    pub fn error_for(&self, id: &str) -> Option<&str> {
        self.error
            .as_deref()
            .filter(|_| self.item.as_deref() == Some(id))
    }

    /// Opens `path` and starts playing it.
    pub fn play(
        &mut self,
        item_id: String,
        path: PathBuf,
        title: String,
        start: Option<Duration>,
        has_script: bool,
        cx: &mut Context<Self>,
    ) {
        self.error = None;
        self.set_playing(false, cx);
        let home = self.state.read(cx).data_home();
        if self.playback_home != home {
            self.playback_home = home;
            self.progress = Arc::default();
        }
        self.item = Some(item_id);
        self.title = title;
        self.has_script = has_script;
        match playback::open(&path, cx).and_then(|player| {
            player.set_speed(self.store.speed)?;
            Ok(player)
        }) {
            Ok(mut player) => {
                if let Some(position) = start
                    && let Err(error) = player.seek(position)
                {
                    self.error = Some(format!("이동할 수 없어요: {error}"));
                }
                self.player = Some(player);
                if !self.at_end() {
                    self.set_playing(true, cx);
                } else {
                    self.record_position(cx);
                }
            }
            Err(error) => {
                self.player = None;
                eprintln!("audio: {error}");
                self.error = Some(open_error(&error));
            }
        }
        cx.notify();
    }

    /// Stops and hides the player without saving the position. Only for front ends that
    /// start a screen state over (the design mockup); the app has no close control.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.ticker = None;
        self.player = None;
        self.item = None;
        self.playing = false;
        self.subtitles = false;
        self.error = None;
        cx.notify();
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.player.is_some() {
            if !self.playing && self.at_end() && !self.seek_to(Duration::ZERO, cx) {
                return;
            }
            self.set_playing(!self.playing, cx);
            cx.notify();
        }
    }

    fn set_playing(&mut self, playing: bool, cx: &mut Context<Self>) {
        let Some(player) = &self.player else { return };
        self.playing = playing;
        if playing {
            player.play();
            self.last_progress = Instant::now();
            self.ticker = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    let alive = this.update(cx, |this, cx| {
                        if this.at_end() {
                            this.set_playing(false, cx);
                        } else if save_due(this.last_progress.elapsed()) {
                            this.record_position(cx);
                        }
                        cx.notify();
                        this.playing
                    });
                    if !alive.unwrap_or(false) {
                        break;
                    }
                }
            }));
        } else {
            player.pause();
            self.ticker = None;
            self.record_position(cx);
        }
    }

    fn at_end(&self) -> bool {
        self.player
            .as_ref()
            .is_some_and(|p| p.has_ended() || p.duration().is_some_and(|d| p.position() >= d))
    }

    fn queue_position(&mut self, cx: &Context<Self>) -> bool {
        let (Some(id), Some(player)) = (&self.item, &self.player) else {
            return false;
        };
        self.last_progress = Instant::now();
        if self.playback_home != self.state.read(cx).data_home() {
            return false;
        }
        let progress = playback_progress(player.position(), player.duration(), self.at_end());
        self.progress.lock().unwrap().push(id, progress)
    }

    pub fn record_position(&mut self, cx: &mut Context<Self>) {
        if !self.queue_position(cx) {
            return;
        }
        let writes = self.progress.clone();
        let player = cx.weak_entity();
        let home = self.playback_home.clone();
        self.state.update(cx, |state, cx| {
            let background_writes = writes.clone();
            state.with_cli(
                cx,
                move |cli| Ok(write_progress(cli, &background_writes)),
                move |state, result, cx| match result {
                    Ok(saved) if state.data_home() == home => {
                        player
                            .update(cx, |player, _| player.clear_legacy_positions(&saved))
                            .ok();
                        state.apply_listening(saved, cx);
                    }
                    Ok(_) => {}
                    Err(error) => {
                        *writes.lock().unwrap() = ProgressQueue::default();
                        eprintln!("listening progress: {error}");
                    }
                },
            );
        });
    }

    pub fn flush_on_quit(&mut self, cx: &mut Context<Self>) -> Task<()> {
        if let Some(player) = &self.player {
            player.pause();
        }
        self.ticker = None;
        self.queue_position(cx);
        if self.playback_home != self.state.read(cx).data_home()
            || !self.progress.lock().unwrap().scheduled
        {
            return Task::ready(());
        }
        let writes = self.progress.clone();
        // GPUI can await this drain during quit without a foreground callback.
        let task = self.state.read(cx).start_cli_task(cx, move |cli| {
            write_progress(cli, &writes);
            Ok(())
        });
        cx.background_executor().spawn(async move {
            if let Err(error) = task.await {
                eprintln!("listening progress: {error}");
            }
        })
    }

    fn clear_legacy_positions(&mut self, saved: &[Item]) {
        let mut changed = false;
        for item in saved {
            changed |= self.store.clear_position(&item.id);
        }
        if changed && let Err(error) = self.store.save() {
            eprintln!("listening progress: {error}");
        }
    }

    fn save_store(&mut self) {
        if self.store.save().is_err() {
            self.error = Some(SAVE_ERROR.to_owned());
        } else if self.error.as_deref() == Some(SAVE_ERROR) {
            self.error = None;
        }
    }

    fn seek_to(&mut self, position: Duration, cx: &mut Context<Self>) -> bool {
        let Some(player) = &mut self.player else {
            return false;
        };
        if let Err(error) = player.seek(position) {
            self.error = Some(format!("이동할 수 없어요: {error}"));
            cx.notify();
            return false;
        }
        self.error = None;
        if self.at_end() {
            self.set_playing(false, cx);
        } else if !self.playing {
            self.record_position(cx);
        }
        cx.notify();
        true
    }

    pub fn skip(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(player) = &self.player else { return };
        let target = if forward {
            skip_forward(player.position(), player.duration())
        } else {
            skip_back(player.position())
        };
        self.seek_to(target, cx);
    }

    pub fn cycle_speed(&mut self, cx: &mut Context<Self>) {
        let Some(player) = &self.player else { return };
        let next = next_speed(self.store.speed);
        match player.set_speed(next) {
            Ok(()) => {
                self.store.speed = next;
                self.error = None;
                self.save_store();
            }
            Err(error) => self.error = Some(format!("배속을 바꿀 수 없어요: {error}")),
        }
        cx.notify();
    }

    pub fn click_bar(
        &mut self,
        event: &MouseDownEvent,
        bounds: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(duration) = self.player.as_ref().and_then(|player| player.duration()) else {
            return;
        };
        let width = f32::from(bounds.size.width);
        if width <= 0.0 {
            return;
        }
        let fraction = f32::from(event.position.x - bounds.origin.x) / width;
        self.seek_to(duration.mul_f32(fraction.clamp(0.0, 1.0)), cx);
    }
}

fn icon_button(
    id: &'static str,
    label: &'static str,
    glyph: &'static str,
    c: &Colors,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .min_w(px(32.0))
        .h(px(32.0))
        .px(SP_2)
        .rounded(R_MD)
        .border_1()
        .border_color(c.bar)
        .cursor_pointer()
        .hover(|style| style.bg(c.selection))
        .focus_visible(|style| style.border_color(c.accent))
        .child(glyph)
}

impl Render for MiniPlayer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.global::<Theme>().colors();
        let snapshot = self.snapshot();
        let fraction = snapshot.fraction();
        let Snapshot {
            playing,
            position,
            duration,
            speed,
        } = snapshot;
        let bar = self.bar.clone();

        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(SP_3)
            .h(MINI_PLAYER_H)
            .px(SP_4)
            .bg(c.bar)
            .border_t_1()
            .border_color(c.line)
            .child(
                div()
                    .flex_none()
                    .w(px(200.0))
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.title.clone()),
            )
            .child(
                icon_button("mini-back", "15초 뒤로", "↺15", c)
                    .on_click(cx.listener(|this, _, _, cx| this.skip(false, cx))),
            )
            .child(
                icon_button(
                    "mini-toggle",
                    if playing { "정지" } else { "재생" },
                    if playing { "❚❚" } else { "▶" },
                    c,
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle(cx))),
            )
            .child(
                icon_button("mini-forward", "15초 앞으로", "↻15", c)
                    .on_click(cx.listener(|this, _, _, cx| this.skip(true, cx))),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(FS_XS)
                    .text_color(c.text_2)
                    .child(format_time(position)),
            )
            .child(
                // shortcut: click to jump only, no dragging, no keyboard seek; upgrade with the D6 player.
                div()
                    .id("mini-progress")
                    .role(Role::Slider)
                    .aria_label("재생 위치")
                    .relative()
                    .flex_1()
                    .min_w(px(80.0))
                    .h(px(8.0))
                    .rounded(R_MD)
                    .bg(c.line)
                    .cursor_pointer()
                    .child(
                        canvas(move |bounds, _, _| bar.set(bounds), |_, _, _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .child(
                        div()
                            .h_full()
                            .rounded(R_MD)
                            .bg(c.accent)
                            .w(gpui::relative(fraction)),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event, _, cx| this.click_bar(event, this.bar.get(), cx)),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(FS_XS)
                    .text_color(c.text_2)
                    .child(duration.map_or_else(|| "--:--".to_owned(), format_time)),
            )
            .child(
                icon_button("mini-speed", "배속 바꾸기", "", c)
                    .child(format!("{speed}×"))
                    .on_click(cx.listener(|this, _, _, cx| this.cycle_speed(cx))),
            )
            .when(self.has_script && self.current().is_some(), |bar| {
                bar.child(
                    icon_button("mini-subtitles", "자막", "자막", c)
                        .aria_toggled(if self.subtitles {
                            Toggled::True
                        } else {
                            Toggled::False
                        })
                        .when(self.subtitles, |button| {
                            button.bg(c.selection).border_color(c.accent)
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_subtitles(cx))),
                )
            })
            .children(self.error.clone().map(|error| {
                div()
                    .flex_none()
                    .max_w(px(280.0))
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_size(FS_SM)
                    .text_color(c.fail_text)
                    .child(error)
            }))
    }
}

pub fn format_time(time: Duration) -> String {
    let secs = time.as_secs();
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

fn open_error(error: &AudioError) -> String {
    match error {
        AudioError::Output(_) => {
            "소리 출력 장치를 열지 못했어요. 헤드폰·스피커 연결을 확인하고 다시 재생을 눌러 주세요."
        }
        AudioError::Io(_) => {
            "오디오 파일을 열지 못했어요. 파일이 옮겨졌거나 지워졌는지 확인해 주세요."
        }
        _ => "오디오 파일을 읽지 못했어요. 파일이 깨졌을 수 있으니 오디오를 다시 만들어 주세요.",
    }
    .to_owned()
}

fn save_due(elapsed: Duration) -> bool {
    elapsed >= SAVE_INTERVAL
}

fn playback_progress(position: Duration, duration: Option<Duration>, ended: bool) -> Progress {
    let duration = duration.filter(|duration| !duration.is_zero());
    Progress::Position {
        position_s: position.as_secs_f64(),
        duration_s: duration.map(|duration| duration.as_secs_f64()),
        finished: ended
            || duration.is_some_and(|duration| duration.saturating_sub(position) <= FINISH_MARGIN),
    }
}

fn resume_point(
    listening: Option<&Listening>,
    pending: Option<Progress>,
    legacy: Option<Duration>,
) -> Option<Duration> {
    let position = match pending {
        Some(Progress::Position {
            position_s,
            finished: false,
            ..
        }) => Duration::try_from_secs_f64(position_s).ok(),
        Some(_) => None,
        None => match listening {
            Some(listening) if listening.state == "in_progress" => {
                Duration::try_from_secs_f64(listening.position_s).ok()
            }
            Some(_) => None,
            None => legacy,
        },
    };
    position.filter(|&position| position >= RESUME_MARGIN)
}

fn skip_back(position: Duration) -> Duration {
    position.saturating_sub(BACK)
}

fn skip_forward(position: Duration, duration: Option<Duration>) -> Duration {
    let target = position + FORWARD;
    duration.map_or(target, |d| target.min(d))
}

/// Next step of 0.75 → 1.0 → 1.25 → 1.5 → 2.0 → 0.75; unknown values restart at 1.0.
fn next_speed(current: f32) -> f32 {
    match SPEEDS.iter().position(|s| (s - current).abs() < 0.01) {
        Some(i) => SPEEDS[(i + 1) % SPEEDS.len()],
        None => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn formats_minutes_and_seconds() {
        assert_eq!(format_time(s(0)), "00:00");
        assert_eq!(format_time(s(65)), "01:05");
        assert_eq!(format_time(s(3725)), "62:05");
    }

    #[test]
    fn skips_stop_at_the_ends() {
        assert_eq!(skip_back(s(10)), s(0));
        assert_eq!(skip_back(s(100)), s(85));
        assert_eq!(skip_forward(s(110), Some(s(120))), s(120));
        assert_eq!(skip_forward(s(10), Some(s(120))), s(25));
        assert_eq!(skip_forward(s(10), None), s(25));
    }

    #[test]
    fn speed_cycles() {
        assert_eq!(next_speed(1.0), 1.25);
        assert_eq!(next_speed(2.0), 0.75);
        assert_eq!(next_speed(0.75), 1.0);
        assert_eq!(next_speed(0.9), 1.0);
    }

    #[test]
    fn periodic_saves_and_finish_have_ten_second_boundaries() {
        let just_under_ten = Duration::from_millis(9_999);
        assert!(!save_due(just_under_ten));
        assert!(save_due(s(10)));
        assert_eq!(
            playback_progress(s(49), Some(s(60)), false),
            Progress::Position {
                position_s: 49.0,
                duration_s: Some(60.0),
                finished: false,
            }
        );
        assert_eq!(
            playback_progress(s(50), Some(s(60)), false),
            Progress::Position {
                position_s: 50.0,
                duration_s: Some(60.0),
                finished: true,
            }
        );
        assert_eq!(
            playback_progress(s(60), None, true),
            Progress::Position {
                position_s: 60.0,
                duration_s: None,
                finished: true,
            }
        );
    }

    #[test]
    fn resume_uses_worker_state_with_a_legacy_fallback_and_five_second_minimum() {
        let legacy = Some(s(30));
        let mut listening = Listening {
            state: "in_progress".into(),
            position_s: 4.999,
            duration_s: Some(120.0),
            updated_at: None,
        };
        assert_eq!(resume_point(None, None, None), None);
        assert_eq!(resume_point(None, None, legacy), legacy);
        assert_eq!(resume_point(None, None, Some(s(4))), None);
        assert_eq!(resume_point(Some(&listening), None, legacy), None);
        listening.position_s = 5.0;
        assert_eq!(resume_point(Some(&listening), None, legacy), Some(s(5)));
        listening.state = "finished".into();
        assert_eq!(resume_point(Some(&listening), None, legacy), None);
        let pending = playback_progress(s(24), Some(s(120)), false);
        assert_eq!(
            resume_point(Some(&listening), Some(pending), legacy),
            Some(s(24))
        );
    }

    #[test]
    fn progress_queue_keeps_the_latest_position_for_each_episode() {
        let mut queue = ProgressQueue::default();
        let first = playback_progress(s(10), None, false);
        let later = playback_progress(s(20), None, false);
        let finished = playback_progress(s(21), None, true);

        assert!(queue.push("first", first));
        assert_eq!(queue.next(), Some(("first".into(), first)));
        assert_eq!(queue.latest("first"), Some(first));
        assert!(!queue.push("first", later));
        assert!(!queue.push("second", first));
        assert!(!queue.push("first", finished));
        assert_eq!(queue.latest("first"), Some(finished));
        assert_eq!(queue.next(), Some(("second".into(), first)));
        assert_eq!(queue.next(), Some(("first".into(), finished)));
        assert_eq!(queue.next(), None);
        assert_eq!(queue.latest("first"), None);
        assert!(queue.push("second", later));
    }
}
