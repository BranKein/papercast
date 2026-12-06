import shutil
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory

from papercast import paths


@contextmanager
def job_dir(home: Path, item_dir: Path, names: tuple[str, ...]) -> Iterator[Path]:
    """Throwaway engine workdir holding only copies of the named files (security.md 3.1)."""
    root = paths.jobs_dir(home)
    root.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=root) as temporary:
        job = Path(temporary)
        for name in names:
            if (item_dir / name).is_file():
                shutil.copyfile(item_dir / name, job / name)
        yield job
