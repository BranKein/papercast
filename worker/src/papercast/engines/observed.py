import fcntl
import json
import os
from pathlib import Path
from tempfile import NamedTemporaryFile

from papercast.paths import observed_models_path


def read(home: Path) -> dict[str, str]:
    try:
        data = json.loads(observed_models_path(home).read_text(encoding="utf-8"))
    except (OSError, ValueError, RecursionError):
        return {}
    if not isinstance(data, dict):
        return {}
    return {engine: model for engine, model in data.items() if isinstance(model, str)}


def record(home: Path, engine: str, model_used: str) -> None:
    path = observed_models_path(home)
    try:
        home.mkdir(parents=True, exist_ok=True)
        # Lock a stable file while replacing the JSON file underneath readers.
        with path.with_suffix(".lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            models = read(home)
            if models.get(engine) == model_used:
                return
            models[engine] = model_used
            temporary = None
            try:
                with NamedTemporaryFile(
                    mode="w", encoding="utf-8", dir=home, delete=False
                ) as stream:
                    temporary = Path(stream.name)
                    json.dump(models, stream)
                os.replace(temporary, path)
            finally:
                if temporary is not None:
                    temporary.unlink(missing_ok=True)
    except OSError:
        pass
