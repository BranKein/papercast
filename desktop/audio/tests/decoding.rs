use std::f32::consts::TAU;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rodio::{Decoder, Source};

#[test]
fn wav_duration_and_seek_without_audio_output() {
    let path = std::env::temp_dir().join(format!("papercast-audio-{}.wav", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    let sample = TempSample(path);

    let rate = 24_000_u32;
    let size = rate * 2;
    file.write_all(b"RIFF").unwrap();
    file.write_all(&(36 + size).to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&[16, 0, 0, 0, 1, 0, 1, 0]).unwrap();
    file.write_all(&rate.to_le_bytes()).unwrap();
    file.write_all(&size.to_le_bytes()).unwrap();
    file.write_all(&[2, 0, 16, 0]).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&size.to_le_bytes()).unwrap();
    let samples: Vec<_> = (0..rate)
        .flat_map(|frame| {
            let phase = TAU * 440.0 * frame as f32 / rate as f32;
            let value = if frame < rate / 2 {
                0
            } else {
                (phase.sin() * 8_000.0) as i16
            };
            value.to_le_bytes()
        })
        .collect();
    file.write_all(&samples).unwrap();
    drop(file);

    let mut decoder = Decoder::try_from(fs::File::open(&sample.0).unwrap()).unwrap();
    assert_eq!(decoder.total_duration(), Some(Duration::from_secs(1)));
    assert!(decoder.by_ref().take(256).all(|value| value == 0.0));

    let mut source = decoder.track_position();
    source.try_seek(Duration::from_millis(750)).unwrap();
    let window: Vec<_> = source.by_ref().take(240).collect();
    assert!(window.iter().any(|value| value.abs() > 0.1));
    assert_eq!(source.get_pos(), Duration::from_millis(760));
    assert_eq!(source.count(), 5_760);
}

#[test]
#[ignore = "requires a local AAC m4a file in PAPERCAST_TEST_M4A"]
fn m4a_duration_and_seek_without_audio_output() {
    let Some(path) = std::env::var_os("PAPERCAST_TEST_M4A") else {
        eprintln!("PAPERCAST_TEST_M4A is unset, skipping");
        return;
    };
    let mut decoder = Decoder::try_from(fs::File::open(path).unwrap()).unwrap();
    let duration = decoder.total_duration().unwrap();
    assert!(duration > Duration::from_secs(1));
    assert_eq!(decoder.by_ref().take(1_024).count(), 1_024);

    for target in [duration.mul_f64(0.9), duration.mul_f64(0.1)] {
        let start = Instant::now();
        decoder.try_seek(target).unwrap();
        assert_eq!(decoder.by_ref().take(1_024).count(), 1_024);
        eprintln!(
            "{duration:?} file, seek to {target:?} + 1024 samples: {:?}",
            start.elapsed()
        );
    }
}

#[test]
#[ignore = "opens the default output device (stays paused); needs PAPERCAST_TEST_M4A"]
fn opens_the_default_output_device() {
    let path = std::env::var_os("PAPERCAST_TEST_M4A").expect("PAPERCAST_TEST_M4A is unset");
    papercast_audio::Player::open(path).unwrap();
}

struct TempSample(PathBuf);

impl Drop for TempSample {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
