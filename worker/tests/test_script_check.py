import importlib.util
import json
import sys
from copy import deepcopy
from pathlib import Path

import pytest

from papercast.script_check import MIN_DEEP, check, fill_start_lines, summarize, to_md


def make_script(total=10200):
    titles = ["오프닝", "연구 설계", "실험 결과", "적용 범위", "큰 그림", "마무리"]
    starts = [0, 10, 20, 30, 55, 65]
    length, extra = divmod(total, 70)
    body = "이 결과가 어디까지 적용되는지 함께 생각해 봐요. " * 8
    lines = []
    for i in range(70):
        prefix = "사용자님, " if i in {0, 12, 25, 69} else ""
        ending = "?" if i == 69 else "."
        size = length + (i < extra)
        tts = prefix + body[: size - len(prefix) - len(ending)] + ending
        line = {"speaker": "AB"[i % 2], "text": tts, "tts_text": tts, "style": "warm"}
        if i in {10, 11, 20, 21, 30, 31}:
            line["critique"] = True
        lines.append(line)
    return {
        "title": "논문 살펴보기",
        "lines": lines,
        "chapters": [
            {"title": title, "start_line": start}
            for title, start in zip(titles, starts)
        ],
    }


def test_accepts_minimum_deep_script_without_printing(capsys):
    script = make_script()
    assert check(script) == []
    assert capsys.readouterr().out == ""
    assert summarize(script) == {
        "lines": 70,
        "tts_chars": 10200,
        "minutes": 10200 / 420,
        "longest": 146,
        "over120": 70,
        "a_share": 0.5,
        "chapters": [c["title"] for c in script["chapters"]],
        "critique_lines": 6,
        "critique_chapters": 3,
        "listener_mentions": 4,
        "chapter_chars": [1460, 1460, 1460, 3645, 1450, 725],
    }


def test_rejects_short_deep_script():
    assert check(make_script(10199)) == ["total 10199 chars, want 10200-inf (1 short)"]


def test_rejects_long_line():
    script = make_script()
    script["lines"][1]["tts_text"] += "가" * 61
    (error,) = check(script)
    assert error.startswith("line over 180 chars:")


@pytest.mark.parametrize(("speaker", "share"), [("A", "39%"), ("B", "61%")])
def test_rejects_unbalanced_speaker_share(speaker, share):
    script = make_script(12600)
    for line in script["lines"]:
        if line["speaker"] == speaker:
            line["tts_text"] = line["tts_text"][:112] + line["tts_text"][-1]
    assert check(script) == [f"A (릴리) has {share} of chars"]


@pytest.mark.parametrize(
    ("line", "critique_lines", "chapters"), [(10, 5, 3), (30, 6, 2)]
)
def test_rejects_insufficient_critique(line, critique_lines, chapters):
    script = make_script()
    del script["lines"][line]["critique"]
    if chapters == 2:
        del script["lines"][31]["critique"]
        script["lines"][12]["critique"] = script["lines"][13]["critique"] = True
    assert check(script) == [
        f"critique lines {critique_lines} in {chapters} chapters, want >= 6 in >= 3"
    ]


@pytest.mark.parametrize(
    ("replacement", "count"), [("청취자님", 3), ("사용자님 " * 6, 9)]
)
def test_rejects_listener_mention_count(replacement, count):
    script = make_script()
    line = script["lines"][0]
    line["tts_text"] = line["tts_text"].replace("사용자님", replacement)[
        : len(line["tts_text"])
    ]
    assert check(script) == [f"'사용자님' {count} times, want 4-8"]


def test_rejects_nonquestion_closing():
    script = make_script()
    last = script["lines"][-1]
    last["tts_text"] = last["tts_text"][:-1] + "."
    assert check(script) == ["last line is not a question to the listener"]


