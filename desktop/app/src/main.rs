mod actions;
mod areas;
mod layout;
mod menu_bar;
mod route;
mod sample;
mod settings;
mod state;
mod theme;
mod ui;
mod views;
mod widgets;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use ui::Shell;

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        menu_bar::install();
        actions::bind_keys(cx);
        let settings = settings::Settings::default();
        theme::Theme::set(cx, settings.palette, settings.mode);
        // slot: Keep the app running after the last window closes.
        let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(700.0), px(500.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Papercast".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                let state = cx.new(|cx| state::AppState::new(settings, cx));
                cx.new(|cx| Shell::new(settings, state, window, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
