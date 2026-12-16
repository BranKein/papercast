import argparse
import json
import os
import shutil
import signal
import sqlite3
import subprocess
import sys
import time
import traceback
import uuid
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing, redirect_stdout
from dataclasses import asdict
from datetime import UTC, datetime, timedelta
from http.client import HTTPException
from pathlib import Path
from tempfile import TemporaryDirectory

from papercast import (
    __version__,
    config,
    connect,
    db,
    events,
    fetcher,
    lock,
    paths,
    prompts,
    queue,
    runlog,
    runner,
    service,
    sync,
)
from papercast.engines import base as engine_base
from papercast.engines import catalog, observed, usage
from papercast.stages import audio

_METADATA_DELAY_S = 3

SUCCESS = 0
ERROR = 1
USAGE = 2
NOT_FOUND = 3
BUSY = 4
STOPPED = 5
PARTIAL = 6
NEEDS_INPUT = 7

ERROR_CODES = {
    ERROR: "error",
    USAGE: "usage",
    NOT_FOUND: "not_found",
    BUSY: "busy",
    STOPPED: "stopped",
    PARTIAL: "partial",
    NEEDS_INPUT: "needs_input",
}


def ok(data: dict, *, json_output: bool, summary: str) -> int:
    if json_output:
        print(json.dumps({"v": 1, "ok": True, "data": data}, allow_nan=False))
    else:
        print(summary)
    return SUCCESS


def fail(
    code: int, message: str, *, json_output: bool, data: dict | None = None
) -> int:
    message = " ".join(message.splitlines())
    error = {"code": ERROR_CODES[code], "message": message}
    if json_output:
        payload = {"v": 1, "ok": False, "error": error}
        if data is not None:
            payload["data"] = data
        print(json.dumps(payload, allow_nan=False))
    else:
        print(f"papercast-cli: {message}", file=sys.stderr)
    return code


class UsageError(Exception):
    pass


class Parser(argparse.ArgumentParser):
    def error(self, message: str) -> None:
        raise UsageError(message)


class Engines:
    @staticmethod
    def register(subparsers):
        return subparsers.add_parser(
            "engines", help="List engines and models", allow_abbrev=False
        )

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        defaults = observed.read(paths.home(args.home))
        path = engine_base.scrubbed_env().get("PATH")
        engines = {}
        summary = []
        for engine, models, prefixes in (
            ("claude", ["opus", "sonnet", "haiku"], ["claude-"]),
            ("codex", catalog.codex_models(), []),
        ):
            model = defaults.get(engine)
            source = None
            label = "기본 모델 아직 모름"
            if model:
                source = "observed"
                label = f"기본 {model} (관찰)"
            elif engine == "codex" and models:
                model = models[0]
                source = "catalog"
                label = f"기본 {model} (목록 기준 추정)"
            engines[engine] = {
                "installed": shutil.which(engine, path=path) is not None,
                "default_model": model or None,
                "default_source": source,
                "models": models,
                "model_prefixes": prefixes,
            }
            summary.append(f"{engine}: {label}")
        return ok(
            {"engines": engines}, json_output=args.json, summary="\n".join(summary)
        )


class Status:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "status", help="Show worker and queue status", allow_abbrev=False
        )
        parser.add_argument("--usage", action="store_true", help="Read engine usage")
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        settings, warnings = config.load(paths.config_path(root))
        if "ANTHROPIC_API_KEY" in os.environ:
            warnings.append("ANTHROPIC_API_KEY is set in the environment")

        running = lock.read_holder(paths.lock_path(root))
        if running is not None:
            running = {**running, "item": None, "stage": None}

        with closing(db.connect(paths.db_path(root))) as connection:
            counts = queue.status_counts(connection)
            latest = connection.execute(
                """
                SELECT run_id, started_at, finished_at, exit_code, trigger
                FROM runs ORDER BY julianday(started_at) DESC, rowid DESC LIMIT 1
                """
            ).fetchone()

        last_run = None
        next_run_due_at = None
        if latest is not None:
            last_run = dict(latest)
            started_at = datetime.fromisoformat(last_run.pop("started_at")).astimezone(
                UTC
            )
            due = started_at + timedelta(hours=settings.tick_interval_hours)
            next_run_due_at = due.isoformat().replace("+00:00", "Z")

        engines = {}
        for engine in ("claude", "codex"):
            path = shutil.which(engine)
            installed = path is not None
            engines[engine] = {
                "installed": installed,
                "path": path,
                "remaining": None,
                "logged_in": None,
                "min_remaining_pct": getattr(
                    settings.engine_limits, f"{engine}_min_remaining_pct"
                ),
                "available": installed,
            }

        usage_lines = []
        if args.usage:
            with ThreadPoolExecutor(max_workers=4) as executor:
                pending = {
                    engine: (
                        executor.submit(usage.read, engine),
                        executor.submit(usage.logged_in, engine),
                    )
                    for engine, status in engines.items()
                    if status["installed"]
                }
                for engine, (result, login) in pending.items():
                    engines[engine]["logged_in"] = login.result()
                    reading = result.result()
                    if reading is None:
                        usage_lines.append(f"{engine}: usage unknown")
                        continue
                    status = engines[engine]
                    windows = {
                        window.name: window.remaining_pct for window in reading.windows
                    }
                    status["remaining"] = {
                        "five_hour_pct": windows.get("5h"),
                        "weekly_pct": windows.get("7d"),
                    }
                    status["available"] = not reading.limit_reached and all(
                        window.remaining_pct >= status["min_remaining_pct"]
                        for window in reading.windows
                    )
                    summary = " · ".join(
                        f"{name} {windows[name]:g}%" if name in windows else f"{name} -"
                        for name in ("5h", "7d")
                    )
                    usage_lines.append(f"{engine}: {summary}")

        data = {
            "home": str(root),
            "worker_version": __version__,
            "running": running,
            "queue": counts,
            "last_run": last_run,
            "next_run_due_at": next_run_due_at,
            "engines": engines,
            "warnings": warnings,
        }
        lines = [
            f"Papercast {__version__} | {root}",
            f"Running {running['run_id']} (PID {running['pid']})"
            if running
            else "Idle",
            "Queue: "
            + ", ".join(f"{count} {state}" for state, count in counts.items()),
            f"Last run: {last_run['run_id']}" if last_run else "No runs recorded",
            f"Next run due: {next_run_due_at or '-'}",
            *usage_lines,
            *(f"Warning: {warning}" for warning in warnings),
        ]
        return ok(data, json_output=args.json, summary="\n".join(lines))


