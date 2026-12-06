use std::collections::BTreeMap;
use std::time::SystemTime;

use gpui::{
    ClipboardItem, Context, Div, Entity, FontWeight, IntoElement, Render, Role, Stateful,
    Subscription, Window, div, prelude::*,
};
use papercast_service::{
    cli::{Cli, EngineStatus, Item, Result},
    time::{format_local, parse_utc},
};

use crate::{
    state::{AppState, DataSource},
    theme::{Colors, FONT_MONO, FS_LG, FS_SM, R_LG, SP_2, SP_3, Theme},
    widgets::{ButtonKind, button},
};

const STAGES: [(&str, &str); 4] = [
    ("review", "리뷰"),
    ("script_writer", "대본 쓰기"),
    ("script_expander", "대본 늘리기"),
    ("script_editor", "대본 다듬기"),
];
const ENGINES: [(&str, &str, &str); 2] = [
    ("claude", "Claude", "claude"),
    ("codex", "Codex", "codex login"),
];
const DEFAULT_LIMIT: i64 = 15;
const MAX_LIMIT: i64 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StageEngines {
    engine: &'static str,
    fallback: &'static str,
}

impl StageEngines {
    fn allows(self, fallback: bool, candidate: &str) -> bool {
        candidate.is_empty() || candidate != if fallback { self.engine } else { self.fallback }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct EngineSettings {
    stages: [StageEngines; 4],
    limits: [i64; 2],
}

impl Default for EngineSettings {
    fn default() -> Self {
        let script = StageEngines {
            engine: "codex",
            fallback: "claude",
        };
        Self {
            stages: [
                StageEngines {
                    engine: script.fallback,
                    fallback: script.engine,
                },
                script,
                script,
                script,
            ],
            limits: [DEFAULT_LIMIT; 2],
        }
    }
}

impl EngineSettings {
    fn load(cli: &mut dyn Cli) -> Result<Self> {
        let values = cli.config_get(None)?;
        let mut settings = Self::default();
        let read_engine = |key: &str, choices: &[&'static str]| {
            let value = values.get(key)?.as_str()?;
            choices.iter().copied().find(|choice| *choice == value)
        };

        for ((stage, _), setting) in STAGES.into_iter().zip(&mut settings.stages) {
            setting.engine = read_engine(&format!("engines.{stage}.engine"), &["claude", "codex"])
                .unwrap_or(setting.engine);
            setting.fallback = read_engine(
                &format!("engines.{stage}.fallback"),
                &["claude", "codex", ""],
            )
            .unwrap_or(setting.fallback);
        }
        for ((engine, _, _), limit) in ENGINES.into_iter().zip(&mut settings.limits) {
            *limit = values
                .get(&limit_key(engine))
                .and_then(|value| value.as_i64())
                .filter(|value| (0..=100).contains(value))
                .unwrap_or(DEFAULT_LIMIT);
        }
        Ok(settings)
    }
}

fn limit_key(engine: &str) -> String {
    format!("engine_limits.{engine}_min_remaining_pct")
}

fn step_limit(limit: i64, step: i64) -> i64 {
    (limit + step).clamp(0, MAX_LIMIT)
}

fn quota_wait(items: &[Item]) -> (usize, Option<SystemTime>) {
    let mut count = 0;
    let mut earliest = None;
    for item in items {
        let mut waiting = item
            .stages
            .values()
            .filter(|stage| stage.state == "waiting_quota")
            .peekable();
        if waiting.peek().is_some() {
            count += 1;
            earliest = waiting
                .filter_map(|stage| stage.resets_at.as_deref().and_then(parse_utc))
                .chain(earliest)
                .min();
        }
    }
    (count, earliest)
}

fn connection_status<'a>(
    usage: Option<&'a BTreeMap<String, EngineStatus>>,
    status: Option<&'a BTreeMap<String, EngineStatus>>,
) -> Option<&'a BTreeMap<String, EngineStatus>> {
    usage.or(status).filter(|engines| !engines.is_empty())
}

pub(super) struct EnginesView {
    state: Entity<AppState>,
    settings: EngineSettings,
    open: bool,
    needs_load: bool,
    busy: bool,
    loaded: bool,
    error: Option<String>,
    usage: Option<BTreeMap<String, EngineStatus>>,
    usage_loading: bool,
    usage_error: Option<&'static str>,
    _observer: Subscription,
}

