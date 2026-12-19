//! The Papercast desktop UI. `run_product` boots the installed app; other front ends (the
//! design mockup) open the same `Shell` with their own data through the narrow API below.
mod actions;
mod areas;
mod files;
mod layout;
mod menu_bar;
mod notify;
mod playback;
mod profile;
mod route;
mod run;
mod sample;
pub mod select;
mod settings;
mod state;
mod text_area;
mod theme;
mod ui;
mod views;
mod widgets;

use gpui::{
    App, Bounds, Entity, Global, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};

pub use files::{Files, OpenFolder, PickPaths, Picked, ReadText};
pub use papercast_audio::{DecodeError, DeviceSinkError, Error as AudioError};
pub use playback::{OpenSession, Session};
pub use route::Route;
pub use run::RunState;
pub use sample::sample_cli;
pub use settings::{Settings, SubtitleStyle};
pub use state::{AppState, CLI_MISSING_MESSAGE, ChangeDataHome, CliMissing, PhoneLink};
pub use theme::{Mode, Palette};
pub use ui::Shell;
pub use views::{ImportFile, LibraryDocument, Origin, SettingsSection};

/// The menu bar menu (D10) as rows and commands, for drawing it without the menu bar item.
pub mod menu {
    pub use crate::menu_bar::{
        Command, Entry, Model, PlaybackModel, auto_run_shown, current, model, run,
    };
}

/// The shared state, kept alive by the app so it survives closing every window.
struct Resident(Entity<AppState>);

impl Global for Resident {}

/// Key bindings and theme, shared by every front end before it creates state or windows.
pub fn init(settings: Settings, cx: &mut App) {
    actions::bind_keys(cx);
    theme::Theme::set(cx, settings.palette, settings.mode);
}

/// Registers the player `Shell` and the views share. It never reads `playback.json`.
pub fn install_memory_player(state: Entity<AppState>, cx: &mut App) {
    let player = cx.new(|_| areas::mini_player::MiniPlayer::in_memory(state));
    cx.set_global(areas::mini_player::Handle(player));
}

/// Answers document reads and file dialogs from memory instead of the disk and the system.
pub fn install_files(files: Files, cx: &mut App) {
    cx.set_global(files);
}

/// Plays episodes and voice samples through `open` (a silent session) instead of the
/// audio device.
pub fn install_sessions(open: OpenSession, cx: &mut App) {
    playback::install(open, cx);
}

/// Options of the main window: 1280×800pt content, centered.
pub fn window_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(700.0), px(500.0))),
        titlebar: Some(TitlebarOptions {
            title: Some("Papercast".into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Boots the installed app: real CLI and services, resident menu bar item, quit flush.
pub fn run_product() {
    // A Finder launch has only the system PATH; the worker needs it to find claude and codex.
    // SAFETY: nothing else is running yet, so no other thread reads the environment.
    unsafe {
        std::env::set_var(
            "PATH",
            papercast_service::locate::SearchPaths::from_env().tool_path(),
        );
    }
    let app = gpui_platform::application();
    // Dock icon click with no window open: bring the window back.
    app.on_reopen(open_shell);
    app.run(|cx: &mut App| {
        let settings = Settings::default();
        init(settings, cx);
        let state = cx.new(|cx| AppState::new(settings, cx));
        cx.set_global(Resident(state.clone()));
        let player = cx.new(|_| areas::mini_player::MiniPlayer::new(state.clone()));
        cx.set_global(areas::mini_player::Handle(player.clone()));
        cx.on_window_closed(|cx, _| {
            let player = cx.global::<areas::mini_player::Handle>().0.clone();
            player.update(cx, |player, cx| player.record_position(cx));
        })
        .detach();
        cx.on_app_quit(move |cx| {
            let flush = player.update(cx, |player, cx| player.flush_on_quit(cx));
            let state = cx.global::<Resident>().0.clone();
            state.update(cx, |state, _| state.shutdown_service());
            flush
        })
        .detach();
        // On macOS closing the last window does not quit (gpui `QuitMode::Default`), so the
        // menu bar item below stays; "종료" there is the way to quit.
        menu_bar::install(state, open_shell, cx);
        open_shell(cx);
    });
}

/// Opens the main window, or raises it when one is already open.
fn open_shell(cx: &mut App) {
    cx.activate(true);
    if let Some(window) = cx.windows().first() {
        window
            .update(cx, |_, window, _| window.activate_window())
            .ok();
        return;
    }
    let state = cx.global::<Resident>().0.clone();
    let settings = state.read(cx).settings;
    cx.open_window(window_options(cx), move |window, cx| {
        cx.new(|cx| Shell::new(settings, state, window, cx))
    })
    .detach_and_log_err(cx);
}