def _nonnegative_int(value: str) -> int:
    number = int(value)
    if not 0 <= number < 2**63:
        raise argparse.ArgumentTypeError("expected a nonnegative 64-bit integer")
    return number


def _item_output(
    args: argparse.Namespace,
    root: Path,
    row: sqlite3.Row,
    *,
    summary: str | None = None,
) -> int:
    item = queue.item_json(root, row)
    return ok(
        {"item": item}, json_output=args.json, summary=summary or _item_summary(item)
    )


def _item_summary(item: dict) -> str:
    return f"{item['id']} | {item['status']} | {item['target']}"


class Add:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser("add", help="Add papers", allow_abbrev=False)
        parser.add_argument("refs", metavar="ref", nargs="+")
        parser.add_argument("--target", choices=queue.TARGETS)
        priority = parser.add_mutually_exclusive_group()
        priority.add_argument("--tier", type=_nonnegative_int, default=1)
        priority.add_argument("--now", dest="tier", action="store_const", const=0)
        parser.add_argument("--note")
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        target = args.target
        if target is None:
            settings, _ = config.load(paths.config_path(root))
            target = settings.default_target
            if target not in queue.TARGETS:
                return fail(
                    ERROR, "Invalid default_target in config", json_output=args.json
                )

        data = {"items": [], "created": []}
        errors = []
        with closing(db.connect(paths.db_path(root))) as connection:
            for ref in args.refs:
                try:
                    item, created = queue.add(
                        connection,
                        root,
                        ref,
                        target=target,
                        tier=args.tier,
                        note=args.note,
                    )
                except (ValueError, OSError, sqlite3.Error) as error:
                    errors.append(
                        {
                            "ref": ref,
                            "code": "error",
                            "message": " ".join(str(error).splitlines()),
                        }
                    )
                    continue
                data["items"].append(item)
                data["created"].append(created)

        summary = "\n".join(
            f"{'Added' if created else 'Existing'} {_item_summary(item)}"
            for item, created in zip(data["items"], data["created"], strict=True)
        )
        if errors:
            data["errors"] = errors
            if not args.json and summary:
                print(summary)
            message = "\n".join(
                f"{error['ref']}: {error['message']}" for error in errors
            )
            return fail(ERROR, message, json_output=args.json, data=data)
        return ok(data, json_output=args.json, summary=summary)


class List:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "list", help="List queued papers", allow_abbrev=False
        )
        parser.add_argument("--status", choices=queue.STATUSES)
        parser.add_argument("--target", choices=queue.TARGETS)
        parser.add_argument("--limit", type=_nonnegative_int)
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        with closing(db.connect(paths.db_path(root))) as connection:
            items, total = queue.list_items(
                connection,
                root,
                status=args.status,
                target=args.target,
                limit=args.limit,
            )
        lines = [f"{len(items)} of {total} papers", *map(_item_summary, items)]
        return ok(
            {"items": items, "total": total},
            json_output=args.json,
            summary="\n".join(lines),
        )


class Show:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser("show", help="Show a paper", allow_abbrev=False)
        parser.add_argument("id")
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        with closing(db.connect(paths.db_path(root))) as connection:
            item = queue.item_json(root, queue.get_row(connection, args.id))
        # shortcut: runs []; link runs to items in a later issue.
        data = {"item": item, "runs": []}
        lines = [
            _item_summary(item),
            *(f"{name}: {stage['state']}" for name, stage in item["stages"].items()),
        ]
        return ok(data, json_output=args.json, summary="\n".join(lines))


