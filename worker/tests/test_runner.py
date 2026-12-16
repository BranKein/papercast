import json
import os
import shutil
import subprocess
from contextlib import closing
from hashlib import sha256
from io import StringIO

import pytest
from test_fetcher import PDF, TEXT, fake_poppler
from test_stage_review import BAD, LOW, RESET, VALID
from test_stage_script import EDITOR, WRITER, draft, encode, stages
from test_stages_audio import make_script, write_marker

from papercast import db, events, fetcher, paths, queue, runner
from papercast.config import AudioConfig, Config, EngineConfig
from papercast.engines.fake import FakeEngine
from papercast.stages import audio


@pytest.fixture
def connection(home):
    with closing(db.connect(paths.db_path(home))) as connection:
        yield connection


@pytest.fixture
def config():
    return Config(
        engines=dict.fromkeys(Config().engines, EngineConfig("fake", "fake", "test")),
        audio=AudioConfig(backend="fake"),
    )


@pytest.fixture
def engine():
    answer = encode(draft())
    return FakeEngine(
        {"review": VALID, WRITER: answer, EDITOR: answer}, model_used="test-actual"
    )


def add(connection, home, ref, *, target="review", tier=1):
    item, _ = queue.add(connection, home, ref, target=target, tier=tier, note=None)
    return item["id"]


def local(connection, home, name="", *, target="review", with_text=True):
    pdf = home / f"paper-{name}.pdf"
    pdf.write_bytes(PDF + name.encode())
    item = add(connection, home, str(pdf), target=target)
    if with_text:
        (paths.library_dir(home) / item / "paper.txt").write_text(
            TEXT, encoding="utf-8"
        )
    return item


def run(connection, home, config, engine, *items, **kwargs):
    stream = StringIO()
    options = {
        "installed": lambda _: True,
        "read_usage": lambda _: None,
        "get_engine": lambda _: engine,
        "sleep": lambda _: pytest.fail("Unexpected retry"),
        **kwargs,
    }
    result = runner.execute(
        connection,
        home,
        config,
        items,
        emitter=events.Emitter(stream, "run"),
        **options,
    )
    return result, [json.loads(line) for line in stream.getvalue().splitlines()]


def stage_results(connection, item):
    return json.loads(queue.get_row(connection, item)["stages"])


def test_backfill_timings_recreates_original(connection, home, rendered_episode):
    timings = rendered_episode() / "timings.json"
    original = timings.read_bytes()
    timings.unlink()

    assert runner.backfill_timings(connection, home) == {"written": 1, "skipped": 0}
    assert timings.read_bytes() == original


@pytest.mark.parametrize("issue", ["missing_cache", "incomplete_cache", "size", "json"])
def test_backfill_timings_skips_bad_episode_and_continues(
    connection, home, rendered_episode, issue
):
    invalid = rendered_episode()
    if issue == "missing_cache":
        shutil.rmtree(invalid / "audio_cache")
    elif issue == "incomplete_cache":
        (invalid / "audio_cache" / "legacy" / "001.wav").unlink()
    elif issue == "size":
        (invalid / "episode.m4a").write_bytes(b"too small")
    else:
        (invalid / "script.json").write_bytes(b"{")
    valid = rendered_episode("2611.00002")
    for directory in (invalid, valid):
        (directory / "timings.json").unlink()

    assert runner.backfill_timings(connection, home) == {"written": 1, "skipped": 1}
    assert not (invalid / "timings.json").exists()
    assert (valid / "timings.json").is_file()


def test_backfill_timings_preserves_existing_file(connection, home, rendered_episode):
    timings = rendered_episode() / "timings.json"
    original = timings.read_bytes()
    os.utime(timings, (1, 1))
    mtime = timings.stat().st_mtime_ns

    assert runner.backfill_timings(connection, home) == {"written": 0, "skipped": 0}
    assert timings.read_bytes() == original
    assert timings.stat().st_mtime_ns == mtime