impl EnginesView {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let observer = cx.observe(&state, |this, _, cx| {
            if this.disabled_reason(cx).is_some() {
                this.needs_load = true;
                this.loaded = false;
                this.usage = None;
                this.usage_error = None;
            }
            this.load_if_needed(cx);
            cx.notify();
        });
        Self {
            state,
            settings: EngineSettings::default(),
            open: false,
            needs_load: false,
            busy: false,
            loaded: false,
            error: None,
            usage: None,
            usage_loading: false,
            usage_error: None,
            _observer: observer,
        }
    }

    pub(super) fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.open = open;
        if open {
            self.needs_load = true;
            self.load_if_needed(cx);
        }
    }

    fn disabled_reason(&self, cx: &Context<Self>) -> Option<&'static str> {
        let state = self.state.read(cx);
        if state.finding_cli {
            Some("papercast-cli를 확인하는 중이에요.")
        } else if state.source == DataSource::Sample {
            Some("샘플 모드에서는 예시 상태만 볼 수 있어요.")
        } else if state.cli_missing.is_some() {
            Some("papercast-cli를 연결하면 엔진 상태를 확인하고 설정을 바꿀 수 있어요.")
        } else {
            None
        }
    }

    fn load_if_needed(&mut self, cx: &mut Context<Self>) {
        if !self.open || !self.needs_load || self.busy || self.disabled_reason(cx).is_some() {
            return;
        }
        self.needs_load = false;
        self.busy = true;
        self.loaded = false;
        self.error = None;
        let view = cx.weak_entity();
        self.state.update(cx, |state, cx| {
            state.with_cli(cx, EngineSettings::load, move |_, result, cx| {
                cx.defer(move |cx| {
                    view.update(cx, |this, cx| {
                        this.busy = false;
                        match result {
                            Ok(settings) => {
                                this.settings = settings;
                                this.loaded = true;
                            }
                            Err(error) => {
                                this.error = Some(format!("엔진 설정을 읽지 못했어요. {error}"));
                            }
                        }
                        if this.needs_load {
                            this.load_if_needed(cx);
                        } else {
                            this.refresh_usage(cx);
                        }
                        cx.notify();
                    })
                    .ok();
                });
            });
        });
        cx.notify();
    }

    fn refresh_usage(&mut self, cx: &mut Context<Self>) {
        if !self.open || self.usage_loading || self.disabled_reason(cx).is_some() {
            return;
        }
        self.usage_loading = true;
        self.usage_error = None;
        let view = cx.weak_entity();
        self.state.update(cx, |state, cx| {
            state.with_cli(
                cx,
                |cli| cli.status_with_usage(),
                move |_, result, cx| {
                    cx.defer(move |cx| {
                        view.update(cx, |this, cx| {
                            this.usage_loading = false;
                            if this.disabled_reason(cx).is_none() {
                                match result {
                                    Ok(status) => this.usage = Some(status.engines),
                                    Err(_) => {
                                        this.usage = None;
                                        this.usage_error =
                                            Some("사용량을 읽지 못했어요. 다시 시도해 주세요.");
                                    }
                                }
                            }
                            cx.notify();
                        })
                        .ok();
                    });
                },
            );
        });
        cx.notify();
    }

    fn save(
        &mut self,
        key: String,
        value: String,
        apply: impl FnOnce(&mut EngineSettings) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.busy || !self.loaded || self.disabled_reason(cx).is_some() {
            return;
        }
        self.busy = true;
        self.error = None;
        let view = cx.weak_entity();
        self.state.update(cx, |state, cx| {
            state.with_cli(
                cx,
                move |cli| {
                    cli.config_set(&key, &value)?;
                    // Changing the writer can also change inherited script stage settings.
                    Ok(EngineSettings::load(cli))
                },
                move |state, result, cx| {
                    if result.is_ok() {
                        state.refresh(cx);
                    }
                    cx.defer(move |cx| {
                        view.update(cx, |this, cx| {
                            this.busy = false;
                            match result {
                                Ok(Ok(settings)) => this.settings = settings,
                                Ok(Err(error)) => {
                                    apply(&mut this.settings);
                                    this.loaded = false;
                                    this.error = Some(format!(
                                        "저장했지만 엔진 설정을 다시 읽지 못했어요. {error}"
                                    ));
                                }
                                Err(error) => {
                                    this.error = Some(format!("저장하지 못했어요. {error}"))
                                }
                            }
                            this.load_if_needed(cx);
                            cx.notify();
                        })
                        .ok();
                    });
                },
            );
        });
        cx.notify();
    }

    fn stage_choices(
        &self,
        index: usize,
        disabled: bool,
        ui: &Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (stage, title) = STAGES[index];
        let setting = self.settings.stages[index];
        div()
            .id(stage)
            .flex()
            .flex_col()
            .gap(SP_2)
            .child(div().font_weight(FontWeight::MEDIUM).child(title))
            .children([("엔진", "engine", false), ("폴백", "fallback", true)].map(
                |(label, field, fallback)| {
                    let current = if fallback {
                        setting.fallback
                    } else {
                        setting.engine
                    };
                    let options = [("claude", "Claude"), ("codex", "Codex"), ("", "없음")];
                    div()
                        .id(field)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(SP_2)
                        .child(detail(ui, label))
                        .children(options.into_iter().take(if fallback { 3 } else { 2 }).map(
                            |(candidate, name)| {
                                let selected = current == candidate;
                                let blocked = disabled || !setting.allows(fallback, candidate);
                                button(
                                    name,
                                    if selected {
                                        format!("✓ {name}")
                                    } else {
                                        name.to_owned()
                                    }
                                    .as_str(),
                                    if selected {
                                        ButtonKind::Primary
                                    } else {
                                        ButtonKind::Secondary
                                    },
                                    blocked,
                                    ui,
                                )
                                .role(Role::RadioButton)
                                .aria_label(format!("{title} {label} {name}"))
                                .aria_selected(selected)
                                .when(
                                    !blocked && !selected,
                                    |el| {
                                        el.on_click(cx.listener(move |this, _, _, cx| {
                                            if !this.settings.stages[index]
                                                .allows(fallback, candidate)
                                            {
                                                return;
                                            }
                                            this.save(
                                                format!("engines.{stage}.{field}"),
                                                candidate.to_owned(),
                                                move |settings| {
                                                    let setting = &mut settings.stages[index];
                                                    if fallback {
                                                        setting.fallback = candidate;
                                                    } else {
                                                        setting.engine = candidate;
                                                    }
                                                },
                                                cx,
                                            );
                                        }))
                                    },
                                )
                            },
                        ))
                },
            ))
    }

    fn limit_row(
        &self,
        index: usize,
        disabled: bool,
        ui: &Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (engine, name, _) = ENGINES[index];
        let limit = self.settings.limits[index];
        div()
            .id(engine)
            .flex()
            .flex_wrap()
            .gap(SP_2)
            .items_center()
            .child(div().child(format!("{name} · 남은 양이 {limit}% 아래면 멈춰요")))
            .children(
                [("−", "내리기", -5), ("+", "올리기", 5)].map(|(label, action, step)| {
                    let next = step_limit(limit, step);
                    let blocked = disabled
                        || if step < 0 {
                            limit <= 0
                        } else {
                            limit >= MAX_LIMIT
                        };
                    button(label, label, ButtonKind::Secondary, blocked, ui)
                        .aria_label(format!("{name} 한도 {action}"))
                        .when(!blocked, |el| {
                            el.on_click(cx.listener(move |this, _, _, cx| {
                                this.save(
                                    limit_key(engine),
                                    next.to_string(),
                                    move |settings| settings.limits[index] = next,
                                    cx,
                                );
                            }))
                        })
                }),
            )
    }
}