class Move:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "move", help="Move a paper in the queue", allow_abbrev=False
        )
        parser.add_argument("id")
        destination = parser.add_mutually_exclusive_group(required=True)
        destination.add_argument("--top", action="store_true")
        destination.add_argument("--after", metavar="id")
        destination.add_argument("--tier", type=_nonnegative_int)
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        with closing(db.connect(paths.db_path(root))) as connection:
            row = queue.move(
                connection, args.id, top=args.top, after=args.after, tier=args.tier
            )
        return _item_output(args, root, row)


class Target:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "target", help="Set a paper's target stage", allow_abbrev=False
        )
        parser.add_argument("id")
        parser.add_argument("target", choices=queue.TARGETS)
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        with closing(db.connect(paths.db_path(root))) as connection:
            row = queue.set_target(connection, args.id, args.target)
        return _item_output(args, root, row)


class Edit:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "edit", help="Edit paper metadata", allow_abbrev=False
        )
        parser.add_argument("id")
        parser.add_argument("--title")
        parser.add_argument("--authors", help="Semicolon-separated author names")
        parser.add_argument("--year", type=int)
        parser.add_argument("--venue")
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        if all(
            value is None for value in (args.title, args.authors, args.year, args.venue)
        ):
            raise UsageError(
                "Provide at least one of --title, --authors, --year, or --venue"
            )
        authors = args.authors.split(";") if args.authors is not None else None
        root = paths.home(args.home)
        with closing(db.connect(paths.db_path(root))) as connection:
            try:
                row = queue.edit(
                    connection,
                    args.id,
                    title=args.title,
                    authors=authors,
                    year=args.year,
                    venue=args.venue,
                )
            except ValueError as error:
                raise UsageError(str(error)) from error
        return _item_output(args, root, row)


class Progress:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "progress", help="Save or reset listening progress", allow_abbrev=False
        )
        parser.add_argument("id")
        action = parser.add_mutually_exclusive_group(required=True)
        action.add_argument("--position", type=float, metavar="SECONDS")
        action.add_argument("--reset", action="store_true")
        parser.add_argument("--duration", type=float, metavar="SECONDS")
        parser.add_argument("--state", choices=queue.LISTENING_STATES)
        parser.add_argument("--updated-at", metavar="ISO")
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        if args.reset and any(
            value is not None for value in (args.duration, args.state, args.updated_at)
        ):
            raise UsageError(
                "--reset cannot be combined with --duration, --state, or --updated-at"
            )
        root = paths.home(args.home)
        with closing(db.connect(paths.db_path(root))) as connection:
            if args.reset:
                applied = queue.clear_listening(connection, args.id)
            else:
                try:
                    progress = queue.set_listening(
                        connection,
                        root,
                        args.id,
                        position_s=args.position,
                        state=args.state or "in_progress",
                        duration_s=args.duration,
                        updated_at=args.updated_at,
                    )
                except ValueError as error:
                    raise UsageError(str(error)) from error
                applied = progress["applied"]
            item = queue.item_json(root, queue.get_row(connection, args.id))
        return ok(
            {"item": item, "applied": applied},
            json_output=args.json,
            summary=_item_summary(item),
        )


class Import:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "import", help="Import audio or a review", allow_abbrev=False
        )
        parser.add_argument("--title", required=True)
        parser.add_argument("--audio", type=Path)
        parser.add_argument("--review", type=Path)
        parser.add_argument("--pdf", type=Path)
        parser.add_argument("--authors", help="Semicolon-separated author names")
        parser.add_argument("--year", type=int)
        parser.add_argument("--venue")
        parser.add_argument("--target", choices=queue.TARGETS, default="review")
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        authors = args.authors.split(";") if args.authors is not None else None
        try:
            with closing(db.connect(paths.db_path(root))) as connection:
                item, created, warnings = queue.add_import(
                    connection,
                    root,
                    title=args.title,
                    audio_path=args.audio,
                    review_path=args.review,
                    pdf_path=args.pdf,
                    authors=authors,
                    year=args.year,
                    venue=args.venue,
                    target=args.target,
                )
        except ValueError as error:
            raise UsageError(str(error)) from error
        except (OSError, RuntimeError) as error:
            return fail(ERROR, str(error), json_output=args.json)
        except subprocess.CalledProcessError:
            return fail(ERROR, "Audio conversion to M4A failed", json_output=args.json)
        return ok(
            {"item": item, "created": created, "warnings": warnings},
            json_output=args.json,
            summary="\n".join(
                [_item_summary(item), *(f"Warning: {warning}" for warning in warnings)]
            ),
        )


