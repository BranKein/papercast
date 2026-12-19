use gpui::{Context, EventEmitter, FontWeight, IntoElement, Render, Role, Window, div, prelude::*};

use crate::{
    theme::{Colors, FS_LG, FS_SM, FS_XL, R_LG, R_MD, SP_1, SP_2, SP_3, SP_4, SP_5, Theme},
    widgets::{ButtonKind, button},
};

const STEPS: [&str; 7] = [
    "로그인",
    "기기 등록",
    "연결",
    "엔진 묶음",
    "오디오",
    "기본 목표 단계",
    "백그라운드",
];
const ENGINES: [&str; 3] = ["모두 Claude", "모두 Codex", "리뷰 Claude·대본 Codex (추천)"];
const AUDIO: [&str; 2] = ["대본+TTS · 모델 받기", "나중에 (리뷰까지만)"];
const GOALS: [&str; 3] = ["팟캐스트까지", "리뷰+대본", "리뷰만"];
pub(super) const CONTROL_IDS: [&str; 5] = [
    "welcome-login",
    "welcome-register",
    "welcome-launch",
    "welcome-prev",
    "welcome-next",
];

fn next_step(step: usize) -> usize {
    step.saturating_add(1).min(STEPS.len() - 1)
}

fn prev_step(step: usize) -> usize {
    step.saturating_sub(1)
}

pub(super) struct Finished;

pub struct Welcome {
    step: usize,
    engine: usize,
    goal: usize,
    audio: usize,
}

impl EventEmitter<Finished> for Welcome {}

impl Welcome {
    pub fn new() -> Self {
        Self {
            step: 0,
            engine: 2,
            goal: 0,
            audio: 0,
        }
    }

    /// Shows step `step` (0~6, clamped), as [이전]/[다음] reach it.
    pub(super) fn set_step(&mut self, step: usize, cx: &mut Context<Self>) {
        self.step = step.min(STEPS.len() - 1);
        cx.notify();
    }

    fn choices(&self, c: &Colors, cx: &mut Context<Self>) -> gpui::AnyElement {
        let (group, labels, selected): (_, &[_], _) = match self.step {
            3 => ("welcome-engine", &ENGINES, self.engine),
            4 => ("welcome-audio", &AUDIO, self.audio),
            5 => ("welcome-goal", &GOALS, self.goal),
            _ => unreachable!("only choice steps render choices"),
        };
        let step = self.step;
        div()
            .flex()
            .flex_col()
            .gap(SP_2)
            .children(labels.iter().enumerate().map(|(index, &label)| {
                let selected = selected == index;
                div()
                    .id((group, index))
                    .role(Role::RadioButton)
                    .aria_label(label)
                    .aria_selected(selected)
                    .tab_index(0)
                    .cursor_pointer()
                    .p(SP_3)
                    .rounded(R_LG)
                    .border_2()
                    .border_color(if selected { c.accent } else { c.line })
                    .bg(if selected { c.selection } else { c.bg })
                    .focus_visible(|style| style.border_color(c.running))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match step {
                            3 => this.engine = index,
                            4 => this.audio = index,
                            5 => this.goal = index,
                            _ => unreachable!(),
                        }
                        cx.notify();
                    }))
                    .child(if selected {
                        format!("✓ {label}")
                    } else {
                        label.to_owned()
                    })
            }))
            .into_any_element()
    }

    fn body(&self, c: &Colors, cx: &mut Context<Self>) -> gpui::AnyElement {
        let content = div().flex().flex_col().gap(SP_3);
        match self.step {
            0 => content
                .child("Google 계정으로 논문과 리뷰를 이어서 볼 수 있어요.")
                .child(div().flex().child(button(
                    CONTROL_IDS[0],
                    "Google로 로그인",
                    ButtonKind::Primary,
                    true,
                    c,
                ))),
            1 => content
                .child("이 Mac이 논문 리뷰와 오디오를 만들어요.")
                .child(div().text_color(c.text_2).child("기기 이름"))
                .child(
                    div()
                        .p(SP_3)
                        .rounded(R_MD)
                        .border_1()
                        .border_color(c.line)
                        .bg(c.rail)
                        .child("내 MacBook"),
                )
                .child(div().flex().child(button(
                    CONTROL_IDS[1],
                    "등록",
                    ButtonKind::Primary,
                    true,
                    c,
                ))),
            2 => content
                .child("Mac에 설치된 엔진 연결 상태를 확인해요.")
                .children(
                    [
                        ("Claude Code", "연결됨", c.done),
                        ("Codex", "찾지 못함", c.off),
                    ]
                    .map(|(name, status, color)| {
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(SP_2)
                            .p(SP_3)
                            .rounded(R_LG)
                            .border_1()
                            .border_color(c.line)
                            .child(name)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(SP_2)
                                    .child(div().size(SP_2).rounded(R_LG).bg(color))
                                    .child(status),
                            )
                    }),
                ),
            3 => content
                .child("리뷰와 대본에 쓸 엔진 묶음을 골라요.")
                .child(self.choices(c, cx)),
            4 => content
                .child("오디오는 이 Mac의 로컬 TTS로 만들어요.")
                .child(self.choices(c, cx)),
            5 => content
                .child("새 논문을 어디까지 만들지 골라요.")
                .child(self.choices(c, cx)),
            6 => content
                .child("창을 닫아도 메뉴 막대에서 계속 돌아요.")
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(SP_3)
                        .child("로그인할 때 열기")
                        .child(
                            div()
                                .id(CONTROL_IDS[2])
                                .role(Role::Switch)
                                .aria_label("로그인할 때 열기 · 켬 · 고정 예시")
                                .aria_toggled(gpui::Toggled::True)
                                .aria_description("샘플이라 바꿀 수 없어요")
                                .flex()
                                .items_center()
                                .gap(SP_2)
                                .px(SP_2)
                                .py(SP_1)
                                .rounded(R_LG)
                                .bg(c.accent)
                                .text_color(c.accent_ink)
                                .child("켬")
                                .child(div().size(SP_4).rounded(R_LG).bg(c.accent_ink)),
                        ),
                ),
            _ => unreachable!("step stays inside STEPS"),
        }
        .into_any_element()
    }
}

