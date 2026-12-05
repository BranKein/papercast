import fcntl
import json
from contextlib import contextmanager
from pathlib import Path


class Busy(Exception):
    pass


@contextmanager
def acquire(path: Path, info: dict):
    path.parent.mkdir(parents=True, exist_ok=True)
    # Keep the inode so all workers continue to lock the same file.
    with path.open("a", encoding="utf-8") as stream:
        try:
            fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise Busy("Another worker is running") from error

        metadata = json.dumps(info)
        stream.seek(0)
        stream.truncate()
        stream.write(metadata)
        stream.flush()
        yield


def read_holder(path: Path) -> dict | None:
    try:
        stream = path.open(encoding="utf-8")
    except FileNotFoundError:
        return None
    with stream:
        try:
            fcntl.flock(stream, fcntl.LOCK_SH | fcntl.LOCK_NB)
        except BlockingIOError:
            try:
                holder = json.load(stream)
            except ValueError:
                return None
            if (
                isinstance(holder, dict)
                and {"pid", "run_id", "trigger", "started_at"} <= holder.keys()
            ):
                return holder
    return None
