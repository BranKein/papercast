//! C: main area. One file per destination; each issue fills only its own file.
mod library;
mod prompts;
mod recommendations;
mod settings;

use gpui::{AppContext as _, Context, Entity, IntoElement, ParentElement, Styled, div};

use crate::{
    route::Route,
    state::AppState,
    theme::{Colors, FS_2XL, FS_SM, SP_2, SP_5},
};

use library::Library;
use settings::SettingsView;

/// Screens that keep their own state live as entities; the others are plain functions.
pub struct Views {
    library: Entity<Library>,
    settings: Entity<SettingsView>,
}

impl Views {
    pub fn new<T: 'static>(state: &Entity<AppState>, cx: &mut Context<T>) -> Self {
        Self {
            library: cx.new(|cx| Library::new(state.clone(), cx)),
            settings: cx.new(|cx| SettingsView::new(state.clone(), cx)),
        }
    }
}

pub fn render(route: Route, c: &Colors, views: &Views) -> gpui::AnyElement {
    match route {
        Route::Recommendations => recommendations::render(c).into_any_element(),
        Route::Library => views.library.clone().into_any_element(),
        Route::Prompts => prompts::render(c).into_any_element(),
        Route::Settings => views.settings.clone().into_any_element(),
    }
}

/// Title and "준비 중" while a destination has no screen yet.
fn placeholder(title: &'static str, c: &Colors) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .size_full()
        .gap(SP_2)
        .p(SP_5)
        .child(div().text_size(FS_2XL).child(title))
        .child(div().text_size(FS_SM).text_color(c.text_2).child("준비 중"))
}
