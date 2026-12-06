//! E: mini player. Hidden until something has been played.
use std::{cell::Cell, path::PathBuf, rc::Rc, time::Duration};

use gpui::{
    Bounds, Context, Entity, FontWeight, Global, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Render, Role, StatefulInteractiveElement, Styled, Task,
    Window, canvas, div, px,
};
use papercast_audio::Player;

use crate::{
    layout::MINI_PLAYER_H,
    theme::{Colors, FS_SM, FS_XS, R_MD, SP_2, SP_3, SP_4, Theme},
};

const SPEEDS: [f32; 5] = [0.75, 1.0, 1.25, 1.5, 2.0];
const BACK: Duration = Duration::from_secs(15);
const FORWARD: Duration = Duration::from_secs(30);
const TICK: Duration = Duration::from_millis(400);

/// Lets other views start playback without owning the player.
pub struct Handle(pub Entity<MiniPlayer>);
impl Global for Handle {}

pub struct MiniPlayer {
    player: Option<Player>,
    title: String,
    speed: f32,
    playing: bool,
    error: Option<String>,
    /// Alive only while playing, so a paused player runs no timer.
    ticker: Option<Task<()>>,
    bar: Rc<Cell<Bounds<Pixels>>>,
}

impl MiniPlayer {
    pub fn new() -> Self {
        Self {
            player: None,
            title: String::new(),
            speed: 1.0,
            playing: false,
            error: None,
            ticker: None,
            bar: Rc::default(),
        }
    }

    pub fn visible(&self) -> bool {
        self.player.is_some() || self.error.is_some()
    }

    /// Opens `path` and starts playing it.
    pub fn play(&mut self, path: PathBuf, title: String, cx: &mut Context<Self>) {
        self.title = title;
        self.stop_ticker();
        self.playing = false;
        match Player::open(&path) {
            Ok(player) => {
                // A new episode starts at normal speed.
                self.speed = 1.0;
                self.player = Some(player);
                self.error = None;
                self.set_playing(true, cx);
            }
            Err(error) => {
                self.player = None;
                self.error = Some(format!("오디오를 열 수 없어요: {error}"));
            }
        }
        cx.notify();
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.player.is_some() {
            self.set_playing(!self.playing, cx);
            cx.notify();
        }
    }

    fn set_playing(&mut self, playing: bool, cx: &mut Context<Self>) {
        let Some(player) = &self.player else { return };
        self.playing = playing;
        if playing {
            player.play();
            self.ticker = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    let alive = this.update(cx, |this, cx| {
                        // Reaching the end of the file stops playback.
                        if this
                            .player
                            .as_ref()
                            .is_some_and(|p| p.duration().is_some_and(|d| p.position() >= d))
                        {
                            this.playing = false;
                            this.ticker = None;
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
            self.stop_ticker();
        }
    }

    fn stop_ticker(&mut self) {
        self.ticker = None;
    }

    fn seek_to(&mut self, position: Duration, cx: &mut Context<Self>) {
        let Some(player) = &mut self.player else {
            return;
        };
        if let Err(error) = player.seek(position) {
            self.error = Some(format!("이동할 수 없어요: {error}"));
        } else {
            self.error = None;
        }
        // Seeking to the end leaves the sink empty; make sure the UI shows "stopped".
        cx.notify();
    }

    fn skip(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(player) = &self.player else { return };
        let target = if forward {
            skip_forward(player.position(), player.duration())
        } else {
            skip_back(player.position())
        };
        self.seek_to(target, cx);
    }

    fn cycle_speed(&mut self, cx: &mut Context<Self>) {
        let Some(player) = &self.player else { return };
        let next = next_speed(self.speed);
        match player.set_speed(next) {
            Ok(()) => self.speed = next,
            Err(error) => self.error = Some(format!("배속을 바꿀 수 없어요: {error}")),
        }
        cx.notify();
    }

    fn click_bar(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(duration) = self.player.as_ref().and_then(Player::duration) else {
            return;
        };
        let bounds = self.bar.get();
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
        let (position, duration) = self
            .player
            .as_ref()
            .map_or((Duration::ZERO, None), |p| (p.position(), p.duration()));
        let fraction = duration
            .filter(|d| !d.is_zero())
            .map_or(0.0, |d| (position.as_secs_f32() / d.as_secs_f32()).min(1.0));
        let bar = self.bar.clone();
        let playing = self.playing;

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
                icon_button("mini-forward", "30초 앞으로", "↻30", c)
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
                        cx.listener(|this, event, _, cx| this.click_bar(event, cx)),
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
                    .child(format!("{}×", self.speed))
                    .on_click(cx.listener(|this, _, _, cx| this.cycle_speed(cx))),
            )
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

fn format_time(time: Duration) -> String {
    let secs = time.as_secs();
    format!("{:02}:{:02}", secs / 60, secs % 60)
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
        assert_eq!(skip_forward(s(100), Some(s(120))), s(120));
        assert_eq!(skip_forward(s(10), Some(s(120))), s(40));
        assert_eq!(skip_forward(s(10), None), s(40));
    }

    #[test]
    fn speed_cycles() {
        assert_eq!(next_speed(1.0), 1.25);
        assert_eq!(next_speed(2.0), 0.75);
        assert_eq!(next_speed(0.75), 1.0);
        assert_eq!(next_speed(0.9), 1.0);
    }
}
