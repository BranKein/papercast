import builtins
import json
import os
import shutil
import sys
import wave
from io import StringIO
from pathlib import Path
from types import SimpleNamespace

import pytest

from papercast import events, paths, runner, script_check
from papercast.stages import audio
from papercast.stages.audio import (
    BUNDLED_VOICES,
    REF_TEXT,
    SR,
    AudioResult,
    _median_pitch,
    _qwen3,
    ensure_voices,
    render,
    timings_from_cache,
)


@pytest.fixture
def audio_paths(tmp_path):
    return {
        "out_m4a": tmp_path / "library" / "paper" / "episode.m4a",
        "cache_dir": tmp_path / "lines",
        "voices_dir": tmp_path / "voices",
    }


def make_script(*texts):
    return {
        "lines": [
            {"speaker": "AB"[i % 2], "text": text, "tts_text": text, "style": "warm"}
            for i, text in enumerate(texts)
        ],
        "chapters": [{"start_line": 0}],
    }


def test_fake_writes_pcm_and_calls_converter(audio_paths):
    progress = []
    calls = []

    def convert(wav, m4a):
        calls.append(m4a.name)
        with wave.open(str(wav), "rb") as audio:
            assert (
                audio.getnchannels(),
                audio.getsampwidth(),
                audio.getframerate(),
            ) == (
                1,
                2,
                24_000,
            )
            assert audio.getnframes() == 13_584
            assert audio.readframes(audio.getnframes()) == bytes(27_168)
        m4a.write_bytes(b"converted")

    result = render(
        make_script("안녕", "반가워"),
        backend="fake",
        progress=lambda done, total: progress.append((done, total)),
        convert=convert,
        **audio_paths,
    )

    assert result == AudioResult(0.566, 2, 2)
    assert progress == [(1, 2), (2, 2)]
    assert calls == ["episode.m4a"]
    assert audio_paths["out_m4a"].read_bytes() == b"converted"
    assert sorted(path.name for path in audio_paths["cache_dir"].iterdir()) == [
        "000.wav",
        "001.wav",
    ]
    assert not audio_paths["voices_dir"].exists()


def write_marker(wav, m4a):
    m4a.write_bytes(b"converted")


def test_fake_writes_timings_and_reuses_cached_lines(audio_paths):
    script = make_script("가", "나다", "라마바", "사")
    script["chapters"].append({"start_line": 2})
    script["lines"][2]["pause_after_ms"] = 625
    script["title"] = "Test"
    for chapter in script["chapters"]:
        chapter["title"] = "Chapter"
    script["lines"][0]["text"] = "GPT-4 **원문**"
    timings = audio_paths["out_m4a"].with_name("timings.json")

    first = render(script, backend="fake", convert=write_marker, **audio_paths)
    expected = {
        "version": 1,
        "duration_s": 2.423,
        "lines": [
            {"start_s": 0.0, "end_s": 0.02},
            {"start_s": 0.478, "end_s": 0.518},
            {"start_s": 1.718, "end_s": 1.778},
            {"start_s": 2.403, "end_s": 2.423},
        ],
    }
    for timing, line in zip(expected["lines"], script["lines"], strict=True):
        timing.update(speaker=script_check.NAMES[line["speaker"]], text=line["text"])
        assert f"**{timing['speaker']}**: {timing['text']}" in script_check.to_md(
            script
        )
        assert list(timing) == ["start_s", "end_s", "speaker", "text"]
    assert json.loads(timings.read_text(encoding="utf-8")) == expected
    assert timings_from_cache(script, audio_paths["cache_dir"]) == expected
    timings.unlink()
    second = render(script, backend="fake", convert=write_marker, **audio_paths)
    assert first == AudioResult(2.423, 4, 4)
    assert second == AudioResult(2.423, 4, 0)
    assert json.loads(timings.read_text(encoding="utf-8")) == expected


