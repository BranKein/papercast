use gpui::{Context, Entity, IntoElement, Render, Window};

use crate::{state::AppState, theme::Theme};

/// Settings screen. pc-xmi.11 owns this file.
pub struct SettingsView {
    // slot: pc-xmi.11 reads `state.read(cx).settings` and calls `update_settings`.
    #[allow(dead_code)]
    state: Entity<AppState>,
}

impl SettingsView {
    pub fn new(state: Entity<AppState>, _cx: &mut Context<Self>) -> Self {
        Self { state }
    }
}

impl Render for SettingsView {
    // slot: pc-xmi.11 replaces this placeholder.
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        super::placeholder("설정", cx.global::<Theme>().colors())
    }
}
