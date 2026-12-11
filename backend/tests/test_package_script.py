import shutil
import subprocess
from pathlib import Path

import pytest

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "package.sh"


def test_package_script_is_executable_bash(tmp_path):
    bash = shutil.which("bash")
    if not bash:
        pytest.skip("bash is not installed")

    assert SCRIPT.stat().st_mode & 0o111
    subprocess.run([bash, "-n", str(SCRIPT)], cwd=tmp_path, check=True)
