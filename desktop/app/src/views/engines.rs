use std::collections::BTreeMap;
use std::time::SystemTime;

use gpui::{
    ClipboardItem, Context, Div, Entity, FontWeight, IntoElement, Render, Role, Stateful,
    Subscription, Window, div, prelude::*, px,
};
use papercast_service::{
    cli::{Cli, EngineInfo, EngineStatus, Item, Result},
    time::{format_local, parse_utc},
};

use crate::{
    select::{Select, SelectChanged, SelectOption},
    state::{AppState, DataSource},
    text_area::TextArea,
    theme::{Colors, FONT_MONO, FS_LG, FS_SM, R_LG, SP_2, SP_3, Theme},
    widgets::{ButtonKind, button},
};

const STAGES: [&str; 3] = ["review", "script_writer", "script_editor"];
const CARD_TITLES: [&str; 2] = ["리뷰", "대본"];
const SCRIPT_CARD: usize = 1;
const ENGINES: [(&str, &str, &str); 2] = [
    ("claude", "Claude", "claude"),
    ("codex", "Codex", "codex login"),
];
pub(super) const CUSTOM_MODEL: &str = "\0custom";
const MODEL_FIELDS: [&str; 2] = ["model", "fallback_model"];
const DEFAULT_LIMIT: i64 = 15;
const MAX_LIMIT: i64 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StageEngines {
    engine: &'static str,
    fallback: &'static str,
}

impl StageEngines {
    fn allows(self, fallback: bool, candidate: &str) -> bool {
        !fallback || candidate.is_empty() || candidate != self.engine
    }
}

fn choose_engine(current: StageEngines, candidate: &'static str) -> StageEngines {
    let fallback = if current.fallback == candidate && !candidate.is_empty() {
        let [(first, _, _), (second, _, _)] = ENGINES;
        if candidate == first { second } else { first }
    } else {
        current.fallback
    };
    StageEngines {
        engine: candidate,
        fallback,
    }
}

#[derive(Debug, PartialEq, Eq)]
struct EngineSettings {
    stages: [StageEngines; STAGES.len()],
    models: [[String; 2]; STAGES.len()],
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
            ],
            models: Default::default(),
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

        for (stage, setting) in STAGES.into_iter().zip(&mut settings.stages) {
            setting.engine = read_engine(&format!("engines.{stage}.engine"), &["claude", "codex"])
                .unwrap_or(setting.engine);
            setting.fallback = read_engine(
                &format!("engines.{stage}.fallback"),
                &["claude", "codex", ""],
            )
            .unwrap_or(setting.fallback);
        }
        for (stage, models) in STAGES.into_iter().zip(&mut settings.models) {
            for (field, model) in MODEL_FIELDS.into_iter().zip(models) {
                *model = values
                    .get(&format!("engines.{stage}.{field}"))
                    .and_then(|value| value.as_str())
                    .unwrap_or_default()
                    .to_owned();
            }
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

fn config_stages(index: usize) -> &'static [&'static str] {
    match index {
        0 => &STAGES[..SCRIPT_CARD],
        SCRIPT_CARD => &STAGES[SCRIPT_CARD..],
        _ => unreachable!("invalid engine card index"),
    }
}

fn stage_changes(index: usize, fields: &[(&str, &str)]) -> Vec<(String, String)> {
    config_stages(index)
        .iter()
        .flat_map(|stage| {
            fields.iter().map(move |(field, value)| {
                (format!("engines.{stage}.{field}"), (*value).to_owned())
            })
        })
        .collect()
}

fn script_parts_differ(settings: &EngineSettings) -> bool {
    (SCRIPT_CARD + 1..STAGES.len()).any(|index| {
        settings.stages[index] != settings.stages[SCRIPT_CARD]
            || settings.models[index] != settings.models[SCRIPT_CARD]
    })
}

