use gpui::{FontWeight, IntoElement, ParentElement, Styled, div, prelude::*};

use crate::{
    theme::{Colors, FS_LG, FS_SM, FS_XS, SP_2, SP_3, SP_4},
    views::{recommendations::sample_badge, samples::AccountSource},
    widgets::{ButtonKind, button},
};

pub(super) const REVOKE_ID: &str = "settings-device-revoke";
pub(super) const ACTION_IDS: [&str; 3] = [
    "settings-disconnect-all",
    "settings-rss-copy",
    "settings-rss-renew",
];

pub(super) fn render(c: &Colors, source: &dyn AccountSource) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(SP_3)
        .pt(SP_4)
        .border_t_1()
        .border_color(c.line)
        .text_size(FS_SM)
        .child(
            div()
                .text_size(FS_LG)
                .font_weight(FontWeight::MEDIUM)
                .child("기기·보안"),
        )
        .child(sample_badge(c))
        .children(source.devices().into_iter().enumerate().map(|(i, device)| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(SP_2)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(SP_2)
                        .child(div().font_weight(FontWeight::MEDIUM).child(device.name))
                        .child(
                            div()
                                .text_color(c.text_2)
                                .child(device.kind)
                                .when(device.is_this_mac, |el| el.child(" · 이 Mac")),
                        )
                        .child(
                            div()
                                .text_size(FS_XS)
                                .text_color(c.text_2)
                                .child(format!("마지막 연결 · {}", device.last_connected)),
                        ),
                )
                .child(button((REVOKE_ID, i), "폐기", ButtonKind::Danger, true, c))
        }))
        .child(div().flex().child(button(
            ACTION_IDS[0],
            "모든 세션 끊기",
            ButtonKind::Danger,
            true,
            c,
        )))
        .child(
            div()
                .pt(SP_2)
                .font_weight(FontWeight::MEDIUM)
                .child("RSS 주소"),
        )
        .child(div().text_color(c.text_2).child(source.rss_url()))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(SP_2)
                .child(button(
                    ACTION_IDS[1],
                    "복사",
                    ButtonKind::Secondary,
                    true,
                    c,
                ))
                .child(button(
                    ACTION_IDS[2],
                    "새로 만들기",
                    ButtonKind::Secondary,
                    true,
                    c,
                )),
        )
        .child(
            div()
                .pt(SP_2)
                .font_weight(FontWeight::MEDIUM)
                .child("보안 기록"),
        )
        .children(source.security_log().into_iter().map(|event| {
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .gap(SP_2)
                .child(event.action)
                .child(div().text_color(c.text_2).child(event.time))
        }))
}
