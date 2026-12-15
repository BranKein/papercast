from pathlib import Path

import pytest

from papercast import prompts


def test_load_reads_default_then_prefers_cache(home):
    assert "{{paper_text}}" in prompts.load("review_rules", home)
    cache = home / "prompts"
    cache.mkdir(parents=True)
    (cache / "review_rules.md").write_text("캐시 규칙", encoding="utf-8")
    assert prompts.load("review_rules", home) == "캐시 규칙"


def test_load_reports_missing_kind(home):
    with pytest.raises(prompts.PromptMissing, match="absent"):
        prompts.load("absent", home)


def test_render_fills_places_once_and_defaults_optional_values():
    assert (
        prompts.render(
            "{{review_guide}} / {{paper_text}} / {{research_profile}} / {{paper_meta}}",
            {
                "review_guide": "지침",
                "paper_text": "{{review_guide}} {{x}}",
                "paper_meta": "제목",
            },
        )
        == "지침 / {{review_guide}} {{x}} /  / 제목"
    )


@pytest.mark.parametrize("template", ["{{unknown}}", "{{paper_text", "{{paper_text}}"])
def test_render_rejects_unknown_or_unfilled_required_places(template):
    with pytest.raises(prompts.PromptError):
        prompts.render(template, {})


def test_every_prompt_kind_has_a_default_file_that_the_wheel_ships():
    import tomllib

    root = Path(__file__).resolve().parents[1]
    assert {p.stem for p in (root / "prompts").glob("*.md")} == set(
        prompts.PLACEHOLDERS
    )
    force = tomllib.loads((root / "pyproject.toml").read_text())["tool"]["hatch"][
        "build"
    ]["targets"]["wheel"]["force-include"]
    assert force == {"prompts": f"papercast/{prompts._PACKAGE_DIR.name}"}
