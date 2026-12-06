"""macOS LaunchAgent `com.papercast.tick` (docs/architecture/cli.md 4.8, 5)."""

import os
import plistlib
import shutil
import subprocess
import sys
from pathlib import Path

from papercast import paths

LABEL = "com.papercast.tick"
INTERVAL_SECONDS = 1800  # wake often; `tick --if-due` keeps the real interval


class ProgramNotFound(Exception):
    pass


def agents_dir() -> Path:
    override = os.getenv("PAPERCAST_LAUNCH_AGENTS")
    return Path(override) if override else Path.home() / "Library" / "LaunchAgents"


def plist_path() -> Path:
    return agents_dir() / f"{LABEL}.plist"


def program() -> str:
    found = shutil.which("papercast-cli")
    if found:
        return str(Path(found).absolute())
    argv0 = Path(sys.argv[0]).absolute()
    if argv0.name == "papercast-cli" and argv0.is_file():
        return str(argv0)
    raise ProgramNotFound("Cannot find the papercast-cli executable")


def plist(root: Path, executable: str) -> bytes:
    home_args = ["--home", str(root)] if root != paths.home(paths.DEFAULT_HOME) else []
    log = str(paths.logs_dir(root) / "launchd.log")
    return plistlib.dumps(
        {
            "Label": LABEL,
            "ProgramArguments": [
                executable,
                *home_args,
                "tick",
                "--if-due",
                "--trigger",
                "launchd",
                "--events",
                "jsonl",
            ],
            "StartInterval": INTERVAL_SECONDS,
            "RunAtLoad": True,
            "StandardOutPath": log,
            "StandardErrorPath": log,
            # shortcut: PATH is a snapshot from install time, re-run install after changing it
            "EnvironmentVariables": {"PATH": os.environ.get("PATH", "/usr/bin:/bin")},
        }
    )


def target() -> str:
    return f"gui/{os.getuid()}/{LABEL}"


def install_commands() -> list[list[str]]:
    return [
        ["launchctl", "bootout", target()],
        ["launchctl", "bootstrap", f"gui/{os.getuid()}", str(plist_path())],
    ]


def uninstall_commands() -> list[list[str]]:
    return [["launchctl", "bootout", target()]]


def _launchctl(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(
        ["launchctl", *args], check=False, capture_output=True, text=True
    )


def run(command: list[str]) -> subprocess.CompletedProcess:
    return _launchctl(*command[1:])


def loaded() -> bool:
    return _launchctl("print", target()).returncode == 0
