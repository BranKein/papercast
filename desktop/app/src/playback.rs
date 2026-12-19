use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use gpui::{App, Global};
use papercast_audio::{Error as AudioError, Player};
use serde::{Deserialize, Serialize};

pub(crate) const SPEEDS: [f32; 5] = [0.75, 1.0, 1.25, 1.5, 2.0];

#[derive(Deserialize, Serialize)]
pub(crate) struct PlaybackStore {
    #[serde(skip)]
    path: Option<PathBuf>,
    pub speed: f32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    positions: BTreeMap<String, f64>,
}

impl PlaybackStore {
    pub fn load(path: Option<PathBuf>) -> Self {
        let mut store = path
            .as_ref()
            .and_then(|path| fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .unwrap_or(Self {
                path: None,
                speed: 1.0,
                positions: BTreeMap::new(),
            });
        if !SPEEDS.contains(&store.speed) {
            store.speed = 1.0;
        }
        store.path = path;
        store
    }

    pub fn save(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let dir = path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(dir)?;
        let bytes = serde_json::to_vec(self)?;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let (temp, mut file) = loop {
            let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
            let temp = dir.join(format!(".playback-{}-{sequence}.tmp", std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&temp) {
                Ok(file) => break (temp, file),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        };
        let written = file.write_all(&bytes).and_then(|()| file.sync_all());
        drop(file);
        let result = written.and_then(|()| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }

    pub fn position(&self, id: &str) -> Option<Duration> {
        Duration::try_from_secs_f64(*self.positions.get(id)?).ok()
    }

    pub fn clear_position(&mut self, id: &str) -> bool {
        self.positions.remove(id).is_some()
    }
}

/// An open episode or voice sample: what the mini player and the TTS preview do with it.
/// The installed app plays through `papercast_audio::Player`; another front end (the design
/// mockup) installs an `OpenSession` that plays silently and never opens an output device.
pub trait Session {
    fn play(&self);
    fn pause(&self);
    fn seek(&mut self, position: Duration) -> Result<(), AudioError>;
    fn set_speed(&self, speed: f32) -> Result<(), AudioError>;
    fn position(&self) -> Duration;
    fn duration(&self) -> Option<Duration>;
    fn has_ended(&self) -> bool;
}

impl Session for Player {
    fn play(&self) {
        Player::play(self);
    }
    fn pause(&self) {
        Player::pause(self);
    }
    fn seek(&mut self, position: Duration) -> Result<(), AudioError> {
        Player::seek(self, position)
    }
    fn set_speed(&self, speed: f32) -> Result<(), AudioError> {
        Player::set_speed(self, speed)
    }
    fn position(&self) -> Duration {
        Player::position(self)
    }
    fn duration(&self) -> Option<Duration> {
        Player::duration(self)
    }
    fn has_ended(&self) -> bool {
        Player::has_ended(self)
    }
}

/// Opens `path` paused, like `Player::open`.
pub type OpenSession = Rc<dyn Fn(&Path) -> Result<Box<dyn Session>, AudioError>>;

struct Opener(OpenSession);

impl Global for Opener {}

/// Plays every later episode and sample through `open` instead of the audio device.
pub(crate) fn install(open: OpenSession, cx: &mut App) {
    cx.set_global(Opener(open));
}

/// Whether a front end installed its own sessions (the TTS preview is then available
/// without a real data folder).
pub(crate) fn installed(cx: &App) -> bool {
    cx.has_global::<Opener>()
}

pub(crate) fn open(path: &Path, cx: &App) -> Result<Box<dyn Session>, AudioError> {
    open_with(cx.try_global::<Opener>().map(|opener| &opener.0), path)
}

fn open_with(installed: Option<&OpenSession>, path: &Path) -> Result<Box<dyn Session>, AudioError> {
    match installed {
        Some(open) => open(path),
        None => Player::open(path).map(|player| Box::new(player) as Box<dyn Session>),
    }
}

pub(crate) fn store_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|home| !home.is_empty())?;
    Some(crate::profile::app_dir(Path::new(&home)).join("playback.json"))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    struct Silent;

    impl Session for Silent {
        fn play(&self) {}
        fn pause(&self) {}
        fn seek(&mut self, _: Duration) -> Result<(), AudioError> {
            Ok(())
        }
        fn set_speed(&self, _: f32) -> Result<(), AudioError> {
            Ok(())
        }
        fn position(&self) -> Duration {
            Duration::ZERO
        }
        fn duration(&self) -> Option<Duration> {
            Some(Duration::from_secs(7))
        }
        fn has_ended(&self) -> bool {
            false
        }
    }

    #[test]
    fn installed_sessions_answer_instead_of_the_audio_device() {
        let opened = Rc::new(Cell::new(0));
        let counter = opened.clone();
        let open: OpenSession = Rc::new(move |_: &Path| {
            counter.set(counter.get() + 1);
            Ok(Box::new(Silent) as Box<dyn Session>)
        });
        // A file that exists: the real player would decode it; the installed one answers.
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let session = open_with(Some(&open), &manifest).unwrap();
        assert_eq!(session.duration(), Some(Duration::from_secs(7)));
        assert_eq!(opened.get(), 1);
        // Without one, a missing file fails before any output device is opened.
        let missing = open_with(None, Path::new("/nonexistent/papercast/episode.m4a"));
        assert!(matches!(missing, Err(AudioError::Io(_))));
    }

    fn with_playback_path(test: &str, check: impl FnOnce(PathBuf)) {
        let dir =
            std::env::temp_dir().join(format!("papercast-playback-{}-{test}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        check(dir.join("playback.json"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn round_trips_speed_and_positions() {
        with_playback_path("round-trip", |path| {
            let mut store = PlaybackStore::load(Some(path.clone()));
            let position = Duration::from_millis(12_500);
            assert_eq!(store.speed, 1.0);
            assert_eq!(store.position("episode"), None);
            store.speed = 1.25;
            store
                .positions
                .insert("episode".into(), position.as_secs_f64());
            store.save().unwrap();

            let store = PlaybackStore::load(Some(path));
            assert_eq!(store.speed, 1.25);
            assert_eq!(store.position("episode"), Some(position));
        });
    }

    #[test]
    fn defaults_when_file_is_corrupt() {
        with_playback_path("corrupt", |path| {
            fs::write(&path, "{").unwrap();
            let store = PlaybackStore::load(Some(path));
            assert_eq!(store.speed, 1.0);
            assert!(store.positions.is_empty());
        });
    }

    #[test]
    fn ignores_unsupported_speed_and_invalid_positions() {
        with_playback_path("invalid-values", |path| {
            fs::write(
                &path,
                r#"{"speed":1.1,"positions":{"episode":12.5,"invalid":-1}}"#,
            )
            .unwrap();
            let store = PlaybackStore::load(Some(path));
            assert_eq!(store.speed, 1.0);
            assert_eq!(
                store.position("episode"),
                Some(Duration::from_millis(12_500))
            );
            assert_eq!(store.position("invalid"), None);
        });
    }

    #[test]
    fn clearing_legacy_positions_preserves_speed_and_other_episodes() {
        with_playback_path("clear", |path| {
            let mut store = PlaybackStore::load(Some(path.clone()));
            let position = Duration::from_secs(10);
            store
                .positions
                .insert("first".into(), position.as_secs_f64());
            store
                .positions
                .insert("second".into(), position.as_secs_f64());
            store.speed = 1.25;
            store.save().unwrap();
            assert!(store.clear_position("first"));
            store.save().unwrap();

            let mut store = PlaybackStore::load(Some(path.clone()));
            assert_eq!(store.position("first"), None);
            assert_eq!(store.position("second"), Some(position));
            assert!(store.clear_position("second"));
            assert!(!store.clear_position("first"));
            store.save().unwrap();
            let prefs: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(prefs, serde_json::json!({"speed": 1.25}));
            assert_eq!(PlaybackStore::load(Some(path)).speed, 1.25);
        });
    }
}