class Metadata:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "metadata",
            help="Fill missing authors, year and venue from arXiv or Semantic Scholar",
            allow_abbrev=False,
        )
        parser.add_argument("id", nargs="?")
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        with closing(db.connect(paths.db_path(root))) as connection:
            if args.id:
                rows = [queue.get_row(connection, args.id)]
            else:
                rows = connection.execute(
                    queue._ITEM_SELECT + " WHERE authors IS NULL AND year IS NULL"
                    " AND venue IS NULL AND source_kind IN ('arxiv', 'doi')"
                    " ORDER BY position"
                ).fetchall()
            updated = failed = 0
            for index, row in enumerate(rows):
                if index:
                    time.sleep(
                        _METADATA_DELAY_S
                    )  # arXiv and Semantic Scholar rate limits
                try:
                    found = fetcher.metadata(queue.item_json(root, row))
                except (OSError, HTTPException, ValueError, fetcher.FetchError):
                    failed += 1
                    continue
                updated += queue.set_metadata(
                    connection,
                    row["id"],
                    authors=found.get("authors"),
                    year=found.get("year"),
                    venue=found.get("venue"),
                )
        return ok(
            {"checked": len(rows), "updated": updated, "failed": failed},
            json_output=args.json,
            summary=f"Checked {len(rows)}, updated {updated}, failed {failed}",
        )


class TtsSample:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "tts-sample", help="Render a short Korean voice sample", allow_abbrev=False
        )
        parser.add_argument("--speed", metavar="X")
        parser.add_argument("--backend", choices=("qwen3", "supertonic", "fake"))
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        try:
            speed_override = (
                config.parse_audio_speed(args.speed) if args.speed is not None else None
            )
        except ValueError as error:
            raise UsageError("--speed must be between 0.8 and 1.5") from error
        try:
            settings, _ = config.load(paths.config_path(root))
            backend = args.backend or settings.audio.backend
            speed = settings.audio.speed if speed_override is None else speed_override
            script = {
                "lines": [
                    {
                        "speaker": "A",
                        "tts_text": "안녕하세요, 릴리예요. 오늘은 속도를 한번 들어 볼게요.",
                    },
                    {
                        "speaker": "B",
                        "tts_text": "안녕하세요, 제임스예요. 이 정도 속도면 어떤가요?",
                    },
                ],
                "chapters": [{"start_line": 0}],
            }
            for line in script["lines"]:
                line["text"] = line["tts_text"]
            output = root / "tmp" / "tts-sample.m4a"
            output.parent.mkdir(parents=True, exist_ok=True)
            with (
                TemporaryDirectory(dir=output.parent) as tmp,
                redirect_stdout(sys.stderr),
            ):
                staging = Path(tmp) / output.name
                result = audio.render(
                    script,
                    staging,
                    backend=backend,
                    speed=speed,
                    cache_dir=Path(tmp) / "cache",
                    voices_dir=paths.voices_dir(root),
                )
                staging.replace(output)
        except (RuntimeError, ImportError, ValueError, TypeError, OSError) as error:
            return fail(ERROR, str(error), json_output=args.json)
        except subprocess.CalledProcessError:
            return fail(
                ERROR, "TTS sample audio conversion failed", json_output=args.json
            )
        return ok(
            {
                "path": str(output),
                "duration_s": result.duration_s,
                "backend": backend,
                "speed": speed,
            },
            json_output=args.json,
            summary=str(output),
        )


class Retry:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "retry", help="Retry a failed stage", allow_abbrev=False
        )
        parser.add_argument("id")
        parser.add_argument("--stage", choices=queue.STAGES)
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        with closing(db.connect(paths.db_path(root))) as connection:
            row = queue.retry(connection, args.id, args.stage)
        return _item_output(args, root, row)


class Remake:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "remake", help="Redo a stage and all later stages", allow_abbrev=False
        )
        parser.add_argument("id")
        parser.add_argument(
            "--from", dest="from_stage", required=True, choices=queue.STAGES[1:]
        )
        parser.add_argument("--as-new", action="store_true")
        for stage in ("review", "script"):
            parser.add_argument(
                f"--{stage}-engine", choices=("claude", "codex", "fake")
            )
            parser.add_argument(f"--{stage}-model")
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        overrides = {}
        for stage in ("review", "script"):
            engine = getattr(args, f"{stage}_engine")
            model = getattr(args, f"{stage}_model")
            if engine is None and model is None:
                continue
            if queue.STAGES.index(stage) < queue.STAGES.index(args.from_stage):
                raise UsageError(
                    f"--{stage}-engine and --{stage}-model require remaking {stage}"
                )
            if model is not None and not config._valid_model(model):
                raise UsageError(f"Invalid --{stage}-model")
            overrides[stage] = {"engine": engine, "model": model}
        root = paths.home(args.home)
        with closing(db.connect(paths.db_path(root))) as connection:
            try:
                if args.as_new:
                    row = queue.remake_as_new(
                        connection, root, args.id, args.from_stage, overrides
                    )
                else:
                    row = queue.remake(connection, args.id, args.from_stage, overrides)
            except ValueError as error:
                raise UsageError(str(error)) from error
        summary = f"Remade {args.id} as {row['id']}" if args.as_new else None
        return _item_output(args, root, row, summary=summary)


