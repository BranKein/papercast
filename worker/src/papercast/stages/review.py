import os
import re
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path
from sqlite3 import Connection
from tempfile import TemporaryDirectory

from papercast import prompts, queue
from papercast.config import Config
from papercast.engines import registry
from papercast.engines.base import Engine
from papercast.engines.usage import Usage
from papercast.stages import StageOutcome as ReviewOutcome
from papercast.stages import run_engine_stage

_TRACK_ML = (
    "Introduction",
    "Related Works",
    "Method",
    "Experiments & Results",
    "Conclusion",
)
_CHI_SYSTEM_NAMES = ("System Design", "Research Questions & Approach", "Approach")
_TRACK_CHI = (
    "Introduction",
    "Related Works",
    _CHI_SYSTEM_NAMES,
    "Study Design",
    "Findings",
    "Discussion & Conclusion",
)
MIN_CHARS = 2000  # shortcut: fixed minimum length, make it configurable after reviewing real output.
_HEADER = (
    ("Title", "no_title"),
    ("Venue", "no_venue"),
    ("One line summary", "no_summary_line"),
)
_SECTION = re.compile(r"^## \d+\) (.+?)\s*$")


def check(text: str) -> list[str]:
    lines = text.splitlines()
    issues = []
    head = [line for line in lines if line.strip()][:3]
    for (label, code), line in zip(_HEADER, head + [""] * 3):
        if not re.match(rf"{label}\s*:", line):
            issues.append(code)
    if len(text.strip()) < MIN_CHARS:
        issues.append("too_short")

    seen = [m.group(1) for line in lines if (m := _SECTION.match(line))]
    track = _TRACK_CHI if {"Study Design", "Findings"} & set(seen) else _TRACK_ML
    expected = []
    for part in track:
        names = (part,) if isinstance(part, str) else part
        found = next((n for n in names if n in seen), names[0])
        expected.append(found)
        if found not in seen:
            issues.append(f"missing_section:{found}")
    issues.extend(f"extra_section:{n}" for n in seen if n not in expected)
    if [n for n in seen if n in expected] != [n for n in expected if n in seen]:
        issues.append("wrong_order")

    last = next(
        (i for i in reversed(range(len(lines))) if _SECTION.match(lines[i])), None
    )
    if last is not None and "저자들이 언급한 Limitations" not in "\n".join(
        lines[last:]
    ):
        issues.append("no_limitations")
    return issues


def _prompt(item: dict, home: Path, paper_text: str) -> str:
    guide = prompts.load("review", home)
    if not re.sub(r"<!--.*?-->", "", guide, flags=re.DOTALL).strip():
        guide = "별도 지침 없음"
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

    def validate(text: str) -> str | None:
        issues = check(text)
        return "check_failed:" + ",".join(issues) if issues else None

    outcome, text = run_engine_stage(
        "review",
        home,
        directory,
        config,
        prompt=lambda: prompt,
        validate=validate,
        installed=installed,
        read_usage=read_usage,
        get_engine=get_engine,
        workdir_timeout_s=workdir_timeout_s,
        job_files=("paper.pdf", "paper.txt"),
    )
    outcome = replace(outcome, warnings=warnings + outcome.warnings)
    if text is None:
        return outcome
    try:
        with TemporaryDirectory(dir=directory) as temporary:
            draft = Path(temporary) / "review.md"
            draft.write_text(text, encoding="utf-8")
            os.replace(draft, directory / "review.md")
    except (OSError, UnicodeError):
        return replace(outcome, state="failed", error="review_write_error")
    return outcome


def apply(connection: Connection, item_id: str, outcome: ReviewOutcome) -> None:
    queue.set_stage_result(
        connection,
        item_id,
        "review",
        state=outcome.state,
        move_to_top=outcome.state == "pending",
        error=outcome.error,
        resets_at=outcome.resets_at,
        engine=outcome.engine,
        model=outcome.model,
        model_used=outcome.model_used,
        fallback_used=outcome.fallback_used,
        models={"review": outcome.model_record()},
    )