@pytest.mark.skipif(shutil.which("ffmpeg") is None, reason="requires ffmpeg")
@pytest.mark.parametrize("speed", [0.8, 1.25])
def test_fake_applies_speed_after_reusing_cached_lines(audio_paths, speed):
    script = make_script("가" * 100, "나" * 150)
    timings_path = audio_paths["out_m4a"].with_name("timings.json")
    original = render(script, backend="fake", convert=write_marker, **audio_paths)
    original_timings = json.loads(timings_path.read_text(encoding="utf-8"))

    def convert(wav, m4a):
        with wave.open(str(wav), "rb") as adjusted:
            duration = adjusted.getnframes() / adjusted.getframerate()
        assert duration == pytest.approx(original.duration_s / speed, abs=0.075)
        write_marker(wav, m4a)

    result = render(script, backend="fake", speed=speed, convert=convert, **audio_paths)
    assert result.lines_new == 0
    assert result.duration_s == pytest.approx(original.duration_s / speed)
    timings = json.loads(timings_path.read_text(encoding="utf-8"))
    assert timings["version"] == 1
    assert timings["duration_s"] == round(result.duration_s, 3)
    for line, original_line in zip(
        timings["lines"], original_timings["lines"], strict=True
    ):
        for key in ("start_s", "end_s"):
            assert line[key] == pytest.approx(original_line[key] / speed, abs=0.00051)
        for key in ("speaker", "text"):
            assert line[key] == original_line[key]
    assert timings_from_cache(script, audio_paths["cache_dir"]) == original_timings


def test_nondefault_speed_requires_ffmpeg(audio_paths, monkeypatch):
    monkeypatch.setattr(audio.shutil, "which", lambda _: None)
    with pytest.raises(RuntimeError, match="speed other than 1.0 requires ffmpeg"):
        render(make_script("가"), backend="fake", speed=1.25, **audio_paths)


def test_timings_from_cache_requires_line_wavs(tmp_path):
    with pytest.raises(FileNotFoundError, match="000.wav"):
        timings_from_cache(make_script("가"), tmp_path)


@pytest.mark.parametrize(
    ("sample_rate", "truncate", "error"),
    [(16_000, False, "expected 24 kHz mono PCM16"), (SR, True, "incomplete WAV data")],
)
def test_timings_from_cache_rejects_invalid_line_wavs(
    tmp_path, sample_rate, truncate, error
):
    cached = tmp_path / "000.wav"
    with wave.open(str(cached), "wb") as wav:
        wav.setparams((1, 2, sample_rate, 0, "NONE", "not compressed"))
        wav.writeframes(bytes(10))
    if truncate:
        cached.write_bytes(cached.read_bytes()[:-2])

    with pytest.raises(ValueError, match=error):
        timings_from_cache(make_script("가"), tmp_path)


def test_fake_resumes_after_progress_callback_stops_render(audio_paths):
    def stop(done, total):
        raise RuntimeError("stopped")

    script = make_script("안녕", "반가워")
    with pytest.raises(RuntimeError, match="stopped"):
        render(
            script, backend="fake", progress=stop, convert=write_marker, **audio_paths
        )

    assert not audio_paths["out_m4a"].exists()
    assert render(
        script, backend="fake", convert=write_marker, **audio_paths
    ) == AudioResult(0.566, 2, 1)


@pytest.mark.parametrize(
    ("chapter_start", "pause", "expected_frames"),
    [
        (False, 200, 11_952),
        (False, 600, 15_360),
        (True, 600, 29_760),
        (True, 1200, 29_760),
    ],
)
def test_fake_uses_longer_of_chapter_or_script_pause(
    audio_paths, chapter_start, pause, expected_frames
):
    script = make_script("가", "나")
    script["lines"][0]["pause_after_ms"] = pause
    script["lines"][1]["pause_after_ms"] = 1_200
    if chapter_start:
        script["chapters"].append({"start_line": 1})

    def convert(wav, m4a):
        with wave.open(str(wav), "rb") as audio:
            assert audio.getnframes() == expected_frames
        write_marker(wav, m4a)

    result = render(script, backend="fake", convert=convert, **audio_paths)
    assert result.duration_s == expected_frames / 24_000


def test_unknown_backend_errors(audio_paths):
    with pytest.raises(ValueError, match="Unknown audio backend: 'other'"):
        render(make_script("가"), backend="other", **audio_paths)


def test_qwen3_reports_missing_extra(audio_paths, monkeypatch):
    monkeypatch.setitem(sys.modules, "mlx_audio", None)
    with pytest.raises(
        RuntimeError, match="install the tts extra: uv sync --extra tts"
    ) as exc:
        render(make_script("가"), backend="qwen3", **audio_paths)
    assert isinstance(exc.value.__cause__, ImportError)


