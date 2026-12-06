"""Render a checked podcast script to an AAC episode."""

import math
import shutil
import subprocess
import wave
from array import array
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path
from tempfile import TemporaryDirectory

SR = 24_000
GAP_MS, CHAPTER_MS = 350, 800
PCM16_MONO = (1, 2, SR)
QWEN = "mlx-community/Qwen3-TTS-12Hz-1.7B-{}-bf16"
REF_TEXT = {
    "A": "안녕하세요, 지윤입니다. 오늘 여러분이랑 같이 파고들 자료는 로봇과 사람이 대화하면서 서로의 표현을 어떻게 맞춰 가는지에 대한 연구예요.",
    "B": "안녕하세요, 도현입니다. 오늘은 로봇이랑 사람이 서로를 어떻게 부르게 되는지, 그 얘기를 좀 해 보려고 해요. 생각보다 재밌는 결과가 나왔거든요.",
}
DESIGN = {
    "A": "삼십대 한국인 여성. 서울 표준어. 또렷하고 안정적인 중음, 라디오 팟캐스트 진행자처럼 자신감 있고 편안한 대화체. 너무 빠르지 않게.",
    "B": "삼십대 한국인 남성. 서울 표준어. 차분하고 따뜻한 중저음, 팟캐스트 진행자처럼 편안한 대화체. 너무 빠르지 않게.",
}


@dataclass(frozen=True)
class AudioResult:
    duration_s: float
    lines_total: int
    lines_new: int


@contextmanager
def _pcm_wav(path: Path, sample_rate: int = SR) -> Iterator[wave.Wave_write]:
    with wave.open(str(path), "wb") as wav:
        wav.setparams((1, 2, sample_rate, 0, "NONE", "not compressed"))
        yield wav