class Remove:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "remove", help="Remove a paper from the queue", allow_abbrev=False
        )
        parser.add_argument("id")
        parser.add_argument("--delete-files", action="store_true")
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        with closing(db.connect(paths.db_path(root))) as connection:
            deleted = queue.remove(
                connection, root, args.id, delete_files=args.delete_files
            )
        summary = f"Removed {args.id}" + (" and deleted files" if deleted else "")
        return ok(
            {"removed": args.id, "files_deleted": deleted},
            json_output=args.json,
            summary=summary,
        )


class Timings:
    @staticmethod
    def register(subparsers):
        return subparsers.add_parser(
            "timings", help="Backfill missing episode timings", allow_abbrev=False
        )

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        with (
            lock.acquire(paths.lock_path(root), {}),
            closing(db.connect(paths.db_path(root))) as connection,
        ):
            data = runner.backfill_timings(connection, root)
        return ok(
            data,
            json_output=args.json,
            summary=f"Episode timings: {data['written']} written, {data['skipped']} skipped",
        )


class Sync:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "sync", help="Upload completed episodes", allow_abbrev=False
        )
        parser.add_argument("ids", nargs="*")
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        with ExitStack() as stack:
            stack.enter_context(lock.acquire(paths.lock_path(root), {}))
            runlog.configure(root, uuid.uuid4().hex)
            stack.callback(runlog.close)
            settings, _ = config.load(paths.config_path(root))
            credentials = (
                sync.load_credentials() if settings.sync.api_base_url else None
            )
            if credentials is None:
                return fail(
                    ERROR,
                    "Set sync.api_base_url and connect this Mac to your account first",
                    json_output=args.json,
                )
            connection = stack.enter_context(closing(db.connect(paths.db_path(root))))
            if args.ids:
                items = [
                    queue.item_json(root, queue.get_row(connection, id))
                    for id in args.ids
                ]
            else:
                items, _ = queue.list_items(connection, root)
            result = sync.run(
                root, items, api=sync.Api(settings.sync.api_base_url, credentials)
            )
        data = asdict(result)
        summary = (
            f"Uploaded {len(result.uploaded)}, skipped {len(result.skipped)}, "
            f"failed {len(result.failed)}"
        )
        if result.stopped:
            return fail(
                ERROR,
                f"Upload stopped: {result.stopped}",
                json_output=args.json,
                data=data,
            )
        if result.failed:
            return fail(PARTIAL, summary, json_output=args.json, data=data)
        return ok(data, json_output=args.json, summary=summary)


TRIGGERS = ("launchd", "app", "agent", "manual")
RUN_MESSAGES = {
    ERROR: "Unexpected error during the run",
    STOPPED: "Run stopped before finishing",
    PARTIAL: "Some stages failed",
    NEEDS_INPUT: "Some papers need a PDF",
}


def _runtime() -> dict:
    """Engine probes for runner.execute; tests replace this."""
    return {
        "installed": lambda engine: shutil.which(engine) is not None,
        "read_usage": usage.read,
    }


def _now() -> str:
    return datetime.now(UTC).isoformat().replace("+00:00", "Z")


def _is_due(connection: sqlite3.Connection, hours: int) -> bool:
    latest = connection.execute(
        "SELECT started_at FROM runs ORDER BY julianday(started_at) DESC, rowid DESC LIMIT 1"
    ).fetchone()
    if latest is None:
        return True
    due = datetime.fromisoformat(latest["started_at"]) + timedelta(hours=hours)
    return datetime.now(UTC) >= due


def _exit_code(connection: sqlite3.Connection, result: runner.RunResult) -> int:
    if result.summary["stopped"] == "user":
        return SUCCESS
    codes = [SUCCESS]
    if result.stopped is not None:
        codes.append(STOPPED)
    if result.summary["stages_failed"]:
        codes.append(PARTIAL)
    for item in result.items:
        fetch = queue._stages(queue.get_row(connection, item["item"]))["fetch"]
        if fetch["state"] == "failed" and fetch.get("error") == "pdf_required":
            codes.append(NEEDS_INPUT)
    return max(codes)


