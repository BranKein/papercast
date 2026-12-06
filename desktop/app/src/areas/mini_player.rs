//! E: mini player. Hidden until something has been played.
use gpui::{IntoElement, ParentElement, Styled, div};

use crate::{
    layout::MINI_PLAYER_H,
    theme::{Colors, SP_4},
};

// slot: pc-xmi.13 fills the player; the shell shows it only while `visible` is true.
pub fn render(c: &Colors) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(MINI_PLAYER_H)
        .px(SP_4)
        .bg(c.bar)
        .border_t_1()
        .border_color(c.line)
        .child("E 미니 플레이어")
}
