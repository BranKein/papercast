mod account;
mod phone;
mod security;

use std::time::Duration;

use gpui::{
    App, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    PathPromptOptions, Render, Role, ScrollHandle, StatefulInteractiveElement, Styled,
    Subscription, Toggled, Window, div, point, prelude::*, px,
};
use papercast_service::{
    cli::{Error as CliError, TtsSample},
    time::{format_local, parse_utc},
};

use crate::{
    areas::{cli_guide, mini_player::Handle},
    files::{self, Picked},
    playback::{self, Session},
    settings::{
        AudioBackend, DEFAULT_AUDIO_SPEED, MAX_AUDIO_SPEED, MIN_AUDIO_SPEED, Settings,
        SubtitleStyle,
    },
    state::{AppState, CLI_MISSING_MESSAGE, DataSource},
    theme::{
        Colors, FONT_UI, FS_2XL, FS_LG, FS_SM, FS_XS, Mode, Palette, R_LG, R_MD, SP_1, SP_2, SP_3,
        SP_4, SP_5, Theme,
    },
    widgets::{ButtonKind, button},
};

use super::{
    recommendations::sample_badge,
    samples::SampleSource,
    welcome::{self, Welcome},
};

const SCROLL_ID: &str = "settings-scroll";
const BACK_ID: &str = "settings-back";
const AUTO_RUN_ID: &str = "settings-auto-run";
const TTS_SAMPLE_ID: &str = "settings-tts-sample";
const TTS_SLOWER_ID: &str = "settings-tts-slower";
const TTS_FASTER_ID: &str = "settings-tts-faster";
const TTS_RESET_SPEED_ID: &str = "settings-tts-reset-speed";
const OPEN_DATA_HOME_ID: &str = "settings-open-data-home";
const PICK_DATA_HOME_ID: &str = "settings-pick-data-home";
const RESET_DATA_HOME_ID: &str = "settings-reset-data-home";

const PALETTES: [Palette; 3] = [Palette::Ink, Palette::Metro, Palette::Celadon];
const MODES: [Mode; 3] = [Mode::Light, Mode::Dark, Mode::System];
const SUBTITLE_STYLES: [(SubtitleStyle, &str, &str); 2] = [
    (SubtitleStyle::List, "settings-subtitle-list", "목록"),
    (SubtitleStyle::Chat, "settings-subtitle-chat", "채팅"),
];
const TTS_BACKENDS: [(AudioBackend, &str, &str); 2] = [
    (AudioBackend::Qwen3, "settings-tts-qwen3", "Qwen3"),
    (
        AudioBackend::Supertonic,
        "settings-tts-supertonic",
        "Supertonic 3 (릴리·제임스)",
    ),
];

/// A settings detail screen (the rows of the settings list).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Appearance,
    AutoRun,
    Voice,
    DataHome,
    Engines,
    Phone,
    Security,
    Account,
    Welcome,
}

impl Section {
    const ALL: [Self; 9] = [
        Self::Appearance,
        Self::AutoRun,
        Self::Voice,
        Self::DataHome,
        Self::Engines,
        Self::Phone,
        Self::Security,
        Self::Account,
        Self::Welcome,
    ];

    fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Appearance => ("화면 모양", "색 세트, 밝기, 대본 보기"),
            Self::AutoRun => ("자동 실행", "논문 자동 처리"),
            Self::Voice => ("목소리(TTS)", "음성 엔진과 합성 속도"),
            Self::DataHome => ("데이터 폴더", "파일 저장 위치"),
            Self::Engines => ("엔진", "리뷰와 대본에 쓸 엔진 및 모델"),
            Self::Phone => ("폰과 연결", "휴대폰에서 에피소드 듣기"),
            Self::Security => ("보안", "기기와 세션 관리"),
            Self::Account => ("계정", "회원 정보와 저장 용량"),
            Self::Welcome => ("처음 실행 안내", "안내 미리보기"),
        }
    }

    fn row_id(self) -> gpui::ElementId {
        ("settings-section", self as usize).into()
    }
}