def _add_run_options(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--trigger", choices=TRIGGERS, default="manual")
    parser.add_argument("--events", choices=("jsonl",))


def _execute(args: argparse.Namespace, mode: str, pick, until: str | None) -> int:
    if args.events and args.json:
        raise UsageError("--events and --json cannot be combined")
    root = paths.home(args.home)
    settings, _ = config.load(paths.config_path(root))
    if getattr(args, "if_due", False):
        with closing(db.connect(paths.db_path(root))) as connection:
            if not _is_due(connection, settings.tick_interval_hours):
                return ok(
                    {"skipped": "not_due"},
                    json_output=args.json or bool(args.events),
                    summary="Not due yet",
                )

    run_id = uuid.uuid4().hex
    started_at = _now()
    info = {
        "pid": os.getpid(),
        "run_id": run_id,
        "trigger": args.trigger,
        "started_at": started_at,
    }
    with ExitStack() as stack:
        stack.enter_context(lock.acquire(paths.lock_path(root), info))
        # The handler only sets a flag; run_cli and the runner act on it.
        engine_base.cancel.clear()
        previous = signal.signal(signal.SIGTERM, lambda *_: engine_base.cancel.set())
        stack.callback(engine_base.cancel.clear)
        stack.callback(signal.signal, signal.SIGTERM, previous)
        runlog.configure(root, run_id)
        stack.callback(runlog.close)
        connection = stack.enter_context(closing(db.connect(paths.db_path(root))))
        queue.reset_running(connection)
        try:
            runner.backfill_timings(connection, root)
        except Exception:  # noqa: BLE001 -- Backfill must not interrupt the run.
            runlog.write(
                "exception",
                code="timings_backfill",
                traceback=traceback.format_exc()[-4000:],
            )
        item_ids = pick(connection, settings)
        with connection:
            connection.execute(
                "INSERT INTO runs (run_id, started_at, trigger, mode)"
                " VALUES (?, ?, ?, ?)",
                (run_id, started_at, args.trigger, mode),
            )
        out = (
            sys.stdout
            if args.events
            else stack.enter_context(Path(os.devnull).open("w"))
        )
        emitter = events.Emitter(out, run_id)
        emitter.emit(events.STARTED, trigger=args.trigger, mode=mode, pid=os.getpid())
        if "ANTHROPIC_API_KEY" in os.environ:
            emitter.emit(
                events.WARNING,
                code="anthropic_api_key_set",
                message="ANTHROPIC_API_KEY is set in the environment",
            )
        try:
            # shortcut: SIGTERM is noticed between stages and while an engine runs, check inside fetch and audio if they run long.
            result = runner.execute(
                connection,
                root,
                settings,
                item_ids,
                until=until,
                emitter=emitter,
                should_stop=engine_base.cancel.is_set,
                **_runtime(),
            )
            exit_code = _exit_code(connection, result)
        except Exception:  # noqa: BLE001 -- finish the run record even when the runner breaks.
            traceback.print_exc()
            runlog.write("exception", traceback=traceback.format_exc()[-4000:])
            summary = dict.fromkeys(
                ("items_started", "stages_done", "stages_failed"), 0
            )
            result = runner.RunResult(ERROR, {**summary, "stopped": None}, [], None)
            exit_code = ERROR
        sync_data = None
        try:
            if not settings.sync.api_base_url:
                runlog.write("sync_skipped", code="not_configured")
            elif (credentials := sync.load_credentials()) is None:
                runlog.write("sync_skipped", code="no_credentials")
            else:
                items, _ = queue.list_items(connection, root)
                sync_data = asdict(
                    sync.run(
                        root,
                        items,
                        api=sync.Api(settings.sync.api_base_url, credentials),
                    )
                )
        except Exception:  # noqa: BLE001 -- Upload must not affect the run result.
            runlog.write(
                "exception", code="sync", traceback=traceback.format_exc()[-4000:]
            )
        with connection:
            connection.execute(
                "UPDATE runs SET finished_at = ?, exit_code = ?, result_json = ?"
                " WHERE run_id = ?",
                (_now(), exit_code, json.dumps(result.summary), run_id),
            )
        emitter.emit(events.FINISHED, exit_code=exit_code, summary=result.summary)

    if args.events:
        return exit_code
    data = {
        "run_id": run_id,
        "exit_code": exit_code,
        "summary": result.summary,
        "items": result.items,
        "stopped": result.stopped,
    }
    if sync_data is not None:
        data["sync"] = sync_data
    summary = (
        f"Run {run_id}: {result.summary['items_started']} papers, "
        f"{result.summary['stages_done']} stages done, "
        f"{result.summary['stages_failed']} failed"
    )
    if exit_code == SUCCESS:
        return ok(data, json_output=args.json, summary=summary)
    if not args.json:
        print(summary)
    return fail(exit_code, RUN_MESSAGES[exit_code], json_output=args.json, data=data)


class Tick:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "tick", help="Run the next queued papers", allow_abbrev=False
        )
        parser.add_argument("--max-items", type=_nonnegative_int)
        parser.add_argument("--if-due", action="store_true")
        _add_run_options(parser)
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        def pick(connection, settings):
            limit = (
                settings.items_per_tick if args.max_items is None else args.max_items
            )
            return runner.select_items(connection, settings, max_items=limit)

        return _execute(args, "tick", pick, None)


class Run:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "run", help="Run one paper up to a stage", allow_abbrev=False
        )
        parser.add_argument("--item", required=True, metavar="id")
        parser.add_argument("--until", choices=queue.STAGES)
        _add_run_options(parser)
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        def pick(connection, settings):
            queue.get_row(connection, args.item)
            return [args.item]

        return _execute(args, "run", pick, args.until)


def _seconds(value: str) -> float:
    number = float(value)
    if not 0 <= number < 3600:
        raise argparse.ArgumentTypeError("expected 0 to 3600 seconds")
    return number


