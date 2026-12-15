use std::collections::BTreeMap;

use gpui::{App, Context, Div, Entity, Subscription, div, prelude::*, px};
use papercast_service::cli::{EngineInfo, Item, RemakeChoice, RemakeOptions};

use super::Library;
use crate::{
    select::{Select, SelectChanged, SelectOption},
    theme::{Colors, FS_SM, SP_1, SP_2, SP_3},
    views::engines::{CUSTOM_MODEL, model_options},
    widgets::{ButtonKind, button},
};

const CURRENT: &str = "@current";
const CLI_DEFAULT: &str = "@default";
const UNITS: [Unit; 3] = [Unit::Review, Unit::Script, Unit::Audio];
const IMPORTED_REASONS: [&str; 3] = [
    "가져온 리뷰는 다시 만들 수 없어요",
    "가져온 대본은 다시 만들 수 없어요",
    "가져온 오디오는 다시 만들 수 없어요",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Unit {
    Review,
    Script,
    Audio,
}

impl Unit {
    pub fn key(self) -> &'static str {
        match self {
            Self::Review => "review",
            Self::Script => "script",
            Self::Audio => "audio",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Review => "리뷰부터",
            Self::Script => "대본부터",
            Self::Audio => "오디오만",
        }
    }

    fn button_id(self) -> &'static str {
        match self {
            Self::Review => "remake-from-review",
            Self::Script => "remake-from-script",
            Self::Audio => "remake-from-audio",
        }
    }
}

type Availability = (Unit, Option<&'static str>);

fn units_for(item: &Item, new_version: bool) -> Vec<Availability> {
    UNITS
        .into_iter()
        .enumerate()
        .filter(|(_, unit)| !new_version || *unit != Unit::Audio)
        .map(|(index, unit)| {
            let reason = UNITS[index..]
                .iter()
                .zip(&IMPORTED_REASONS[index..])
                .find_map(|(unit, &reason)| {
                    item.stages
                        .get(unit.key())
                        .is_some_and(|stage| stage.imported)
                        .then_some(reason)
                });
            (unit, reason)
        })
        .collect()
}

fn selected_unit(preferred: Option<Unit>, units: &[Availability]) -> Option<Unit> {
    preferred
        .into_iter()
        .chain([Unit::Script, Unit::Review, Unit::Audio])
        .find(|unit| units.contains(&(*unit, None)))
}

fn remake_blocked_by_running(item: &Item, new_version: bool) -> bool {
    !new_version && item.stages.values().any(|stage| stage.state == "running")
}

fn options_from(
    unit: Unit,
    new_version: bool,
    review_engine: &str,
    review_model: &str,
    script_engine: &str,
    script_model: &str,
) -> RemakeOptions {
    let choice = |engine: &str, model: &str| {
        if engine == CURRENT {
            return RemakeChoice::default();
        }
        RemakeChoice {
            engine: Some(engine.into()),
            model: match model {
                CURRENT => None,
                CLI_DEFAULT => Some(String::new()),
                model => Some(model.into()),
            },
        }
    };
    RemakeOptions {
        as_new: new_version,
        review: if unit == Unit::Review {
            choice(review_engine, review_model)
        } else {
            RemakeChoice::default()
        },
        script: if unit != Unit::Audio {
            choice(script_engine, script_model)
        } else {
            RemakeChoice::default()
        },
    }
}

fn current_option() -> SelectOption {
    SelectOption {
        value: CURRENT.into(),
        label: "현재 설정 사용".into(),
    }
}

struct Choice {
    engine: Entity<Select>,
    model: Entity<Select>,
    _engine_changed: Subscription,
}

impl Choice {
    fn new(index: usize, cx: &mut Context<Library>) -> Self {
        let engine = cx.new(|cx| Select::new(vec![current_option()], CURRENT, cx));
        let model = cx.new(|cx| {
            let mut select = Select::new(vec![current_option()], CURRENT, cx);
            select.set_disabled(true);
            select
        });
        let changed = cx.subscribe(&engine, move |view, _, event: &SelectChanged, cx| {
            if let Some(panel) = &view.remaking {
                panel.choices[index].update_models(&event.0, &panel.engines, cx);
                cx.notify();
            }
        });
        Self {
            engine,
            model,
            _engine_changed: changed,
        }
    }

    fn update_models(&self, engine: &str, engines: &BTreeMap<String, EngineInfo>, cx: &mut App) {
        let mut options = vec![current_option()];
        if engine != CURRENT {
            options.extend(
                model_options(engine, engines.get(engine), "")
                    .into_iter()
                    .filter(|option| option.value != CUSTOM_MODEL)
                    .map(|mut option| {
                        if option.value.is_empty() {
                            option.value = CLI_DEFAULT.into();
                        }
                        option
                    }),
            );
        }
        self.model.update(cx, |select, cx| {
            select.set_options(options, cx);
            select.set_selected(CURRENT, cx);
            if select.set_disabled(engine == CURRENT) {
                cx.notify();
            }
        });
    }

    fn set_busy(&self, busy: bool, cx: &mut App) {
        let model_disabled = busy || self.engine.read(cx).selected() == CURRENT;
        for (field, disabled) in [(&self.engine, busy), (&self.model, model_disabled)] {
            field.update(cx, |select, cx| {
                if select.set_disabled(disabled) {
                    cx.notify();
                }
            });
        }
    }

    fn form(&self, index: usize, c: &Colors, cx: &App) -> Div {
        let (title, engine_id, model_id) = CHOICE_FIELDS[index];
        div()
            .flex()
            .flex_col()
            .gap(SP_1)
            .child(super::section_heading(title))
            .child(field(engine_id, "엔진", &self.engine, c))
            .child(field(model_id, "모델", &self.model, c))
            .when(self.engine.read(cx).selected() == CURRENT, |block| {
                block.child(detail("엔진을 고르면 모델도 고를 수 있어요", c))
            })
    }
}

const CHOICE_FIELDS: [(&str, &str, &str); 2] = [
    ("리뷰", "remake-review-engine", "remake-review-model"),
    ("대본", "remake-script-engine", "remake-script-model"),
];
pub(super) const OPEN_ID: &str = "remake-open";
pub(super) const OPEN_NEW_ID: &str = "remake-open-new-version";
const SUBMIT_ID: &str = "remake-submit";
const CANCEL_ID: &str = "remake-cancel";

fn detail(message: &'static str, c: &Colors) -> Div {
    div().text_size(FS_SM).text_color(c.text_2).child(message)
}

fn field(id: &'static str, label: &'static str, select: &Entity<Select>, c: &Colors) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(SP_1)
        .child(detail(label, c))
        .child(div().id(id).w_full().child(select.clone()))
}

