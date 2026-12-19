use gpui::{
    Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, Styled, Subscription, Window, div, prelude::*,
};

use crate::{
    actions::{
        FocusSearch, GoTo1, GoTo2, GoTo3, GoTo4, NewPaper, OpenImport, OpenSettings,
        TogglePlayback, ToggleQueue, ToggleRail,
    },
    areas::{
        add_paper::AddPaper,
        mini_player::{self, MiniPlayer},
        queue::{self, QueuePanel},
        rail,
        top_bar::TopBar,
    },
    layout::{Layout, QUEUE_EDGE_W, QueueMode, RailMode},
    route::Route,
    settings::Settings,
    state::AppState,
    theme::{FONT_UI, FS_SM, Theme},
    views::{self, ImportFile, LibraryDocument, Origin, SettingsSection, Views},
};

pub struct Shell {
    _settings: Settings,
    _state: Entity<AppState>,
    top_bar: Entity<TopBar>,
    add_paper: Entity<AddPaper>,
    queue: Entity<QueuePanel>,
    views: Views,
    _state_observer: Subscription,
    route: Route,
    /// The user's manual rail choice; `None` follows the width rule.
    rail_override: Option<RailMode>,
    /// Whether the queue overlay is open while the queue is not docked.
    queue_open: bool,
    mini_player: Entity<MiniPlayer>,
    focus: FocusHandle,
    _appearance: Subscription,
}

impl Shell {
    pub fn new(
        settings: Settings,
        state: Entity<AppState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Follow the OS light/dark switch while the mode is "system".
        let appearance = cx.observe_window_appearance(window, |_, _, cx| {
            Theme::refresh_system(cx);
            cx.notify();
        });
        // Repaint when the shared state (data, settings) changes.
        let state_observer = cx.observe(&state, |_, _, cx| cx.notify());
        // Key bindings are scoped to the "Shell" context, so the shell holds focus by default.
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mini_player = cx.global::<mini_player::Handle>().0.clone();
        cx.observe(&mini_player, |_, _, cx| cx.notify()).detach();
        Self {
            _settings: settings,
            top_bar: cx.new(|cx| TopBar::new(state.clone(), cx)),
            add_paper: {
                let dialog = cx.new(|cx| AddPaper::new(state.clone(), cx));
                cx.observe(&dialog, |_, _, cx| cx.notify()).detach();
                dialog
            },
            queue: cx.new(|cx| QueuePanel::new(state.clone(), cx)),
            views: Views::new(&state, cx),
            _state: state,
            _state_observer: state_observer,
            route: Route::default(),
            rail_override: None,
            queue_open: false,
            mini_player,
            focus,
            _appearance: appearance,
        }
    }

    fn layout(&self, window: &Window) -> Layout {
        Layout::for_width(
            f32::from(window.viewport_size().width),
            self.rail_override,
            self.queue_open,
        )
    }

    /// Shows `route` the way the rail and shortcuts do (for front ends that pick the start screen).
    pub fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        self.go_to(route, cx);
    }

    fn go_to(&mut self, route: Route, cx: &mut Context<Self>) {
        if (self.route == Route::Settings) != (route == Route::Settings) {
            self.views.set_settings_open(route == Route::Settings, cx);
        }
        self.route = route;
        cx.notify();
    }

    fn toggle_rail(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.rail_override = Some(self.layout(window).rail.toggled());
        cx.notify();
    }

    fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        self.queue_open = !self.queue_open;
        cx.notify();
    }
}