def test_supertonic_reports_missing_extra(home, monkeypatch):
    monkeypatch.setitem(sys.modules, "numpy", SimpleNamespace())
    monkeypatch.setitem(
        sys.modules, "huggingface_hub", SimpleNamespace(hf_hub_download=None)
    )
    monkeypatch.setitem(sys.modules, "supertonic", None)
    script = make_script("안녕하세요.")
    directory = paths.library_dir(home) / "paper"
    directory.mkdir(parents=True)
    (directory / "script.json").write_text(json.dumps(script), encoding="utf-8")

    with pytest.raises(RuntimeError, match="install the supertonic extra") as exc:
        audio._supertonic()
    assert isinstance(exc.value.__cause__, ImportError)
    assert exc.value.__cause__.name == "supertonic"

    result = runner._render_audio(
        home, "paper", "supertonic", events.Emitter(StringIO(), "run")
    )
    assert result.state == "failed"
    assert result.error == "tts_not_installed"
    assert not paths.voices_dir(home).exists()


def test_supertonic_cache_uses_presets_and_revision(home, monkeypatch):
    directory = paths.library_dir(home) / "paper"
    directory.mkdir(parents=True)
    script = make_script("안녕하세요.", "반갑습니다.")
    (directory / "script.json").write_text(json.dumps(script), encoding="utf-8")
    voices_dir = paths.voices_dir(home)
    voices_dir.mkdir()
    reference = voices_dir / "A.wav"
    cache_dirs = []

    speeds = []

    def capture_render(*args, cache_dir, speed, **kwargs):
        cache_dirs.append(cache_dir)
        speeds.append(speed)
        return AudioResult(0, 2, 0)

    def unexpected_reference(*args):
        pytest.fail("Supertonic asked for reference voices")

    monkeypatch.setattr(audio, "render", capture_render)
    monkeypatch.setattr(audio, "ensure_voices", unexpected_reference)
    emitter = events.Emitter(StringIO(), "run")
    assert (
        runner._render_audio(home, "paper", "supertonic", emitter, speed=1.25).state
        == "done"
    )
    reference.write_bytes(b"custom reference")
    assert runner._render_audio(home, "paper", "supertonic", emitter).state == "done"
    monkeypatch.setattr(audio, "SUPERTONIC_VOICES", {"A": "F1", "B": "M2"})
    assert runner._render_audio(home, "paper", "supertonic", emitter).state == "done"
    monkeypatch.setattr(audio, "SUPERTONIC_REVISION", "another-revision")
    assert runner._render_audio(home, "paper", "supertonic", emitter).state == "done"

    assert cache_dirs[0] == cache_dirs[1]
    assert speeds[:2] == [1.25, 1.0]
    assert len(set(cache_dirs)) == 3


def test_supertonic_uses_korean_presets_and_resamples(
    audio_paths, tmp_path, monkeypatch
):
    np = pytest.importorskip("numpy")
    downloads, loaded, calls = [], [], []

    def download(repo_id, filename, *, revision):
        downloads.append((repo_id, filename, revision))
        return str(tmp_path / "model" / filename)

    def synthesize(text, **kwargs):
        calls.append((text, kwargs))
        return np.full((1, 9600), 0.5), np.array([0.2])

    def load(**kwargs):
        loaded.append(kwargs)
        return SimpleNamespace(
            sample_rate=48_000, get_voice_style=lambda name: name, synthesize=synthesize
        )

    monkeypatch.setitem(sys.modules, "supertonic", SimpleNamespace(TTS=load))
    monkeypatch.setitem(
        sys.modules, "huggingface_hub", SimpleNamespace(hf_hub_download=download)
    )
    script = make_script("안녕하세요.", "반갑습니다.")
    first = render(script, backend="supertonic", convert=write_marker, **audio_paths)
    second = render(script, backend="supertonic", convert=write_marker, **audio_paths)

    assert first == AudioResult(0.898, 2, 2)
    assert second == AudioResult(0.898, 2, 0)
    assert loaded == [
        {
            "model": "supertonic-3",
            "model_dir": tmp_path / "model",
            "auto_download": False,
        }
    ]
    assert len(downloads) == 8
    assert {repo for repo, _, _ in downloads} == {audio.SUPERTONIC_REPO}
    assert {revision for _, _, revision in downloads} == {audio.SUPERTONIC_REVISION}
    assert [name for _, name, _ in downloads if name.startswith("voice_styles/")] == [
        "voice_styles/F2.json",
        "voice_styles/M2.json",
    ]
    assert calls == [
        ("안녕하세요.", {"voice_style": "F2", "lang": "ko", "speed": 1.0}),
        ("반갑습니다.", {"voice_style": "M2", "lang": "ko", "speed": 1.0}),
    ]
    for path in sorted(audio_paths["cache_dir"].glob("*.wav")):
        with wave.open(str(path), "rb") as part:
            assert (part.getnchannels(), part.getsampwidth(), part.getframerate()) == (
                1,
                2,
                24_000,
            )
            assert part.readframes(1) == b"\x00\x40"


