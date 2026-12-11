"""Generate and check a Deep Dive podcast script."""

import json
import os
import re
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path
from sqlite3 import Connection
from tempfile import TemporaryDirectory

from papercast import prompts, queue, script_check
from papercast.config import Config
from papercast.engines import registry
from papercast.engines.base import Engine
from papercast.engines.usage import Usage
from papercast.stages import StageOutcome as ScriptOutcome
from papercast.stages import run_engine_stage

MAX_EXPANSIONS = 2
FENCE = re.compile(r"```(?:json)?[^\S\n]*\n(.*?)\n```", re.DOTALL | re.IGNORECASE)
LINE_NUMBER = re.compile(r"^line [0-9]+: ")
# shortcut: Map checker messages to safe codes until the checker exposes structured issues.
CHECK_CODES = {
    "total ": "too_short",
    "line over 180 chars": "line_too_long",
    "A (릴리) has ": "speaker_balance",
    "critique lines ": "critique_coverage",
    "'사용자님' ": "listener_mentions",
    "last line ": "closing_question",
    "chapters should be ": "chapter_structure",
    "critique should be woven in": "critique_chapter",
    "chapter start_line ": "chapter_starts",
    "bad speaker ": "bad_speaker",
    "bad style ": "bad_style",
    "tts_text has ": "tts_characters",
    "same speaker twice ": "speaker_order",
}


def _render(template: str, values: dict[str, str]) -> str:
    if any("{{" + name + "}}" not in template for name in values):
        raise prompts.PromptError("Missing required script placeholders")
    return prompts.render(template, values)


def _json(draft: dict) -> str:
    return json.dumps(draft, ensure_ascii=False, allow_nan=False, indent=2) + "\n"


def _parse(text: str) -> tuple[dict | None, str | None]:
    text = text.strip()
    if fenced := FENCE.fullmatch(text):
        text = fenced[1]
    try:
        raw = json.loads(text)
    except (ValueError, RecursionError):
        return None, "invalid_json"
    try:
        draft = script_check.fill_start_lines(raw)
        if script_check._schema_errors(draft) or any(
            ("critique" in line and type(line["critique"]) is not bool)
            or ("pause_after_ms" in line and type(line["pause_after_ms"]) is not int)
            for line in draft["lines"]
        ):
            return None, "invalid_script"
        _json(draft).encode("utf-8")
    except (TypeError, ValueError, RecursionError):
        return None, "invalid_script"
    return draft, None


def _codes(errors: list[str]) -> tuple[str, ...]:
    codes = []
    for error in errors:
        error = LINE_NUMBER.sub("", error, count=1)
        code = next(
            (code for prefix, code in CHECK_CODES.items() if error.startswith(prefix)),
            "invalid_script",
        )
        codes.append(code)
    return tuple(dict.fromkeys(codes))


def _report(draft: dict) -> str:
    summary = script_check.summarize(draft)
    chapter_sizes = zip(summary["chapters"], summary["chapter_chars"], strict=True)
    measurements = [f"전체 {summary['tts_chars']}자"]
    measurements.extend(f"{title} {chars}자" for title, chars in chapter_sizes)
    issues = [f"FAIL: {error}" for error in script_check.check(draft)]
    return "\n".join([*measurements, *(issues or ["PASS"])])


def _write_draft(directory: Path, draft: dict) -> None:
    output = directory / "script.draft.json"
    with TemporaryDirectory(dir=directory) as temporary:
        staged = Path(temporary) / output.name
        staged.write_text(_json(draft), encoding="utf-8")
        os.replace(staged, output)


def _write_script(directory: Path, draft: dict) -> None:
    json_path = directory / "script.json"
    md_path = directory / "script.md"
    with TemporaryDirectory(dir=directory) as temporary:
        scratch = Path(temporary)
        staged_json = scratch / json_path.name
        staged_md = scratch / md_path.name
        staged_json.write_text(_json(draft), encoding="utf-8")
        staged_md.write_text(script_check.to_md(draft), encoding="utf-8")
        previous_md = scratch / "previous.md"
        try:
            os.link(md_path, previous_md, follow_symlinks=False)
        except FileNotFoundError:
            previous_md = None

        # shortcut: Publish JSON last and restore Markdown on I/O errors, add pair-level recovery if crash consistency is needed.
        os.replace(staged_md, md_path)
        try:
            os.replace(staged_json, json_path)
        except OSError:
            if previous_md is None:
                md_path.unlink()
            else:
                os.replace(previous_md, md_path)
            raise


