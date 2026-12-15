"""Render a checked podcast script to an AAC episode."""

import json
import math
import re
import shutil
import subprocess
import wave
from array import array
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path
from tempfile import TemporaryDirectory

from papercast.script_check import NAMES

SR = 24_000
GAP_MS, CHAPTER_MS, MAX_GAP_MS = 450, 1200, 1100
SENTENCE_GAP_MS, MAX_SENTENCE_GAP_MS = 400, 1000
PCM16_MONO = (1, 2, SR)
QWEN = "mlx-community/Qwen3-TTS-12Hz-1.7B-{}-bf16"
BASE_SETTINGS = {"lang_code": "Korean"}
REFERENCE_STRATEGY = "first-line-anchor-v1"
SUPERTONIC_MODEL = "supertonic-3"
SUPERTONIC_REPO = "supertone-oss-archive/supertonic-3"
SUPERTONIC_REVISION = "aafc6e32416a594460b32413efc49d7fe4ce6d46"
# Community catalogs agree on Lily (F2) and James (M2); the original demo is offline.
SUPERTONIC_VOICES = {"A": "F2", "B": "M2"}
SUPERTONIC_SETTINGS = {"lang": "ko", "speed": 1.0}
BUNDLED_VOICES = Path(__file__).resolve().parent.parent / "voices"
REF_TEXT = {
    "A": "안녕하세요, 지윤입니다. 오늘 여러분이랑 같이 파고들 자료는 로봇과 사람이 대화하면서 서로의 표현을 어떻게 맞춰 가는지에 대한 연구예요.",
    "B": "안녕하세요, 도현입니다. 오늘은 로봇이랑 사람이 서로를 어떻게 부르게 되는지, 그 얘기를 좀 해 보려고 해요. 생각보다 재밌는 결과가 나왔거든요.",
}
DESIGN = {
    "A": "삼십대 한국인 여성. 서울 표준어. 또렷하고 안정적인 중음, 라디오 팟캐스트 진행자처럼 자신감 있고 편안한 대화체. 너무 빠르지 않게.",
    "B": "성인 남성의 낮고 굵은 목소리. 삼십대 후반 한국인 남자 아나운서. 서울 표준어. 가슴에서 울리는 저음, 차분하고 편안한 대화체. 절대 여성 목소리가 아님.",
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


def _write_fake_line(
    path: Path, line: dict, anchor: tuple[Path, str] | None = None
) -> None:
    samples, sample_rate = _fake_say(line)
    with _pcm_wav(path, sample_rate) as wav:
        wav.writeframes(samples.tobytes())


def _median_pitch(samples, sample_rate: int) -> float:
    import numpy as np

    frame_size = sample_rate // 25
    min_lag, max_lag = sample_rate // 500, sample_rate // 60
    lags = np.arange(min_lag - 1, max_lag + 2)
    pitches = []
    for start in range(0, len(samples) - frame_size + 1, frame_size // 2):
        frame = np.asarray(samples[start : start + frame_size], dtype=np.float64)
        frame = frame - frame.mean()
        if np.max(np.abs(frame)) < 0.01:
            continue
        energy = np.r_[0.0, np.cumsum(frame**2)]
        overlap = np.sqrt(energy[frame_size - lags] * (energy[-1] - energy[lags]))
        correlation = np.correlate(frame, frame, mode="full")[frame_size - 1 + lags]
        scores = correlation / np.maximum(overlap, 1e-12)
        peaks = (
            np.flatnonzero((scores[1:-1] > scores[:-2]) & (scores[1:-1] >= scores[2:]))
            + 1
        )
        if peaks.size:
            # Prefer the first strong peak to avoid counting multiples of the period.
            strong = peaks[scores[peaks] >= max(0.65, 0.9 * scores[peaks].max())]
            if strong.size:
                pitches.append(sample_rate / lags[strong[0]])
    return float(np.median(pitches)) if pitches else math.inf


def _collect(results):
    import numpy as np

    return np.concatenate(
        [np.array(result.audio, dtype=np.float32) for result in results]
    )


def _sentences(text: str) -> list[str]:
    """Split at sentence ends; pieces under 6 chars stay with the next one."""
    out = []
    for piece in re.split(r"(?<=[.?!…])\s+", text.strip()):
        if out and len(out[-1]) < 6:
            out[-1] += " " + piece
        else:
            out.append(piece)
    return out or [text]


def _trim_silence(samples):
    import numpy as np

    loud = np.flatnonzero(np.abs(samples) > 0.01)
    if len(loud):
        keep = SR // 20
        return samples[max(0, loud[0] - keep) : loud[-1] + keep]
    return samples


# VoiceDesign returned a female-range voice for the male prompt 4 times in 10.
B_ATTEMPTS = 8


def ensure_voices(voices_dir: Path) -> None:
    missing = [
        speaker for speaker in REF_TEXT if not (voices_dir / f"{speaker}.wav").exists()
    ]
    if not missing:
        return
    voices_dir.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=voices_dir) as temp:
        for speaker in missing:
            voice = f"{speaker}.wav"
            bundled = BUNDLED_VOICES / voice
            if not bundled.is_file():
                continue
            staging = Path(temp) / voice
            shutil.copyfile(bundled, staging)
            try:
                (voices_dir / voice).hardlink_to(staging)
            except FileExistsError:
                pass  # Another render published this voice while it was being copied.
    missing = [
        speaker for speaker in missing if not (voices_dir / f"{speaker}.wav").exists()
    ]
    if not missing:
        return
    try:
        import mlx_audio.tts.utils as tts
        import soundfile as sf
    except ImportError as exc:
        raise RuntimeError("install the tts extra: uv sync --extra tts") from exc

    with TemporaryDirectory(dir=voices_dir) as temp:
        design = tts.load_model(QWEN.format("VoiceDesign"))
        for speaker in missing:
            for _ in range(B_ATTEMPTS if speaker == "B" else 1):
                samples = _collect(
                    design.generate_voice_design(
                        text=REF_TEXT[speaker],
                        language="Korean",
                        instruct=DESIGN[speaker],
                    )
                )
                if speaker != "B" or _median_pitch(samples, SR) < 180:
                    break
            else:
                raise RuntimeError(
                    f"no B reference below 180 Hz in {B_ATTEMPTS} attempts"
                )
            voice = f"{speaker}.wav"
            staging = Path(temp) / voice
            sf.write(staging, samples, SR)
            try:
                (voices_dir / voice).hardlink_to(staging)
            except FileExistsError:
                pass  # Another render published this voice while it was being designed.


def _qwen3(voices_dir: Path):
    try:
        import mlx.core as mx
        import mlx_audio.tts.utils as tts
        import numpy as np
        import pyloudnorm
        import soundfile as sf
        from mlx_audio.utils import load_audio
    except ImportError as exc:
        raise RuntimeError("install the tts extra: uv sync --extra tts") from exc

    base = None
    references = {}

    def say(line: dict, anchor: tuple[Path, str] | None):
        nonlocal base
        if base is None:
            ensure_voices(voices_dir)
            base = tts.load_model(QWEN.format("Base"))

        speaker = line["speaker"]
        reference = str(voices_dir / f"{speaker}.wav")
        ref_audio, ref_text = reference, REF_TEXT[speaker]
        if anchor is not None:
            if speaker not in references:
                first_path, first_text = anchor
                # shortcut: A bad first line affects later lines, add quality checks/regeneration if observed.
                references[speaker] = (
                    mx.concatenate(
                        (
                            load_audio(reference, sample_rate=SR),
                            load_audio(str(first_path), sample_rate=SR),
                        )
                    ),
                    REF_TEXT[speaker] + " " + first_text,
                )
            ref_audio, ref_text = references[speaker]
        # shortcut: Base cloning ignores line style, add it when the model supports style with references.
        samples = _collect(
            base.generate(
                text=line["tts_text"],
                ref_audio=ref_audio,
                ref_text=ref_text,
                **BASE_SETTINGS,
            )
        )
        return _trim_silence(samples), SR

    def write_line(
        path: Path, line: dict, anchor: tuple[Path, str] | None = None
    ) -> None:
        samples, sample_rate = say(line, anchor)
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


def _supertonic():
    try:
        import numpy as np
        from huggingface_hub import hf_hub_download
        from supertonic import TTS
    except ImportError as exc:
        raise RuntimeError(
            "install the supertonic extra: uv tool install --reinstall --editable ./worker[tts,supertonic] --python 3.12"
        ) from exc

    model = None
    voices = {}

    def write_line(
        path: Path, line: dict, anchor: tuple[Path, str] | None = None
    ) -> None:
        nonlocal model
        if model is None:
            files = (
                "onnx/tts.json",
                "onnx/unicode_indexer.json",
                "onnx/duration_predictor.onnx",
                "onnx/text_encoder.onnx",
                "onnx/vector_estimator.onnx",
                "onnx/vocoder.onnx",
                *(f"voice_styles/{name}.json" for name in SUPERTONIC_VOICES.values()),
            )
            try:
                cached = [
                    hf_hub_download(SUPERTONIC_REPO, name, revision=SUPERTONIC_REVISION)
                    for name in files
                ]
            except Exception as exc:
                raise RuntimeError(
                    "failed to download the pinned Supertonic 3 model"
                ) from exc
            model = TTS(
                model=SUPERTONIC_MODEL,
                model_dir=Path(cached[0]).parent.parent,
                auto_download=False,
            )
            voices.update(
                (speaker, model.get_voice_style(name))
                for speaker, name in SUPERTONIC_VOICES.items()
            )
        waveform, _ = model.synthesize(
            line["tts_text"], voice_style=voices[line["speaker"]], **SUPERTONIC_SETTINGS
        )
        samples = waveform[0]
        if not samples.size:
            raise ValueError("Supertonic generated an empty waveform")
        if model.sample_rate != SR:
            ratio = model.sample_rate / SR
            count = max(1, round(samples.size / ratio))
            samples = np.interp(
                np.arange(count) * ratio, np.arange(samples.size), samples
            )
        samples = _trim_silence(samples)
        pcm = np.clip(samples * 32768, -32768, 32767).astype("<i2")
        with _pcm_wav(path) as wav:
            wav.writeframes(pcm.tobytes())

    return write_line


def _pause_between_sentences(write_line):
    """Wrap a backend so each sentence of a line is spoken alone, with a pause between."""

    def write(path: Path, line: dict, anchor: tuple[Path, str] | None = None) -> None:
        sentences = _sentences(line["tts_text"])
        if len(sentences) == 1:
            return write_line(path, line, anchor)
        with TemporaryDirectory(dir=path.parent) as temporary, _pcm_wav(path) as out:
            for k, sentence in enumerate(sentences):
                part = Path(temporary) / f"{k}.wav"
                write_line(part, {**line, "tts_text": sentence}, anchor)
                if k:
                    gap_ms = min(
                        MAX_SENTENCE_GAP_MS,
                        SENTENCE_GAP_MS + 20 * len(sentences[k - 1]),
                    )
                    out.writeframesraw(bytes(SR * gap_ms // 1000 * 2))
                with _open_cached_line(part) as audio:
                    out.writeframesraw(audio.readframes(audio.getnframes()))

    return write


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


def _pause_frames(lines: list[dict], i: int, starts: set[int]) -> int:
    if i == 0:
        return 0
    # Listeners need time to digest the previous line: longer lines get longer pauses.
    gap = (
        CHAPTER_MS
        if i in starts
        else min(MAX_GAP_MS, GAP_MS + 8 * len(lines[i - 1].get("tts_text", "")))
    )
    pause = max(gap, lines[i - 1].get("pause_after_ms", 0))
    return int(pause * SR / 1000)


@contextmanager
def _open_cached_line(path: Path) -> Iterator[wave.Wave_read]:
    try:
        with wave.open(str(path), "rb") as part:
            params = (part.getnchannels(), part.getsampwidth(), part.getframerate())
            if params != PCM16_MONO:
                raise ValueError(f"{path}: expected 24 kHz mono PCM16")
            yield part
    except (wave.Error, EOFError) as exc:
        raise ValueError(f"{path}: expected 24 kHz mono PCM16") from exc


def with_script_text(timings: dict, lines: list[dict]) -> dict:
    """Attach the same speaker names and display text used by script.md."""
    if not isinstance(timings["lines"], list) or not isinstance(lines, list):
        raise TypeError("Timing and script lines must be arrays")
    enriched = []
    for timing, line in zip(timings["lines"], lines, strict=True):
        if not isinstance(line["text"], str):
            raise TypeError("Script text must be a string")
        if (
            not all(
                type(timing[key]) in (int, float) and math.isfinite(timing[key])
                for key in ("start_s", "end_s")
            )
            or not 0 <= timing["start_s"] <= timing["end_s"]
        ):
            raise ValueError("Invalid line timing")
        enriched.append(
            {**timing, "speaker": NAMES[line["speaker"]], "text": line["text"]}
        )
    return {**timings, "lines": enriched}


def _timings(
    line_frames: list[tuple[int, int]],
    frames_total: int,
    lines: list[dict],
    speed: float = 1.0,
) -> dict:
    # Use the PCM timeline and ignore AAC encoder priming delay.
    frames_per_second = SR * speed
    timings = {
        "version": 1,
        "duration_s": round(frames_total / frames_per_second, 3),
        "lines": [
            {
                "start_s": round(start / frames_per_second, 3),
                "end_s": round(end / frames_per_second, 3),
            }
            for start, end in line_frames
        ],
    }

    return with_script_text(timings, lines)


def timings_from_cache(script: dict, cache_dir: Path) -> dict:
    lines = script["lines"]
    starts = {chapter["start_line"] for chapter in script["chapters"]}
    line_frames = []
    frames_total = 0
    for i in range(len(lines)):
        cached = cache_dir / f"{i:03d}.wav"
        with _open_cached_line(cached) as part:
            frames = part.getnframes()
            if frames:
                part.setpos(frames - 1)
                if len(part.readframes(1)) != 2:
                    raise ValueError(f"{cached}: incomplete WAV data")
        start = frames_total + _pause_frames(lines, i, starts)
        frames_total = start + frames
        line_frames.append((start, frames_total))
    return _timings(line_frames, frames_total, lines)


def write_timings(path: Path, timings: dict) -> None:
    with TemporaryDirectory(dir=path.parent) as temporary:
        staged = Path(temporary) / path.name
        staged.write_text(json.dumps(timings), encoding="utf-8")
        staged.replace(path)


def render(
    script: dict,
    out_m4a: Path,
    *,
    backend: str,
    cache_dir: Path,
    voices_dir: Path,
    speed: float = 1.0,
    progress: Callable[[int, int], None] | None = None,
    convert: Callable[[Path, Path], None] = _convert,
) -> AudioResult:
    """Render one script using its own cache directory.

    The converter writes M4A to the supplied temporary path.
    """
    ffmpeg = None
    if speed != 1.0:
        ffmpeg = shutil.which("ffmpeg")
        if ffmpeg is None:
            raise RuntimeError("speed other than 1.0 requires ffmpeg")
    normalize = None
    if backend == "qwen3":
        write_line, normalize = _qwen3(voices_dir)
        write_line = _pause_between_sentences(write_line)
    elif backend == "supertonic":
        write_line = _pause_between_sentences(_supertonic())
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
    line_frames = []
    anchors = {}
    with (
        TemporaryDirectory(dir=cache_dir) as cache_scratch,
        TemporaryDirectory(dir=out_m4a.parent) as out_scratch,
    ):
        temp_line = Path(cache_scratch) / "line.wav"
        wav = Path(out_scratch) / "episode.wav"
        with _pcm_wav(wav) as episode:
            for i, line in enumerate(lines):
                # The caller scopes this directory to one script, backend, settings and voice set.
                cached = cache_dir / f"{i:03d}.wav"
                if not cached.exists():
                    write_line(temp_line, line, anchors.get(line["speaker"]))
                    temp_line.replace(cached)
                    lines_new += 1
                pause = _pause_frames(lines, i, starts)
                if pause:
                    episode.writeframesraw(bytes(pause * 2))
                    frames_total += pause
                start = frames_total
                with _open_cached_line(cached) as part:
                    frames = part.getnframes()
                    data = part.readframes(frames)
                    if len(data) != frames * 2:
                        raise ValueError(f"{cached}: incomplete WAV data")
                    episode.writeframesraw(data)
                    frames_total += frames
                line_frames.append((start, frames_total))
                if backend != "supertonic":
                    anchors.setdefault(line["speaker"], (cached, line["tts_text"]))
                if progress is not None:
                    progress(i + 1, len(lines))
        if normalize is not None:
            normalize(wav)
        if ffmpeg is not None:
            adjusted = wav.with_name("adjusted.wav")
            subprocess.run(
                [
                    ffmpeg,
                    "-nostdin",
                    "-v",
                    "error",
                    "-i",
                    wav,
                    "-filter:a",
                    f"atempo={speed}",
                    adjusted,
                ],
                check=True,
            )
            wav = adjusted
        m4a = Path(out_scratch) / out_m4a.name
        convert(wav, m4a)
        m4a.replace(out_m4a)
        write_timings(
            out_m4a.with_name("timings.json"),
            _timings(line_frames, frames_total, lines, speed),
        )
    return AudioResult(frames_total / (SR * speed), len(lines), lines_new)