class Stop:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "stop", help="Stop the running worker", allow_abbrev=False
        )
        parser.add_argument("--grace", type=_seconds, default=10)
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        path = paths.lock_path(root)
        holder = lock.read_holder(path)
        if holder is None or holder["pid"] == os.getpid():
            return ok({"stopped": False}, json_output=args.json, summary="Not running")
        pid = holder["pid"]
        try:
            os.kill(pid, signal.SIGTERM)
        except ProcessLookupError:
            return ok({"stopped": False}, json_output=args.json, summary="Not running")
        deadline = time.monotonic() + args.grace
        killed = False
        while (current := lock.read_holder(path)) is not None and current["pid"] == pid:
            if not killed and time.monotonic() >= deadline:
                os.kill(pid, signal.SIGKILL)
                killed = True
            time.sleep(0.1)
        if paths.db_path(root).exists():
            try:
                with (
                    lock.acquire(path, {}),
                    closing(db.connect(paths.db_path(root))) as connection,
                ):
                    queue.reset_running(connection)
            except lock.Busy:
                pass
        summary = f"Stopped {pid}" + (" (killed)" if killed else "")
        return ok(
            {"stopped": True, "pid": pid, "killed": killed},
            json_output=args.json,
            summary=summary,
        )


class Config:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "config", help="Read or write worker settings", allow_abbrev=False
        )
        actions = parser.add_subparsers(dest="action", required=True)
        for action in ("get", "set"):
            command = actions.add_parser(action, allow_abbrev=False)
            command.add_argument("key", nargs="?" if action == "get" else None)
            if action == "set":
                command.add_argument("value")
            _add_global_options(command)
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        path = paths.config_path(paths.home(args.home))
        try:
            if args.action == "set":
                data = config.set_value(path, args.key, args.value)
                if args.key in config.GOOGLE_DESKTOP_KEYS:
                    data.update(value=None, previous=None)
                    summary = f"Updated {args.key}"
                else:
                    summary = f"{args.key} = {data['value']}"
            elif args.key is not None:
                value = config.get(path, args.key)
                data = {"key": args.key, "value": value}
                summary = f"{args.key} = {value}"
            else:
                values = config.get(path)
                data = {"config": values}
                summary = "\n".join(f"{key} = {value}" for key, value in values.items())
        except (ValueError, TypeError, OSError) as error:
            return fail(ERROR, str(error), json_output=args.json)
        return ok(data, json_output=args.json, summary=summary)


class Phone:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "phone", help="Manage this Mac's account connection", allow_abbrev=False
        )
        actions = parser.add_subparsers(dest="action", required=True)
        for action in ("connect", "cancel", "status", "disconnect"):
            command = actions.add_parser(action, allow_abbrev=False)
            if action == "connect":
                command.add_argument("--name", help="Device name")
            _add_global_options(command)
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        if args.action == "disconnect":
            try:
                sync.delete_credentials()
            except OSError:
                return fail(ERROR, "keychain_delete_failed", json_output=args.json)
            return ok(
                {"disconnected": True, "server_device_kept": True},
                json_output=args.json,
                summary="Disconnected this Mac from the Keychain",
            )

        home = paths.home(args.home)
        if args.action == "cancel":
            try:
                cancelled = connect.cancel_stale(home)
            except connect.PhoneError as error:
                return fail(ERROR, error.code, json_output=args.json)
            return ok(
                {"cancelled": cancelled},
                json_output=args.json,
                summary="Connection cancelled"
                if cancelled
                else "No connection in progress",
            )

        path = paths.config_path(home)
        try:
            settings, _ = config.load(path)
        except (OSError, TypeError, ValueError):
            return fail(ERROR, "invalid_config", json_output=args.json)
        if args.action == "connect":
            try:
                data = connect.connect(settings, name=args.name, home=home)
            except connect.PhoneError as error:
                return fail(ERROR, error.code, json_output=args.json)
            return ok(data, json_output=args.json, summary="Connected this Mac")

        credentials = sync.load_credentials()
        source = None
        if credentials:
            source = (
                "env"
                if os.environ.get("PAPERCAST_DEVICE_ID")
                and os.environ.get("PAPERCAST_DEVICE_SECRET")
                else "keychain"
            )
        data = {
            "api_base_url_set": bool(settings.sync.api_base_url),
            "client_id_set": bool(settings.sync.google_desktop_client_id),
            "client_secret_set": bool(settings.sync.google_desktop_client_secret),
            "connected": credentials is not None,
            "source": source,
            "device_id": credentials.device_id if credentials else None,
        }
        return ok(
            data,
            json_output=args.json,
            summary="Connected" if credentials else "Not connected",
        )


