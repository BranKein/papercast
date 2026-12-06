use papercast_service::cli::{Cli, Result};

use crate::theme::{Mode, Palette};

/// Desktop app preferences, stored by the worker as `ui.palette` / `ui.mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub palette: Palette,
    pub mode: Mode,
}

impl Settings {
    /// Unreadable or unknown values fall back to the defaults.
    pub fn load(cli: &mut dyn Cli) -> Self {
        let read = |cli: &mut dyn Cli, key: &str| {
            cli.config_get(Some(key))
                .ok()
                .and_then(|map| map.get(key)?.as_str().map(str::to_owned))
        };
        let defaults = Self::default();
        Self {
            palette: read(cli, "ui.palette")
                .and_then(|value| Palette::from_str(&value))
                .unwrap_or(defaults.palette),
            mode: read(cli, "ui.mode")
                .and_then(|value| Mode::from_str(&value))
                .unwrap_or(defaults.mode),
        }
    }

    pub fn save(&self, cli: &mut dyn Cli) -> Result<()> {
        cli.config_set("ui.palette", self.palette.as_str())?;
        cli.config_set("ui.mode", self.mode.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papercast_service::cli::FakeCli;

    #[test]
    fn missing_or_unknown_values_give_defaults() {
        let mut cli = FakeCli::default();
        assert_eq!(Settings::load(&mut cli), Settings::default());
        cli.config_set("ui.palette", "neon").unwrap();
        cli.config_set("ui.mode", "").unwrap();
        assert_eq!(Settings::load(&mut cli), Settings::default());
    }

    #[test]
    fn saved_settings_load_back_the_same() {
        let mut cli = FakeCli::default();
        let settings = Settings {
            palette: Palette::Celadon,
            mode: Mode::Dark,
        };
        settings.save(&mut cli).unwrap();
        assert_eq!(Settings::load(&mut cli), settings);
    }
}