@pytest.mark.skipif(
    os.environ.get("PAPERCAST_TTS_SMOKE") != "1",
    reason="requires PAPERCAST_TTS_SMOKE=1",
)
def test_supertonic_smoke(home, audio_paths):
    pytest.importorskip("supertonic")
    script = make_script("안녕하세요, 릴리입니다.", "반갑습니다, 제임스입니다.")
    result = render(script, backend="supertonic", **audio_paths)
    output = audio_paths["out_m4a"]
    timing_path = output.with_name("timings.json")
    timings = json.loads(timing_path.read_text(encoding="utf-8"))
    assert output.stat().st_size > 0
    assert result.lines_new == result.lines_total == len(timings["lines"]) == 2
    assert timings["duration_s"] == round(result.duration_s, 3) > 0
    assert timings == timings_from_cache(script, audio_paths["cache_dir"])
    for index in range(2):
        with wave.open(
            str(audio_paths["cache_dir"] / f"{index:03d}.wav"), "rb"
        ) as part:
            assert (part.getnchannels(), part.getsampwidth(), part.getframerate()) == (
                1,
                2,
                24_000,
            )
            assert any(part.readframes(part.getnframes()))
    print(
        f"Synthetic audio: {result.duration_s:.3f}s, {audio.SUPERTONIC_VOICES}, "
        "24000 Hz mono PCM16, timings.json written"
    )


def test_qwen3_base_passes_lang_code(audio_paths, monkeypatch):
    np = pytest.importorskip("numpy")
    voices = audio_paths["voices_dir"]
    voices.mkdir()
    for speaker in REF_TEXT:
        (voices / f"{speaker}.wav").touch()
    calls = []

    def generate(**kwargs):
        calls.append(kwargs)
        return [SimpleNamespace(audio=np.zeros(SR))]

    tts = SimpleNamespace(load_model=lambda _: SimpleNamespace(generate=generate))
    monkeypatch.setitem(sys.modules, "mlx", SimpleNamespace(core=SimpleNamespace()))
    monkeypatch.setitem(sys.modules, "mlx.core", SimpleNamespace())
    monkeypatch.setitem(
        sys.modules,
        "mlx_audio.utils",
        SimpleNamespace(load_audio=lambda *a, **kw: None),
    )
    monkeypatch.setitem(
        sys.modules, "mlx_audio", SimpleNamespace(tts=SimpleNamespace(utils=tts))
    )
    monkeypatch.setitem(sys.modules, "mlx_audio.tts", SimpleNamespace(utils=tts))
    monkeypatch.setitem(sys.modules, "mlx_audio.tts.utils", tts)
    monkeypatch.setitem(sys.modules, "pyloudnorm", SimpleNamespace())
    monkeypatch.setitem(
        sys.modules, "soundfile", SimpleNamespace(write=lambda *a, **kw: None)
    )

    write_line, _ = _qwen3(voices)
    write_line(voices.parent / "line.wav", {"speaker": "A", "tts_text": "안녕"})

    assert calls == [
        {
            "text": "안녕",
            "ref_audio": str(voices / "A.wav"),
            "ref_text": REF_TEXT["A"],
            "lang_code": "Korean",
        }
    ]


