"""Run the remaining pipeline stages for items in the local queue."""

import json
import subprocess
import time
import traceback
from collections.abc import Callable, Iterable
from dataclasses import dataclass, replace
from hashlib import sha256
from pathlib import Path
from sqlite3 import Connection

from papercast import events, fetcher, paths, queue, runlog
from papercast.config import Config
from papercast.engines import registry
from papercast.engines.base import Engine
from papercast.engines.usage import Usage
from papercast.stages import StageOutcome, audio, review, script

_TEXT_STAGES = {"review": review, "script": script}
_RUNNABLE_STATES = {"pending", "running", "waiting_quota"}
LONG_EPISODE_S = 1800


@dataclass
class RunResult:
    exit_code: int
    summary: dict
    items: list[dict]
    stopped: dict | None


def select_items(
    connection: Connection, config: Config, *, max_items: int
) -> list[str]:
    """Select still-runnable items in the same order as the queue."""
    if max_items <= 0:
        return []
    selected = []
    for row in connection.execute(
        "SELECT id, target, stages FROM items ORDER BY tier, position, id"
    ):
        stages = queue._stages(row)
        states = {
            stages[stage]["state"]
            for stage in queue.STAGES[: queue.STAGES.index(row["target"]) + 1]
        }
        if states & _RUNNABLE_STATES and not states & {"failed", "needs_pdf"}:
            selected.append(row["id"])
            if len(selected) == max_items:
                break
    return selected


def backfill_timings(connection: Connection, home: Path) -> dict[str, int]:
    counts = {"written": 0, "skipped": 0}
    for row in connection.execute("SELECT id, stages FROM items"):
        try:
            if queue._stages(row)["audio"]["state"] != "done":
                continue
            directory = queue._writable_item_dir(home, row["id"])
            output = directory / "timings.json"
            episode = directory / "episode.m4a"
            script_path = directory / "script.json"
            if output.is_symlink():
                continue
            if output.exists():
                timings = json.loads(output.read_bytes())
                if not isinstance(timings["lines"], list):
                    raise TypeError("Timing lines must be an array")
                if all("text" in line for line in timings["lines"]):
                    continue
                if any("text" in line for line in timings["lines"]):
                    raise ValueError("Timing lines have inconsistent text fields")
                parsed_script = json.loads(script_path.read_bytes())
                timings = audio.with_script_text(timings, parsed_script["lines"])
            else:
                if not episode.is_file() or not script_path.is_file():
                    continue

                parsed_script = json.loads(script_path.read_bytes())
                filenames = [f"{i:03d}.wav" for i in range(len(parsed_script["lines"]))]
                complete_caches = (
                    cache
                    for cache in (directory / "audio_cache").glob("*/")
                    if all((cache / name).is_file() for name in filenames)
                )
                cache = max(
                    complete_caches,
                    key=lambda path: path.stat().st_mtime_ns,
                    default=None,
                )
                if cache is None:
                    counts["skipped"] += 1
                    continue

                timings = audio.timings_from_cache(parsed_script, cache)
                duration = timings["duration_s"]
                # shortcut: Estimate duration from 64 kbps AAC size, decode the M4A if more precision is needed.
                estimated = episode.stat().st_size / 8000
                if duration <= 0 or abs(estimated - duration) / duration > 0.15:
                    counts["skipped"] += 1
                    continue
            audio.write_timings(output, timings)
        except (
            ValueError,
            OSError,
            KeyError,
            TypeError,
            AttributeError,
            OverflowError,
        ):
            counts["skipped"] += 1
        else:
            counts["written"] += 1
    return counts


