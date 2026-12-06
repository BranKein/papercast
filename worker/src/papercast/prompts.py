from pathlib import Path

MAX_PAPER_CHARS = 400_000
_DEFAULT_DIR = Path(__file__).resolve().parents[2] / "prompts"
_OPTIONAL = {"research_profile", "paper_meta"}


class PromptError(ValueError):
    pass


class PromptMissing(PromptError):
    pass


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
