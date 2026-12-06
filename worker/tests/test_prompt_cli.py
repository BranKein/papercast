import io
import json

import pytest

from papercast import prompts
from papercast.cli import main

KINDS = ["review", "review_rules", "script_writer", "script_expander", "script_editor"]


def call(capsys, *argv):
    code = main(["prompt", *argv, "--json"])
    captured = capsys.readouterr()
    assert captured.err == ""
    return code, json.loads(captured.out)


def test_list_get_defaults(home, capsys):
    assert call(capsys, "list") == (
        0,
        {
            "v": 1,
            "ok": True,
            "data": {"prompts": [{"kind": k, "overridden": False} for k in KINDS]},
        },
    )
    for kind in KINDS:
        code, out = call(capsys, "get", kind)
        assert code == 0
        assert out["data"] == {
            "kind": kind,
            "text": prompts.load(kind, home),
            "default_text": prompts.load(kind, home),
            "overridden": False,
            "placeholders": sorted(prompts.PLACEHOLDERS[kind]),
        }
    assert not home.exists()


def test_file_get_reset(home, capsys, tmp_path):
    default = prompts.load("review_rules", home)
    source = tmp_path / "source.md"
    text = "규칙\n{{paper_text}} {{review_guide}}\n"
    source.write_text(text, encoding="utf-8")
    assert call(capsys, "set", "review_rules", "--file", str(source)) == (
        0,
        {
            "v": 1,
            "ok": True,
            "data": {"kind": "review_rules", "overridden": True},
        },
    )
    assert prompts.load("review_rules", home) == text
    code, out = call(capsys, "get", "review_rules")
    assert code == 0
    assert out["data"]["text"] == text
    assert out["data"]["default_text"] == default
    assert out["data"]["overridden"] is True
    assert call(capsys, "list")[1]["data"]["prompts"][1]["overridden"] is True
    for _ in range(2):
        code, out = call(capsys, "reset", "review_rules")
        assert code == 0
        assert out["data"] == {"kind": "review_rules", "overridden": False}
        assert prompts.load("review_rules", home) == default


@pytest.mark.parametrize("source", [["-"], ["--stdin"], ["--file", "-"]])
def test_stdin(home, capsys, monkeypatch, source):
    text = "지침\n{{paper_text}} {{review}}"
    monkeypatch.setattr("sys.stdin", io.StringIO(text))
    assert call(capsys, "set", "script_writer", *source)[0] == 0
    assert prompts.load("script_writer", home) == text


@pytest.mark.parametrize(
    "text", ["", " \n", "{{unknown}}", "{{paper_text", "{{review}}"]
)
def test_invalid_text_preserves_file(home, capsys, monkeypatch, text):
    prompts.set_value("review_rules", home, "기존 지침")
    monkeypatch.setattr("sys.stdin", io.StringIO(text))
    code, out = call(capsys, "set", "review_rules", "--stdin")
    assert code == 1
    assert out["ok"] is False
    assert out["error"]["code"] == "error"
    assert prompts.load("review_rules", home) == "기존 지침"
    assert [p.name for p in (home / "prompts").iterdir()] == ["review_rules.md"]


@pytest.mark.parametrize("action", ["get", "set", "reset"])
def test_unknown_kind(home, capsys, action):
    args = [action, "../escape"] + (["--stdin"] if action == "set" else [])
    code, out = call(capsys, *args)
    assert code == 1
    assert out["error"] == {
        "code": "error",
        "message": "unknown prompt kind: ../escape",
    }
    assert not home.exists()


def test_empty_default_rejects_empty_set(home, capsys, tmp_path, monkeypatch):
    (tmp_path / "review.md").write_text("")
    monkeypatch.setattr(prompts, "_DEFAULT_DIR", tmp_path)
    monkeypatch.setattr("sys.stdin", io.StringIO(""))
    assert call(capsys, "get", "review")[1]["data"]["default_text"] == ""
    assert call(capsys, "set", "review", "--stdin")[0] == 1
    assert not home.exists()


def test_failed_replace_cleans_temp(home, capsys, monkeypatch):
    prompts.set_value("review", home, "기존 지침")
    monkeypatch.setattr("sys.stdin", io.StringIO("새 지침"))

    def fail_replace(*args):
        raise OSError("replace failed")

    monkeypatch.setattr(prompts.os, "replace", fail_replace)
    code, out = call(capsys, "set", "review", "--stdin")
    assert code == 1
    assert out["error"]["message"] == "replace failed"
    assert prompts.load("review", home) == "기존 지침"
    assert [p.name for p in (home / "prompts").iterdir()] == ["review.md"]


@pytest.mark.parametrize(
    "args", [[], ["get"], ["set", "review"], ["set", "review", "-", "--stdin"]]
)
def test_usage_errors(capsys, args):
    code, out = call(capsys, *args)
    assert code == 2
    assert out["error"]["code"] == "usage"


def test_global_options_plain_output(home, capsys, tmp_path):
    other = tmp_path / "other"
    prompts.set_value("review", other, "본문 그대로")
    assert main(["--home", str(other), "prompt", "get", "review"]) == 0
    assert capsys.readouterr().out == "본문 그대로"
    assert not home.exists()
    for args in (["list"], ["reset", "review"]):
        assert main(["prompt", *args]) == 0
        assert len(capsys.readouterr().out.splitlines()) == 1
