//! C: main area. One file per destination; each issue fills only its own file.
mod engines;
mod library;
mod prompts;
mod recommendations;
mod samples;
mod settings;
mod welcome;

use gpui::{AppContext as _, Context, Entity, IntoElement};

use crate::{route::Route, state::AppState, theme::Colors};

pub use library::{Document as LibraryDocument, ImportFile};
pub use samples::Origin;
pub use settings::Section as SettingsSection;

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
            prompts: cx.new(|cx| PromptsView::new(state.clone(), cx)),
            settings: cx.new(|cx| SettingsView::new(state.clone(), cx)),
        }
    }

    pub fn set_settings_open(&self, open: bool, cx: &mut gpui::App) {
        self.settings.update(cx, |view, cx| view.set_open(open, cx));
    }

    pub fn show_recommendations(
        &self,
        filter: Option<Origin>,
        open: Option<String>,
        cx: &mut gpui::App,
    ) {
        self.recommendations
            .update(cx, |view, cx| view.show(filter, open, cx));
    }

    pub fn show_library(&self, item: Option<String>, all: bool, cx: &mut gpui::App) {
        self.library
            .update(cx, |library, cx| library.show(item, all, cx));
    }

    pub fn show_prompt(&self, kind: &str, cx: &mut gpui::App) {
        self.prompts.update(cx, |view, cx| view.show(kind, cx));
    }

    pub fn show_settings(
        &self,
        section: Option<SettingsSection>,
        welcome_step: usize,
        cx: &mut gpui::App,
    ) {
        self.settings
            .update(cx, |view, cx| view.show(section, welcome_step, cx));
    }

    pub fn connect_phone(&self, cx: &mut gpui::App) -> bool {
        self.settings.update(cx, |view, cx| view.connect_phone(cx))
    }

    pub fn type_engine_model(&self, card: usize, text: &str, cx: &mut gpui::App) -> bool {
        self.settings
            .update(cx, |view, cx| view.type_engine_model(card, text, cx))
    }

    pub fn start_import(&self, cx: &mut gpui::App) {
        self.library
            .update(cx, |library, cx| library.start_import(cx));
    }

    pub fn pick_import(&self, file: ImportFile, cx: &mut gpui::App) {
        self.library
            .update(cx, |library, cx| library.pick_import(file, cx));
    }

    pub fn submit_import(&self, cx: &mut gpui::App) {
        self.library
            .update(cx, |library, cx| library.submit_import(cx));
    }

    pub fn edit_item(&self, id: &str, year: Option<&str>, save: bool, cx: &mut gpui::App) {
        self.library
            .update(cx, |library, cx| library.edit_item(id, year, save, cx));
    }

    pub fn start_remake(&self, id: &str, new_version: bool, cx: &mut gpui::App) {
        self.library
            .update(cx, |library, cx| library.start_remake(id, new_version, cx));
    }

    pub fn show_document(&self, document: LibraryDocument, cx: &mut gpui::App) {
        self.library
            .update(cx, |library, cx| library.show_document(document, cx));
    }

    pub fn play_episode(&self, id: &str, resume: bool, cx: &mut gpui::App) {
        self.library
            .update(cx, |library, cx| library.play_episode(id, resume, cx));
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