def test_backfill_timings_enriches_legacy_without_recalculating(
    connection, home, rendered_episode
):
    directory = rendered_episode()
    path = directory / "timings.json"
    expected = json.loads(path.read_bytes())
    expected["duration_s"] = 9.876
    expected["lines"][0].update(start_s=0.123456, end_s=4.56789)
    expected["lines"][1].update(start_s=5.6789, end_s=9.876)
    legacy = {
        **expected,
        "lines": [
            {
                key: value
                for key, value in line.items()
                if key not in ("speaker", "text")
            }
            for line in expected["lines"]
        ],
    }
    path.write_text(json.dumps(legacy), encoding="utf-8")
    shutil.rmtree(directory / "audio_cache")
    (directory / "episode.m4a").unlink()

    assert runner.backfill_timings(connection, home) == {"written": 1, "skipped": 0}
    assert json.loads(path.read_bytes()) == expected
    assert runner.backfill_timings(connection, home) == {"written": 0, "skipped": 0}


@pytest.mark.parametrize(
    "issue",
    [
        "line_count",
        "timings_json",
        "script_json",
        "missing_script",
        "timing_line",
        "script_text",
    ],
)
def test_backfill_timings_preserves_bad_legacy_files(
    connection, home, rendered_episode, issue
):
    directory = rendered_episode()
    path = directory / "timings.json"
    legacy = json.loads(path.read_bytes())
    for line in legacy["lines"]:
        del line["speaker"], line["text"]
    script_path = directory / "script.json"
    if issue == "line_count":
        legacy["lines"].pop()
    elif issue == "timing_line":
        del legacy["lines"][0]["end_s"]
    elif issue == "script_json":
        script_path.write_bytes(b"{")
    elif issue == "missing_script":
        script_path.unlink()
    elif issue == "script_text":
        script = json.loads(script_path.read_bytes())
        script["lines"][0]["text"] = None
        script_path.write_text(json.dumps(script), encoding="utf-8")
    path.write_bytes(b"{" if issue == "timings_json" else json.dumps(legacy).encode())
    original = path.read_bytes()
    os.utime(path, (1, 1))
    mtime = path.stat().st_mtime_ns

    assert runner.backfill_timings(connection, home) == {"written": 0, "skipped": 1}
    assert path.read_bytes() == original
    assert path.stat().st_mtime_ns == mtime


def test_backfill_timings_uses_newest_complete_cache(
    connection, home, rendered_episode
):
    directory = rendered_episode()
    timings = directory / "timings.json"
    original = json.loads(timings.read_bytes())
    timings.unlink()
    old = directory / "audio_cache" / "legacy"
    newer = old.with_name("newer")
    newer.mkdir()
    shutil.copyfile(old / "000.wav", newer / "001.wav")
    shutil.copyfile(old / "001.wav", newer / "000.wav")
    incomplete = old.with_name("incomplete")
    incomplete.mkdir()
    shutil.copyfile(old / "000.wav", incomplete / "000.wav")
    for mtime, cache in enumerate((old, newer, incomplete), start=1):
        os.utime(cache, (mtime, mtime))

    assert runner.backfill_timings(connection, home) == {"written": 1, "skipped": 0}
    recovered = json.loads(timings.read_bytes())
    assert recovered["duration_s"] == original["duration_s"]
    assert recovered["lines"][0]["end_s"] == 0.4
    assert recovered != original


