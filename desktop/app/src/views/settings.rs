mod account;
mod security;

use gpui::{
    App, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    PathPromptOptions, Render, Role, StatefulInteractiveElement, Styled, Subscription, Toggled,
    Window, div, prelude::*,
};
use papercast_service::time::{format_local, parse_utc};

use crate::{
    areas::cli_guide,
    settings::{Settings, SubtitleStyle},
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
const WELCOME_OPEN_ID: &str = "settings-welcome-open";
const WELCOME_CLOSE_ID: &str = "settings-welcome-close";
const AUTO_RUN_ID: &str = "settings-auto-run";
const OPEN_DATA_HOME_ID: &str = "settings-open-data-home";
const PICK_DATA_HOME_ID: &str = "settings-pick-data-home";
const RESET_DATA_HOME_ID: &str = "settings-reset-data-home";

const PALETTES: [Palette; 3] = [Palette::Ink, Palette::Metro, Palette::Celadon];
const MODES: [Mode; 3] = [Mode::Light, Mode::Dark, Mode::System];
const SUBTITLE_STYLES: [(SubtitleStyle, &str, &str); 2] = [
    (SubtitleStyle::List, "settings-subtitle-list", "목록"),
    (SubtitleStyle::Chat, "settings-subtitle-chat", "채팅"),
];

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
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("저장 폴더 선택".into()),
    });
    cx.spawn(async move |cx| match picked.await {
        Ok(Ok(Some(paths))) => {
            if let Some(path) = paths.into_iter().next() {
                state.update(cx, |state, cx| state.set_data_home(Some(path), cx));
            }
        }
        Ok(Ok(None)) => {}
        _ => state.update(cx, |state, cx| {
            state.error = Some("폴더 선택 창을 열지 못했어요.".into());
            cx.notify();
        }),
    })
    .detach();
}

/// Settings screen: appearance and sample device/account information.
pub struct SettingsView {
    state: Entity<AppState>,
    pub(super) engines: Entity<super::engines::EnginesView>,
    welcome: Option<Entity<Welcome>>,
    _observer: Subscription,
}

impl SettingsView {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let observer = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            engines: cx.new(|cx| super::engines::EnginesView::new(state.clone(), cx)),
            state,
            welcome: None,
            _observer: observer,
        }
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

    fn data_home_card(&self, ui: &Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let path = state.data_home();
        let can_open = state.source == DataSource::Real && !state.finding_cli && path.is_some();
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
                    if let Err(error) = state.open_data_home() {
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
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = cx.global::<Theme>().colors();
        if let Some(welcome) = &self.welcome {
            return div().id(SCROLL_ID).size_full().overflow_y_scroll().child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SP_4)
                    .p(SP_5)
                    .font_family(FONT_UI)
                    .text_color(ui.text)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(SP_3)
                            .child(
                                button(WELCOME_CLOSE_ID, "닫기", ButtonKind::Secondary, false, ui)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.welcome = None;
                                        cx.notify();
                                    })),
                            )
                            .child(sample_badge(ui)),
                    )
                    .child(welcome.clone()),
            );
        }
        let state = self.state.read(cx);
        let current = state.settings;
        let error = state
            .error
            .clone()
            .filter(|message| message != CLI_MISSING_MESSAGE);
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

        div().id(SCROLL_ID).size_full().overflow_y_scroll().child(
            div()
                .flex()
                .flex_col()
                .gap(SP_4)
                .p(SP_5)
                .font_family(FONT_UI)
                .text_color(ui.text)
                .child(div().text_size(FS_2XL).child("설정"))
                .children(cli_guide::render(&self.state, ui, cx))
                .child(
                    div().flex().child(
                        button(
                            WELCOME_OPEN_ID,
                            "처음 실행 안내 미리보기",
                            ButtonKind::Secondary,
                            false,
                            ui,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let welcome = cx.new(|_| Welcome::new());
                            cx.subscribe(&welcome, |this, _, _: &welcome::Finished, cx| {
                                this.welcome = None;
                                cx.notify();
                            })
                            .detach();
                            this.welcome = Some(welcome);
                            cx.notify();
                        })),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(SP_3)
                        .child(
                            div()
                                .text_size(FS_LG)
                                .font_weight(FontWeight::MEDIUM)
                                .child("화면 모양"),
                        )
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
                        .child(div().flex().gap(SP_2).children(subtitle_styles)),
                )
                .child(self.auto_run_card(ui, cx))
                .child(self.data_home_card(ui, cx))
                .child(self.engines.clone())
                .children(error.map(|message| {
                    div()
                        .text_size(FS_SM)
                        .text_color(ui.fail_text)
                        .child(format!("저장하지 못했어요: {message}"))
                }))
                .child(security::render(ui, &SampleSource))
                .child(account::render(ui, &SampleSource)),
        )
    }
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
    fn element_ids_are_distinct() {
        let mut ids: Vec<gpui::ElementId> = vec![
            SCROLL_ID.into(),
            WELCOME_OPEN_ID.into(),
            WELCOME_CLOSE_ID.into(),
            AUTO_RUN_ID.into(),
            OPEN_DATA_HOME_ID.into(),
            PICK_DATA_HOME_ID.into(),
            RESET_DATA_HOME_ID.into(),
            account::LOGOUT_ID.into(),
            account::STORAGE_ID.into(),
        ];
        ids.extend(welcome::CONTROL_IDS.map(Into::into));
        ids.extend(welcome::choice_ids());
        ids.extend(PALETTES.iter().map(|p| ("palette", *p as usize).into()));
        ids.extend(MODES.iter().map(|m| ("mode", *m as usize).into()));
        ids.extend(SUBTITLE_STYLES.map(|(_, id, _)| id.into()));
        ids.extend(security::ACTION_IDS.map(Into::into));
        ids.extend((0..SampleSource.devices().len()).map(|i| (security::REVOKE_ID, i).into()));
        for (index, id) in ids.iter().enumerate() {
            assert!(!ids[..index].contains(id), "duplicate element id: {id:?}");
        }
    }
}