impl Render for Welcome {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.global::<Theme>().colors();
        let last = self.step == STEPS.len() - 1;
        div()
            .flex()
            .flex_col()
            .gap(SP_5)
            .text_size(FS_SM)
            .child(div().text_size(FS_XL).child("Papercast 시작하기"))
            .child(
                div()
                    .text_color(c.text_2)
                    .child("화면을 둘러보는 미리보기예요. 선택은 저장하지 않아요."),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(SP_2)
                    .children(STEPS.iter().enumerate().map(|(index, name)| {
                        div()
                            .px(SP_2)
                            .py(SP_1)
                            .rounded(R_MD)
                            .bg(if index == self.step { c.accent } else { c.rail })
                            .text_color(if index == self.step {
                                c.accent_ink
                            } else {
                                c.text_2
                            })
                            .child(format!(
                                "{} {name}{}",
                                index + 1,
                                if index == self.step { " · 현재" } else { "" }
                            ))
                    })),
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
                            .child(STEPS[self.step]),
                    )
                    .child(self.body(c, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap(SP_2)
                    .child(
                        button(
                            CONTROL_IDS[3],
                            "이전",
                            ButtonKind::Secondary,
                            self.step == 0,
                            c,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.step = prev_step(this.step);
                            cx.notify();
                        })),
                    )
                    .child(
                        button(
                            CONTROL_IDS[4],
                            if last { "끝내기" } else { "다음" },
                            ButtonKind::Primary,
                            false,
                            c,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.step == STEPS.len() - 1 {
                                cx.emit(Finished);
                            } else {
                                this.step = next_step(this.step);
                                cx.notify();
                            }
                        })),
                    ),
            )
    }
}

#[cfg(test)]
pub(super) fn choice_ids() -> Vec<gpui::ElementId> {
    [
        ("welcome-engine", ENGINES.len()),
        ("welcome-audio", AUDIO.len()),
        ("welcome-goal", GOALS.len()),
    ]
    .into_iter()
    .flat_map(|(group, count)| (0..count).map(move |i| (group, i).into()))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_follow_the_seven_stage_flow() {
        assert_eq!(STEPS.len(), 7);
        let mut step = 0;
        for expected in 1..STEPS.len() {
            step = next_step(step);
            assert_eq!(step, expected);
        }
        assert_eq!(next_step(6), 6);
        for expected in (0..6).rev() {
            step = prev_step(step);
            assert_eq!(step, expected);
        }
        assert_eq!(prev_step(0), 0);
    }

    #[test]
    fn preview_starts_with_recommended_defaults() {
        let welcome = Welcome::new();
        assert_eq!(
            (welcome.step, welcome.engine, welcome.audio, welcome.goal),
            (0, 2, 0, 0)
        );
    }
}
