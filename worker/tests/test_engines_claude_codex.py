import json
import tomllib
from pathlib import Path

import pytest

from papercast.engines.base import EngineRequest
from papercast.engines.registry import get


@pytest.fixture
def job(tmp_path, monkeypatch):
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    monkeypatch.setenv("PATH", f"{bin_dir}:/usr/bin:/bin")
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("LANG", "C")
    monkeypatch.setenv("ANTHROPIC_API_KEY", "secret")
    monkeypatch.setenv("AWS_SESSION_TOKEN", "secret")
    monkeypatch.setenv("OTHER_VARIABLE", "secret")
    workdir = tmp_path / "jobs" / "job with spaces"
    workdir.mkdir(parents=True)
    return workdir, bin_dir


def install_cli(bin_dir, name, body):
    executable = bin_dir / name
    executable.write_text(
        "#!/bin/sh\n"
        "set -eu\n"
        "printf '%s\\n' \"$@\" > argv\n"
        "pwd > cwd\n"
        "/usr/bin/env > env\n"
        "/bin/cat > prompt\n" + body
    )
    executable.chmod(0o755)


def assert_invocation(request, bin_dir):
    workdir = request.workdir
    assert Path((workdir / "cwd").read_text().strip()).samefile(workdir)
    assert (workdir / "prompt").read_text() == request.prompt
    env = dict(
        line.split("=", 1) for line in (workdir / "env").read_text().splitlines()
    )
    assert env["PATH"] == f"{bin_dir}:/usr/bin:/bin"
    assert env["HOME"] == str(bin_dir.parent)
    assert env["LANG"] == "C"
    # /bin/sh may initialize its own working-directory variables.
    assert set(env) <= {"PATH", "HOME", "LANG", "USER", "PWD", "OLDPWD", "SHLVL", "_"}
    flags = (workdir / "argv").read_text().splitlines()
    assert not {
        "--dangerously-skip-permissions",
        "--dangerously-bypass-approvals-and-sandbox",
        "--dangerously-bypass-hook-trust",
        "workspace-write",
        "danger-full-access",
        "--approve-for-me",
    }.intersection(flags)
    assert request.prompt not in flags
    return flags


def test_claude_command_and_empty_mcp_config(job):
    workdir, bin_dir = job
    request = EngineRequest("review", "논문을 읽어 주세요.\n", "sonnet", workdir, 2)
    install_cli(
        bin_dir,
        "claude",
        """
while [ "$#" -gt 0 ]; do
    if [ "$1" = "--mcp-config" ]; then
        /bin/cat "$2" > captured_mcp.json
        break
    fi
    shift
done
printf '%s' '{"result":"review","is_error":false,"modelUsage":{"claude-test":{"outputTokens":4}}}'
""",
    )

    result = get("claude").run(request)

    assert (result.ok, result.kind, result.exit_code, result.error) == (
        True,
        "ok",
        0,
        None,
    )
    assert (result.text, result.engine, result.model) == ("review", "claude", "sonnet")
    assert result.model_used == "claude-test"
    assert result.elapsed_s >= 0
    argv = assert_invocation(request, bin_dir)
    assert argv[0] == "-p"
    assert {"--strict-mcp-config", "--restricted", "--safe-mode"} <= set(argv)
    for flag, value in {
        "--tools": "Read",
        "--allowedTools": "Read",
        "--disallowedTools": "Bash Edit Write WebFetch WebSearch",
        "--setting-sources": "",
        "--permission-mode": "dontAsk",
        "--permission-prompts": "none",
        "--output-format": "json",
        "--model": "sonnet",
    }.items():
        assert argv[argv.index(flag) + 1] == value
    assert json.loads((workdir / "captured_mcp.json").read_text()) == {"mcpServers": {}}
    mcp_path = Path(argv[argv.index("--mcp-config") + 1])
    assert mcp_path.is_relative_to(workdir)
    assert not mcp_path.exists()


@pytest.mark.parametrize(
    ("output", "kind", "answer", "model_used", "error"),
    [
        (
            '{"result":"ok","modelUsage":{"main":{"outputTokens":8},"helper":{"outputTokens":2}}}',
            "ok",
            "ok",
            "main",
            None,
        ),
        ('{"result":"ok"}', "ok", "ok", "", None),
        ("invalid output", "error", "", "", "Claude output was not valid JSON."),
        ('{"result":7}', "error", "", "", "Claude output was not valid JSON."),
        (
            '{"is_error":true,"result":"Usage limit reached with private content"}',
            "limit_reached",
            "",
            "",
            "CLI usage limit reached.",
        ),
        (
            '{"is_error":true,"result":"Private error detail"}',
            "error",
            "",
            "",
            "Claude reported an error.",
        ),
    ],
)
def test_claude_json_result(job, output, kind, answer, model_used, error):
    workdir, bin_dir = job
    install_cli(bin_dir, "claude", f"printf '%s' '{output}'")
    result = get("claude").run(EngineRequest("review", "Prompt", "", workdir, 2))
    assert (result.kind, result.text, result.model_used, result.error) == (
        kind,
        answer,
        model_used,
        error,
    )