def _render_audio(
    home: Path,
    item_id: str,
    backend: str,
    emitter: events.Emitter,
    *,
    speed: float = 1.0,
) -> StageOutcome:
    last_pct = 0

    def progress(done: int, total: int) -> None:
        nonlocal last_pct
        pct = 100 * done // total
        if pct - last_pct >= 5:
            emitter.emit(
                events.STAGE, item=item_id, stage="audio", state="running", pct=pct
            )
            last_pct = pct

    try:
        directory = queue._writable_item_dir(home, item_id)
        try:
            script_bytes = (directory / "script.json").read_bytes()
        except FileNotFoundError:
            return StageOutcome("failed", error="script_missing")
        parsed_script = json.loads(script_bytes)
        voices_dir = paths.voices_dir(home)
        fingerprint = sha256(script_bytes + backend.encode())
        if backend == "qwen3":
            audio.ensure_voices(voices_dir)
            fingerprint.update(json.dumps(audio.BASE_SETTINGS, sort_keys=True).encode())
            fingerprint.update(audio.REFERENCE_STRATEGY.encode())
        if backend == "supertonic":
            settings = {
                "model": audio.SUPERTONIC_MODEL,
                "repo": audio.SUPERTONIC_REPO,
                "revision": audio.SUPERTONIC_REVISION,
                "voices": audio.SUPERTONIC_VOICES,
                **audio.SUPERTONIC_SETTINGS,
            }
            fingerprint.update(json.dumps(settings, sort_keys=True).encode())
        else:
            for speaker in ("A", "B"):
                try:
                    voice_bytes = (voices_dir / f"{speaker}.wav").read_bytes()
                except FileNotFoundError:
                    continue
                fingerprint.update(speaker.encode() + sha256(voice_bytes).digest())
        result = audio.render(
            parsed_script,
            directory / "episode.m4a",
            backend=backend,
            cache_dir=directory / "audio_cache" / fingerprint.hexdigest()[:16],
            voices_dir=voices_dir,
            speed=speed,
            progress=progress,
        )
    except ImportError:
        return _audio_failed(item_id, "tts_not_installed")
    except RuntimeError as error:
        if isinstance(error.__cause__, ImportError):
            return _audio_failed(item_id, "tts_not_installed")
        return _audio_failed(item_id, "audio_error")
    except (ValueError, TypeError, KeyError, OSError, subprocess.CalledProcessError):
        return _audio_failed(item_id, "audio_error")
    warnings = ("episode_long",) if result.duration_s > LONG_EPISODE_S else ()
    return StageOutcome("done", warnings=warnings)


def _audio_failed(item_id: str, code: str) -> StageOutcome:
    # Called inside an except block, so the traceback is the audio failure's.
    runlog.write(
        "exception",
        item=item_id,
        stage="audio",
        code=code,
        traceback=traceback.format_exc()[-4000:],
    )
    return StageOutcome("failed", error=code)


def _extract_if_needed(item: dict, home: Path) -> fetcher.FetchResult | None:
    if item["files"]["pdf"] is not None:
        directory = paths.library_dir(home) / item["id"]
        if not (directory / "paper.txt").is_file():
            return fetcher.extract_text(item["id"], home)
    return None


def with_override(config: Config, stage: str, override: dict | None) -> Config:
    if not override:
        return config
    parts = (
        ("review",)
        if stage == "review"
        else ("script_writer", "script_expander", "script_editor")
    )
    engines = config.engines.copy()
    for part in parts:
        settings = engines[part]
        engine = override.get("engine") or settings.engine
        fallback = settings.fallback
        model = settings.model if engine == settings.engine else ""
        if override.get("engine") and fallback == engine:
            fallback = {"claude": "codex", "codex": "claude"}.get(engine, "")
        if override.get("model") is not None:
            model = override["model"]
        engines[part] = replace(
            settings,
            engine=engine,
            fallback=fallback,
            model=model,
            fallback_model=settings.fallback_model
            if fallback == settings.fallback
            else "",
        )
    return replace(config, engines=engines)