fn palette_label(palette: Palette) -> &'static str {
    match palette {
        Palette::Ink => "먹",
        Palette::Metro => "지하철",
        Palette::Celadon => "청자",
    }
}

fn mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Light => "라이트",
        Mode::Dark => "다크",
        Mode::System => "시스템",
    }
}

fn pick_data_home(state: Entity<AppState>, cx: &mut App) {
    let options = PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("저장 폴더 선택".into()),
    };
    // An isolated state (the design mockup) without its own picker never opens the system one.
    match files::picker(cx) {
        Some(pick) => finish_data_home_pick(state, pick(&options), cx),
        None if state.read(cx).isolated() => {}
        None => {
            let picked = cx.prompt_for_paths(options);
            cx.spawn(async move |cx| {
                let picked = Picked::from_dialog(picked.await);
                cx.update(|cx| finish_data_home_pick(state, picked, cx));
            })
            .detach();
        }
    }
}

fn finish_data_home_pick(state: Entity<AppState>, picked: Picked, cx: &mut App) {
    match picked {
        Picked::Paths(paths) => {
            if let Some(path) = paths.into_iter().next() {
                state.update(cx, |state, cx| state.set_data_home(Some(path), cx));
            }
        }
        Picked::Cancelled => {}
        Picked::Failed => state.update(cx, |state, cx| {
            state.error = Some("폴더 선택 창을 열지 못했어요.".into());
            cx.notify();
        }),
    }
}

/// Settings list and its detail screens.
pub struct SettingsView {
    state: Entity<AppState>,
    engines: Entity<super::engines::EnginesView>,
    phone: phone::PhoneCard,
    section: Option<Section>,
    scroll: ScrollHandle,
    welcome: Option<Entity<Welcome>>,
    sample_pending: bool,
    sample_player: Option<(TtsSample, Box<dyn Session>)>,
    sample_error: Option<String>,
    _observer: Subscription,
    _episode_observer: Subscription,
}

