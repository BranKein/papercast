import shutil
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from dataclasses import dataclass, replace
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import Literal

from papercast import paths, runlog
from papercast.config import Config, EngineConfig
from papercast.engines import observed, select
from papercast.engines.base import Engine, EngineRequest
from papercast.engines.usage import Usage


@dataclass(frozen=True)
class StageOutcome:
    state: Literal["done", "failed", "waiting_quota"]
    error: str | None = None
    resets_at: str | None = None
    engine: str | None = None
    model: str | None = None
    fallback_used: bool = False
    warnings: tuple[str, ...] = ()
    model_used: str | None = None
    models: dict[str, dict] | None = None

    def model_record(self) -> dict:
        return {
            "engine": self.engine,
            "model": self.model or None,
            "model_used": self.model_used,
            "fallback_used": self.fallback_used,
        }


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


def run_engine_stage(
    stage: str,
    home: Path,
    directory: Path,
    config: Config,
    *,
    prompt: Callable[[], str],
    validate: Callable[[str], str | None],
    installed: Callable[[str], bool],
    read_usage: Callable[[str], Usage | None],
    get_engine: Callable[[str], Engine],
    workdir_timeout_s: int,
    job_files: tuple[str, ...] = (),
    attempts: int = 3,
    recheck_quota: bool = False,
    record_call: Callable[[StageOutcome], None] | None = None,
) -> tuple[StageOutcome, str | None]:
    """Retry rejected output once on the same engine, then once on the fallback."""
    settings = config.engines[stage]
    outcome = StageOutcome("failed")
    for attempt in range(attempts):
        if attempt == 0:
            candidate = settings
        elif attempt == 1:
            assert outcome.engine is not None
            candidate = EngineConfig(outcome.engine, "", outcome.model or "")
        else:
            if (
                settings.engine == "fake"
                or outcome.fallback_used
                or not settings.fallback
                or settings.fallback == settings.engine
            ):
                break
            candidate = EngineConfig(settings.fallback, "", settings.fallback_model)

        if attempt != 1 or recheck_quota:
            choice = select.choose(
                candidate,
                config.engine_limits,
                installed=installed,
                read_usage=read_usage,
                fallback_models={settings.fallback: settings.fallback_model},
            )
            if isinstance(choice, select.Blocked):
                if attempt and not recheck_quota:
                    break
                return replace(
                    outcome,
                    state="waiting_quota",
                    error=choice.reason,
                    resets_at=choice.resets_at,
                    engine=outcome.engine or choice.engine,
                ), None
            outcome = replace(
                outcome,
                engine=choice.engine,
                model=choice.model,
                model_used=outcome.model_used
                if choice.engine == outcome.engine
                else None,
                fallback_used=outcome.fallback_used
                or choice.fallback_used
                or attempt == 2,
                warnings=tuple(dict.fromkeys(outcome.warnings + choice.warnings)),
            )
            if attempt != 1:
                engine = get_engine(choice.engine)

        request_prompt = prompt()
        try:
            with job_dir(home, directory, job_files) as job:
                result = engine.run(
                    EngineRequest(
                        stage=stage,
                        prompt=request_prompt,
                        model=outcome.model or "",
                        workdir=job,
                        timeout_s=workdir_timeout_s,
                    )
                )
        except OSError:
            runlog.write(
                "engine",
                item=directory.name,
                stage=stage,
                attempt=attempt + 1,
                engine=outcome.engine,
                kind="job_dir_error",
            )
            return replace(outcome, error="job_dir_error"), None
        runlog.write(
            "engine",
            item=directory.name,
            stage=stage,
            attempt=attempt + 1,
            engine=result.engine,
            model=result.model,
            model_used=result.model_used or None,
            fallback_used=outcome.fallback_used,
            kind=result.kind,
            exit_code=result.exit_code,
            elapsed_s=round(result.elapsed_s, 1),
            error=result.error,
            stderr_tail=result.stderr_tail or None,
        )
        outcome = replace(outcome, model_used=result.model_used or outcome.model_used)
        if record_call is not None:
            record_call(outcome)
        if not result.ok:
            state = "waiting_quota" if result.kind == "limit_reached" else "failed"
            return replace(outcome, state=state, error=result.kind), None
        if not outcome.model and result.model_used and result.engine != "fake":
            observed.record(home, result.engine, result.model_used)
        error = validate(result.text)
        if error is not None:
            runlog.write(
                "validation",
                item=directory.name,
                stage=stage,
                attempt=attempt + 1,
                error=error,
                chars=len(result.text),
            )
        if error is None:
            return replace(outcome, state="done", error=None), result.text
        outcome = replace(outcome, error=error)
    return outcome, None