class Prompt:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "prompt", help="Read or edit worker prompts", allow_abbrev=False
        )
        actions = parser.add_subparsers(dest="action", required=True)
        for action in ("list", "get", "set", "reset"):
            command = actions.add_parser(action, allow_abbrev=False)
            if action != "list":
                command.add_argument("kind")
            if action == "set":
                source = command.add_mutually_exclusive_group(required=True)
                source.add_argument("input", nargs="?", choices=["-"])
                source.add_argument("--file", type=Path)
                source.add_argument("--stdin", action="store_true")
            _add_global_options(command)
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        root = paths.home(args.home)
        try:
            if args.action == "list":
                data = {"prompts": prompts.kinds(root)}
                summary = f"{len(data['prompts'])} prompts"
            else:
                prompts.check_kind(args.kind)
                if args.action == "get":
                    data = prompts.get(args.kind, root)
                    if not args.json:
                        print(data["text"], end="")
                        return SUCCESS
                    summary = data["text"]
                elif args.action == "set":
                    text = (
                        args.file.read_text(encoding="utf-8")
                        if args.file is not None and str(args.file) != "-"
                        else sys.stdin.read()
                    )
                    data = prompts.set_value(args.kind, root, text)
                    summary = f"Updated prompt: {args.kind}"
                else:
                    data = prompts.reset(args.kind, root)
                    summary = f"Reset prompt: {args.kind}"
        except (prompts.PromptError, OSError, UnicodeError) as error:
            return fail(ERROR, str(error), json_output=args.json)
        return ok(data, json_output=args.json, summary=summary)


class Service:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "service", help="Manage the launchd schedule", allow_abbrev=False
        )
        parser.add_argument("action", choices=["install", "uninstall", "status"])
        parser.add_argument("--dry-run", action="store_true")
        parser.add_argument("--interval-hours", type=_nonnegative_int)
        return parser

    @staticmethod
    def run(args: argparse.Namespace) -> int:
        json_output = args.json
        path = service.plist_path()
        if args.action == "status":
            if args.dry_run:
                raise UsageError("status has no --dry-run")
            installed, loaded = path.exists(), service.loaded()
            return ok(
                {"installed": installed, "loaded": loaded, "plist_path": str(path)},
                json_output=json_output,
                summary=f"Installed: {installed}, loaded: {loaded} ({path})",
            )

        installing = args.action == "install"
        commands = (
            service.install_commands() if installing else service.uninstall_commands()
        )
        data: dict = {"plist_path": str(path), "commands": commands}
        lines = [" ".join(command) for command in commands]
        if installing:
            root = paths.home(args.home)
            try:
                content = service.plist(root, service.program())
            except service.ProgramNotFound as error:
                return fail(ERROR, str(error), json_output=json_output)
            data["plist"] = content.decode()
            lines.insert(0, content.decode())
            if args.interval_hours is not None:
                # The plist only wakes the worker; `tick --if-due` reads the interval from config.toml.
                note = "--interval-hours is not stored in the plist; set tick_interval_hours in config.toml"
                data["warnings"] = [note]
                lines.append(note)
        if args.dry_run:
            return ok(data, json_output=json_output, summary="\n".join(lines))

        if installing:
            path.parent.mkdir(parents=True, exist_ok=True)
            paths.logs_dir(root).mkdir(parents=True, exist_ok=True)
            path.write_bytes(content)
            service.run(
                commands[0]
            )  # Not loaded yet is fine; makes install idempotent.
            result = service.run(commands[1])
            if result.returncode != 0:
                return fail(
                    ERROR,
                    f"launchctl bootstrap failed: {result.stderr.strip()}",
                    json_output=json_output,
                )
        else:
            service.run(commands[0])  # Not loaded is fine.
            path.unlink(missing_ok=True)
        data.pop("plist", None)
        return ok(
            {**data, "installed": installing},
            json_output=json_output,
            summary=f"{'Installed' if installing else 'Uninstalled'} {path}",
        )


COMMANDS = [
    Engines,
    Status,
    Add,
    Import,
    List,
    Show,
    Move,
    Target,
    Edit,
    Progress,
    Metadata,
    TtsSample,
    Retry,
    Remake,
    Remove,
    Timings,
    Sync,
    Phone,
    Tick,
    Run,
    Stop,
    Config,
    Prompt,
    Service,
]


def _add_global_options(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--home", default=argparse.SUPPRESS, help="Data directory")
    parser.add_argument(
        "--json", action="store_true", default=argparse.SUPPRESS, help="Output JSON"
    )


def main(argv: list[str] | None = None) -> int:
    argv = sys.argv[1:] if argv is None else argv
    options = argv[: argv.index("--")] if "--" in argv else argv
    json_output = "--json" in options
    parser = Parser(prog="papercast-cli", allow_abbrev=False)
    _add_global_options(parser)
    subparsers = parser.add_subparsers(dest="command", required=True)
    for command in COMMANDS:
        subparser = command.register(subparsers)
        _add_global_options(subparser)
        subparser.set_defaults(run=command.run)

    try:
        args = parser.parse_args(
            argv, namespace=argparse.Namespace(home=None, json=False)
        )
        return args.run(args)
    except UsageError as error:
        if not json_output:
            parser.print_usage(sys.stderr)
        return fail(USAGE, str(error), json_output=json_output)
    except queue.ItemNotFound as error:
        return fail(NOT_FOUND, str(error), json_output=json_output)
    except lock.Busy as error:
        return fail(BUSY, str(error), json_output=json_output)
    except Exception:  # noqa: BLE001 -- The CLI must return a structured error for unexpected failures.
        traceback.print_exc()
        return fail(ERROR, "Unexpected error", json_output=json_output)


if __name__ == "__main__":
    sys.exit(main())