@pytest.mark.parametrize("resume", [False, True])
def test_qwen3_anchors_each_speaker_to_cached_first_line(
    audio_paths, monkeypatch, resume
):
    np = pytest.importorskip("numpy")
    calls, loaded = [], []

    def write(path, samples, sample_rate, **kwargs):
        with wave.open(str(path), "wb") as wav:
            wav.setparams((1, 2, sample_rate, 0, "NONE", "not compressed"))
            wav.writeframes((samples * 32768).astype("<i2").tobytes())

    def read(path, **kwargs):
        with wave.open(str(path), "rb") as wav:
            return (
                np.frombuffer(wav.readframes(wav.getnframes()), dtype="<i2").astype(
                    np.float32
                )
                / 32768,
                wav.getframerate(),
            )

    def load_audio(path, *, sample_rate):
        loaded.append(path)
        samples, actual_rate = read(path)
        assert actual_rate == sample_rate == SR
        return samples

    def generate(**kwargs):
        calls.append(kwargs)
        return [SimpleNamespace(audio=np.full(240, 0.123456 * len(calls)))]

    mx = SimpleNamespace(concatenate=np.concatenate)
    tts = SimpleNamespace(load_model=lambda _: SimpleNamespace(generate=generate))
    monkeypatch.setitem(sys.modules, "mlx", SimpleNamespace(core=mx))
    monkeypatch.setitem(sys.modules, "mlx.core", mx)
    monkeypatch.setitem(
        sys.modules, "mlx_audio", SimpleNamespace(tts=SimpleNamespace(utils=tts))
    )
    monkeypatch.setitem(sys.modules, "mlx_audio.tts", SimpleNamespace(utils=tts))
    monkeypatch.setitem(sys.modules, "mlx_audio.tts.utils", tts)
    monkeypatch.setitem(
        sys.modules, "mlx_audio.utils", SimpleNamespace(load_audio=load_audio)
    )
    monkeypatch.setitem(
        sys.modules, "soundfile", SimpleNamespace(write=write, read=read)
    )
    monkeypatch.setitem(
        sys.modules,
        "pyloudnorm",
        SimpleNamespace(
            Meter=lambda _: SimpleNamespace(integrated_loudness=lambda _: float("inf"))
        ),
    )
    voices = audio_paths["voices_dir"]
    voices.mkdir()
    for speaker, value in (("A", 0.3), ("B", 0.4)):
        write(voices / f"{speaker}.wav", np.full(120, value), SR)
    script = make_script(
        "first A", "first B", "second A", "second B", "third A", "third B"
    )

    def stop(done, total):
        if done == 2:
            raise RuntimeError("stopped")

    if resume:
        with pytest.raises(RuntimeError, match="stopped"):
            render(
                script,
                backend="qwen3",
                progress=stop,
                convert=write_marker,
                **audio_paths,
            )
        assert len(calls) == 2
        assert loaded == []

    result = render(script, backend="qwen3", convert=write_marker, **audio_paths)
    assert result.lines_new == (4 if resume else 6)
    assert [call["text"] for call in calls] == [
        line["tts_text"] for line in script["lines"]
    ]
    for i, speaker in enumerate(("A", "B")):
        assert calls[i]["ref_audio"] == str(voices / f"{speaker}.wav")
        assert calls[i]["ref_text"] == REF_TEXT[speaker]
        first = audio_paths["cache_dir"] / f"{i:03d}.wav"
        expected = np.concatenate((read(voices / f"{speaker}.wav")[0], read(first)[0]))
        for call in (calls[i + 2], calls[i + 4]):
            np.testing.assert_array_equal(call["ref_audio"], expected)
            assert (
                call["ref_text"]
                == REF_TEXT[speaker] + " " + script["lines"][i]["tts_text"]
            )
            assert call["lang_code"] == "Korean"
    assert loaded == [
        str(voices / "A.wav"),
        str(audio_paths["cache_dir"] / "000.wav"),
        str(voices / "B.wav"),
        str(audio_paths["cache_dir"] / "001.wav"),
    ]


