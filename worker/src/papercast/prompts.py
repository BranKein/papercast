import os
from pathlib import Path
from tempfile import TemporaryDirectory

MAX_PAPER_CHARS = 400_000
# A wheel carries the defaults inside the package (see pyproject force-include);
# a source checkout reads worker/prompts directly.
_PACKAGE_DIR = Path(__file__).resolve().parent / "default_prompts"
_DEFAULT_DIR = (
    _PACKAGE_DIR
    if _PACKAGE_DIR.is_dir()
    else Path(__file__).resolve().parents[2] / "prompts"
)
_OPTIONAL = {"research_profile", "paper_meta"}
PLACEHOLDERS = {
    "review": _OPTIONAL,
    "review_rules": _OPTIONAL | {"review_guide", "paper_text"},
    "script_writer": _OPTIONAL | {"paper_text", "review"},
    "script_editor": _OPTIONAL
    | {"paper_text", "review", "script_json", "check_report"},
}


class PromptError(ValueError):
    pass


class PromptMissing(PromptError):
    pass


def check_kind(kind: str) -> None:
    if kind not in PLACEHOLDERS:
        raise PromptError(f"unknown prompt kind: {kind}")


def kinds(home: Path) -> list[dict]:
    return [
        {"kind": kind, "overridden": (home / "prompts" / f"{kind}.md").exists()}
        for kind in PLACEHOLDERS
    ]


def get(kind: str, home: Path) -> dict:
    check_kind(kind)
    return {
        "kind": kind,
        "text": load(kind, home),
        "default_text": (_DEFAULT_DIR / f"{kind}.md").read_text(encoding="utf-8"),
        "overridden": (home / "prompts" / f"{kind}.md").exists(),
        "placeholders": sorted(PLACEHOLDERS[kind]),
    }


def validate(kind: str, text: str) -> None:
    check_kind(kind)
    if not text.strip():
        raise PromptError("Prompt text must not be empty")
    render(text, dict.fromkeys(PLACEHOLDERS[kind], ""))


def set_value(kind: str, home: Path, text: str) -> dict:
    validate(kind, text)
    directory = home / "prompts"
    directory.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=directory) as temporary:
        draft = Path(temporary) / f"{kind}.md"
        draft.write_text(text, encoding="utf-8")
        os.replace(draft, directory / f"{kind}.md")
    return {"kind": kind, "overridden": True}


def reset(kind: str, home: Path) -> dict:
    check_kind(kind)
    (home / "prompts" / f"{kind}.md").unlink(missing_ok=True)
    return {"kind": kind, "overridden": False}


def load(kind: str, home: Path) -> str:
    filename = f"{kind}.md"
    for directory in (home / "prompts", _DEFAULT_DIR):
        try:
            return (directory / filename).read_text(encoding="utf-8")
        except FileNotFoundError:
            continue
    raise PromptMissing(kind)


def render(template: str, values: dict[str, str]) -> str:
    parts = []
    offset = 0
    while (start := template.find("{{", offset)) != -1:
        end = template.find("}}", start + 2)
        if end == -1:
            raise PromptError("Unclosed placeholder")
        name = template[start + 2 : end]
        if name not in values and name not in _OPTIONAL:
            raise PromptError("Unknown placeholder")
        parts.append(template[offset:start])
        parts.append(values.get(name, ""))
        offset = end + 2
    parts.append(template[offset:])
    return "".join(parts)