def test_local_pdf_runs_remaining_stages_and_emits_events(
    connection, home, config, engine, monkeypatch
):
    item = local(connection, home, target="audio", with_text=False)
    directory = paths.library_dir(home) / item
    extract = fetcher.extract_text
    monkeypatch.setattr(
        fetcher,
        "extract_text",
        lambda item, home: extract(item, home, run=fake_poppler(pages=1)),
    )
    render = audio.render

    def convert(wav, m4a):
        assert wav.stat().st_size > 44
        m4a.write_bytes(b"converted")

    # render's default converter was bound at definition time.
    monkeypatch.setattr(
        audio,
        "render",
        lambda *args, **kwargs: render(*args, **kwargs, convert=convert),
    )

    result, emitted = run(connection, home, config, engine, item)

    assert result == runner.RunResult(
        0,
        {"items_started": 1, "stages_done": 3, "stages_failed": 0, "stopped": None},
        [
            {
                "item": item,
                "stages_done": ["review", "script", "audio"],
                "status": "ready",
            }
        ],
        None,
    )
    assert stages(engine) == ["review", WRITER, EDITOR]
    assert {stage["state"] for stage in stage_results(connection, item).values()} == {
        "done"
    }
    assert (directory / "paper.txt").read_text(encoding="utf-8") == TEXT
    assert (directory / "episode.m4a").read_bytes() == b"converted"
    fingerprint = sha256(
        (directory / "script.json").read_bytes() + b"fake"
    ).hexdigest()[:16]
    assert (directory / "audio_cache" / fingerprint / "000.wav").is_file()
    assert paths.voices_dir(home) == home / "voices"

    assert all(event["v"] == 1 and event["run_id"] == "run" for event in emitted)
    assert all(event["ts"].endswith("Z") and event["item"] == item for event in emitted)
    payloads = [
        {k: v for k, v in event.items() if k not in {"v", "ts", "run_id", "item"}}
        for event in emitted
    ]
    progress = [event["pct"] for event in payloads if "pct" in event]
    assert progress and progress[-1] <= 100
    assert all(later - earlier >= 5 for earlier, later in zip([0, *progress], progress))
    main = [event for event in payloads if "pct" not in event]
    assert main[0] == {"event": "item", "state": "started"}
    assert main[-1] == {"event": "item", "state": "finished", "status": "ready"}
    for start, end, stage in zip(
        main[1:-1:2], main[2:-1:2], ("review", "script", "audio"), strict=True
    ):
        assert start == {"event": "stage", "stage": stage, "state": "running"}
        assert end.pop("elapsed_s") >= 0
        assert end == {
            "event": "stage",
            "stage": stage,
            "state": "done",
            "engine": None if stage == "audio" else "fake",
            "model": None if stage == "audio" else "test",
            "model_used": None if stage == "audio" else "test-actual",
            "fallback_used": False,
        }


def test_audio_cache_reuses_first_run_and_invalidates_input_changes(
    connection, home, monkeypatch
):
    item = local(connection, home, target="audio")
    script_path = paths.library_dir(home) / item / "script.json"
    script = make_script("안녕", "반가워")
    script_path.write_text(encode(script), encoding="utf-8")
    lines_new = []
    render = audio.render

    def ensure_voices(voices_dir):
        voices_dir.mkdir(exist_ok=True)
        for voice in ("A.wav", "B.wav"):
            path = voices_dir / voice
            if not path.exists():
                path.write_bytes(b"initial voice")

    def capture_render(*args, **kwargs):
        result = render(*args, **kwargs, convert=write_marker)
        lines_new.append(result.lines_new)
        return result

    monkeypatch.setattr(audio, "ensure_voices", ensure_voices)
    monkeypatch.setattr(audio, "_qwen3", lambda _: (audio._write_fake_line, None))
    monkeypatch.setattr(audio, "render", capture_render)
    emitter = events.Emitter(StringIO(), "run")

    ensure_voices(paths.voices_dir(home))
    legacy = sha256(script_path.read_bytes() + b"qwen3")
    legacy.update(json.dumps(audio.BASE_SETTINGS, sort_keys=True).encode())
    for speaker in (b"A", b"B"):
        legacy.update(speaker + sha256(b"initial voice").digest())
    legacy_cache = script_path.parent / "audio_cache" / legacy.hexdigest()[:16]
    legacy_cache.mkdir(parents=True)
    (legacy_cache / "000.wav").write_bytes(b"old audio")

    for voice in (None, None, "A.wav", "B.wav", None):
        if voice:
            (paths.voices_dir(home) / voice).write_bytes(b"updated voice")
        assert runner._render_audio(home, item, "qwen3", emitter).state == "done"
    script["lines"][0]["tts_text"] += " 바뀐 대본."
    script_path.write_text(encode(script), encoding="utf-8")
    assert runner._render_audio(home, item, "qwen3", emitter).state == "done"
    monkeypatch.setattr(audio, "BASE_SETTINGS", {"lang_code": "auto"})
    assert runner._render_audio(home, item, "qwen3", emitter).state == "done"
    assert runner._render_audio(home, item, "qwen3", emitter).state == "done"
    monkeypatch.setattr(audio, "REFERENCE_STRATEGY", "another-reference-strategy")
    assert runner._render_audio(home, item, "qwen3", emitter).state == "done"
    assert runner._render_audio(home, item, "qwen3", emitter).state == "done"

    count = len(script["lines"])
    assert lines_new == [count, 0, count, count, 0, count, count, 0, count, 0]