impl Focusable for Shell {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let k = cx.global::<Theme>().colors();
        let layout = self.layout(window);
        div()
            .key_context("Shell")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &GoTo1, _, cx| this.go_to_index(1, cx)))
            .on_action(cx.listener(|this, _: &GoTo2, _, cx| this.go_to_index(2, cx)))
            .on_action(cx.listener(|this, _: &GoTo3, _, cx| this.go_to_index(3, cx)))
            .on_action(cx.listener(|this, _: &GoTo4, _, cx| this.go_to_index(4, cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| this.go_to(Route::Settings, cx)))
            .on_action(cx.listener(|this, _: &ToggleRail, window, cx| this.toggle_rail(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleQueue, _, cx| this.toggle_queue(cx)))
            // slot: pc-xmi.9 focuses the search field.
            .on_action(|_: &FocusSearch, _, _| {})
            .on_action(cx.listener(|this, _: &NewPaper, window, cx| {
                this.add_paper
                    .update(cx, |dialog, cx| dialog.open(window, cx))
            }))
            .on_action(cx.listener(|this, _: &OpenImport, _, cx| {
                this.go_to(Route::Library, cx);
                this.views.start_import(cx);
            }))
            .on_action(cx.listener(|this, _: &TogglePlayback, _, cx| {
                this.mini_player.update(cx, |player, cx| player.toggle(cx))
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(k.bg)
            .text_color(k.text)
            .font_family(FONT_UI)
            .text_size(FS_SM)
            .child(self.top_bar.clone())
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(rail::render(k, self.route, layout))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(views::render(self.route, k, &self.views)),
                    )
                    .when(layout.queue == QueueMode::Docked, |el| {
                        el.child(self.queue.clone())
                    })
                    .when(layout.queue != QueueMode::Docked, |el| {
                        el.child(queue::edge_tab(k, layout.queue))
                    })
                    .when(layout.queue == QueueMode::Overlay, |el| {
                        // Sits over the main area, left of the edge tab that closes it.
                        el.child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .right(QUEUE_EDGE_W)
                                .occlude()
                                .child(self.queue.clone()),
                        )
                    }),
            )
            .when(self.mini_player.read(cx).visible(), |el| {
                el.child(self.mini_player.clone())
            })
            .when(self.add_paper.read(cx).is_open(), |el| {
                el.child(self.add_paper.clone())
            })
    }
}

/// Entry points for front ends that open a screen state directly (the design mockup's tool
/// panel). Each does what the matching click or key does; none changes how a state looks.
impl Shell {
    /// The screen the main area shows now.
    pub fn route(&self) -> Route {
        self.route
    }

    /// Icons-only rail (`Some(true)`), wide rail (`Some(false)`) or the width rule (`None`).
    pub fn set_rail_icons(&mut self, icons: Option<bool>, cx: &mut Context<Self>) {
        self.rail_override = icons.map(|icons| {
            if icons {
                RailMode::Icons
            } else {
                RailMode::Wide
            }
        });
        cx.notify();
    }

