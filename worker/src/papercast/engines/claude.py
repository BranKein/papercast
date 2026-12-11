import json
from dataclasses import replace
from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic

from .base import (
    LIMIT_PHRASES,
    CliResult,
    EngineRequest,
    EngineResult,
    run_cli,
    scrubbed_env,
)


class ClaudeEngine:
    name = "claude"

    def run(self, request: EngineRequest) -> EngineResult:
        workdir = request.workdir.absolute()
        started = monotonic()
        try:
            with TemporaryDirectory(dir=workdir, prefix=".claude-") as scratch:
                mcp_config = Path(scratch) / "mcp.json"
                mcp_config.write_text('{"mcpServers": {}}', encoding="utf-8")
                argv = [
                    "claude",
                    "-p",
                    "--restricted",
                    "--safe-mode",
                    "--setting-sources",
                    "",
                    "--tools",
                    "Read",
                    "--allowedTools",
                    "Read",
                    "--disallowedTools",
                    "Bash Edit Write WebFetch WebSearch",
                    "--strict-mcp-config",
                    "--mcp-config",
                    str(mcp_config),
                    "--permission-mode",
                    "dontAsk",
                    "--permission-prompts",
                    "none",
                    "--no-session-persistence",
                    "--output-format",
                    "json",
                ]
                if request.model:
                    argv.extend(["--model", request.model])
                result = run_cli(
                    argv,
                    cwd=workdir,
                    env=scrubbed_env(),
                    stdin_text=request.prompt,
                    timeout_s=request.timeout_s,
                    max_output_bytes=request.max_output_bytes,
                )
        except OSError:
            result = CliResult(
                "error",
                monotonic() - started,
                error="Could not prepare Claude's MCP config.",
            )
        if result.kind != "ok":
            return result.for_engine(self.name, request.model)

        try:
            output = json.loads(result.text)
        except (ValueError, RecursionError):
            output = None
        answer = output.get("result") if isinstance(output, dict) else None
        if not isinstance(answer, str):
            return replace(
                result, kind="error", text="", error="Claude output was not valid JSON."
            ).for_engine(self.name, request.model)

        usage = output.get("modelUsage")
        model_used = ""
        if isinstance(usage, dict):
            model_used = max(
                usage, key=lambda model: _output_tokens(usage[model]), default=""
            )

        if output.get("is_error") is True:
            if any(phrase in answer.lower() for phrase in LIMIT_PHRASES):
                result = replace(
                    result,
                    kind="limit_reached",
                    text="",
                    error="CLI usage limit reached.",
                )
            else:
                result = replace(
                    result, kind="error", text="", error="Claude reported an error."
                )
        elif len(answer.encode("utf-8", errors="replace")) > request.max_output_bytes:
            result = replace(
                result,
                kind="output_too_large",
                text="",
                error="Claude's answer exceeded its byte limit.",
            )
        else:
            result = replace(result, text=answer)
        return result.for_engine(self.name, request.model, model_used)


def _output_tokens(usage: object) -> int:
    tokens = usage.get("outputTokens") if isinstance(usage, dict) else None
    return tokens if isinstance(tokens, int) else 0