@pytest.mark.parametrize("duration_s", [1500.0, 1800.0, 1801.0])
def test_audio_duration_warning(
    connection, home, config, engine, monkeypatch, duration_s
):
    item = local(connection, home, target="audio")
    for stage in ("review", "script"):
        queue.set_stage_result(connection, item, stage, state="done")
    (paths.library_dir(home) / item / "script.json").write_text(
        encode(draft()), encoding="utf-8"
    )
    monkeypatch.setattr(
        audio, "render", lambda *args, **kwargs: audio.AudioResult(duration_s, 10, 10)
    )

    result, emitted = run(connection, home, config, engine, item)

    assert result.exit_code == 0
    assert result.items == [{"item": item, "stages_done": ["audio"], "status": "ready"}]
    assert stage_results(connection, item)["audio"]["state"] == "done"
    warnings = [event for event in emitted if event["event"] == "warning"]
    assert [(e["code"], e["message"], e["item"]) for e in warnings] == (
        [("episode_long", "episode_long", item)] if duration_s > 1800 else []
    )


def test_until_overrides_target_and_skips_done_stages(connection, home, config, engine):
    item = local(connection, home)
    result, emitted = run(connection, home, config, engine, item, until="fetch")
    assert result.items == [{"item": item, "stages_done": [], "status": "in_progress"}]
    assert not engine.calls
    assert [event["event"] for event in emitted] == ["item", "item"]

    queue.set_stage_result(connection, item, "review", state="running")
    run(connection, home, config, engine, item)
    result, emitted = run(connection, home, config, engine, item, until="script")
    assert stages(engine) == ["review", WRITER, EDITOR]
    assert result.items == [
        {"item": item, "stages_done": ["script"], "status": "ready"}
    ]
    assert {event["stage"] for event in emitted if event["event"] == "stage"} == {
        "script"
    }
    assert queue.get_row(connection, item)["target"] == "review"
    assert stage_results(connection, item)["audio"]["state"] == "pending"
    with pytest.raises(ValueError, match="Invalid pipeline stage"):
        run(connection, home, config, engine, until="")


@pytest.mark.parametrize(
    ("initial", "changed", "until", "completed"),
    [
        ("audio", "review", None, ["review"]),
        ("review", "script", None, ["review", "script"]),
        ("audio", "review", "script", ["review", "script"]),
        ("review", "script", "review", ["review"]),
    ],
)
def test_target_changes_take_effect_after_the_running_stage(
    connection, home, config, initial, changed, until, completed
):
    item = local(connection, home, target=initial)

    def respond(request):
        if request.stage == "review":
            with closing(db.connect(paths.db_path(home))) as editor:
                assert stage_results(editor, item)["review"]["state"] == "running"
                queue.set_target(editor, item, changed)
            return VALID
        return encode(draft())

    engine = FakeEngine(respond)
    result, emitted = run(connection, home, config, engine, item, until=until)

    status = "in_progress" if changed == "script" and until == "review" else "ready"
    assert result.exit_code == 0
    assert result.summary["stages_done"] == len(completed)
    assert result.items == [{"item": item, "stages_done": completed, "status": status}]
    assert [
        event["stage"]
        for event in emitted
        if event["event"] == "stage" and event["state"] == "running"
    ] == completed
    assert emitted[-1]["event"] == "item"
    assert emitted[-1]["state"] == "finished"
    assert emitted[-1]["status"] == status


def test_quota_blocks_only_the_stage_and_emits_first_stop(
    connection, home, config, engine
):
    failed = local(connection, home, "failed", target="audio")
    blocked = local(connection, home, "blocked", target="script")
    still_pending = local(connection, home, "pending", target="script")
    ready_for_script = local(connection, home, "script", target="script")
    other_blocked = local(connection, home, "other", target="script")
    for item in (failed, ready_for_script, other_blocked):
        queue.set_stage_result(connection, item, "review", state="done")
        (paths.library_dir(home) / item / "review.md").write_text(
            VALID, encoding="utf-8"
        )
    queue.set_stage_result(connection, failed, "script", state="done")
    config.engines["review"] = EngineConfig("claude", "")
    config.engines[WRITER] = EngineConfig("codex", "")
    usage = iter([LOW, None, LOW])

    result, emitted = run(
        connection,
        home,
        config,
        engine,
        failed,
        blocked,
        still_pending,
        ready_for_script,
        other_blocked,
        read_usage=lambda _: next(usage),
    )

    assert result.exit_code == 5
    assert result.summary["stages_failed"] == 1
    assert (
        result.summary["stopped"]
        == result.stopped
        == {
            "reason": "usage_low",
            "engine": "claude",
            "remaining_pct": None,
            "threshold_pct": 15,
            "resets_at": RESET,
        }
    )
    quota_events = [event for event in emitted if event["event"] == "stopped"]
    assert len(quota_events) == 1
    assert {key: quota_events[0][key] for key in result.stopped} == result.stopped
    assert stages(engine) == [WRITER, EDITOR]
    assert stage_results(connection, blocked)["review"]["state"] == "pending"
    assert stage_results(connection, still_pending)["review"]["state"] == "pending"
    assert stage_results(connection, ready_for_script)["script"]["state"] == "done"
    assert stage_results(connection, other_blocked)["script"]["state"] == "pending"
    assert stage_results(connection, failed)["audio"]["error"] == "script_missing"
    warnings = [event for event in emitted if event["event"] == "warning"]
    assert [(e["code"], e["message"], e["item"]) for e in warnings] == [
        ("usage_unknown", "usage_unknown", ready_for_script)
    ]


