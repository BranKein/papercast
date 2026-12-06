//! C: main area. One file per destination; each issue fills only its own file.
mod library;
mod prompts;
mod recommendations;
mod settings;

use gpui::{IntoElement, ParentElement, Styled, div};

use crate::{
    route::Route,
    theme::{Colors, FS_2XL, FS_SM, SP_2, SP_5},
};

pub fn render(route: Route, c: &Colors) -> gpui::AnyElement {
    match route {
        Route::Recommendations => recommendations::render(c).into_any_element(),
        Route::Library => library::render(c).into_any_element(),
        Route::Prompts => prompts::render(c).into_any_element(),
        Route::Settings => settings::render(c).into_any_element(),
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
