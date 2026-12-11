import os
from pathlib import Path
from tempfile import TemporaryDirectory
from uuid import uuid4

DEFAULT_HOME = "~/Library/Application Support/Papercast"


def home(arg: str | Path | None = None) -> Path:
    if arg is None:
        arg = os.getenv("PAPERCAST_HOME") or DEFAULT_HOME
    return Path(arg).expanduser().absolute()


def db_path(root: Path) -> Path:
    return root / "papercast.db"


def device_id(root: Path) -> str:
    path = root / "device_id"
    try:
        return path.read_text(encoding="ascii")
    except FileNotFoundError:
        with TemporaryDirectory(dir=root) as temporary:
            candidate = Path(temporary) / path.name
            value = uuid4().hex
            candidate.write_text(value, encoding="ascii")
            try:
                path.hardlink_to(candidate)
            except FileExistsError:
                return path.read_text(encoding="ascii")
            return value


def lock_path(root: Path) -> Path:
    return root / "papercast.lock"


def library_dir(root: Path) -> Path:
    return root / "library"


def voices_dir(root: Path) -> Path:
    return root / "voices"


def jobs_dir(root: Path) -> Path:
    return root / "jobs"


def logs_dir(root: Path) -> Path:
    return root / "logs"


def config_path(root: Path) -> Path:
    return root / "config.toml"


def observed_models_path(root: Path) -> Path:
    return root / "observed_models.json"
