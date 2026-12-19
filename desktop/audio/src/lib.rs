use std::fmt;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use rodio::cpal::BufferSize;
use rodio::source::SeekError;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Source};

/// The causes `Error` carries, for callers that build one (a silent stand-in player).
pub use rodio::DeviceSinkError;
pub use rodio::decoder::DecoderError as DecodeError;

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Decode(DecodeError),
    Output(DeviceSinkError),
    Seek(SeekError),
    InvalidSpeed(f32),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "cannot open audio file: {error}"),
            Self::Decode(error) => write!(f, "cannot decode audio file: {error}"),
            Self::Output(error) => write!(f, "cannot open audio output: {error}"),
            Self::Seek(error) => write!(f, "cannot seek in audio file: {error}"),
            Self::InvalidSpeed(speed) => write!(f, "playback speed must be 0.5–2.0, got {speed}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Decode(error) => Some(error),
            Self::Output(error) => Some(error),
            Self::Seek(error) => Some(error),
            Self::InvalidSpeed(_) => None,
        }
    }
}

/// Plays one local episode. Positions and durations use the original file timeline.
pub struct Player {
    path: PathBuf,
    sink: rodio::Player,
    output: MixerDeviceSink,
    position_ms: Arc<AtomicU64>,
    duration: Option<Duration>,
}

impl Player {
    /// Opens the file on the default output device and starts paused.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref().canonicalize().map_err(Error::Io)?;
        let decoder =
            Decoder::try_from(File::open(&path).map_err(Error::Io)?).map_err(Error::Decode)?;
        let duration = decoder.total_duration();
        let output = open_output().map_err(Error::Output)?;
        let sink = rodio::Player::connect_new(output.mixer());
        let position_ms = Arc::new(AtomicU64::new(0));
        sink.pause();
        append_at(&sink, decoder, Duration::ZERO, &position_ms);
        Ok(Self {
            path,
            sink,
            output,
            position_ms,
            duration,
        })
    }

    pub fn play(&self) {
        self.sink.play();
    }

    pub fn pause(&self) {
        self.sink.pause();
    }

    /// Seeks in file time, preserving the paused state and playback speed.
    pub fn seek(&mut self, position: Duration) -> Result<(), Error> {
        let position = position.min(self.duration.unwrap_or(position));
        let (replacement, source) = rodio::Player::new();
        replacement.set_speed(self.sink.speed());
        if self.sink.is_paused() {
            replacement.pause();
        }

        // Seek before enqueueing so this works at EOF and independently of Rodio's speed filter.
        let position_ms = Arc::new(AtomicU64::new(position.as_millis() as u64));
        if self.duration != Some(position) {
            let mut decoder = Decoder::try_from(File::open(&self.path).map_err(Error::Io)?)
                .map_err(Error::Decode)?;
            if !position.is_zero() {
                decoder.try_seek(position).map_err(Error::Seek)?;
            }
            append_at(&replacement, decoder, position, &position_ms);
        }
        self.sink.stop();
        self.output.mixer().add(source);
        self.sink = replacement;
        self.position_ms = position_ms;
        Ok(())
    }

    pub fn set_speed(&self, speed: f32) -> Result<(), Error> {
        if !(0.5..=2.0).contains(&speed) {
            return Err(Error::InvalidSpeed(speed));
        }
        self.sink.set_speed(speed);
        Ok(())
    }

    pub fn position(&self) -> Duration {
        let position = Duration::from_millis(self.position_ms.load(Ordering::Relaxed));
        match self.duration {
            Some(duration) if self.sink.empty() => duration,
            Some(duration) => position.min(duration),
            None => position,
        }
    }

    pub fn duration(&self) -> Option<Duration> {
        self.duration
    }

    pub fn has_ended(&self) -> bool {
        self.sink.empty()
    }
}

/// rodio asks for about 50 ms of buffer (2048 frames), which some Bluetooth headphones
/// refuse (they stop at 1024). Then take the buffer size the device already has.
fn open_output() -> Result<MixerDeviceSink, DeviceSinkError> {
    DeviceSinkBuilder::open_default_sink().or_else(|first| {
        DeviceSinkBuilder::from_default_device()
            .and_then(|builder| builder.with_buffer_size(BufferSize::Default).open_stream())
            .map_err(|_| first)
    })
}

fn append_at(
    sink: &rodio::Player,
    decoder: impl Source + Send + 'static,
    offset: Duration,
    position_ms: &Arc<AtomicU64>,
) {
    let position_ms = Arc::clone(position_ms);
    // Track samples before the sink changes their playback rate.
    sink.append(decoder.track_position().periodic_access(
        Duration::from_millis(5),
        move |source| {
            let position = offset + source.get_pos();
            position_ms.store(position.as_millis() as u64, Ordering::Relaxed);
        },
    ));
}
