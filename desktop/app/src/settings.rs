use papercast_service::cli::{Cli, Result};

use crate::theme::{Mode, Palette};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubtitleStyle {
    #[default]
    List,
    Chat,
}

impl SubtitleStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Chat => "chat",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        [Self::List, Self::Chat]
            .into_iter()
            .find(|style| style.as_str() == value)
    }
}

/// Desktop app preferences, stored under the worker's `ui` config.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub palette: Palette,
    pub mode: Mode,
    pub auto_run: bool,
    pub subtitle_style: SubtitleStyle,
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
            auto_run: read(cli, "ui.auto_run").as_deref() == Some("true"),
            subtitle_style: read(cli, "ui.subtitle_style")
                .and_then(|value| SubtitleStyle::from_str(&value))
                .unwrap_or(defaults.subtitle_style),
        }
    }

    pub fn save(&self, cli: &mut dyn Cli) -> Result<()> {
        cli.config_set("ui.palette", self.palette.as_str())?;
        cli.config_set("ui.mode", self.mode.as_str())?;
        cli.config_set("ui.auto_run", if self.auto_run { "true" } else { "false" })?;
        cli.config_set("ui.subtitle_style", self.subtitle_style.as_str())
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
        cli.config_set("ui.auto_run", "yes").unwrap();
        cli.config_set("ui.subtitle_style", "unknown").unwrap();
        assert_eq!(Settings::load(&mut cli), Settings::default());
    }

    #[test]
    fn saved_settings_load_back_the_same() {
        let mut cli = FakeCli::default();
        let settings = Settings {
            palette: Palette::Celadon,
            mode: Mode::Dark,
            auto_run: true,
            subtitle_style: SubtitleStyle::Chat,
        };
        settings.save(&mut cli).unwrap();
        assert_eq!(Settings::load(&mut cli), settings);
        let settings = Settings {
            auto_run: false,
            subtitle_style: SubtitleStyle::List,
            ..settings
        };
        settings.save(&mut cli).unwrap();
        assert_eq!(Settings::load(&mut cli), settings);
    }
}
