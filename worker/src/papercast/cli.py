import argparse
import json
import os
import shutil
import sqlite3
import sys
import traceback
from contextlib import closing
from datetime import UTC, datetime, timedelta
from pathlib import Path

from papercast import __version__, config, db, lock, paths, queue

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
                "min_remaining_pct": getattr(
                    settings.engine_limits, f"{engine}_min_remaining_pct"
                ),
                "available": installed,
            }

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
            *(f"Warning: {warning}" for warning in warnings),
        ]
        return ok(data, json_output=args.json, summary="\n".join(lines))


def _nonnegative_int(value: str) -> int:
    number = int(value)
    if not 0 <= number < 2**63:
        raise argparse.ArgumentTypeError("expected a nonnegative 64-bit integer")
    return number


def _item_output(args: argparse.Namespace, root: Path, row: sqlite3.Row) -> int:
    item = queue.item_json(root, row)
    return ok({"item": item}, json_output=args.json, summary=_item_summary(item))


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
        # shortcut: Runs are not linked to items yet, link in pc-dc9.7.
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


class Retry:
    @staticmethod
    def register(subparsers):
        parser = subparsers.add_parser(
            "retry", help="Retry a failed or blocked stage", allow_abbrev=False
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


COMMANDS = [Status, Add, List, Show, Move, Target, Retry, Remove]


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
