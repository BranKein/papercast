import json
import wave
from contextlib import closing

import pytest
from test_stages_audio import make_script

from papercast import db, paths, queue
from papercast.cli import main
from papercast.stages import audio


@pytest.fixture
def home(tmp_path, monkeypatch):
    root = tmp_path / "papercast"
    monkeypatch.setenv("PAPERCAST_HOME", str(root))
    return root


@pytest.fixture
def invoke(home, capsys):
    def run(*args, exit_code=0):
        assert main(["--home", str(home), "--json", *args]) == exit_code
        out, err = capsys.readouterr()
        assert err == ""
        assert len(out.splitlines()) == 1
        payload = json.loads(out)
        assert payload["v"] == 1
        assert payload["ok"] == (exit_code == 0)
        return payload["data"] if exit_code == 0 else payload

    return run


@pytest.fixture
def rendered_episode(home):
    def convert(wav, m4a):
        with wave.open(str(wav), "rb") as source:
            size = round(8000 * source.getnframes() / source.getframerate())
        m4a.write_bytes(bytes(size))

    def create(ref="2611.00001"):
        with closing(db.connect(paths.db_path(home))) as connection:
            item, _ = queue.add(
                connection, home, ref, target="audio", tier=1, note=None
            )
            for stage in queue.STAGES:
                queue.set_stage_result(connection, item["id"], stage, state="done")
        directory = paths.library_dir(home) / item["id"]
        script = make_script("First line", "A longer second line")
        audio.render(
            script,
            directory / "episode.m4a",
            backend="fake",
            cache_dir=directory / "audio_cache" / "legacy",
            voices_dir=paths.voices_dir(home),
            convert=convert,
        )
        (directory / "script.json").write_text(json.dumps(script), encoding="utf-8")
        return directory

    return create
