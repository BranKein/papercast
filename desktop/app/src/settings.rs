use papercast_service::cli::{Cli, Result};

use crate::theme::{Mode, Palette};

pub const MIN_AUDIO_SPEED: f32 = 0.8;
pub const MAX_AUDIO_SPEED: f32 = 1.5;
pub const DEFAULT_AUDIO_SPEED: f32 = 1.0;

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

    // Returns `Option` for stored config values; `FromStr`'s error type would add nothing.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> Option<Self> {
        [Self::List, Self::Chat]
            .into_iter()
            .find(|style| style.as_str() == value)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AudioBackend {
    #[default]
    Qwen3,
    Supertonic,
}

impl AudioBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Qwen3 => "qwen3",
            Self::Supertonic => "supertonic",
        }
    }

    fn from_str(value: &str) -> Option<Self> {
        [Self::Qwen3, Self::Supertonic]
            .into_iter()
            .find(|backend| backend.as_str() == value)
    }
}

/// Preferences stored under the worker's `ui` and `audio` config.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub palette: Palette,
    pub mode: Mode,
    pub auto_run: bool,
    pub subtitle_style: SubtitleStyle,
    pub audio_backend: AudioBackend,
    pub audio_speed: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            palette: Palette::default(),
            mode: Mode::default(),
            auto_run: false,
            subtitle_style: SubtitleStyle::default(),
            audio_backend: AudioBackend::default(),
            audio_speed: DEFAULT_AUDIO_SPEED,
        }
    }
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
            audio_backend: read(cli, "audio.backend")
                .and_then(|value| AudioBackend::from_str(&value))
                .unwrap_or(defaults.audio_backend),
            audio_speed: cli
                .config_get(Some("audio.speed"))
                .ok()
                .and_then(|map| {
                    let value = map.get("audio.speed")?;
                    value
                        .as_f64()
                        .map(|speed| speed as f32)
                        .or_else(|| value.as_str()?.parse().ok())
                })
                .filter(|speed| speed.is_finite())
                .map(|speed| speed.clamp(MIN_AUDIO_SPEED, MAX_AUDIO_SPEED))
                .unwrap_or(defaults.audio_speed),
        }
    }

    pub fn save(&self, cli: &mut dyn Cli) -> Result<()> {
        cli.config_set("ui.palette", self.palette.as_str())?;
        cli.config_set("ui.mode", self.mode.as_str())?;
        cli.config_set("ui.auto_run", if self.auto_run { "true" } else { "false" })?;
        cli.config_set("ui.subtitle_style", self.subtitle_style.as_str())?;
        cli.config_set("audio.backend", self.audio_backend.as_str())?;
        cli.config_set("audio.speed", &format!("{:.2}", self.audio_speed))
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
        cli.config_set("audio.backend", "fake").unwrap();
        cli.config_set("audio.speed", "NaN").unwrap();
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
            audio_backend: AudioBackend::Supertonic,
            audio_speed: 1.25,
        };
        settings.save(&mut cli).unwrap();
        assert_eq!(cli.config["audio.speed"], "1.25");
        assert_eq!(Settings::load(&mut cli), settings);
        let settings = Settings {
            auto_run: false,
            subtitle_style: SubtitleStyle::List,
            ..settings
        };
        settings.save(&mut cli).unwrap();
        assert_eq!(Settings::load(&mut cli), settings);
    }

    #[test]
    fn numeric_audio_speed_is_clamped() {
        let mut cli = FakeCli::default();
        for (value, expected) in [(0.5, MIN_AUDIO_SPEED), (1.2, 1.2), (2.0, MAX_AUDIO_SPEED)] {
            cli.config.insert("audio.speed".into(), value.into());
            assert_eq!(Settings::load(&mut cli).audio_speed, expected);
        }
    }
}
