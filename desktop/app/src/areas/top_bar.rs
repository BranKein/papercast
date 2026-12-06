//! A: logo, search (⌘K), status chip, engine usage, "+ 논문 넣기" (⌘N).
use gpui::{
    Context, Div, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Window, div, prelude::*,
};

use crate::{
    actions::{FocusSearch, NewPaper},
    layout::TOP_BAR_H,
    state::AppState,
    theme::{Colors, FONT_UI, FS_LG, FS_SM, FS_XS, R_MD, SP_1, SP_2, SP_3, Theme},
    widgets::{ButtonKind, StageStatus, button, status_chip},
};

/// The top bar. pc-xmi.9 owns this file: status chip, activity popover and usage go here.
pub struct TopBar {
    // slot: pc-xmi.9 reads `state.read(cx).status` and `.events`.
    #[allow(dead_code)]
    state: Entity<AppState>,
}

impl TopBar {
    pub fn new(state: Entity<AppState>, _cx: &mut Context<Self>) -> Self {
        Self { state }
    }
}

impl Render for TopBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        render(cx.global::<Theme>().colors(), window)
    }
}

/// Below this width the usage readout is dropped to keep search usable.
const COMPACT_W: f32 = 800.0;

fn render(c: &Colors, window: &Window) -> impl IntoElement {
    let compact = f32::from(window.viewport_size().width) < COMPACT_W;
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(SP_3)
        .h(TOP_BAR_H)
        .px(SP_3)
        .bg(c.bar)
        .border_b_1()
        .border_color(c.line)
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(FS_LG)
                .text_color(c.accent)
                .child("Papercast"),
        )
        .child(search(c))
        .child(status_chip_slot(c))
        .when(!compact, |el| el.child(usage_slot(c)))
        .child(
            button("new-paper", "+ 논문 넣기", ButtonKind::Primary, false, c)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(NewPaper), cx)),
        )
}

fn search(c: &Colors) -> impl IntoElement {
    use gpui::Action as _;
    div()
        .id("search")
        .role(Role::Button)
        .aria_label("논문 찾기, arXiv·DOI 붙여넣기 (⌘K)")
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(SP_2)
        .px(SP_2)
        .h(TOP_BAR_H - SP_3 - SP_1)
        .rounded(R_MD)
        .border_1()
        .border_color(c.line)
        .bg(c.bg)
        .text_size(FS_SM)
        .text_color(c.text_2)
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(|s| s.border_color(c.accent))
        .on_click(|_, window, cx| window.dispatch_action(FocusSearch.boxed_clone(), cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child("논문 찾기 · arXiv/DOI 붙여넣기"),
        )
        .child(div().flex_none().text_size(FS_XS).child("⌘K"))
}

// slot: pc-xmi.9 replaces this with the live run-status chip and activity popover.
fn status_chip_slot(c: &Colors) -> Div {
    div()
        .flex_none()
        .child(status_chip("쉬는 중", StageStatus::Todo, c))
}

// slot: engine usage meters (pc-xmi.9).
fn usage_slot(c: &Colors) -> Div {
    div()
        .flex_none()
        .font_family(FONT_UI)
        .text_size(FS_XS)
        .text_color(c.text_2)
        .child("Claude – · Codex –")
}
