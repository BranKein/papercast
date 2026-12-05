from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic

from .base import CliResult, EngineRequest, EngineResult, run_cli, scrubbed_env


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
                    "text",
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
        return result.for_engine(self.name, request.model)