def execute(
    connection: Connection,
    home: Path,
    config: Config,
    item_ids: Iterable[str],
    *,
    until: str | None = None,
    emitter: events.Emitter,
    installed: Callable[[str], bool],
    read_usage: Callable[[str], Usage | None],
    get_engine: Callable[[str], Engine] = registry.get,
    sleep: Callable[[float], None] = time.sleep,
    should_stop: Callable[[], bool] = lambda: False,
    retry_backoff_s: tuple[float, ...] = (30, 120),
) -> RunResult:
    if until is not None and until not in queue.STAGES:
        raise ValueError("Invalid pipeline stage")

    def run_stage(item: dict, stage: str) -> fetcher.FetchResult | StageOutcome | None:
        item_id = item["id"]
        if stage == "fetch":
            fetched = fetcher.fetch(item, home)
            fetcher.apply(connection, item_id, fetched)
            return fetched
        if stage == "audio":
            outcome = _render_audio(
                home, item_id, config.audio.backend, emitter, speed=config.audio.speed
            )
            for code in outcome.warnings:
                emitter.emit(events.WARNING, item=item_id, code=code, message=code)
            queue.set_stage_result(
                connection, item_id, stage, state=outcome.state, error=outcome.error
            )
            return outcome
        handler = _TEXT_STAGES[stage]
        extracted = _extract_if_needed(item, home)
        can_use_review_alone = stage == "script" and item["stages"]["fetch"].get(
            "imported"
        )
        if (
            extracted is not None
            and extracted.state != "done"
            and not can_use_review_alone
        ):
            outcome = StageOutcome("failed", error=extracted.error)
        else:
            stage_config = with_override(
                config, stage, item["stages"][stage].get("override")
            )
            warned = set()
            # shortcut: Retry the whole stage, retry individual script passes when the stage API exposes them.
            for delay in (*retry_backoff_s[:2], None):
                outcome = handler.run(
                    item,
                    home,
                    stage_config,
                    installed=installed,
                    read_usage=read_usage,
                    get_engine=get_engine,
                )
                for code in outcome.warnings:
                    if code not in warned:
                        emitter.emit(
                            events.WARNING, item=item_id, code=code, message=code
                        )
                        warned.add(code)
                if outcome.state == "failed" and should_stop():
                    return None
                if (
                    delay is None
                    or outcome.state != "failed"
                    or outcome.error not in ("timeout", "error")
                ):
                    break
                if should_stop():
                    return None
                sleep(delay)
                if should_stop():
                    return None
        handler.apply(connection, item_id, outcome)
        return outcome

    items = []
    stages_done = stages_failed = 0
    blocked_stages = set()
    stopped = None
    user_stopped = False
    for item_id in item_ids:
        if should_stop():
            user_stopped = True
            break
        completed = []
        emitter.emit(events.ITEM, item=item_id, state="started")
        for index, stage in enumerate(queue.STAGES):
            row = queue.get_row(connection, item_id)
            target = until if until is not None else row["target"]
            if index > queue.STAGES.index(target):
                break
            state = queue._stages(row)[stage]["state"]
            if state == "done":
                continue
            if stage in blocked_stages or state not in _RUNNABLE_STATES:
                break
            if should_stop():
                user_stopped = True
                break

            started = time.monotonic()
            # Remake may reset an earlier stage before this one starts.
            if not queue.set_stage_result(
                connection, item_id, stage, state="running", require_prerequisites=True
            ):
                break
            emitter.emit(events.STAGE, item=item_id, stage=stage, state="running")
            item = queue.item_json(home, queue.get_row(connection, item_id))
            outcome = run_stage(item, stage)
            if outcome is None:
                user_stopped = True
                state = "pending"
                queue.set_stage_result(connection, item_id, stage, state=state)
            else:
                state = outcome.state
                if state != "done":
                    runlog.write(
                        "stage_failed" if state == "failed" else "stage_blocked",
                        item=item_id,
                        stage=stage,
                        state=state,
                        error=getattr(outcome, "error", None),
                    )
            engine_outcome = outcome if isinstance(outcome, StageOutcome) else None
            emitter.emit(
                events.STAGE,
                item=item_id,
                stage=stage,
                state=state,
                engine=engine_outcome.engine if engine_outcome else None,
                model=engine_outcome.model if engine_outcome else None,
                model_used=engine_outcome.model_used if engine_outcome else None,
                fallback_used=engine_outcome.fallback_used if engine_outcome else False,
                elapsed_s=time.monotonic() - started,
            )
            if state == "done":
                stages_done += 1
                completed.append(stage)
                continue
            if state == "failed":
                stages_failed += 1
            if engine_outcome is not None and state == "waiting_quota":
                blocked_stages.add(stage)
                if stopped is None:
                    engine = engine_outcome.engine
                    stopped = {
                        "reason": engine_outcome.error,
                        "engine": engine,
                        "remaining_pct": None,
                        "threshold_pct": getattr(
                            config.engine_limits, f"{engine}_min_remaining_pct", None
                        ),
                        "resets_at": engine_outcome.resets_at,
                    }
                    emitter.emit(events.STOPPED, **stopped)
            break
        row = queue.get_row(connection, item_id)
        status = queue.item_status(row["target"], queue._stages(row))
        items.append({"item": item_id, "stages_done": completed, "status": status})
        emitter.emit(events.ITEM, item=item_id, state="finished", status=status)
        if user_stopped:
            break

    user_stopped = user_stopped or should_stop()
    return RunResult(
        exit_code=0
        if user_stopped
        else 5
        if stopped is not None
        else int(stages_failed > 0),
        summary={
            "items_started": len(items),
            "stages_done": stages_done,
            "stages_failed": stages_failed,
            "stopped": "user" if user_stopped else stopped,
        },
        items=items,
        stopped=stopped,
    )
