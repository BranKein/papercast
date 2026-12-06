use gpui::{Context, Div, IntoElement, Render, Window, div, prelude::*, px, rgb};

use crate::{settings::Settings, state::AppState};

pub struct Shell {
    _settings: Settings,
    _state: AppState,
}

impl Shell {
    pub fn new(settings: Settings, state: AppState) -> Self {
        Self {
            _settings: settings,
            _state: state,
        }
    }
}

impl Render for Shell {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .text_color(rgb(0x333333))
            .child(
                region("A 상단 바")
                    .flex_none()
                    .h(px(48.0))
                    .flex()
                    .items_center()
                    .py_0()
                    .border_b_1(),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(region("B 레일").flex_none().w(px(160.0)).border_r_1())
                    .child(region("C 메인 영역").flex_1().min_w_0().bg(rgb(0xfafafa)))
                    .child(
                        region("D 큐 사이드바")
                            .flex_none()
                            .w(px(320.0))
                            .border_l_1(),
                    ),
            )
            .child(
                region("E 미니 플레이어")
                    .flex_none()
                    .h(px(56.0))
                    .flex()
                    .items_center()
                    .py_0()
                    .border_t_1(),
            )
    }
}

fn region(label: &'static str) -> Div {
    div()
        .p_4()
        .bg(rgb(0xf3f3f3))
        .border_color(rgb(0xd0d0d0))
        .child(label)
}