@pytest.mark.parametrize(
    ("exit_code", "model_used"), [(0, ""), (0, "gpt-test"), (1, "gpt-test")]
)
def test_codex_reports_model_from_stderr(job, exit_code, model_used):
    workdir, bin_dir = job
    header = (
        f"printf 'OpenAI Codex\\nmodel: {model_used}\\n' >&2" if model_used else "true"
    )
    install_cli(
        bin_dir,
        "codex",
        'while [ "$1" != --output-last-message ]; do shift; done\n'
        'printf ok > "$2"\n'
        f"{header}\nexit {exit_code}",
    )
    result = get("codex").run(EngineRequest("review", "Prompt", "", workdir, 2))
    assert result.kind == ("ok" if exit_code == 0 else "error")
    assert result.model == ""
    assert result.model_used == model_used


@pytest.mark.parametrize(
    ("command", "limit", "kind", "answer"),
    [
        ("printf '한국어 대본' > \"$last_message\"", 200, "ok", "한국어 대본"),
        ("printf '123456789' > \"$last_message\"", 8, "output_too_large", ""),
        ("true", 200, "error", ""),
    ],
)
def test_codex_permission_profile_and_final_answer(job, command, limit, kind, answer):
    workdir, bin_dir = job
    (workdir / "last_message.txt").write_text("unrelated")
    request = EngineRequest(
        "script_writer", "대본을 써 주세요.\n", "gpt", workdir, 2, limit
    )
    install_cli(
        bin_dir,
        "codex",
        """
while [ "$#" -gt 0 ]; do
    if [ "$1" = "--output-last-message" ]; then
        last_message=$2
        break
    fi
    shift
done
printf 'progress' >&2
"""
        + command,
    )

    result = get("codex").run(request)

    assert (result.kind, result.ok, result.text) == (kind, kind == "ok", answer)
    assert (result.engine, result.model, result.exit_code) == ("codex", "gpt", 0)
    argv = assert_invocation(request, bin_dir)
    assert "exec" in argv
    assert "--sandbox" not in argv
    assert argv[argv.index("-C") + 1] == str(workdir.resolve())
    assert {"--skip-git-repo-check", "--ignore-user-config", "--ephemeral"} <= set(argv)
    assert argv[0] == "--no-daemon"
    overrides = [argv[index + 1] for index, value in enumerate(argv) if value == "-c"]
    assert tomllib.loads("\n".join(overrides)) == {
        "default_permissions": "papercast",
        "permissions": {
            "papercast": {
                "filesystem": {
                    ":minimal": "read",
                    str(workdir.resolve()): "read",
                    # codex's sandbox helper re-executes the binary
                    str(bin_dir): "read",
                    str(bin_dir.resolve()): "read",
                },
                "network": {"enabled": False},
            }
        },
        "approval_policy": "never",
        "web_search": "disabled",
    }
    disabled = {
        argv[index + 1] for index, value in enumerate(argv) if value == "--disable"
    }
    assert disabled == {"apps", "hooks", "plugins"}
    assert argv[argv.index("-m") + 1] == "gpt"
    assert argv[-1] == "-"
    last_message = Path(argv[argv.index("--output-last-message") + 1])
    assert last_message.is_relative_to(workdir)
    assert last_message.name == "last_message.txt"
    assert not last_message.exists()
    assert (workdir / "last_message.txt").read_text() == "unrelated"


@pytest.mark.parametrize(("engine", "flag"), [("claude", "--model"), ("codex", "-m")])
def test_default_model_is_left_to_the_cli(job, engine, flag):
    workdir, bin_dir = job
    install_cli(bin_dir, engine, "exit 1")
    request = EngineRequest("review", "Prompt", "", workdir, 2)
    result = get(engine).run(request)
    assert result.kind == "error"
    assert result.model == ""
    assert flag not in assert_invocation(request, bin_dir)


def test_registry(tmp_path):
    for name in ("claude", "codex", "fake"):
        assert get(name).name == name
    assert get("fake").run(EngineRequest("review", "", "", tmp_path, 2)).text == "OK"
    with pytest.raises(ValueError, match="Unknown engine"):
        get("unknown")