fn default_model_label(engine: &str, info: Option<&EngineInfo>) -> String {
    if engine.is_empty() {
        return "폴백 없음".into();
    }
    let Some(info) = info else {
        return "CLI 기본 (모름)".into();
    };
    match (
        info.default_source.as_deref(),
        info.default_model.as_deref(),
    ) {
        (Some("observed"), Some(model)) => format!("CLI 기본 ({model})"),
        (Some("catalog"), Some(model)) => format!("CLI 기본 (추정: {model})"),
        _ => "CLI 기본 (아직 몰라요 — 한 번 돌리면 알려 드려요)".into(),
    }
}

pub(super) fn model_options(
    engine: &str,
    info: Option<&EngineInfo>,
    saved: &str,
) -> Vec<SelectOption> {
    let mut options = vec![SelectOption {
        value: String::new(),
        label: default_model_label(engine, info),
    }];
    if let Some(info) = info {
        options.extend(info.models.iter().map(|model| SelectOption {
            value: model.clone(),
            label: model.clone(),
        }));
    }
    if !saved.is_empty() && !options.iter().any(|option| option.value == saved) {
        options.push(SelectOption {
            value: saved.to_owned(),
            label: format!("{saved} (목록에 없음)"),
        });
    }
    options.push(SelectOption {
        value: CUSTOM_MODEL.to_owned(),
        label: "직접 입력…".to_owned(),
    });
    options
}

fn unknown_model(model: &str, info: Option<&EngineInfo>) -> bool {
    !model.is_empty()
        && info.is_some_and(|info| {
            !info.models.iter().any(|name| name == model)
                && !info
                    .model_prefixes
                    .iter()
                    .any(|prefix| model.starts_with(prefix))
        })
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
            .filter(|stage| stage.paused_for_quota())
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
    model_inputs: [[Entity<TextArea>; 2]; CARD_TITLES.len()],
    model_selects: [[Entity<Select>; 2]; CARD_TITLES.len()],
    custom_models: [[bool; 2]; CARD_TITLES.len()],
    engine_info: BTreeMap<String, EngineInfo>,
    open: bool,
    needs_load: bool,
    busy: bool,
    loaded: bool,
    error: Option<String>,
    usage: Option<BTreeMap<String, EngineStatus>>,
    usage_loading: bool,
    usage_error: Option<&'static str>,
    _observer: Subscription,
    _model_observers: Vec<Subscription>,
}