def test_quota_requeues_item_at_front_for_next_run(connection, home, config, engine):
    first = add(connection, home, "2611.00001", tier=0)
    deferred = local(connection, home)
    config.engines["review"] = EngineConfig("claude", "")
    queue.set_stage_result(connection, deferred, "review", state="failed")
    queue.set_stage_result(connection, deferred, "review", state="pending")

    result, emitted = run(
        connection, home, config, engine, deferred, read_usage=lambda _: LOW
    )

    assert result.exit_code == 5
    review = stage_results(connection, deferred)["review"]
    assert review["state"] == "pending"
    assert review["attempts"] == 1
    assert review["error"] == "usage_low"
    assert review["resets_at"] == RESET
    assert [e["state"] for e in emitted if e.get("stage") == "review"] == [
        "running",
        "pending",
    ]
    assert runner.select_items(connection, config, max_items=2) == [deferred, first]


def test_editor_quota_stop_identifies_editor_engine(connection, home, config, engine):
    item = local(connection, home, target="script")
    config.engines[EDITOR] = EngineConfig("codex", "")

    result, emitted = run(
        connection,
        home,
        config,
        engine,
        item,
        read_usage=lambda name: LOW if name == "codex" else None,
    )

    assert result.exit_code == 5
    stopped = next(event for event in emitted if event["event"] == "stopped")
    assert (stopped["engine"], stopped["reason"], stopped["resets_at"]) == (
        "codex",
        "usage_low",
        RESET,
    )
    script = stage_results(connection, item)["script"]
    assert script["state"] == "pending"
    assert script["models"][WRITER]["engine"] == "fake"


@pytest.mark.parametrize("kind", ["timeout", "error"])
def test_engine_errors_retry_twice(connection, home, config, kind):
    item = local(connection, home)
    engine = FakeEngine(kind=kind)
    delays = []

    result, emitted = run(connection, home, config, engine, item, sleep=delays.append)

    assert stages(engine) == ["review"] * 3
    assert delays == [30, 120]
    assert result.exit_code == result.summary["stages_failed"] == 1
    assert stage_results(connection, item)["review"]["error"] == kind
    assert [event["state"] for event in emitted if event["event"] == "stage"] == [
        "running",
        "failed",
    ]


def test_validation_failure_has_no_runner_retry(connection, home, config):
    item = local(connection, home)
    engine = FakeEngine({"review": BAD})
    result, emitted = run(connection, home, config, engine, item)

    assert result.exit_code == 1
    assert stages(engine) == ["review", "review"]
    assert stage_results(connection, item)["review"]["error"].startswith(
        "check_failed:"
    )
    assert BAD not in json.dumps(emitted)


def test_engine_reported_limit_emits_limit_reached(connection, home, config):
    item = local(connection, home)
    result, emitted = run(
        connection, home, config, FakeEngine(kind="limit_reached"), item
    )
    assert result.exit_code == 5
    assert result.stopped["reason"] == "limit_reached"
    assert {event["reason"] for event in emitted if event["event"] == "stopped"} == {
        "limit_reached"
    }


def test_stop_before_stage(connection, home, config, engine):
    item = local(connection, home)
    result, emitted = run(
        connection, home, config, engine, item, should_stop=lambda: True
    )
    assert result.exit_code == 0
    assert result.summary["stopped"] == "user"
    assert stage_results(connection, item)["review"]["state"] == "pending"
    assert not emitted
    assert not engine.calls