fn heading(label: &'static str) -> Div {
    div()
        .text_size(FS_LG)
        .font_weight(FontWeight::MEDIUM)
        .child(label)
}

fn detail(ui: &Colors, text: impl Into<gpui::SharedString>) -> Div {
    div()
        .text_size(FS_SM)
        .text_color(ui.text_2)
        .child(text.into())
}

fn card(ui: &Colors) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(SP_2)
        .p(SP_3)
        .rounded(R_LG)
        .border_1()
        .border_color(ui.line)
}

fn connection_card(
    index: usize,
    status: Option<&EngineStatus>,
    disabled: bool,
    usage_loading: bool,
    ui: &Colors,
) -> impl IntoElement {
    let (engine, name, login) = ENGINES[index];
    let panel = card(ui)
        .id(("engine-connection", index))
        .child(heading(name));
    let Some(status) = status else {
        return panel.child(detail(ui, "연결 상태를 확인할 수 없어요."));
    };
    let remaining = status.remaining.as_ref();
    let usage = [
        remaining.and_then(|usage| usage.five_hour_pct),
        remaining.and_then(|usage| usage.weekly_pct),
    ];
    let unreadable = usage.iter().all(Option::is_none);
    let [five_hour, weekly] =
        usage.map(|pct| pct.map_or_else(|| "알 수 없음".to_owned(), |pct| format!("{pct}%")));
    panel
        .child(detail(
            ui,
            if status.installed {
                "설치되어 있어요."
            } else {
                "설치되어 있지 않아요."
            },
        ))
        .children(
            status
                .path
                .as_ref()
                .map(|path| detail(ui, path.display().to_string()).font_family(FONT_MONO)),
        )
        .when(status.installed && (!unreadable || !usage_loading), |el| {
            el.child(detail(
                ui,
                if unreadable {
                    "사용량을 읽지 못했어요.".to_owned()
                } else {
                    format!("남은 사용량 · 5시간 {five_hour} · 주간 {weekly}")
                },
            ))
            .child(detail(
                ui,
                if status.available {
                    "지금 쓸 수 있어요.".to_owned()
                } else if usage
                    .iter()
                    .flatten()
                    .any(|pct| *pct < status.min_remaining_pct)
                {
                    format!("한도 아래라 멈춰요 (최소 {}%).", status.min_remaining_pct)
                } else {
                    "사용량 한도에 도달했어요.".to_owned()
                },
            ))
        })
        .when(!status.installed || (unreadable && !usage_loading), |el| {
            el.child(detail(
                ui,
                if status.installed {
                    "터미널에서 로그인 상태를 확인해요."
                } else {
                    "설치한 뒤 터미널에서 아래 명령을 실행해 로그인해요."
                },
            ))
            .child(
                div().flex().child(
                    button(
                        engine,
                        &format!("{login} · 복사"),
                        ButtonKind::Secondary,
                        disabled,
                        ui,
                    )
                    .font_family(FONT_MONO)
                    .aria_label(format!("{name} 로그인 명령 복사: {login}"))
                    .aria_description("로그인 명령을 클립보드에 복사해요.")
                    .when(!disabled, |el| {
                        el.on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(login.to_owned()))
                        })
                    }),
                ),
            )
        })
}

