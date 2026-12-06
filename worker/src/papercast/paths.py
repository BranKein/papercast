import os
from pathlib import Path

DEFAULT_HOME = "~/Library/Application Support/Papercast"


def home(arg: str | Path | None = None) -> Path:
    if arg is None:
        arg = os.getenv("PAPERCAST_HOME") or DEFAULT_HOME
    return Path(arg).expanduser().absolute()


def db_path(root: Path) -> Path:
    return root / "papercast.db"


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