pub(super) struct Remaker {
    pub id: String,
    pub error: Option<String>,
    unit: Option<Unit>,
    new_version: bool,
    choices: [Choice; 2],
    engines: BTreeMap<String, EngineInfo>,
    engine_message: Option<&'static str>,
}

impl Remaker {
    pub fn new(item: &Item, new_version: bool, cx: &mut Context<Library>) -> Self {
        Self {
            id: item.id.clone(),
            error: None,
            unit: selected_unit(None, &units_for(item, new_version)),
            new_version,
            choices: std::array::from_fn(|index| Choice::new(index, cx)),
            engines: BTreeMap::new(),
            engine_message: Some("엔진 목록을 불러오고 있어요"),
        }
    }

    pub fn session(&self) -> gpui::EntityId {
        self.choices[0].engine.entity_id()
    }

    pub fn load_engines(
        &mut self,
        result: papercast_service::cli::Result<BTreeMap<String, EngineInfo>>,
        cx: &mut App,
    ) {
        let Ok(engines) = result else {
            self.engine_message = Some("엔진 목록을 불러오지 못했어요");
            return;
        };
        self.engine_message = None;
        self.engines = engines;
        for choice in &self.choices {
            let options = std::iter::once(current_option())
                .chain(self.engines.iter().map(|(name, info)| SelectOption {
                    value: name.clone(),
                    label: if info.installed {
                        name.clone()
                    } else {
                        format!("{name} (설치 안 됨)")
                    },
                }))
                .collect();
            choice.engine.update(cx, |select, cx| {
                select.set_options(options, cx);
            });
        }
    }