impl SettingsView {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let observer = cx.observe(&state, |this, _, cx| {
            this.update_phone_cli(cx);
            cx.notify();
        });
        let episode = cx.global::<Handle>().0.clone();
        let episode_observer = cx.observe(&episode, |this, episode, cx| {
            if episode.read(cx).snapshot().playing
                && let Some((_, sample)) = this.sample_player.take()
            {
                sample.pause();
            }
        });
        Self {
            engines: cx.new(|cx| super::engines::EnginesView::new(state.clone(), cx)),
            state,
            phone: phone::PhoneCard::default(),
            section: None,
            scroll: ScrollHandle::new(),
            welcome: None,
            sample_pending: false,
            sample_player: None,
            sample_error: None,
            _observer: observer,
            _episode_observer: episode_observer,
        }
    }

    pub(super) fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.engines.update(cx, |view, cx| view.set_open(open, cx));
        self.set_phone_open(open, cx);
        if !open {
            self.show_list(cx);
        }
    }

    fn show_list(&mut self, cx: &mut Context<Self>) {
        self.section = None;
        self.welcome = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    /// The list (`None`) or a detail screen, as the rows and the back button open them.
    /// `welcome_step` is the 처음 실행 안내 step shown (0~6).
    pub(super) fn show(
        &mut self,
        section: Option<Section>,
        welcome_step: usize,
        cx: &mut Context<Self>,
    ) {
        match section {
            Some(section) => {
                self.open_section(section, cx);
                if let Some(welcome) = &self.welcome {
                    welcome.update(cx, |welcome, cx| welcome.set_step(welcome_step, cx));
                }
            }
            None => self.show_list(cx),
        }
    }

    pub(super) fn type_engine_model(
        &mut self,
        card: usize,
        text: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        self.engines
            .update(cx, |view, cx| view.type_model(card, text, cx))
    }

    fn open_section(&mut self, section: Section, cx: &mut Context<Self>) {
        if section == Section::Welcome {
            let welcome = cx.new(|_| Welcome::new());
            cx.subscribe(&welcome, |this, _, _: &welcome::Finished, cx| {
                this.show_list(cx);
            })
            .detach();
            self.welcome = Some(welcome);
        }
        self.section = Some(section);
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    fn apply(&self, settings: Settings, cx: &mut Context<Self>) {
        self.state
            .update(cx, |state, cx| state.update_settings(settings, cx));
    }

    fn auto_run_card(&self, ui: &Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let on = state.settings.auto_run;
        let disabled_reason = if state.source == DataSource::Sample {
            Some("샘플 모드에서는 자동 실행을 사용할 수 없어요.")
        } else if state.finding_cli {
            Some("papercast-cli를 확인하는 중이에요.")
        } else if !state.can_set_auto_run() {
            Some("papercast-cli를 연결하면 자동 실행을 사용할 수 있어요.")
        } else {
            None
        };
        let next_run = if on && disabled_reason.is_none() {
            state
                .status
                .as_ref()
                .and_then(|status| status.next_run_due_at.as_deref())
                .and_then(parse_utc)
                .and_then(format_local)
        } else {
            None
        };
        let toggle = button(
            AUTO_RUN_ID,
            if on { "켜짐" } else { "꺼짐" },
            if on {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            },
            disabled_reason.is_some(),
            ui,
        )
        .aria_label(if on {
            "자동 실행 켜짐"
        } else {
            "자동 실행 꺼짐"
        })
        .when(disabled_reason.is_none(), |el| {
            el.on_click(cx.listener(move |this, _, _, cx| {
                this.state
                    .update(cx, |state, cx| state.set_auto_run(!on, cx));
            }))
        });
        div()
            .flex()
            .flex_col()
            .gap(SP_2)
            .p(SP_3)
            .rounded(R_LG)
            .border_1()
            .border_color(ui.line)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .gap(SP_2)
                    .child(
                        div()
                            .text_size(FS_LG)
                            .font_weight(FontWeight::MEDIUM)
                            .child("자동 실행"),
                    )
                    .child(toggle),
            )
            .child(div().text_size(FS_SM).text_color(ui.text_2).child(
                "켜 두면 앱이 켜져 있는 동안 6시간마다 논문 1편을 처리해요. 앱을 끄면 멈춰요.",
            ))
            .children(
                disabled_reason
                    .map(|reason| div().text_size(FS_SM).text_color(ui.text_2).child(reason)),
            )
            .children(
                next_run.map(|time| div().text_size(FS_SM).child(format!("다음 실행: {time}"))),
            )
    }

    fn tts_card(&self, ui: &Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let current = &state.settings;
        let speed = current.audio_speed;
        let unavailable = state.finding_cli || state.cli_missing.is_some();
        // Installed sessions (the design mockup) play the fake CLI's sample without a data folder.
        let real = state.source == DataSource::Real || playback::installed(cx);
        let can_sample = !unavailable && real && !self.sample_pending;
        let backends = TTS_BACKENDS.map(|(backend, id, label)| {
            let selected = current.audio_backend == backend;
            button(
                id,
                label,
                if selected {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                },
                unavailable,
                ui,
            )
            .aria_toggled(if selected {
                Toggled::True
            } else {
                Toggled::False
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                let settings = Settings {
                    audio_backend: backend,
                    ..this.state.read(cx).settings
                };
                this.apply(settings, cx);
            }))
        });
        let speed_button = |id, label, aria_label, value, disabled| {
            button(
                id,
                label,
                ButtonKind::Secondary,
                unavailable || disabled,
                ui,
            )
            .aria_label(aria_label)
            .on_click(cx.listener(move |this, _, _, cx| {
                let settings = Settings {
                    audio_speed: value,
                    ..this.state.read(cx).settings
                };
                this.apply(settings, cx);
            }))
        };
        let slower = speed_button(
            TTS_SLOWER_ID,
            "−",
            "합성 속도 낮추기",
            step_audio_speed(speed, -5),
            speed <= MIN_AUDIO_SPEED,
        );
        let faster = speed_button(
            TTS_FASTER_ID,
            "+",
            "합성 속도 높이기",
            step_audio_speed(speed, 5),
            speed >= MAX_AUDIO_SPEED,
        );
        let reset = speed_button(
            TTS_RESET_SPEED_ID,
            "기본값",
            "합성 속도 기본값으로",
            DEFAULT_AUDIO_SPEED,
            speed == DEFAULT_AUDIO_SPEED,
        );
        let sample = button(
            TTS_SAMPLE_ID,
            if self.sample_pending {
                "만드는 중…"
            } else {
                "샘플 듣기"
            },
            ButtonKind::Secondary,
            !can_sample,
            ui,
        )
        .on_click(cx.listener(|this, _, _, cx| this.play_sample(cx)));

        div()
            .flex()
            .flex_col()
            .gap(SP_2)
            .p(SP_3)
            .rounded(R_LG)
            .border_1()
            .border_color(ui.line)
            .child(
                div()
                    .text_size(FS_LG)
                    .font_weight(FontWeight::MEDIUM)
                    .child("목소리(TTS)"),
            )
            .child(div().text_size(FS_SM).text_color(ui.text_2).child("엔진"))
            .child(div().flex().flex_wrap().gap(SP_2).children(backends))
            .child(
                div()
                    .text_size(FS_SM)
                    .text_color(ui.text_2)
                    .child("합성 속도"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(SP_2)
                    .child(slower)
                    .child(div().text_size(FS_SM).child(format!("{speed:.2}×")))
                    .child(faster)
                    .child(reset),
            )
            .child(div().flex().child(sample))
            .children(self.sample_error.as_ref().map(|message| {
                div()
                    .text_size(FS_SM)
                    .text_color(ui.fail_text)
                    .child(format!("샘플을 재생하지 못했어요. {message}"))
            }))
    }

    fn play_sample(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        if self.sample_pending
            || (state.source != DataSource::Real && !playback::installed(cx))
            || state.finding_cli
            || state.cli_missing.is_some()
        {
            return;
        }
        let backend = state.settings.audio_backend.as_str();
        let speed = state.settings.audio_speed;
        self.sample_error = None;
        if let Some((sample, mut player)) = self.sample_player.take() {
            player.pause();
            let position = player.position();
            if sample.backend == backend
                && sample.speed as f32 == speed
                && player.duration().map_or_else(
                    || position.as_secs_f64() < sample.duration_s,
                    |duration| position < duration,
                )
            {
                match player.seek(Duration::ZERO) {
                    Ok(()) => {
                        self.start_sample(sample, player, cx);
                        cx.notify();
                        return;
                    }
                    Err(error) => {
                        self.sample_error = Some(error.to_string());
                        cx.notify();
                        return;
                    }
                }
            }
        }

        self.sample_pending = true;
        cx.notify();
        let view = cx.weak_entity();
        self.state.update(cx, |state, cx| {
            state.with_cli(
                cx,
                move |cli| cli.tts_sample(Some(backend), Some(speed)),
                move |_, result, cx| {
                    view.update(cx, |view, cx| {
                        view.sample_pending = false;
                        match result {
                            Ok(sample) => match playback::open(&sample.path, cx) {
                                Ok(player) => view.start_sample(sample, player, cx),
                                Err(error) => view.sample_error = Some(error.to_string()),
                            },
                            Err(CliError::Command(failure)) if failure.error.is_some() => {
                                view.sample_error = failure.error.map(|error| error.message);
                            }
                            Err(error) => view.sample_error = Some(error.to_string()),
                        }
                        cx.notify();
                    })
                    .ok();
                },
            );
        });
    }

    fn start_sample(
        &mut self,
        sample: TtsSample,
        player: Box<dyn Session>,
        cx: &mut Context<Self>,
    ) {
        // Pause the episode in place so both players cannot be heard at once.
        let episode = cx.global::<Handle>().0.clone();
        episode.update(cx, |episode, cx| {
            if episode.snapshot().playing {
                episode.toggle(cx);
            }
        });
        player.play();
        self.sample_player = Some((sample, player));
    }

    fn data_home_card(&self, ui: &Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let path = state.data_home();
        let can_open = state.source != DataSource::Sample && !state.finding_cli && path.is_some();
        let can_change = state.can_change_data_home();
        let can_reset = can_change && state.has_custom_data_home;
        let disabled_reason = if state.source == DataSource::Sample {
            Some("샘플 모드에서는 저장 폴더를 사용할 수 없어요.")
        } else if state.finding_cli {
            Some("papercast-cli를 확인하는 중이에요.")
        } else if !can_change {
            Some("일꾼이 대기 상태일 때 위치를 바꿀 수 있어요.")
        } else {
            None
        };
        let path_label = path.map_or_else(
            || "현재 저장 폴더를 확인할 수 없어요.".to_owned(),
            |path| path.display().to_string(),
        );
        let open = button(
            OPEN_DATA_HOME_ID,
            "Finder에서 열기",
            ButtonKind::Secondary,
            !can_open,
            ui,
        )
        .when(can_open, |el| {
            el.on_click(cx.listener(|this, _, _, cx| {
                this.state.update(cx, |state, cx| {
                    if let Err(error) = state.open_data_home(cx) {
                        state.error =
                            Some(format!("Finder에서 저장 폴더를 열지 못했어요. {error}"));
                        cx.notify();
                    }
                });
            }))
        });
        let pick = button(
            PICK_DATA_HOME_ID,
            "위치 바꾸기…",
            ButtonKind::Secondary,
            !can_change,
            ui,
        )
        .when(can_change, |el| {
            el.on_click(cx.listener(|this, _, _, cx| {
                if this.state.read(cx).can_change_data_home() {
                    pick_data_home(this.state.clone(), cx);
                }
            }))
        });
        let reset = button(
            RESET_DATA_HOME_ID,
            "기본 위치로",
            ButtonKind::Secondary,
            !can_reset,
            ui,
        )
        .when(can_reset, |el| {
            el.on_click(cx.listener(|this, _, _, cx| {
                this.state
                    .update(cx, |state, cx| state.set_data_home(None, cx));
            }))
        });
        div()
            .flex()
            .flex_col()
            .gap(SP_2)
            .p(SP_3)
            .rounded(R_LG)
            .border_1()
            .border_color(ui.line)
            .child(div().text_size(FS_LG).font_weight(FontWeight::MEDIUM).child("저장 폴더"))
            .child(div().text_size(FS_SM).child(path_label))
            .when(crate::profile::is_dev(), |card| {
                card.child(
                    div()
                        .text_size(FS_SM)
                        .text_color(ui.text_2)
                        .child("개발용 빌드라서 설치한 앱의 데이터와 따로 써요."),
                )
            })
            .child(div().text_size(FS_SM).text_color(ui.text_2).child(
                "PDF·리뷰·대본·오디오는 이 폴더의 library 안에 논문마다 따로 쌓여요. 위치를 바꿔도 기존 파일은 옮기지 않아요.",
            ))
            .child(div().flex().flex_wrap().gap(SP_2).child(open).child(pick).child(reset))
            .children(disabled_reason.map(|reason| div().text_size(FS_SM).text_color(ui.text_2).child(reason)))
    }

    fn palette_card(
        &self,
        palette: Palette,
        current: Settings,
        shown: &Colors,
        ui: &Colors,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let selected = current.palette == palette;
        let label = palette_label(palette);
        let swatch = |color| {
            div()
                .size(SP_5)
                .rounded(R_MD)
                .border_1()
                .border_color(shown.line)
                .bg(color)
        };
        div()
            .id(("palette", palette as usize))
            .role(Role::RadioButton)
            .aria_label(label)
            .aria_selected(selected)
            .tab_index(0)
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap(SP_3)
            .w(gpui::px(150.0))
            .p(SP_3)
            .rounded(R_LG)
            .border_2()
            .border_color(if selected { ui.accent } else { ui.line })
            .bg(shown.bg)
            .text_color(shown.text)
            .focus_visible(|style| style.border_color(ui.running))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.apply(Settings { palette, ..current }, cx);
            }))
            .child(
                div()
                    .flex()
                    .gap(SP_2)
                    .child(swatch(shown.bg))
                    .child(swatch(shown.accent))
                    .child(swatch(shown.text)),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(FS_LG)
                            .font_weight(FontWeight::MEDIUM)
                            .child(label),
                    )
                    .when(selected, |el| {
                        el.child(div().text_size(FS_XS).child("선택됨"))
                    }),
            )
            .into_any_element()
    }

    fn mode_button(
        &self,
        mode: Mode,
        current: Settings,
        ui: &Colors,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let selected = current.mode == mode;
        let label = mode_label(mode);
        div()
            .id(("mode", mode as usize))
            .role(Role::RadioButton)
            .aria_label(label)
            .aria_selected(selected)
            .tab_index(0)
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .gap(SP_1)
            .h(SP_5 + R_MD)
            .px(SP_3)
            .rounded(R_MD)
            .border_1()
            .border_color(if selected { ui.accent } else { ui.off })
            .bg(if selected { ui.accent } else { ui.bg })
            .text_color(if selected { ui.accent_ink } else { ui.text })
            .text_size(FS_SM)
            .font_weight(FontWeight::MEDIUM)
            .focus_visible(|style| style.border_color(ui.running))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.apply(Settings { mode, ..current }, cx);
            }))
            .child(if selected {
                format!("✓ {label}")
            } else {
                label.to_owned()
            })
            .into_any_element()
    }

    fn appearance(&self, ui: &Colors, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.state.read(cx).settings;
        // Swatches show each palette in the scheme the app is using right now.
        let scheme = current.mode.resolve(window.appearance());
        let cards = PALETTES.map(|palette| {
            self.palette_card(palette, current, Colors::of(palette, scheme), ui, cx)
        });
        let modes = MODES.map(|mode| self.mode_button(mode, current, ui, cx));
        let subtitle_styles = SUBTITLE_STYLES.map(|(subtitle_style, id, label)| {
            let selected = current.subtitle_style == subtitle_style;
            let kind = if selected {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            };
            button(id, label, kind, false, ui)
                .aria_toggled(if selected {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.apply(
                        Settings {
                            subtitle_style,
                            ..current
                        },
                        cx,
                    );
                }))
        });

        div()
            .flex()
            .flex_col()
            .gap(SP_3)
            .child(
                div()
                    .text_size(FS_SM)
                    .text_color(ui.text_2)
                    .child("색 세트"),
            )
            .child(div().flex().flex_wrap().gap(SP_3).children(cards))
            .child(div().text_size(FS_SM).text_color(ui.text_2).child("밝기"))
            .child(div().flex().gap(SP_2).children(modes))
            .child(
                div()
                    .text_size(FS_SM)
                    .text_color(ui.text_2)
                    .child("대본 보기"),
            )
            .child(div().flex().gap(SP_2).children(subtitle_styles))
    }

    fn section_list(&self, ui: &Colors, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(SP_2)
            .children(Section::ALL.map(|section| {
                let (title, description) = section.labels();
                button(section.row_id(), title, ButtonKind::Secondary, false, ui)
                    .w_full()
                    .justify_start()
                    .gap(SP_2)
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(ui.text_2)
                            .child(description),
                    )
                    .child(div().text_size(FS_LG).text_color(ui.text_2).child("›"))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_section(section, cx)))
            }))
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = cx.global::<Theme>().colors();
        let error = self
            .state
            .read(cx)
            .error
            .clone()
            .filter(|message| message != CLI_MISSING_MESSAGE);
        let content = match self.section {
            None => self.section_list(ui, cx).into_any_element(),
            Some(Section::Appearance) => self.appearance(ui, window, cx).into_any_element(),
            Some(Section::AutoRun) => self.auto_run_card(ui, cx).into_any_element(),
            Some(Section::Voice) => self.tts_card(ui, cx).into_any_element(),
            Some(Section::DataHome) => self.data_home_card(ui, cx).into_any_element(),
            Some(Section::Engines) => self.engines.clone().into_any_element(),
            Some(Section::Phone) => self.phone_card(ui, cx).into_any_element(),
            Some(Section::Security) => security::render(ui, &SampleSource).into_any_element(),
            Some(Section::Account) => account::render(ui, &SampleSource).into_any_element(),
            Some(Section::Welcome) => div()
                .flex()
                .flex_col()
                .gap(SP_4)
                .child(div().flex().child(sample_badge(ui)))
                .children(self.welcome.clone())
                .into_any_element(),
        };
        let title = self.section.map_or("설정", |section| section.labels().0);

        div()
            .id(SCROLL_ID)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SP_4)
                    .p(SP_5)
                    .font_family(FONT_UI)
                    .text_color(ui.text)
                    .when(self.section.is_some(), |el| {
                        el.child(
                            div().flex().child(
                                button(BACK_ID, "← 설정", ButtonKind::Secondary, false, ui)
                                    .aria_label("설정 목록으로")
                                    .on_click(cx.listener(|this, _, _, cx| this.show_list(cx))),
                            ),
                        )
                    })
                    .child(div().text_size(FS_2XL).child(title))
                    .children(cli_guide::render(&self.state, ui, cx))
                    .children(error.map(|message| {
                        div()
                            .text_size(FS_SM)
                            .text_color(ui.fail_text)
                            .child(format!("저장하지 못했어요: {message}"))
                    }))
                    .child(content),
            )
    }
}

