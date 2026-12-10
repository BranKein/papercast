"""Validate podcast scripts and render their display text as Markdown."""

import re
from itertools import pairwise

NAMES = {"A": "릴리", "B": "제임스"}
STYLES = {
    "calm",
    "curious",
    "excited",
    "surprised",
    "skeptical",
    "amused",
    "thoughtful",
    "warm",
}
MIN_DEEP = 10200
BAD_TTS = re.compile(r"[^가-힣\s.,?!…~]")


def _schema_errors(script: dict) -> list[str]:
    if not isinstance(script, dict):
        return ["script must be an object"]

    errors = []
    if not isinstance(script.get("title"), str):
        errors.append("title must be a string")

    fields = {
        "lines": {"speaker": str, "text": str, "tts_text": str, "style": str},
        "chapters": {"title": str, "start_line": int},
    }
    for key, required in fields.items():
        items = script.get(key)
        if not isinstance(items, list):
            errors.append(f"{key} must be an array")
            continue
        for i, item in enumerate(items):
            if not isinstance(item, dict):
                errors.append(f"{key}[{i}] must be an object")
                continue
            for field, expected in required.items():
                if type(item.get(field)) is not expected:
                    kind = "a string" if expected is str else "an integer"
                    errors.append(f"{key}[{i}].{field} must be {kind}")
    return errors


def _a_share(lines: list[dict], total: int) -> float:
    a_chars = sum(len(line["tts_text"]) for line in lines if line["speaker"] == "A")
    return a_chars / total if total else 0.0


def _critique_counts(lines: list[dict], starts: list[int]) -> tuple[int, int]:
    criticism = [i for i, line in enumerate(lines) if line.get("critique")]
    chapters = {
        max((start for start in starts if start <= i), default=None) for i in criticism
    }
    chapters.discard(None)
    return len(criticism), len(chapters)


def summarize(script: dict) -> dict:
    """Measure a structurally valid script, including drafts that fail content checks."""
    lines, chapters = script["lines"], script["chapters"]
    tts = [line["tts_text"] for line in lines]
    lengths = [len(line) for line in tts]
    total = sum(lengths)
    starts = [chapter["start_line"] for chapter in chapters]
    critique_lines, critique_chapters = _critique_counts(lines, starts)
    return {
        "lines": len(lines),
        "tts_chars": total,
        "minutes": total / 420,
        "longest": max(lengths, default=0),
        "over120": sum(length > 120 for length in lengths),
        "a_share": _a_share(lines, total),
        "chapters": [chapter["title"] for chapter in chapters],
        "critique_lines": critique_lines,
        "critique_chapters": critique_chapters,
        "listener_mentions": sum(line.count("사용자님") for line in tts),
        "chapter_chars": [
            sum(lengths[a:b]) for a, b in pairwise([*starts, len(lines)])
        ],
    }


def check(script: dict, deep: bool = True) -> list[str]:
    """Return schema or content errors without printing a report."""
    if errors := _schema_errors(script):
        return errors

    lines, chapters = script["lines"], script["chapters"]
    tts = [line["tts_text"] for line in lines]
    total = sum(map(len, tts))
    longest = max(tts, key=len, default="")
    a_share = _a_share(lines, total)
    lo, hi = (MIN_DEEP, float("inf")) if deep else (5000, 7700)
    if not lo <= total <= hi:
        shortfall = f" ({lo - total} short)" if total < lo else ""
        errors.append(f"total {total} chars, want {lo}-{hi}{shortfall}")
    if len(longest) > 180:
        errors.append(f"line over 180 chars: {longest[:40]}…")
    if not (0.40 <= a_share <= 0.60 if deep else a_share >= 0.30):
        errors.append(f"A (릴리) has {a_share:.0%} of chars")

    starts = [chapter["start_line"] for chapter in chapters]
    titles = [chapter["title"] for chapter in chapters]
    if deep:
        critique_lines, critique_chapters = _critique_counts(lines, starts)
        if critique_lines < 6 or critique_chapters < 3:
            errors.append(
                f"critique lines {critique_lines} in {critique_chapters} chapters, want >= 6 in >= 3"
            )
        you = sum(line.count("사용자님") for line in tts)
        if not 4 <= you <= 8:
            errors.append(f"'사용자님' {you} times, want 4-8")
        # shortcut: Detect questions by wording and punctuation, revisit if semantic validation is needed.
        if not tts or "사용자님" not in tts[-1] or not tts[-1].rstrip().endswith("?"):
            errors.append("last line is not a question to the listener")
        if (
            titles[:1] != ["오프닝"]
            or titles[-2:] != ["큰 그림", "마무리"]
            or not 3 <= len(titles) - 3 <= 5
        ):
            errors.append(
                f"chapters should be 오프닝, 3-5 topics, 큰 그림, 마무리: {titles}"
            )
        if any("비판" in title for title in titles):
            errors.append("critique should be woven in, not a separate chapter")
    elif "비판과 토론" not in titles:
        errors.append("missing chapter '비판과 토론'")

    if (
        not starts
        or starts[0] != 0
        or any(a >= b for a, b in pairwise([*starts, len(lines)]))
    ):
        errors.append(
            f"chapter start_line must start at 0, ascend, and leave every chapter non-empty: {starts}"
        )
    for i, line in enumerate(lines):
        if line["speaker"] not in NAMES:
            errors.append(f"line {i}: bad speaker {line['speaker']}")
        if line["style"] not in STYLES:
            errors.append(f"line {i}: bad style {line['style']}")
        if bad := set(BAD_TTS.findall(line["tts_text"])):
            errors.append(f"line {i}: tts_text has {''.join(sorted(bad))!r}")
        if i and line["speaker"] == lines[i - 1]["speaker"]:
            errors.append(f"line {i}: same speaker twice in a row")
    return errors


def to_md(script: dict) -> str:
    starts = {chapter["start_line"]: chapter["title"] for chapter in script["chapters"]}
    out = [f"# {script['title']}", ""]
    for i, line in enumerate(script["lines"]):
        if i in starts:
            out += [f"## {starts[i]}", ""]
        out += [f"**{NAMES[line['speaker']]}**: {line['text']}", ""]
    return "\n".join(out)


def fill_start_lines(script: dict) -> dict:
    """Return a copy with chapter starts computed from marked lines, if present."""
    if not isinstance(script, dict) or not isinstance(script.get("lines"), list):
        raise TypeError("script must contain a lines array")

    chapters = []
    for i, line in enumerate(script["lines"]):
        if not isinstance(line, dict):
            raise TypeError(f"lines[{i}] must be an object")
        if "chapter" not in line:
            continue
        if i and not chapters:
            raise ValueError("lines[0] must mark the first chapter")
        title = line["chapter"]
        if not isinstance(title, str) or not title.strip():
            raise ValueError(f"lines[{i}].chapter must be a non-empty string")
        if not chapters or chapters[-1]["title"] != title:
            chapters.append({"title": title, "start_line": i})

    return {**script, "chapters": chapters} if chapters else script.copy()