def test_stop_during_backoff_leaves_stage_runnable(connection, home, config):
    item = local(connection, home)
    engine = FakeEngine(kind="timeout")
    delays = []

    result, emitted = run(
        connection,
        home,
        config,
        engine,
        item,
        sleep=delays.append,
        should_stop=lambda: bool(delays),
    )
    assert delays == [30]
    assert len(engine.calls) == 1
    assert result.exit_code == result.summary["stages_failed"] == 0
    assert result.summary["stopped"] == "user"
    assert stage_results(connection, item)["review"]["state"] == "pending"
    assert [event["state"] for event in emitted if event["event"] == "stage"] == [
        "running",
        "pending",
    ]


def test_stop_while_engine_runs_leaves_stage_pending(connection, home, config):
    item = local(connection, home)
    engine = FakeEngine(kind="cancelled")

    result, _ = run(
        connection,
        home,
        config,
        engine,
        item,
        should_stop=lambda: bool(engine.calls),
    )

    assert len(engine.calls) == 1
    assert result.exit_code == result.summary["stages_failed"] == 0
    assert result.summary["stopped"] == "user"
    assert stage_results(connection, item)["review"]["state"] == "pending"


def test_failed_extraction_keeps_fetch_done(
    connection, home, config, engine, monkeypatch
):
    item = local(connection, home, with_text=False)
    extract = fetcher.extract_text
    monkeypatch.setattr(
        fetcher,
        "extract_text",
        lambda item, home: extract(item, home, run=fake_poppler(text="", pages=1)),
    )
    result, _ = run(connection, home, config, engine, item)
    assert result.exit_code == 1
    saved = stage_results(connection, item)
    assert saved["fetch"]["state"] == "done"
    assert saved["review"]["state"] == "failed"
    assert saved["review"]["error"] == "no_text"
    assert not engine.calls


def test_extraction_failure_preserves_existing_text(connection, home):
    item = local(connection, home)
    prior = paths.library_dir(home) / item / "paper.txt"

    result = fetcher.extract_text(item, home, run=fake_poppler(text="", pages=1))

    assert result == fetcher.FetchResult("failed", error="no_text")
    assert prior.read_text(encoding="utf-8") == TEXT


@pytest.mark.parametrize(
    ("error", "code"),
    [
        (ImportError("private TTS import"), "tts_not_installed"),
        (FileNotFoundError("private voice path"), "audio_error"),
        (RuntimeError("private pitch result"), "audio_error"),
        (subprocess.CalledProcessError(1, ["private command"]), "audio_error"),
    ],
)
def test_audio_failures_use_safe_codes(
    connection, home, config, engine, monkeypatch, error, code
):
    item = local(connection, home, target="audio")
    directory = paths.library_dir(home) / item
    (directory / "script.json").write_text("{}", encoding="utf-8")
    for stage in ("review", "script"):
        queue.set_stage_result(connection, item, stage, state="done")

    def fail_render(*args, **kwargs):
        raise error

    monkeypatch.setattr(audio, "render", fail_render)
    result, emitted = run(connection, home, config, engine, item)
    assert result.exit_code == 1
    assert stage_results(connection, item)["audio"]["error"] == code
    assert "private" not in json.dumps(emitted)


def test_missing_pdf_fails_fetch_and_continues_to_next_item(
    connection, home, config, engine, monkeypatch
):
    missing = add(connection, home, "10.1234/closed")
    next_item = local(connection, home)

    def fetch(item, root):
        assert root == home
        assert item["id"] == missing
        assert item["stages"]["fetch"]["state"] == "running"
        return fetcher.FetchResult("failed", error="pdf_required")

    monkeypatch.setattr(fetcher, "fetch", fetch)
    result, emitted = run(connection, home, config, engine, missing, next_item)
    assert result.exit_code == result.summary["stages_failed"] == 1
    assert [item["status"] for item in result.items] == ["failed", "ready"]
    assert stage_results(connection, missing)["fetch"] == {
        "state": "failed",
        "error": "pdf_required",
        "attempts": 1,
    }
    assert [e["state"] for e in emitted if e.get("stage") == "fetch"] == [
        "running",
        "failed",
    ]


