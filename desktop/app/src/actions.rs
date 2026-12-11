//! Keyboard actions of the main window. Handlers live in `Shell`.
use gpui::{App, KeyBinding, actions};

use crate::route::Route;

actions!(
    papercast,
    [
        FocusSearch,
        NewPaper,
        OpenImport,
        TogglePlayback,
        OpenSettings,
        GoTo1,
        GoTo2,
        GoTo3,
        GoTo4,
        ToggleRail,
        ToggleQueue,
    ]
);

/// The `GoTo` action that opens `route`.
pub fn go_to(route: Route) -> Box<dyn gpui::Action> {
    use gpui::Action as _;
    match route.shortcut_index() {
        1 => GoTo1.boxed_clone(),
        2 => GoTo2.boxed_clone(),
        3 => GoTo3.boxed_clone(),
        _ => GoTo4.boxed_clone(),
    }
}

pub fn bind_keys(cx: &mut App) {
    crate::text_area::bind_keys(cx);
    crate::select::bind_keys(cx);
    cx.bind_keys([
        KeyBinding::new("cmd-k", FocusSearch, Some("Shell")),
        KeyBinding::new("cmd-n", NewPaper, Some("Shell")),
        // Only the "Shell" context: a focused text input has its own context and
        // handles the space key before this binding is reached.
        KeyBinding::new("space", TogglePlayback, Some("Shell")),
        KeyBinding::new("cmd-,", OpenSettings, Some("Shell")),
        KeyBinding::new("cmd-1", GoTo1, Some("Shell")),
        KeyBinding::new("cmd-2", GoTo2, Some("Shell")),
        KeyBinding::new("cmd-3", GoTo3, Some("Shell")),
        KeyBinding::new("cmd-4", GoTo4, Some("Shell")),
        // Proposed keys (not decided by the user yet).
        KeyBinding::new("cmd-b", ToggleRail, Some("Shell")),
        KeyBinding::new("cmd-shift-b", ToggleQueue, Some("Shell")),
    ]);
}
