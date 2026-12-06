import os
import re
from collections.abc import Callable
from dataclasses import dataclass, replace
from pathlib import Path
from sqlite3 import Connection
from tempfile import TemporaryDirectory
from typing import Literal

from papercast import prompts, queue
from papercast.config import Config, EngineConfig
from papercast.engines import registry, select
from papercast.engines.base import Engine, EngineRequest
from papercast.engines.usage import Usage
from papercast.stages import job_dir

REQUIRED_SECTIONS = (
    "한 줄 요약",
    "문제와 동기",
    "핵심 아이디어·방법",
    "실험과 결과",
    "기여 정리",
    "비판적 검토",
    "열린 질문",
    "더 읽을거리",
)
MIN_CHARS = 2000  # shortcut: fixed minimum length, make it configurable after reviewing real output.


def check(text: str) -> list[str]:
    lines = text.splitlines()
    issues = []
    first_line = next((line for line in lines if line.strip()), "")
    if not first_line.startswith("# "):
        issues.append("no_title")
    if len(text.strip()) < MIN_CHARS:
        issues.append("too_short")

    seen = []
    in_further_reading = has_items = False
    for line in lines:
        if line.startswith(("## ", "# ")):
            heading = line.partition(" ")[2].rstrip()
            in_further_reading = line.startswith("## ") and heading == "더 읽을거리"
            if line.startswith("## ") and heading in REQUIRED_SECTIONS:
                seen.append(heading)
        elif in_further_reading and line.startswith("- ") and line[2:].strip():
            has_items = True

    issues.extend(
        f"missing_section:{name}" for name in REQUIRED_SECTIONS if name not in seen
    )
    if seen != [name for name in REQUIRED_SECTIONS if name in seen]:
        issues.append("wrong_order")
    if "더 읽을거리" in seen and not has_items:
        issues.append("no_further_reading_items")
    return issues


@dataclass(frozen=True)
class ReviewOutcome:
    state: Literal["done", "failed", "waiting_quota"]
    error: str | None = None
    resets_at: str | None = None
    engine: str | None = None
    model: str | None = None
    fallback_used: bool = False
    warnings: tuple[str, ...] = ()


def _prompt(item: dict, home: Path, paper_text: str) -> str:
    guide = prompts.load("review", home)
    if not re.sub(r"<!--.*?-->", "", guide, flags=re.DOTALL).strip():
        guide = "별도 지침 없음"
    try:
        profile = (home / "research_profile.md").read_text(encoding="utf-8")
    except FileNotFoundError:
        profile = ""
    rules = prompts.load("review_rules", home)
    if "{{review_guide}}" not in rules or "{{paper_text}}" not in rules:
        raise prompts.PromptError("Missing required review placeholders")
    title = " ".join((item.get("title") or "").split())
    ref = " ".join(item["source"]["ref"].split())
    return prompts.render(
        rules,
        {
            "review_guide": guide,
            "paper_text": paper_text,
            "research_profile": profile,
            "paper_meta": " — ".join(filter(None, (title, ref))),
        },
    )


def run(
    item: dict,
    home: Path,
    config: Config,
    *,
    installed: Callable[[str], bool],
    read_usage: Callable[[str], Usage | None],
    get_engine: Callable[[str], Engine] = registry.get,
    workdir_timeout_s: int = 1800,
) -> ReviewOutcome:
    try:
        directory = queue._writable_item_dir(home, item["id"])
    except ValueError:
        return ReviewOutcome("failed", error="invalid_item_dir")
    try:
        with (directory / "paper.txt").open(encoding="utf-8") as paper:
            paper_text = paper.read(prompts.MAX_PAPER_CHARS + 1)
    except FileNotFoundError:
        return ReviewOutcome("failed", error="paper_text_missing")
    except (OSError, UnicodeError):
        return ReviewOutcome("failed", error="paper_text_error")

    warnings = ()
    if len(paper_text) > prompts.MAX_PAPER_CHARS:
        paper_text = paper_text[: prompts.MAX_PAPER_CHARS]
        warnings = ("paper_truncated",)
    try:
        prompt = _prompt(item, home, paper_text)
    except prompts.PromptMissing:
        return ReviewOutcome("failed", error="prompt_missing", warnings=warnings)
    except (OSError, ValueError):
        return ReviewOutcome("failed", error="prompt_error", warnings=warnings)

    stage = config.engines["review"]
    choice = select.choose(
        stage, config.engine_limits, installed=installed, read_usage=read_usage
    )
    if isinstance(choice, select.Blocked):
        return ReviewOutcome(
            "waiting_quota",
            error=choice.reason,
            resets_at=choice.resets_at,
            engine=choice.engine,
            warnings=warnings,
        )

    outcome = ReviewOutcome(
        "failed",
        engine=choice.engine,
        model=choice.model,
        fallback_used=choice.fallback_used,
        warnings=warnings + choice.warnings,
    )
    engine = get_engine(choice.engine)
    for attempt in range(3):
        if attempt == 2:
            if (
                outcome.fallback_used
                or not stage.fallback
                or stage.fallback == stage.engine
            ):
                break
            # shortcut: use the adapter's default model until fallback models are configurable.
            fallback = select.choose(
                EngineConfig(stage.fallback, fallback=""),
                config.engine_limits,
                installed=installed,
                read_usage=read_usage,
            )
            if isinstance(fallback, select.Blocked):
                break
            outcome = replace(
                outcome,
                engine=fallback.engine,
                model=fallback.model,
                fallback_used=True,
                warnings=tuple(dict.fromkeys(outcome.warnings + fallback.warnings)),
            )
            engine = get_engine(fallback.engine)

        try:
            with job_dir(home, directory, ("paper.pdf", "paper.txt")) as job:
                result = engine.run(
                    EngineRequest(
                        stage="review",
                        prompt=prompt,
                        model=outcome.model or "",
                        workdir=job,
                        timeout_s=workdir_timeout_s,
                    )
                )
        except OSError:
            return replace(outcome, error="job_dir_error")
        if not result.ok:
            state = "waiting_quota" if result.kind == "limit_reached" else "failed"
            return replace(outcome, state=state, error=result.kind)
        issues = check(result.text)
        if issues:
            outcome = replace(outcome, error="check_failed:" + ",".join(issues))
            continue

        try:
            with TemporaryDirectory(dir=directory) as temporary:
                draft = Path(temporary) / "review.md"
                draft.write_text(result.text, encoding="utf-8")
                os.replace(draft, directory / "review.md")
        except (OSError, UnicodeError):
            return replace(outcome, error="review_write_error")
        return replace(outcome, state="done", error=None)
    return outcome


def apply(connection: Connection, item_id: str, outcome: ReviewOutcome) -> None:
    queue.set_stage_result(
        connection,
        item_id,
        "review",
        state=outcome.state,
        error=outcome.error,
        resets_at=outcome.resets_at,
        engine=outcome.engine,
        model=outcome.model,
    )
