use gpui::{Context, Div, IntoElement, Render, Rgba, Subscription, Window, div, prelude::*, px};

use crate::{
    settings::Settings,
    state::AppState,
    theme::{FONT_UI, FS_SM, SP_4, Theme},
};

pub struct Shell {
    _settings: Settings,
    _state: AppState,
    _appearance: Subscription,
}

impl Shell {
    pub fn new(
        settings: Settings,
        state: AppState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Follow the OS light/dark switch while the mode is "system".
        let appearance = cx.observe_window_appearance(window, |_, _, cx| {
            Theme::refresh_system(cx);
            cx.notify();
        });
        Self {
            _settings: settings,
            _state: state,
            _appearance: appearance,
        }
    }
}

impl Render for Shell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let k = cx.global::<Theme>().colors();
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(k.bg)
            .text_color(k.text)
            .font_family(FONT_UI)
            .text_size(FS_SM)
            .child(
                region("A 상단 바", k.bar, k.line)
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
                    .child(
                        region("B 레일", k.rail, k.line)
                            .flex_none()
                            .w(px(160.0))
                            .border_r_1(),
                    )
                    .child(region("C 메인 영역", k.bg, k.line).flex_1().min_w_0())
                    .child(
                        region("D 큐 사이드바", k.side, k.line)
                            .flex_none()
                            .w(px(320.0))
                            .border_l_1(),
                    ),
            )
            .child(
                region("E 미니 플레이어", k.bar, k.line)
                    .flex_none()
                    .h(px(56.0))
                    .flex()
                    .items_center()
                    .py_0()
                    .border_t_1(),
            )
    }
}

fn region(label: &'static str, bg: Rgba, line: Rgba) -> Div {
    div().p(SP_4).bg(bg).border_color(line).child(label)
}