fn step_audio_speed(speed: f32, step: i32) -> f32 {
    let hundredths = (speed * 100.0).round() as i32;
    ((hundredths + step) as f32 / 100.0).clamp(MIN_AUDIO_SPEED, MAX_AUDIO_SPEED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::samples::AccountSource;

    #[test]
    fn labels_cover_every_choice_in_order() {
        assert_eq!(PALETTES.map(palette_label), ["먹", "지하철", "청자"]);
        assert_eq!(MODES.map(mode_label), ["라이트", "다크", "시스템"]);
    }

    #[test]
    fn sections_are_unique_and_ordered_with_korean_labels() {
        assert_eq!(
            Section::ALL.map(|section| section.labels().0),
            [
                "화면 모양",
                "자동 실행",
                "목소리(TTS)",
                "데이터 폴더",
                "엔진",
                "폰과 연결",
                "보안",
                "계정",
                "처음 실행 안내",
            ],
        );
        for (index, section) in Section::ALL.iter().enumerate() {
            assert!(!Section::ALL[..index].contains(section));
            let (title, description) = section.labels();
            assert!(!title.trim().is_empty() && !description.trim().is_empty());
        }
    }

    #[test]
    fn audio_speed_steps_by_five_hundredths_and_stays_in_range() {
        assert_eq!(step_audio_speed(1.0, -5), 0.95);
        assert_eq!(step_audio_speed(1.05, 5), 1.10);
        assert_eq!(step_audio_speed(0.82, -5), MIN_AUDIO_SPEED);
        assert_eq!(step_audio_speed(1.48, 5), MAX_AUDIO_SPEED);
    }

    #[test]
    fn element_ids_are_distinct() {
        let mut ids: Vec<gpui::ElementId> = vec![
            SCROLL_ID.into(),
            BACK_ID.into(),
            AUTO_RUN_ID.into(),
            TTS_SAMPLE_ID.into(),
            TTS_SLOWER_ID.into(),
            TTS_FASTER_ID.into(),
            TTS_RESET_SPEED_ID.into(),
            OPEN_DATA_HOME_ID.into(),
            PICK_DATA_HOME_ID.into(),
            RESET_DATA_HOME_ID.into(),
            phone::ACTION_ID.into(),
            account::LOGOUT_ID.into(),
            account::STORAGE_ID.into(),
        ];
        ids.extend(Section::ALL.map(Section::row_id));
        ids.extend(welcome::CONTROL_IDS.map(Into::into));
        ids.extend(welcome::choice_ids());
        ids.extend(PALETTES.iter().map(|p| ("palette", *p as usize).into()));
        ids.extend(MODES.iter().map(|m| ("mode", *m as usize).into()));
        ids.extend(SUBTITLE_STYLES.map(|(_, id, _)| id.into()));
        ids.extend(TTS_BACKENDS.map(|(_, id, _)| id.into()));
        ids.extend(security::ACTION_IDS.map(Into::into));
        ids.extend((0..SampleSource.devices().len()).map(|i| (security::REVOKE_ID, i).into()));
        for (index, id) in ids.iter().enumerate() {
            assert!(!ids[..index].contains(id), "duplicate element id: {id:?}");
        }
    }
}