    pub fn request(&self, item: &Item, cx: &App) -> Option<(Unit, RemakeOptions)> {
        if remake_blocked_by_running(item, self.new_version) {
            return None;
        }
        let unit = selected_unit(self.unit, &units_for(item, self.new_version))?;
        let [review, script] = &self.choices;
        Some((
            unit,
            options_from(
                unit,
                self.new_version,
                review.engine.read(cx).selected(),
                review.model.read(cx).selected(),
                script.engine.read(cx).selected(),
                script.model.read(cx).selected(),
            ),
        ))
    }

    pub fn set_busy(&self, busy: bool, cx: &mut App) {
        for choice in &self.choices {
            choice.set_busy(busy, cx);
        }
    }

    pub fn form(&self, item: &Item, busy: bool, c: &Colors, cx: &Context<Library>) -> Div {
        let units = units_for(item, self.new_version);
        let active = selected_unit(self.unit, &units);
        let running = remake_blocked_by_running(item, self.new_version);
        div()
            .flex()
            .flex_col()
            .gap(SP_3)
            .w_full()
            .max_w(px(520.0))
            .child(if self.new_version {
                "원본은 그대로 두고, 같은 논문을 새 에피소드로 한 번 더 만들어요. 엔진·모델을 바꿔 두 결과를 나란히 들어 볼 수 있어요."
            } else {
                "고른 단계부터 이 에피소드를 같은 자리에서 다시 만들어요. 예전 결과는 새 결과로 덮어써요."
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SP_1)
                    .child(super::section_heading("단계 고르기"))
                    .child(div().flex().flex_wrap().gap(SP_2).children(units.iter().copied().map(
                        |(unit, reason)| {
                            let selected = active == Some(unit);
                            let disabled = busy || reason.is_some();
                            button(
                                unit.button_id(),
                                unit.label(),
                                if selected { ButtonKind::Primary } else { ButtonKind::Secondary },
                                disabled,
                                c,
                            )
                            .aria_selected(selected)
                            .when(!disabled, |button| {
                                button.on_click(cx.listener(move |view, _, _, cx| {
                                    if let Some(panel) = &mut view.remaking {
                                        panel.unit = Some(unit);
                                        cx.notify();
                                    }
                                }))
                            })
                        },
                    )))
                    .children(units.iter().copied().enumerate().filter_map(|(index, (_, reason))| {
                        // One explanation per imported stage, even when it blocks several units.
                        reason.filter(|reason| {
                            !units[..index].iter().any(|(_, prior)| prior.as_ref() == Some(reason))
                        }).map(|reason| detail(reason, c))
                    }))
                    .when(running, |block| {
                        block.child(detail("실행 중에는 다시 만들 수 없어요", c))
                    }),
            )
            .when(matches!(active, Some(Unit::Review | Unit::Script)), |form| {
                form.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(SP_2)
                        .child(super::section_heading("이번에 쓸 엔진·모델"))
                        .children(self.engine_message.map(|message| detail(message, c)))
                        .when(active == Some(Unit::Review), |block| {
                            block.child(self.choices[0].form(0, c, cx))
                        })
                        .child(self.choices[1].form(1, c, cx)),
                )
            })
            .child(detail(
                if self.new_version {
                    "새 에피소드는 큐 맨 뒤에 들어가고 다음 실행에서 만들어요."
                } else {
                    "다음 실행(자동 실행 또는 '지금 실행')에서 만들어요. 폰에 이미 올라간 에피소드는 새 파일이 다시 올라가요."
                },
                c,
            ))
            .children(self.error.as_ref().map(|error| {
                div().text_size(FS_SM).text_color(c.fail_text).child(error.clone())
            }))
            .child(
                div()
                    .flex()
                    .gap(SP_2)
                    .child(
                        button(
                            SUBMIT_ID,
                            if busy {
                                "요청하는 중"
                            } else if self.new_version {
                                "새로 만들기"
                            } else {
                                "다시 만들기"
                            },
                            ButtonKind::Primary,
                            busy || running || active.is_none(),
                            c,
                        )
                        .on_click(cx.listener(|view, _, _, cx| view.submit_remake(cx))),
                    )
                    .child(
                        button(CANCEL_ID, "취소", ButtonKind::Secondary, busy, c)
                            .on_click(cx.listener(|view, _, _, cx| {
                                if !view.changing {
                                    view.remaking = None;
                                    cx.notify();
                                }
                            })),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papercast_service::cli::Stage;

    #[test]
    fn imported_stages_block_their_entire_regeneration_range() {
        let mut item = crate::sample::sample_cli().items.remove(0);
        item.stages.clear();
        assert_eq!(units_for(&item, false), UNITS.map(|unit| (unit, None)));

        for (index, unit) in UNITS.into_iter().enumerate() {
            item.stages.clear();
            item.stages.insert(
                unit.key().into(),
                Stage {
                    state: "done".into(),
                    ..Stage::default()
                },
            );
            assert_eq!(units_for(&item, false), UNITS.map(|unit| (unit, None)));
            item.stages.get_mut(unit.key()).unwrap().imported = true;
            assert_eq!(
                units_for(&item, false),
                std::array::from_fn::<_, 3, _>(|start| {
                    (
                        UNITS[start],
                        (start <= index).then_some(IMPORTED_REASONS[index]),
                    )
                }),
            );
        }
    }

    #[test]
    fn default_prefers_script_then_review_then_audio() {
        for (available, expected) in [
            ([true, true, true], Some(Unit::Script)),
            ([true, false, true], Some(Unit::Review)),
            ([false, true, true], Some(Unit::Script)),
            ([false, false, true], Some(Unit::Audio)),
            ([false, false, false], None),
        ] {
            let units = std::array::from_fn::<_, 3, _>(|i| {
                (UNITS[i], (!available[i]).then_some("blocked"))
            });
            assert_eq!(selected_unit(None, &units), expected);
        }
    }

    #[test]
    fn maps_choices_and_omits_overrides_for_hidden_stages() {
        let options = options_from(Unit::Review, false, "claude", CURRENT, "codex", CLI_DEFAULT);
        assert_eq!(options.review.engine.as_deref(), Some("claude"));
        assert_eq!(options.review.model, None);
        assert_eq!(options.script.engine.as_deref(), Some("codex"));
        assert_eq!(options.script.model.as_deref(), Some(""));

        let options = options_from(
            Unit::Script,
            false,
            "claude",
            "opus",
            "codex",
            "gpt-6.2-sol",
        );
        assert_eq!(options.review, RemakeChoice::default());
        assert_eq!(options.script.engine.as_deref(), Some("codex"));
        assert_eq!(options.script.model.as_deref(), Some("gpt-6.2-sol"));

        assert_eq!(
            options_from(Unit::Audio, false, "claude", "opus", "codex", CLI_DEFAULT),
            RemakeOptions::default(),
        );
        assert_eq!(
            options_from(Unit::Review, false, CURRENT, CURRENT, CURRENT, CLI_DEFAULT),
            RemakeOptions::default(),
        );
    }

    #[test]
    fn new_version_offers_review_and_script_even_while_source_runs() {
        let mut item = crate::sample::sample_cli().items.remove(0);
        item.stages.clear();
        item.stages.insert(
            "script".into(),
            Stage {
                state: "running".into(),
                ..Stage::default()
            },
        );
        let units = units_for(&item, true);
        assert_eq!(units, [(Unit::Review, None), (Unit::Script, None)]);
        assert_eq!(selected_unit(None, &units), Some(Unit::Script));
        assert!(remake_blocked_by_running(&item, false));
        assert!(!remake_blocked_by_running(&item, true));
        assert!(options_from(Unit::Script, true, CURRENT, CURRENT, CURRENT, CURRENT).as_new);
        assert!(!options_from(Unit::Script, false, CURRENT, CURRENT, CURRENT, CURRENT).as_new);
        assert_eq!(selected_unit(Some(Unit::Audio), &units), Some(Unit::Script));

        item.stages.get_mut("script").unwrap().imported = true;
        assert_eq!(selected_unit(None, &units_for(&item, true)), None);
    }

    #[test]
    fn simultaneous_controls_have_unique_element_ids() {
        let ids = [OPEN_ID, OPEN_NEW_ID, SUBMIT_ID, CANCEL_ID]
            .into_iter()
            .chain(UNITS.map(Unit::button_id))
            .chain(
                CHOICE_FIELDS
                    .into_iter()
                    .flat_map(|(_, engine, model)| [engine, model]),
            )
            .collect::<Vec<_>>();
        assert!(
            ids.iter()
                .enumerate()
                .all(|(index, id)| !ids[..index].contains(id))
        );
    }
}
