//! C: main area. One file per destination; each issue fills only its own file.
mod library;
mod prompts;
mod recommendations;
mod samples;
mod settings;
mod welcome;

use gpui::{AppContext as _, Context, Entity, IntoElement};

use crate::{route::Route, state::AppState, theme::Colors};

use library::Library;
use prompts::PromptsView;
use recommendations::Recommendations;
use samples::SampleSource;
use settings::SettingsView;

/// Screens that keep their own state live as entities; the others are plain functions.
pub struct Views {
    library: Entity<Library>,
    recommendations: Entity<Recommendations>,
    prompts: Entity<PromptsView>,
    settings: Entity<SettingsView>,
}

impl Views {
    pub fn new<T: 'static>(state: &Entity<AppState>, cx: &mut Context<T>) -> Self {
        Self {
            library: cx.new(|cx| Library::new(state.clone(), cx)),
            recommendations: cx.new(|_| Recommendations::new(&SampleSource)),
            prompts: cx.new(|_| PromptsView::new(Box::new(SampleSource))),
            settings: cx.new(|cx| SettingsView::new(state.clone(), cx)),
        }
    }
}

pub fn render(route: Route, _c: &Colors, views: &Views) -> gpui::AnyElement {
    match route {
        Route::Recommendations => views.recommendations.clone().into_any_element(),
        Route::Library => views.library.clone().into_any_element(),
        Route::Prompts => views.prompts.clone().into_any_element(),
        Route::Settings => views.settings.clone().into_any_element(),
    }
}
