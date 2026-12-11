import json
import os
import re
import shutil
from dataclasses import replace
from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic

from .base import CliResult, EngineRequest, EngineResult, run_cli, scrubbed_env

# `codex exec` echoes the prompt and tool output on stdout/stderr, so only the final answer file is held to the request's limit.
_TRANSCRIPT_BYTES = 16 * 1024 * 1024


class CodexEngine:
    name = "codex"

    def run(self, request: EngineRequest) -> EngineResult:
        started = monotonic()
        result = CliResult(
            "error", 0, error="Could not prepare Codex's output directory."
        )
        try:
            workdir = request.workdir.resolve(strict=True)
            with TemporaryDirectory(dir=workdir, prefix=".codex-") as scratch:
                last_message = Path(scratch) / "last_message.txt"
                argv = [
                    "codex",
                    "--no-daemon",
                    "exec",
                    "-C",
                    str(workdir),
                    "--skip-git-repo-check",
                    # Keep the normal auth home while ignoring its configuration.
                    "--ignore-user-config",
                    "--ephemeral",
                    *_permission_args(workdir),
                    "--output-last-message",
                    str(last_message),
                ]
                if request.model:
                    argv.extend(["-m", request.model])
                argv.append("-")
                result = run_cli(
                    argv,
                    cwd=workdir,
                    env=scrubbed_env(),
                    stdin_text=request.prompt,
                    timeout_s=request.timeout_s,
                    max_output_bytes=_TRANSCRIPT_BYTES,
                )
                if result.kind == "ok":
                    result = _read_answer(
                        last_message, result, request.max_output_bytes
                    )
        except OSError:
            result = replace(
                result,
                kind="error",
                text="",
                error="Could not use Codex's output directory.",
            )
        model = re.search(r"(?m)^model: (\S+)$", result.stderr_head)
        return replace(result, elapsed_s=monotonic() - started).for_engine(
            self.name, request.model, model[1] if model else ""
        )


def _permission_args(workdir: Path) -> list[str]:
    # Model tools can read jobs/<job_id> and the minimal system paths.
    # The CLI host writes the final answer outside the model's tool sandbox.
    # The sandbox helper re-executes codex, so its install dirs must be readable too.
    found = shutil.which("codex", path=scrubbed_env().get("PATH"))
    dirs = {workdir}
    if found:
        dirs |= {Path(found).parent, Path(os.path.realpath(found)).parent}
    grants = "".join(
        f', {json.dumps(str(path), ensure_ascii=False)} = "read"'
        for path in sorted(dirs)
    )
    profile = (
        'permissions={ papercast = { filesystem = { ":minimal" = "read"'
        f"{grants}"
        " }, network = { enabled = false } } }"
    )
    return [
        "-c",
        'default_permissions="papercast"',
        "-c",
        profile,
        "-c",
        'approval_policy="never"',
        "-c",
        'web_search="disabled"',
        "--disable",
        "apps",
        "--disable",
        "hooks",
        "--disable",
        "plugins",
    ]


def _read_answer(path: Path, result: CliResult, max_output_bytes: int) -> CliResult:
    try:
        with path.open("rb") as stream:
            answer = stream.read(max_output_bytes + 1)
    except OSError:
        return replace(
            result, kind="error", text="", error="Could not read Codex's final answer."
        )
    if len(answer) > max_output_bytes:
        return replace(
            result,
            kind="output_too_large",
            text="",
            error="Codex's final answer exceeded its byte limit.",
        )
    return replace(result, text=answer.decode("utf-8", errors="replace"))