    /// The queue overlay of a narrow window, as the edge tab opens it.
    pub fn set_queue_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.queue_open = open;
        cx.notify();
    }

    pub fn set_activity_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.top_bar
            .update(cx, |top_bar, cx| top_bar.set_popover_open(open, cx));
    }

    /// Opens the ⋯ menu of the queue row with this item ID (`None` closes it).
    pub fn set_queue_menu(&mut self, item: Option<String>, cx: &mut Context<Self>) {
        self.queue
            .update(cx, |queue, cx| queue.set_open_menu(item, cx));
    }

    /// Opens 논문 넣기 with `refs` typed in, and submits them when `submit` is set.
    pub fn open_add_paper(
        &mut self,
        refs: &str,
        submit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.add_paper
            .update(cx, |dialog, cx| dialog.open_with(refs, submit, window, cx));
    }

    pub fn close_add_paper(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add_paper
            .update(cx, |dialog, cx| dialog.close(window, cx));
    }

    /// 가져오기, as ⌘I opens it.
    pub fn open_import(&mut self, cx: &mut Context<Self>) {
        self.go_to(Route::Library, cx);
        self.views.start_import(cx);
    }

    /// 파일 고르기 of one import file; an installed `Files` picker answers.
    pub fn pick_import_file(&mut self, file: ImportFile, cx: &mut Context<Self>) {
        self.views.pick_import(file, cx);
    }

    /// 가져오기 of the open import form.
    pub fn submit_import(&mut self, cx: &mut Context<Self>) {
        self.views.submit_import(cx);
    }

    /// 정보 고치기 on the open detail of `id`, `year` typed in, then 저장 when `save`.
    pub fn edit_item(&mut self, id: &str, year: Option<&str>, save: bool, cx: &mut Context<Self>) {
        self.views.edit_item(id, year, save, cx);
    }

    /// 다시 만들기, or 다른 버전으로 만들기 when `new_version`, on the open detail of `id`.
    pub fn start_remake(&mut self, id: &str, new_version: bool, cx: &mut Context<Self>) {
        self.views.start_remake(id, new_version, cx);
    }

    /// The 리뷰 or 대본 tab of the open library detail.
    pub fn open_document(&mut self, document: LibraryDocument, cx: &mut Context<Self>) {
        self.views.show_document(document, cx);
    }

    /// 재생 (이어서 듣기 when `resume`) on the library detail of `id`.
    pub fn play_episode(&mut self, id: &str, resume: bool, cx: &mut Context<Self>) {
        self.views.play_episode(id, resume, cx);
    }

    /// The mini player's ▶/❚❚, as the playback key does.
    pub fn toggle_playback(&mut self, cx: &mut Context<Self>) {
        self.mini_player.update(cx, |player, cx| player.toggle(cx));
    }

    /// The 자막 toggle of the player, set to `on`.
    pub fn set_subtitles(&mut self, on: bool, cx: &mut Context<Self>) {
        self.mini_player.update(cx, |player, cx| {
            if player.subtitles() != on {
                player.toggle_subtitles(cx);
            }
        });
    }

    /// 폰과 연결하기 on the open 폰과 연결 screen. `false` while the button is not offered
    /// yet (the status is still being read) or at all.
    pub fn connect_phone(&mut self, cx: &mut Context<Self>) -> bool {
        self.views.connect_phone(cx)
    }

    /// 직접 입력 in the 모델 picker of the 엔진 card `card` (0 리뷰, 1 대본) with `text`
    /// typed in. `false` until the engine settings are read.
    pub fn type_engine_model(&mut self, card: usize, text: &str, cx: &mut Context<Self>) -> bool {
        self.views.type_engine_model(card, text, cx)
    }

    /// Stops and hides the mini player without saving the position.
    pub fn close_player(&mut self, cx: &mut Context<Self>) {
        self.mini_player.update(cx, |player, cx| player.close(cx));
    }

    /// 추천 with an origin filter and an open card.
    pub fn show_recommendations(
        &mut self,
        filter: Option<Origin>,
        open: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.go_to(Route::Recommendations, cx);
        self.views.show_recommendations(filter, open, cx);
    }

    /// 라이브러리 list on the 전부 (`all`) or 끝난 것 tab, or the detail of `item`.
    pub fn show_library(&mut self, item: Option<String>, all: bool, cx: &mut Context<Self>) {
        self.go_to(Route::Library, cx);
        self.views.show_library(item, all, cx);
    }

    /// 프롬프트 with the prompt `kind` (`review`, `script_writer`, ...) selected.
    pub fn show_prompt(&mut self, kind: &str, cx: &mut Context<Self>) {
        self.go_to(Route::Prompts, cx);
        self.views.show_prompt(kind, cx);
    }

    /// 설정 list (`None`) or a section; `welcome_step` is the step of 처음 실행 안내.
    pub fn show_settings(
        &mut self,
        section: Option<SettingsSection>,
        welcome_step: usize,
        cx: &mut Context<Self>,
    ) {
        self.go_to(Route::Settings, cx);
        self.views.show_settings(section, welcome_step, cx);
    }
}

impl Shell {
    fn go_to_index(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(route) = Route::from_shortcut_index(index) {
            self.go_to(route, cx);
        }
    }
}
