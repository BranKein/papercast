use crate::theme::{Mode, Palette};

/// Desktop app preferences.
#[derive(Clone, Copy, Debug, Default)]
pub struct Settings {
    pub palette: Palette,
    pub mode: Mode,
}

// slot: Load and save through `papercast-cli config get/set` (pc-xmi.16).