def _fake_say(line: dict) -> tuple[array, int]:
    frames = min(len(line["tts_text"]) * SR // 50, 5 * SR)
    return array("h", [0]) * frames, SR


def _write_fake_line(path: Path, line: dict) -> None:
    samples, sample_rate = _fake_say(line)
    with _pcm_wav(path, sample_rate) as wav:
        wav.writeframes(samples.tobytes())


def _qwen3(voices_dir: Path):
    try:
        import mlx_audio.tts.utils as tts
        import numpy as np
        import pyloudnorm
        import soundfile as sf
    except ImportError as exc:
        raise RuntimeError("install the tts extra: uv sync --extra tts") from exc

    def collect(results):
        return np.concatenate(
            [np.array(result.audio, dtype=np.float32) for result in results]
        )

    def load_base():
        missing = [
            speaker
            for speaker in REF_TEXT
            if not (voices_dir / f"{speaker}.wav").exists()
        ]
        if missing:
            voices_dir.mkdir(parents=True, exist_ok=True)
            with TemporaryDirectory(dir=voices_dir) as temp:
                design = tts.load_model(QWEN.format("VoiceDesign"))
                for speaker in missing:
                    samples = collect(
                        design.generate_voice_design(
                            text=REF_TEXT[speaker],
                            language="Korean",
                            instruct=DESIGN[speaker],
                        )
                    )
                    voice = f"{speaker}.wav"
                    staging = Path(temp) / voice
                    sf.write(staging, samples, SR)
                    staging.replace(voices_dir / voice)
        return tts.load_model(QWEN.format("Base"))

    base = None

    def say(line: dict):
        nonlocal base
        if base is None:
            base = load_base()

        speaker = line["speaker"]
        # shortcut: Base cloning ignores line style, add it when the model supports style with references.
        samples = collect(
            base.generate(
                text=line["tts_text"],
                ref_audio=str(voices_dir / f"{speaker}.wav"),
                ref_text=REF_TEXT[speaker],
                language="Korean",
            )
        )
        loud = np.flatnonzero(np.abs(samples) > 0.01)
        if len(loud):
            keep = SR // 20
            samples = samples[max(0, loud[0] - keep) : loud[-1] + keep]
        return samples, SR

    def write_line(path: Path, line: dict) -> None:
        samples, sample_rate = say(line)
        sf.write(path, samples, sample_rate, subtype="PCM_16")

    def normalize(path: Path) -> None:
        samples, sample_rate = sf.read(path, dtype="float32")
        meter = pyloudnorm.Meter(sample_rate)
        if len(samples) >= 0.4 * sample_rate:
            loudness = meter.integrated_loudness(samples)
            if math.isfinite(loudness):
                samples = pyloudnorm.normalize.loudness(samples, loudness, -16.0)
        # shortcut: Scale peaks uniformly, use a limiter if loud peaks reduce speech audibility.
        samples /= max(1.0, np.abs(samples).max(initial=0.0) / 0.98)
        sf.write(path, samples, sample_rate)

    return write_line, normalize


def _convert(wav: Path, m4a: Path) -> None:
    if afconvert := shutil.which("afconvert"):
        command = [afconvert, "-f", "m4af", "-d", "aac", "-b", "64000", wav, m4a]
    elif ffmpeg := shutil.which("ffmpeg"):
        command = [
            ffmpeg,
            "-nostdin",
            "-v",
            "error",
            "-i",
            wav,
            "-c:a",
            "aac",
            "-b:a",
            "64000",
            m4a,
        ]
    else:
        raise RuntimeError("M4A conversion requires afconvert or ffmpeg")
    subprocess.run(command, check=True)


def render(
    script: dict,
    out_m4a: Path,
    *,
    backend: str,
    cache_dir: Path,
    voices_dir: Path,
    progress: Callable[[int, int], None] | None = None,
    convert: Callable[[Path, Path], None] = _convert,
) -> AudioResult:
    """Render one script using its own cache directory.

    The converter writes M4A to the supplied temporary path.
    """
    normalize = None
    if backend == "qwen3":
        write_line, normalize = _qwen3(voices_dir)
    elif backend == "fake":
        write_line = _write_fake_line
    else:
        raise ValueError(f"Unknown audio backend: {backend!r}")

    lines = script["lines"]
    if not lines:
        raise ValueError("Cannot render a script without lines")
    starts = {chapter["start_line"] for chapter in script["chapters"]}
    cache_dir.mkdir(parents=True, exist_ok=True)
    out_m4a.parent.mkdir(parents=True, exist_ok=True)
    lines_new = 0
    frames_total = 0
    with (
        TemporaryDirectory(dir=cache_dir) as cache_scratch,
        TemporaryDirectory(dir=out_m4a.parent) as out_scratch,
    ):
        temp_line = Path(cache_scratch) / "line.wav"
        wav = Path(out_scratch) / "episode.wav"
        with _pcm_wav(wav) as episode:
            for i, line in enumerate(lines):
                # shortcut: Cache by index for one script, backend and voice set. Add fingerprints when caches must survive edits.
                cached = cache_dir / f"{i:03d}.wav"
                if not cached.exists():
                    write_line(temp_line, line)
                    temp_line.replace(cached)
                    lines_new += 1
                if i:
                    gap = CHAPTER_MS if i in starts else GAP_MS
                    pause = max(gap, lines[i - 1].get("pause_after_ms", 0))
                    frames = int(pause * SR / 1000)
                    episode.writeframesraw(bytes(frames * 2))
                    frames_total += frames
                with wave.open(str(cached), "rb") as part:
                    params = (
                        part.getnchannels(),
                        part.getsampwidth(),
                        part.getframerate(),
                    )
                    if params != PCM16_MONO:
                        raise ValueError(f"{cached}: expected 24 kHz mono PCM16")
                    frames = part.getnframes()
                    data = part.readframes(frames)
                    if len(data) != frames * 2:
                        raise ValueError(f"{cached}: incomplete WAV data")
                    episode.writeframesraw(data)
                    frames_total += frames
                if progress is not None:
                    progress(i + 1, len(lines))
        if normalize is not None:
            normalize(wav)
        m4a = Path(out_scratch) / out_m4a.name
        convert(wav, m4a)
        m4a.replace(out_m4a)
    return AudioResult(frames_total / SR, len(lines), lines_new)
