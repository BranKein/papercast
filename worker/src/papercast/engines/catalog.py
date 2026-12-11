import json
import shutil
import subprocess

from papercast.engines.base import scrubbed_env


def codex_models() -> list[str]:
    env = scrubbed_env()
    codex = shutil.which("codex", path=env.get("PATH"))
    if codex is None:
        return []
    try:
        result = subprocess.run(
            [codex, "debug", "models"],
            env=env,
            capture_output=True,
            stdin=subprocess.DEVNULL,
            timeout=10,
            check=True,
        )
        data = json.loads(result.stdout)
    except (OSError, subprocess.SubprocessError, ValueError, RecursionError):
        return []
    if not isinstance(data, dict) or not isinstance(data.get("models"), list):
        return []

    models = []
    for model in data["models"]:
        if not isinstance(model, dict) or model.get("visibility") != "list":
            continue
        slug = model.get("slug")
        if isinstance(slug, str) and slug:
            priority = model.get("priority")
            models.append((priority if type(priority) is int else float("inf"), slug))
    models.sort(key=lambda model: model[0])
    return [slug for _, slug in models]