impl Render for EnginesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = cx.global::<Theme>().colors();
        let state = self.state.read(cx);
        let reason = self.disabled_reason(cx);
        let disabled = reason.is_some() || self.busy || !self.loaded;
        let (waiting, earliest) = quota_wait(&state.items);
        let wait_message = (waiting > 0).then(|| {
            let mut message = format!("한도 때문에 {waiting}편이 기다리고 있어요.");
            if let Some(time) = earliest.and_then(format_local) {
                message.push_str(&format!(" 가장 빠른 재개: {time}"));
            }
            message
        });
        let status = connection_status(
            self.usage.as_ref(),
            state.status.as_ref().map(|status| &status.engines),
        );
        let connection = status.into_iter().flat_map(|status| {
            ENGINES.iter().enumerate().map(|(index, (key, _, _))| {
                connection_card(
                    index,
                    status.get(*key),
                    reason.is_some(),
                    self.usage_loading,
                    ui,
                )
            })
        });
        let refresh_disabled = reason.is_some() || self.busy || self.usage_loading;
        div()
            .flex()
            .flex_col()
            .gap(SP_3)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(SP_2)
                    .child(heading("엔진"))
                    .child(
                        button(
                            "refresh-engine-usage",
                            "사용량 새로고침",
                            ButtonKind::Secondary,
                            refresh_disabled,
                            ui,
                        )
                        .when(!refresh_disabled, |el| {
                            el.on_click(cx.listener(|this, _, _, cx| this.refresh_usage(cx)))
                        }),
                    ),
            )
            .children(wait_message.map(|message| detail(ui, message)))
            .children(reason.map(|message| detail(ui, message)))
            .when(self.usage_loading, |el| {
                el.child(
                    detail(ui, "사용량을 읽는 중이에요…")
                        .id("engine-usage-loading")
                        .role(Role::Status),
                )
            })
            .when(reason.is_none() && status.is_none() && !self.usage_loading, |el| {
                el.child(detail(ui, "엔진 연결 상태를 확인할 수 없어요."))
            })
            .children(connection)
            .children(self.usage_error.map(|message| {
                detail(ui, message)
                    .text_color(ui.fail_text)
                    .id("engine-usage-error")
                    .role(Role::Status)
            }))
            .child(
                card(ui)
                    .child(heading("단계별 엔진"))
                    .child(detail(ui, "모델 설정을 비워 두면 CLI 기본 모델을 사용해요."))
                    .children((0..STAGES.len()).map(|index| self.stage_choices(index, disabled, ui, cx))),
            )
            .child(
                card(ui)
                    .child(heading("사용량 한도"))
                    .child(detail(ui, "5시간·주간 중 어느 쪽이든 이 값 아래로 떨어지면 그 엔진으로 논문을 안 돌려요."))
                    .children((0..ENGINES.len()).map(|index| self.limit_row(index, disabled, ui, cx))),
            )
            .children(self.error.as_ref().map(|message| {
                div().text_size(FS_SM).text_color(ui.fail_text).child(message.clone())
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::sample_cli;
    use papercast_service::cli::{FakeCli, Stage};

    #[test]
    fn connection_cards_prefer_usage_and_fall_back_to_status() {
        let status = sample_cli().status.engines;
        let mut usage = status.clone();
        let claude = usage.get_mut("claude").unwrap();
        claude.installed = false;
        claude.available = false;
        assert_eq!(connection_status(Some(&usage), Some(&status)), Some(&usage));
        assert_eq!(connection_status(None, Some(&status)), Some(&status));
        assert_eq!(connection_status(None, None), None);
    }

    #[test]
    fn loads_defaults_when_config_is_empty() {
        let mut cli = FakeCli::default();
        let settings = EngineSettings::load(&mut cli).unwrap();
        assert_eq!(
            settings.stages.map(|setting| setting.engine),
            ["claude", "codex", "codex", "codex"]
        );
        assert_eq!(
            settings.stages.map(|setting| setting.fallback),
            ["codex", "claude", "claude", "claude"]
        );
        assert_eq!(settings.limits, [15, 15]);
    }

    #[test]
    fn loads_config_values_and_defaults_invalid_values() {
        let mut cli = FakeCli {
            config: [
                ("engines.review.engine".into(), "codex".into()),
                ("engines.review.fallback".into(), "".into()),
                ("engines.script_expander.engine".into(), "claude".into()),
                ("engines.script_expander.fallback".into(), "codex".into()),
                ("engines.script_editor.engine".into(), "fake".into()),
                (limit_key("claude"), 80.into()),
                (limit_key("codex"), (-1).into()),
            ]
            .into(),
            ..FakeCli::default()
        };
        let settings = EngineSettings::load(&mut cli).unwrap();
        assert_eq!(
            settings.stages.map(|setting| setting.engine),
            ["codex", "codex", "claude", "codex"]
        );
        assert_eq!(
            settings.stages.map(|setting| setting.fallback),
            ["", "claude", "codex", "claude"]
        );
        assert_eq!(settings.limits, [80, 15]);
    }

    #[test]
    fn cannot_choose_the_same_engine_for_both_roles() {
        let setting = EngineSettings::default().stages[0];
        assert!(!setting.allows(false, "codex"));
        assert!(!setting.allows(true, "claude"));
        assert!(setting.allows(true, "codex"));
        assert!(setting.allows(true, ""));
    }

    #[test]
    fn steps_by_five_within_the_editor_range() {
        assert_eq!(step_limit(15, -5), 10);
        assert_eq!(step_limit(15, 5), 20);
        assert_eq!(step_limit(3, -5), 0);
        assert_eq!(step_limit(48, 5), 50);
        assert_eq!(step_limit(80, -5), 50);
    }

    #[test]
    fn counts_waiting_papers_once_and_picks_earliest_valid_reset() {
        let mut items = sample_cli().items;
        items.truncate(3);
        let stage = |state: &str, resets_at: &str| Stage {
            state: state.into(),
            resets_at: Some(resets_at.into()),
            ..Stage::default()
        };
        items[0].stages = [
            (
                "review".into(),
                stage("waiting_quota", "2026-12-07T11:00:00Z"),
            ),
            (
                "script".into(),
                stage("waiting_quota", "2026-12-07T10:00:00+00:00"),
            ),
        ]
        .into();
        items[1].stages = [
            ("review".into(), stage("waiting_quota", "invalid")),
            ("fetch".into(), stage("done", "2026-12-07T09:00:00Z")),
        ]
        .into();
        items[2].stages.clear();
        assert_eq!(quota_wait(&items), (2, parse_utc("2026-12-07T10:00:00Z")));
        assert_eq!(quota_wait(&items[1..]), (1, None));
        assert_eq!(quota_wait(&items[2..]), (0, None));
    }
}