def test_select_items_orders_and_filters_before_limiting(connection, home, config):
    quota = add(connection, home, "2611.00001", tier=2)
    queued = add(connection, home, "2611.00002", tier=1)
    running = add(connection, home, "2611.00003", tier=1)
    failed = add(connection, home, "2611.00004", tier=0)
    missing_pdf = add(connection, home, "2611.00005", tier=0)
    done = local(connection, home)
    queue.set_stage_result(connection, quota, "review", state="pending")
    queue.set_stage_result(connection, running, "review", state="running")
    queue.set_stage_result(connection, failed, "review", state="failed")
    queue.set_stage_result(
        connection, missing_pdf, "fetch", state="failed", error="pdf_required"
    )
    queue.set_stage_result(connection, done, "review", state="done")
    queue.set_stage_result(connection, queued, "audio", state="failed")

    assert runner.select_items(connection, config, max_items=0) == []
    assert runner.select_items(connection, config, max_items=2) == [queued, running]
    assert runner.select_items(connection, config, max_items=20) == [
        queued,
        running,
        quota,
    ]


def test_with_override_swaps_conflicting_fallback_and_clears_model():
    config = Config()
    config.engines["review"] = EngineConfig(
        "claude", "codex", "old-model", "old-fallback-model"
    )
    changed = runner.with_override(config, "review", {"engine": "codex", "model": None})

    assert changed.engines["review"] == EngineConfig("codex", "claude")
    assert config.engines["review"] == EngineConfig(
        "claude", "codex", "old-model", "old-fallback-model"
    )


@pytest.mark.parametrize("model", ["new-model", ""])
def test_with_override_applies_model_to_all_script_parts(config, model):
    changed = runner.with_override(config, "script", {"engine": None, "model": model})

    assert changed.engines["review"] == config.engines["review"]
    for part in ("script_writer", "script_editor"):
        assert changed.engines[part] == EngineConfig("fake", "fake", model)
        assert config.engines[part].model == "test"


def test_runner_uses_stage_override(connection, home, engine):
    item = local(connection, home)
    original = FakeEngine(kind="error")
    override = {"engine": "fake", "model": "new-model"}
    with connection:
        records = stage_results(connection, item)
        records["review"]["override"] = override
        connection.execute(
            "UPDATE items SET stages = ? WHERE id = ?", (json.dumps(records), item)
        )

    result, _ = run(
        connection,
        home,
        Config(),
        engine,
        item,
        get_engine={"claude": original, "fake": engine}.__getitem__,
    )

    assert result.exit_code == 0
    review = stage_results(connection, item)["review"]
    assert review["state"] == "done"
    assert review["engine"] == "fake"
    assert review["model"] == "new-model"
    assert review["override"] == override


def test_stage_override_survives_state_changes_and_retries(connection, home):
    item = local(connection, home)
    override = {"engine": None, "model": ""}
    with connection:
        records = stage_results(connection, item)
        records["review"]["override"] = override
        connection.execute(
            "UPDATE items SET stages = ? WHERE id = ?", (json.dumps(records), item)
        )

    for state in ("running", "done", "pending", "failed"):
        queue.set_stage_result(connection, item, "review", state=state)
        assert stage_results(connection, item)["review"]["override"] == override

    queue.retry(connection, item, "review")
    assert stage_results(connection, item)["review"] == {
        "state": "pending",
        "attempts": 0,
        "override": override,
    }
    queue.set_stage_result(connection, item, "review", state="running")
    assert queue.reset_running(connection) == 1
    assert stage_results(connection, item)["review"] == {
        "state": "pending",
        "attempts": 0,
        "override": override,
    }


def test_runner_leaves_stage_pending_if_prerequisite_is_remade(
    connection, home, config, engine, monkeypatch
):
    item = local(connection, home, target="script")
    queue.set_stage_result(connection, item, "review", state="done")
    set_stage_result = queue.set_stage_result

    def remake_before_claim(connection, item, stage, **kwargs):
        assert stage == "script"
        queue.remake(connection, item, "review", {})
        return set_stage_result(connection, item, stage, **kwargs)

    monkeypatch.setattr(queue, "set_stage_result", remake_before_claim)
    result, _ = run(connection, home, config, engine, item)

    assert result.items[0]["stages_done"] == []
    assert stage_results(connection, item)["script"]["state"] == "pending"