def run(
    item: dict,
    home: Path,
    config: Config,
    *,
    installed: Callable[[str], bool],
    read_usage: Callable[[str], Usage | None],
    get_engine: Callable[[str], Engine] = registry.get,
    workdir_timeout_s: int = 1800,
) -> ScriptOutcome:
    try:
        directory = queue._writable_item_dir(home, item["id"])
    except ValueError:
        return ScriptOutcome("failed", error="invalid_item_dir")
    try:
        with (directory / "paper.txt").open(encoding="utf-8") as paper:
            paper_text = paper.read(prompts.MAX_PAPER_CHARS + 1)
    except FileNotFoundError:
        if not item.get("stages", {}).get("fetch", {}).get("imported"):
            return ScriptOutcome("failed", error="paper_text_missing")
        paper_text = ""
    except (OSError, UnicodeError):
        return ScriptOutcome("failed", error="paper_text_error")
    try:
        review = (directory / "review.md").read_text(encoding="utf-8")
    except FileNotFoundError:
        return ScriptOutcome("failed", error="review_missing")
    except (OSError, UnicodeError):
        return ScriptOutcome("failed", error="review_error")

    warnings = []
    if len(paper_text) > prompts.MAX_PAPER_CHARS:
        paper_text = paper_text[: prompts.MAX_PAPER_CHARS]
        warnings.append("paper_truncated")
    sources = {
        "paper_text": paper_text.replace("</paper>", "&lt;/paper&gt;"),
        "review": review.replace("</review>", "&lt;/review&gt;"),
    }
    fallback_used = False
    parts: dict[str, dict] = {}
    draft = None

    def call(
        stage: str,
        make_prompt: Callable[[], str],
        validate: Callable[[str], str | None],
        *,
        attempts: int = 3,
    ) -> ScriptOutcome:
        def record(outcome: ScriptOutcome) -> None:
            nonlocal fallback_used
            fallback_used |= outcome.fallback_used
            part = outcome.model_record()
            if stage in parts:
                part["fallback_used"] |= parts[stage]["fallback_used"]
            parts[stage] = part

        outcome, _ = run_engine_stage(
            stage,
            home,
            directory,
            config,
            prompt=make_prompt,
            validate=validate,
            installed=installed,
            read_usage=read_usage,
            get_engine=get_engine,
            workdir_timeout_s=workdir_timeout_s,
            attempts=attempts,
            recheck_quota=True,
            record_call=record,
        )
        warnings.extend(outcome.warnings)
        return outcome

    def accept(text: str) -> str | None:
        nonlocal draft
        parsed, error = _parse(text)
        if parsed is not None:
            draft = parsed
        return error

    try:
        writer_template = prompts.load("script_writer", home)
        writer_prompt = _render(writer_template, sources)
    except prompts.PromptMissing:
        return ScriptOutcome("failed", error="prompt_missing", warnings=tuple(warnings))
    except (OSError, ValueError):
        return ScriptOutcome("failed", error="prompt_error", warnings=tuple(warnings))

    writer = call("script_writer", lambda: writer_prompt, accept)

    def finish(outcome: ScriptOutcome) -> ScriptOutcome:
        if outcome.state != "done" and draft is not None:
            try:
                _write_draft(directory, draft)
            except (OSError, UnicodeError):
                warnings.append("script_draft_write_error")
        return replace(
            outcome,
            engine=writer.engine,
            model=writer.model,
            model_used=writer.model_used,
            models=parts,
            fallback_used=fallback_used,
            warnings=tuple(dict.fromkeys(warnings)),
        )

    if writer.state != "done":
        return finish(writer)

    writer_guide = _render(
        writer_template,
        {"paper_text": "(아래 논문 본문 참고)", "review": "(아래 리뷰 참고)"},
    )
    expansions = 0
    expander_blocked = False

    def pass_prompt(stage: str) -> str:
        return _render(
            prompts.load(stage, home),
            {
                **sources,
                "writer_guide": writer_guide,
                "script_json": _json(draft),
                "check_report": _report(draft),
            },
        )

    def expand(text: str) -> str | None:
        nonlocal draft
        expanded, _ = _parse(text)
        if expanded is not None and (
            script_check.summarize(expanded)["tts_chars"]
            >= script_check.summarize(draft)["tts_chars"]
        ):
            draft = expanded
        return None

    def fill() -> ScriptOutcome | None:
        nonlocal expansions, expander_blocked
        while (
            not expander_blocked
            and expansions < MAX_EXPANSIONS
            and script_check.summarize(draft)["tts_chars"] < script_check.MIN_DEEP
        ):
            expansions += 1
            outcome = call(
                "script_expander",
                lambda: pass_prompt("script_expander"),
                expand,
                attempts=1,
            )
            if outcome.state == "waiting_quota":
                expander_blocked = True
                warnings.append("expander_skipped")
            elif outcome.state == "failed":
                return outcome
        return None

    expansion_failure = None
    short = False
    last_check_error = None

    def edit(text: str) -> str | None:
        nonlocal expansion_failure, short, last_check_error
        if error := accept(text):
            return last_check_error or error
        expansion_failure = fill()
        if expansion_failure is not None:
            return None
        codes = _codes(script_check.check(draft))
        short = codes == ("too_short",)
        last_check_error = (
            "check_failed:" + ",".join(codes) if codes and not short else None
        )
        return last_check_error

    try:
        if outcome := fill():
            return finish(outcome)
        editor = call("script_editor", lambda: pass_prompt("script_editor"), edit)
    except prompts.PromptMissing:
        return finish(ScriptOutcome("failed", error="prompt_missing"))
    except (OSError, ValueError):
        return finish(ScriptOutcome("failed", error="prompt_error"))

    outcome = expansion_failure or editor
    if outcome.state == "done":
        if short:
            warnings.append("script_short")
        try:
            _write_script(directory, draft)
        except (OSError, UnicodeError):
            outcome = replace(outcome, state="failed", error="script_write_error")
    return finish(outcome)


def apply(connection: Connection, item_id: str, outcome: ScriptOutcome) -> None:
    queue.set_stage_result(
        connection,
        item_id,
        "script",
        state=outcome.state,
        error=outcome.error,
        resets_at=outcome.resets_at,
        engine=outcome.engine,
        model=outcome.model,
        model_used=outcome.model_used,
        fallback_used=outcome.fallback_used,
        models=outcome.models if outcome.models is not None else {},
    )