def test_rejects_question_without_listener_address():
    script = make_script()
    lines = script["lines"]
    lines[2]["tts_text"] = "사용자님" + lines[2]["tts_text"][3:]
    lines[-1]["tts_text"] = lines[-1]["tts_text"].replace("사용자님", "제임스님")
    assert check(script) == ["last line is not a question to the listener"]


@pytest.mark.parametrize(("index", "title"), [(0, "인사"), (-2, "정리"), (-1, "끝")])
def test_rejects_incorrect_chapter_titles(index, title):
    script = make_script()
    script["chapters"][index]["title"] = title
    (error,) = check(script)
    assert error.startswith("chapters should be 오프닝, 3-5 topics, 큰 그림, 마무리:")


@pytest.mark.parametrize("topics", [2, 6])
def test_rejects_incorrect_topic_count(topics):
    script = make_script()
    if topics == 2:
        del script["chapters"][3]
        for source, destination in [(30, 55), (31, 56)]:
            del script["lines"][source]["critique"]
            script["lines"][destination]["critique"] = True
    else:
        script["chapters"][4:4] = [
            {"title": f"주제 {i}", "start_line": i} for i in (40, 45, 50)
        ]
    (error,) = check(script)
    assert error.startswith("chapters should be 오프닝, 3-5 topics, 큰 그림, 마무리:")


def test_rejects_standalone_critique_chapter():
    script = make_script()
    script["chapters"][1]["title"] = "비판과 토론"
    assert check(script) == ["critique should be woven in, not a separate chapter"]


@pytest.mark.parametrize(
    ("index", "start"), [(0, 1), (2, 10), (2, 9), (-1, 70), (-1, 71)]
)
def test_rejects_invalid_chapter_start(index, start):
    script = make_script()
    script["chapters"][index]["start_line"] = start
    assert any(
        error.startswith("chapter start_line must start at 0")
        for error in check(script)
    )


@pytest.mark.parametrize(
    ("field", "value", "expected"),
    [
        ("speaker", "C", "line 1: bad speaker C"),
        ("speaker", "A", "line 1: same speaker twice in a row"),
        ("style", "loud", "line 1: bad style loud"),
        ("tts_text", "영어 AI, 숫자 2.", "line 1: tts_text has '2AI'"),
    ],
)
def test_rejects_invalid_line(field, value, expected):
    script = make_script(10340)
    script["lines"][1][field] = value
    assert expected in check(script)


@pytest.mark.parametrize("total", [4999, 5000, 7700, 7701])
def test_legacy_length_bounds(total):
    script = make_script(total)
    script["chapters"][1]["title"] = "비판과 토론"
    errors = check(script, deep=False)
    if total in {5000, 7700}:
        assert errors == []
    else:
        (error,) = errors
        assert error.startswith(f"total {total} chars, want 5000-7700")


def test_legacy_requires_critique_chapter_and_allows_lower_a_share():
    script = make_script(7700)
    for line in script["lines"][::2]:
        line["tts_text"] = line["tts_text"][:60]
    assert check(script, deep=False) == ["missing chapter '비판과 토론'"]
    script["chapters"][1]["title"] = "비판과 토론"
    assert check(script, deep=False) == []


def test_legacy_rejects_a_share_under_thirty_percent():
    script = make_script(7700)
    script["chapters"][1]["title"] = "비판과 토론"
    for line in script["lines"][::2]:
        line["tts_text"] = line["tts_text"][:45]
    assert check(script, deep=False) == ["A (릴리) has 29% of chars"]


@pytest.mark.parametrize(
    ("script", "expected"),
    [
        (None, "script must be an object"),
        ({}, "title must be a string"),
        ({"lines": {}}, "lines must be an array"),
        ({"lines": [None]}, "lines[0] must be an object"),
        ({"lines": [{}]}, "lines[0].text must be a string"),
        ({"lines": [{"speaker": []}]}, "lines[0].speaker must be a string"),
        ({"lines": [{"style": {}}]}, "lines[0].style must be a string"),
        ({"lines": [{"tts_text": 123}]}, "lines[0].tts_text must be a string"),
        ({"chapters": None}, "chapters must be an array"),
        ({"chapters": [0]}, "chapters[0] must be an object"),
        ({"chapters": [{}]}, "chapters[0].title must be a string"),
        (
            {"chapters": [{"start_line": False}]},
            "chapters[0].start_line must be an integer",
        ),
    ],
)
def test_returns_schema_errors(script, expected):
    assert expected in check(script)


