use gpui::{Context, Entity, IntoElement, Render, Window};

use crate::{state::AppState, theme::Theme};

/// Library list, item detail and review view. pc-xmi.10 owns this file.
pub struct Library {
    // slot: pc-xmi.10 reads `state.read(cx).items`.
    #[allow(dead_code)]
    state: Entity<AppState>,
}

impl Library {
    pub fn new(state: Entity<AppState>, _cx: &mut Context<Self>) -> Self {
        Self { state }
    }
}

impl Render for Library {
    // slot: pc-xmi.10 replaces this placeholder.
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        super::placeholder("라이브러리", cx.global::<Theme>().colors())
    }
}
