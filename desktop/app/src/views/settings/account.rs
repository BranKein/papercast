use gpui::{
    FontWeight, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement,
    Styled, div, relative,
};

use crate::{
    theme::{Colors, FS_LG, FS_SM, R_SM, SP_2, SP_3, SP_4},
    views::{recommendations::sample_badge, samples::AccountSource},
    widgets::{ButtonKind, button},
};

pub(super) const STORAGE_ID: &str = "settings-storage";

pub(super) const LOGOUT_ID: &str = "settings-logout";

fn storage_percent(used: u64, limit: u64) -> u8 {
    if limit == 0 {
        return 0;
    }
    ((u128::from(used) * 100 / u128::from(limit)).min(100)) as u8
}

pub(super) fn render(c: &Colors, source: &dyn AccountSource) -> impl IntoElement {
    let account = source.account();
    let percent = storage_percent(account.storage_used_mb, account.storage_limit_mb);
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
                .child("계정"),
        )
        .child(sample_badge(c))
        .child(div().child(format!("이메일 · {}", account.email)))
        .child(div().child(format!("회원 등급 · {}", account.tier)))
        .child(div().child(format!(
            "오늘 오디오 · {}/{}",
            account.audio_today, account.audio_limit
        )))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(SP_2)
                .child(format!(
                    "저장 용량 · {} / {} MB ({percent}%)",
                    account.storage_used_mb, account.storage_limit_mb
                ))
                .child(
                    div()
                        .id(STORAGE_ID)
                        .role(Role::Label)
                        .aria_label(format!("저장 용량 {percent}% 사용"))
                        .w_full()
                        .h(SP_2)
                        .rounded(R_SM)
                        .overflow_hidden()
                        .bg(c.rail)
                        .child(
                            div()
                                .h_full()
                                .w(relative(f32::from(percent) / 100.0))
                                .bg(c.accent),
                        ),
                ),
        )
        .child(div().flex().child(button(
            LOGOUT_ID,
            "로그아웃",
            ButtonKind::Secondary,
            true,
            c,
        )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_percentage_stays_in_range() {
        assert_eq!(storage_percent(380, 1000), 38);
        assert_eq!(storage_percent(0, 1000), 0);
        assert_eq!(storage_percent(1200, 1000), 100);
        assert_eq!(storage_percent(0, 0), 0);
        assert_eq!(storage_percent(10, 0), 0);
        assert_eq!(storage_percent(u64::MAX, 1), 100);
        assert_eq!(storage_percent(u64::MAX, u64::MAX), 100);
    }
}