def test_invalid_empty_and_unassigned_data_returns_errors():
    assert check({"title": "빈 대본", "lines": [], "chapters": []})
    script = make_script()
    script["lines"][0]["critique"] = True
    script["chapters"][0]["start_line"] = 1
    assert check(script)
    for line in script["lines"]:
        line["tts_text"] = ""
    assert check(script)[0].startswith("total 0 chars")


def test_matches_poc_checker_and_markdown_without_writing_bytecode(monkeypatch):
    path = Path(__file__).resolve().parents[2] / "poc" / "check_script.py"
    if not path.is_file():
        pytest.skip("POC script checker is unavailable")
    spec = importlib.util.spec_from_file_location("poc_check_script", path)
    poc = importlib.util.module_from_spec(spec)
    monkeypatch.setattr(sys, "dont_write_bytecode", True)
    spec.loader.exec_module(poc)
    monkeypatch.setattr(poc, "MIN_DEEP", MIN_DEEP)

    # The POC checker still says 여러분/지윤/도현; same-width swaps keep every count equal.
    def theirs(script, **kwargs):
        text = json.dumps(script, ensure_ascii=False).replace("사용자님", "여러분 ")
        return poc.check(json.loads(text), **kwargs)

    def ours(script, **kwargs):
        return [
            error.replace("사용자님", "여러분").replace("릴리", "지윤")
            for error in check(script, **kwargs)
        ]

    script = make_script()
    assert ours(script) == theirs(script, deep=True)
    script["lines"][0]["tts_text"] = "컨벤션(convention)."
    script["lines"][1]["style"] = "loud"
    assert ours(script) == theirs(script, deep=True)
    assert ours(script, deep=False) == theirs(script, deep=False)
    assert to_md(script).replace("**릴리**", "**지윤**").replace(
        "**제임스**", "**도현**"
    ) == poc.to_md(script)


def test_fills_start_lines_before_checking_without_mutating_input():
    script = make_script()
    expected = deepcopy(script["chapters"])
    for chapter in script["chapters"]:
        script["lines"][chapter["start_line"]]["chapter"] = chapter["title"]
        chapter["start_line"] = 999
    original = deepcopy(script)

    fixed = fill_start_lines(script)

    assert fixed["chapters"] == expected
    assert check(fixed) == []
    assert script == original


def test_merges_repeated_chapter_markers_until_title_changes():
    script = {
        "lines": [
            {"chapter": "오프닝"},
            {"chapter": "오프닝"},
            {},
            {"chapter": "오프닝"},
            {"chapter": "본론"},
            {"chapter": "오프닝"},
        ]
    }
    assert fill_start_lines(script)["chapters"] == [
        {"title": "오프닝", "start_line": 0},
        {"title": "본론", "start_line": 4},
        {"title": "오프닝", "start_line": 5},
    ]


def test_preserves_chapters_without_markers():
    script = make_script()
    result = fill_start_lines(script)
    assert result == script
    assert result is not script


def test_rejects_chapter_markers_starting_after_first_line():
    with pytest.raises(ValueError, match=r"lines\[0\] must mark the first chapter"):
        fill_start_lines({"lines": [{}, {"chapter": "오프닝"}]})


@pytest.mark.parametrize("title", [None, "", " ", ["오프닝"]])
def test_rejects_invalid_chapter_marker_title(title):
    with pytest.raises(ValueError, match="chapter must be a non-empty string"):
        fill_start_lines({"lines": [{"chapter": title}]})