@pytest.mark.parametrize("frequency", [110, 175, 185, 250])
def test_median_pitch_detects_fundamental(frequency):
    np = pytest.importorskip("numpy")
    phase = 2 * np.pi * frequency * np.arange(SR) / SR
    tone = 0.3 * np.sin(phase) + 0.2 * np.sin(2 * phase)
    samples = np.r_[np.zeros(SR // 2), tone, np.zeros(SR // 2)]
    assert _median_pitch(samples, SR) == pytest.approx(frequency, rel=0.01)
    assert _median_pitch(np.zeros(SR), SR) == float("inf")


@pytest.mark.parametrize("existing_a", [False, True])
def test_ensure_voices_copies_bundled_without_tts(tmp_path, monkeypatch, existing_a):
    voices = tmp_path / "voices"
    if existing_a:
        voices.mkdir()
        (voices / "A.wav").write_bytes(b"existing reference")
    original_import = builtins.__import__

    def guard_import(name, *args, **kwargs):
        assert name.split(".")[0] not in {"mlx", "mlx_audio", "soundfile"}
        return original_import(name, *args, **kwargs)

    monkeypatch.setattr(builtins, "__import__", guard_import)
    ensure_voices(voices)
    ensure_voices(voices)

    for speaker in REF_TEXT:
        expected = (
            b"existing reference"
            if speaker == "A" and existing_a
            else (BUNDLED_VOICES / f"{speaker}.wav").read_bytes()
        )
        assert (voices / f"{speaker}.wav").read_bytes() == expected
    assert sorted(path.name for path in voices.iterdir()) == ["A.wav", "B.wav"]


def test_bundled_copy_preserves_concurrently_published_voice(tmp_path, monkeypatch):
    original_link = Path.hardlink_to

    def publish_first(path, target):
        path.write_bytes(b"concurrent reference")
        original_link(path, target)

    monkeypatch.setattr(Path, "hardlink_to", publish_first)
    ensure_voices(tmp_path)

    for speaker in REF_TEXT:
        assert (tmp_path / f"{speaker}.wav").read_bytes() == b"concurrent reference"
    assert sorted(path.name for path in tmp_path.iterdir()) == ["A.wav", "B.wav"]


@pytest.mark.parametrize("speaker", ["A", "B"])
def test_bundled_voices_are_pcm16_mono_24khz(speaker):
    with wave.open(str(BUNDLED_VOICES / f"{speaker}.wav"), "rb") as wav:
        assert wav.getnchannels() == 1
        assert wav.getsampwidth() == 2
        assert wav.getframerate() == SR
        assert wav.getcomptype() == "NONE"
        assert wav.getnframes() > 0


@pytest.mark.parametrize("pitches", [(250, 110), (250,) * 8])
def test_b_reference_retries_and_only_publishes_low_pitch(
    tmp_path, monkeypatch, pitches
):
    monkeypatch.setattr(audio, "BUNDLED_VOICES", tmp_path / "no-bundled-voices")
    np = pytest.importorskip("numpy")
    existing = tmp_path / "A.wav"
    existing.write_bytes(b"existing reference")
    calls = []
    written = []

    def generate_voice_design(*, text, language, instruct):
        pitch = pitches[len(calls)]
        calls.append(text)
        return [
            SimpleNamespace(audio=0.2 * np.sin(2 * np.pi * pitch * np.arange(SR) / SR))
        ]

    def write(path, samples, sample_rate):
        written.append(_median_pitch(samples, sample_rate))
        path.write_bytes(b"new reference")

    design = SimpleNamespace(generate_voice_design=generate_voice_design)
    tts = SimpleNamespace(load_model=lambda _: design)
    monkeypatch.setitem(
        sys.modules, "mlx_audio", SimpleNamespace(tts=SimpleNamespace(utils=tts))
    )
    monkeypatch.setitem(sys.modules, "mlx_audio.tts", SimpleNamespace(utils=tts))
    monkeypatch.setitem(sys.modules, "mlx_audio.tts.utils", tts)
    monkeypatch.setitem(sys.modules, "soundfile", SimpleNamespace(write=write))

    if pitches[-1] < 180:
        ensure_voices(tmp_path)
        ensure_voices(tmp_path)
        assert (tmp_path / "B.wav").read_bytes() == b"new reference"
        assert written == [pytest.approx(110, rel=0.01)]
    else:
        with pytest.raises(RuntimeError, match="below 180 Hz in 8 attempts"):
            ensure_voices(tmp_path)
        assert not (tmp_path / "B.wav").exists()
        assert not written
    assert calls == [REF_TEXT["B"]] * len(pitches)
    assert existing.read_bytes() == b"existing reference"


def test_fake_reports_missing_converter(audio_paths, monkeypatch):
    monkeypatch.setenv("PATH", "")
    with pytest.raises(
        RuntimeError, match="M4A conversion requires afconvert or ffmpeg"
    ):
        render(make_script("가"), backend="fake", **audio_paths)
    assert not audio_paths["out_m4a"].exists()


def test_sentence_pause_is_inserted_between_sentences_of_one_line(tmp_path):
    from papercast.stages.audio import _pause_between_sentences

    def one_second(path, line, anchor=None):
        with audio._pcm_wav(path) as wav:
            wav.writeframes(bytes(24_000 * 2))

    out = tmp_path / "line.wav"
    line = {"speaker": "A", "tts_text": "첫째 문장이에요. 둘째 문장이에요."}
    _pause_between_sentences(one_second)(out, line)
    with wave.open(str(out), "rb") as wav:
        # 2 s of speech plus 400 ms + 20 ms per char of "첫째 문장이에요."
        assert wav.getnframes() == 48_000 + 24_000 * (400 + 20 * 9) // 1000