impl EnginesView {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let observer = cx.observe(&state, |this, _, cx| {
            if this.disabled_reason(cx).is_some() {
                this.needs_load = true;
                this.loaded = false;
                this.engine_info.clear();
                this.usage = None;
                this.usage_error = None;
            }
            this.load_if_needed(cx);
            cx.notify();
        });
        let model_inputs =
            std::array::from_fn(|_| std::array::from_fn(|_| cx.new(|cx| TextArea::new("", cx))));
        let mut model_observers: Vec<_> = model_inputs
            .iter()
            .flatten()
            .map(|input| cx.observe(input, |_, _, cx| cx.notify()))
            .collect();
        let model_selects = std::array::from_fn(|index| {
            std::array::from_fn(|field| {
                let select = cx.new(|cx| Select::new(Vec::new(), "", cx));
                model_observers.push(cx.subscribe(
                    &select,
                    move |this, _, event: &SelectChanged, cx| {
                        this.choose_model(index, field, &event.0, cx);
                    },
                ));
                select
            })
        });
        Self {
            state,
            model_inputs,
            model_selects,
            custom_models: Default::default(),
            engine_info: BTreeMap::new(),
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
            _model_observers: model_observers,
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
            let info_view = view.clone();
            state.with_cli(
                cx,
                |cli| cli.engines(),
                move |_, result, cx| {
                    cx.defer(move |cx| {
                        info_view
                            .update(cx, |this, cx| {
                                if this.disabled_reason(cx).is_none() {
                                    this.engine_info = result.unwrap_or_default();
                                    cx.notify();
                                }
                            })
                            .ok();
                    });
                },
            );
            state.with_cli(cx, EngineSettings::load, move |_, result, cx| {
                cx.defer(move |cx| {
                    view.update(cx, |this, cx| {
                        this.busy = false;
                        match result {
                            Ok(settings) => {
                                this.update_settings(settings, cx);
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

    fn update_settings(&mut self, settings: EngineSettings, cx: &mut Context<Self>) {
        for ((inputs, old), new) in self
            .model_inputs
            .iter()
            .zip(&self.settings.models)
            .zip(&settings.models)
        {
            for ((input, old), new) in inputs.iter().zip(old).zip(new) {
                if old != new && input.read(cx).text() == old {
                    input.update(cx, |input, cx| input.set_text(new, cx));
                }
            }
        }
        self.settings = settings;
    }

    fn save(
        &mut self,
        changes: Vec<(String, String)>,
        apply: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.busy || !self.loaded || self.disabled_reason(cx).is_some() {
            return;
        }
        self.busy = true;
        self.error = None;
        let multiple_changes = changes.len() > 1;
        let view = cx.weak_entity();
        self.state.update(cx, |state, cx| {
            state.with_cli(
                cx,
                move |cli| {
                    for (key, value) in changes {
                        cli.config_set(&key, &value)?;
                    }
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
                                Ok(Ok(settings)) => {
                                    apply(this, cx);
                                    this.update_settings(settings, cx);
                                }
                                Ok(Err(error)) => {
                                    apply(this, cx);
                                    this.loaded = false;
                                    this.error = Some(format!(
                                        "저장했지만 엔진 설정을 다시 읽지 못했어요. {error}"
                                    ));
                                }
                                Err(error) => {
                                    if multiple_changes {
                                        this.loaded = false;
                                        this.needs_load = true;
                                        this.load_if_needed(cx);
                                    }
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
        let title = CARD_TITLES[index];
        let setting = self.settings.stages[index];
        div()
            .id(STAGES[index])
            .flex()
            .flex_col()
            .gap(SP_2)
            .child(div().font_weight(FontWeight::MEDIUM).child(title))
            .when(index == SCRIPT_CARD, |el| {
                el.child(detail(ui, "쓰기·늘리기·다듬기에 같은 엔진과 모델을 써요"))
                    .when(script_parts_differ(&self.settings), |el| {
                        el.child(detail(
                            ui,
                            "늘리기·다듬기에 따로 저장된 값이 있어요. 여기서 고르면 셋 모두 같은 값으로 바뀌어요.",
                        ))
                    })
            })
            .children([("엔진", "engine", false), ("폴백", "fallback", true)].map(
                |(label, field, fallback)| {
                    let engine = if fallback {
                        setting.fallback
                    } else {
                        setting.engine
                    };
                    let options = [("claude", "Claude"), ("codex", "Codex"), ("", "없음")];
                    let choices = div()
                        .id(field)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(SP_2)
                        .child(detail(ui, label))
                        .children(options.into_iter().take(if fallback { 3 } else { 2 }).map(
                            |(candidate, name)| {
                                let selected = engine == candidate;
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
                                            let current = this.settings.stages[index];
                                            if !current.allows(fallback, candidate) {
                                                return;
                                            }
                                            let next = if fallback {
                                                StageEngines {
                                                    fallback: candidate,
                                                    ..current
                                                }
                                            } else {
                                                choose_engine(current, candidate)
                                            };
                                            let mut fields = vec![(field, candidate)];
                                            if !fallback && next.fallback != current.fallback {
                                                fields.push(("fallback", next.fallback));
                                            }
                                            this.save(
                                                stage_changes(index, &fields),
                                                move |this, _| this.settings.stages[index] = next,
                                                cx,
                                            );
                                        }))
                                    },
                                )
                            },
                        ));
                    div()
                        .flex()
                        .flex_col()
                        .gap(SP_2)
                        .child(choices)
                        .child(self.model_field(index, fallback, engine, disabled, ui, cx))
                },
            ))
    }

    fn model_field(
        &self,
        index: usize,
        fallback: bool,
        engine: &str,
        disabled: bool,
        ui: &Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let info = self.engine_info.get(engine);
        if engine.is_empty() {
            return detail(ui, default_model_label(engine, info)).id("no-fallback-model");
        }
        let title = CARD_TITLES[index];
        let field = usize::from(fallback);
        let key = MODEL_FIELDS[field];
        let label = if fallback { "폴백 모델" } else { "모델" };
        let input = &self.model_inputs[index][field];
        let saved = &self.settings.models[index][field];
        let custom = self.custom_models[index][field];
        let select = &self.model_selects[index][field];
        select.update(cx, |select, cx| {
            select.set_options(model_options(engine, info, saved), cx);
            select.set_selected(if custom { CUSTOM_MODEL } else { saved }, cx);
            if select.set_disabled(disabled) {
                cx.notify();
            }
        });

        let raw = input.read(cx).text();
        let draft = raw.trim();
        let multiline = raw.contains(['\r', '\n']);
        let warning = if custom && multiline {
            Some("한 줄로 적어 주세요.")
        } else if unknown_model(if custom { draft } else { saved }, info) {
            Some("목록에 없는 이름이에요. 그래도 저장은 돼요. 틀리면 실행할 때 실패해요.")
        } else {
            None
        };
        let blocked = disabled || multiline || draft == saved;

        div()
            .id(key)
            .role(Role::Group)
            .aria_label(format!("{title} {label}"))
            .flex()
            .flex_col()
            .gap(SP_2)
            .child(detail(ui, label))
            .child(select.clone())
            .when(custom, |el| {
                el.child(
                    div()
                        .id("input")
                        .role(Role::Group)
                        .aria_label(format!("{title} {label} 직접 입력"))
                        .w_full()
                        .h(px(44.0))
                        .child(input.clone()),
                )
            })
            .children(warning.map(|message| detail(ui, message).text_color(ui.wait)))
            .when(custom, |el| {
                el.child(
                    div().flex().child(
                        button("save", "저장", ButtonKind::Secondary, blocked, ui)
                            .aria_label(format!("{title} {label} 저장"))
                            .when(!blocked, |el| {
                                el.on_click(cx.listener(move |this, _, _, cx| {
                                    this.save_model(index, field, cx);
                                }))
                            }),
                    ),
                )
            })
    }

    fn choose_model(&mut self, index: usize, field: usize, value: &str, cx: &mut Context<Self>) {
        if self.busy || !self.loaded || self.disabled_reason(cx).is_some() {
            cx.notify();
            return;
        }
        let custom = value == CUSTOM_MODEL;
        self.custom_models[index][field] = custom;
        if custom {
            let saved = &self.settings.models[index][field];
            self.model_inputs[index][field].update(cx, |input, cx| input.set_text(saved, cx));
        } else {
            self.persist_model(index, field, value.to_owned(), cx);
        }
        cx.notify();
    }

    /// 직접 입력 in the card's 모델 picker, then `text` typed into its field.
    pub(super) fn type_model(&mut self, index: usize, text: &str, cx: &mut Context<Self>) -> bool {
        if index >= CARD_TITLES.len() || !self.loaded || self.busy {
            return false;
        }
        self.choose_model(index, 0, CUSTOM_MODEL, cx);
        self.model_inputs[index][0].update(cx, |input, cx| input.set_text(text, cx));
        true
    }

    fn save_model(&mut self, index: usize, field: usize, cx: &mut Context<Self>) {
        let raw = self.model_inputs[index][field].read(cx).text();
        if !raw.contains(['\r', '\n']) {
            self.persist_model(index, field, raw.trim().to_owned(), cx);
        }
    }

    fn persist_model(&mut self, index: usize, field: usize, value: String, cx: &mut Context<Self>) {
        if self.settings.models[index][field] == value {
            return;
        }
        let key = MODEL_FIELDS[field];
        self.save(
            stage_changes(index, &[(key, &value)]),
            move |this, _| {
                this.custom_models[index][field] = false;
                this.settings.models[index][field] = value;
            },
            cx,
        );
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
                                    vec![(limit_key(engine), next.to_string())],
                                    move |this, _| this.settings.limits[index] = next,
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
        let reason = self.disabled_reason(cx);
        let disabled = reason.is_some() || self.busy || !self.loaded;
        for input in self.model_inputs.iter().flatten() {
            input.update(cx, |input, _| input.set_read_only(disabled));
        }
        let state = self.state.read(cx);
        let (waiting, earliest) = quota_wait(&state.items);
        let wait_message = (waiting > 0).then(|| {
            let mut message = format!("사용량 한도로 {waiting}편이 대기 중이에요.");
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
                    .child(detail(ui, "CLI 기본을 고르면 해당 CLI의 기본 모델을 사용해요."))
                    .children((0..CARD_TITLES.len()).map(|index| self.stage_choices(index, disabled, ui, cx))),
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
    fn maps_cards_to_config_stages() {
        assert_eq!(config_stages(0), ["review"]);
        assert_eq!(
            config_stages(SCRIPT_CARD),
            ["script_writer", "script_editor"]
        );
    }

    #[test]
    fn detects_separate_script_part_settings() {
        let mut settings = EngineSettings::default();
        assert!(!script_parts_differ(&settings));

        settings.stages[2].fallback = "";
        assert!(script_parts_differ(&settings));
        settings.stages[2] = settings.stages[SCRIPT_CARD];

        settings.models[2][0] = "custom-model".to_owned();
        assert!(script_parts_differ(&settings));
    }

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
            ["claude", "codex", "codex"]
        );
        assert_eq!(
            settings.stages.map(|setting| setting.fallback),
            ["codex", "claude", "claude"]
        );
        assert!(settings.models.iter().flatten().all(String::is_empty));
        assert_eq!(settings.limits, [15, 15]);
    }

    #[test]
    fn loads_config_values_and_defaults_invalid_values() {
        let mut cli = FakeCli {
            config: [
                ("engines.review.engine".into(), "codex".into()),
                ("engines.review.fallback".into(), "".into()),
                ("engines.review.model".into(), "gpt-6.2-sol".into()),
                ("engines.review.fallback_model".into(), "sonnet".into()),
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
            ["codex", "codex", "codex"]
        );
        assert_eq!(
            settings.stages.map(|setting| setting.fallback),
            ["", "claude", "claude"]
        );
        assert_eq!(settings.models[0], ["gpt-6.2-sol", "sonnet"]);
        assert_eq!(settings.models[1], ["", ""]);
        assert_eq!(settings.limits, [80, 15]);
    }

    #[test]
    fn describes_cli_defaults_and_missing_fallback() {
        let mut info = FakeCli::default()
            .engines()
            .unwrap()
            .remove("claude")
            .unwrap();
        info.default_model = Some("claude-sonnet-5-5".into());
        info.default_source = Some("observed".into());
        assert_eq!(
            default_model_label("claude", Some(&info)),
            "CLI 기본 (claude-sonnet-5-5)"
        );
        info.default_model = Some("gpt-6.2-sol".into());
        info.default_source = Some("catalog".into());
        assert_eq!(
            default_model_label("codex", Some(&info)),
            "CLI 기본 (추정: gpt-6.2-sol)"
        );
        info.default_source = None;
        info.default_model = None;
        assert_eq!(
            default_model_label("codex", Some(&info)),
            "CLI 기본 (아직 몰라요 — 한 번 돌리면 알려 드려요)"
        );
        assert_eq!(default_model_label("codex", None), "CLI 기본 (모름)");
        assert_eq!(default_model_label("", None), "폴백 없음");
    }

    #[test]
    fn model_options_put_default_first_and_custom_last() {
        let mut info = EngineInfo {
            installed: true,
            default_model: Some("sonnet".into()),
            default_source: None,
            models: vec!["sonnet".into(), "opus".into()],
            model_prefixes: Vec::new(),
        };
        for (source, expected) in [
            (Some("observed"), "CLI 기본 (sonnet)"),
            (Some("catalog"), "CLI 기본 (추정: sonnet)"),
            (None, "CLI 기본 (아직 몰라요 — 한 번 돌리면 알려 드려요)"),
        ] {
            info.default_source = source.map(str::to_owned);
            let options = model_options("claude", Some(&info), "pinned");
            assert_eq!(
                options
                    .iter()
                    .map(|option| option.value.as_str())
                    .collect::<Vec<_>>(),
                ["", "sonnet", "opus", "pinned", CUSTOM_MODEL]
            );
            assert_eq!(
                options
                    .iter()
                    .map(|option| option.label.as_str())
                    .collect::<Vec<_>>(),
                [
                    expected,
                    "sonnet",
                    "opus",
                    "pinned (목록에 없음)",
                    "직접 입력…"
                ]
            );
        }
        assert_eq!(model_options("claude", Some(&info), "sonnet").len(), 4);
        let options = model_options("claude", None, "");
        assert_eq!(options.len(), 2);
        assert_eq!(options[0].label, "CLI 기본 (모름)");
    }

    #[test]
    fn warns_only_for_nonempty_names_outside_the_catalog_and_prefixes() {
        let info = EngineInfo {
            installed: true,
            default_model: None,
            default_source: None,
            models: vec!["sonnet".into()],
            model_prefixes: vec!["claude-".into()],
        };
        assert!(!unknown_model("sonnet", Some(&info)));
        assert!(!unknown_model("claude-new", Some(&info)));
        assert!(unknown_model("unknown", Some(&info)));
        assert!(!unknown_model("", Some(&info)));
        assert!(!unknown_model("unknown", None));
    }

    #[test]
    fn only_fallback_choices_exclude_the_primary_engine() {
        let setting = EngineSettings::default().stages[0];
        assert!(setting.allows(false, "claude"));
        assert!(setting.allows(false, "codex"));
        assert!(!setting.allows(true, "claude"));
        assert!(setting.allows(true, "codex"));
        assert!(setting.allows(true, ""));
    }

    #[test]
    fn choosing_a_primary_engine_swaps_a_matching_fallback() {
        let script = EngineSettings::default().stages[1];
        let review = EngineSettings::default().stages[0];
        assert_eq!(choose_engine(script, "claude"), review);
        assert_eq!(choose_engine(review, "codex"), script);
    }

    #[test]
    fn choosing_a_primary_engine_keeps_other_fallbacks() {
        let script = EngineSettings::default().stages[1];
        assert_eq!(choose_engine(script, "codex"), script);
        let without_fallback = StageEngines {
            fallback: "",
            ..script
        };
        assert_eq!(
            choose_engine(without_fallback, "claude"),
            StageEngines {
                engine: "claude",
                fallback: ""
            }
        );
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
            error: Some("limit_reached".into()),
            resets_at: Some(resets_at.into()),
            ..Stage::default()
        };
        items[0].stages = [
            ("review".into(), stage("pending", "2026-12-07T11:00:00Z")),
            (
                "script".into(),
                stage("pending", "2026-12-07T10:00:00+00:00"),
            ),
        ]
        .into();
        items[1].stages = [
            ("review".into(), stage("pending", "invalid")),
            ("fetch".into(), stage("done", "2026-12-07T09:00:00Z")),
        ]
        .into();
        items[2].stages.clear();
        assert_eq!(quota_wait(&items), (2, parse_utc("2026-12-07T10:00:00Z")));
        assert_eq!(quota_wait(&items[1..]), (1, None));
        assert_eq!(quota_wait(&items[2..]), (0, None));
    }
}
