import argparse
import json
import os
import shutil
import sys
import traceback
from contextlib import closing
from datetime import UTC, datetime, timedelta

from papercast import __version__, config, db, lock, paths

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


def fail(code: int, message: str, *, json_output: bool) -> int:
    message = " ".join(message.splitlines())
    error = {"code": ERROR_CODES[code], "message": message}
    if json_output:
        print(json.dumps({"v": 1, "ok": False, "error": error}))
    else:
        print(f"papercast-cli: {message}", file=sys.stderr)
    return code


class UsageError(Exception):
    pass


class Parser(argparse.ArgumentParser):
    def error(self, message: str) -> None:
        raise UsageError(message)


class Status:
    @staticmethod
    def register(subparsers):
        return subparsers.add_parser(
            "status", help="Show worker and queue status", allow_abbrev=False
        )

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
            queued = connection.execute("SELECT COUNT(*) FROM items").fetchone()[0]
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
                "min_remaining_pct": getattr(
                    settings.engine_limits, f"{engine}_min_remaining_pct"
                ),
                "available": installed,
            }

        # shortcut: Count every item as queued, replace when item status is computed.
        queue = {
            "queued": queued,
            "in_progress": 0,
            "ready": 0,
            "blocked": 0,
            "failed": 0,
        }
        data = {
            "home": str(root),
            "worker_version": __version__,
            "running": running,
            "queue": queue,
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
            "Queue: " + ", ".join(f"{count} {state}" for state, count in queue.items()),
            f"Last run: {last_run['run_id']}" if last_run else "No runs recorded",
            f"Next run due: {next_run_due_at or '-'}",
            *(f"Warning: {warning}" for warning in warnings),
        ]
        return ok(data, json_output=args.json, summary="\n".join(lines))


COMMANDS = [Status]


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
    except Exception:  # noqa: BLE001 -- The CLI must return a structured error for unexpected failures.
        traceback.print_exc()
        return fail(ERROR, "Unexpected error", json_output=json_output)


if __name__ == "__main__":
    sys.exit(main())
