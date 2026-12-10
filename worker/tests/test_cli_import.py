import json
from hashlib import sha256

import pytest
import test_cli_tick
from test_fetcher import PDF, TEXT, fake_poppler
from test_stage_script import EDITOR, WRITER

from papercast import fetcher, paths
from papercast.stages import audio

fake_engine = test_cli_tick.fake
IMPORTED = {"state": "done", "imported": True}
SKIPPED = {**IMPORTED, "skipped": True}


def test_import_audio_only(home, invoke, tmp_path):
    source = tmp_path / "episode.M4A"
    source.write_bytes(b"imported audio")

    data = invoke("import", "--title", "Test", "--audio", str(source))

    item = data["item"]
    item_id = "import-" + sha256(b"Test" + source.read_bytes()).hexdigest()[:12]
    assert item["id"] == item_id
    assert item["source"] == {"kind": "import", "ref": "Test"}
    assert data["created"] is True
    assert data["warnings"] == []
    assert (item["target"], item["status"]) == ("audio", "ready")
    assert item["stages"] == {
        "fetch": IMPORTED,
        "review": SKIPPED,
        "script": SKIPPED,
        "audio": IMPORTED,
    }
    assert item["files"] == {
        "pdf": None,
        "review": None,
        "script": None,
        "audio": f"library/{item_id}/episode.m4a",
        "timings": None,
    }
    directory = paths.library_dir(home) / item_id
    assert sorted(file.name for file in directory.iterdir()) == [
        "episode.m4a",
        "meta.json",
    ]
    assert (home / item["files"]["audio"]).read_bytes() == source.read_bytes()
    assert json.loads((directory / "meta.json").read_bytes()) == {
        "imported_parts": ["audio"]
    }
    assert invoke("show", item_id)["item"] == item
    assert invoke("tick")["items"] == []


def test_import_review_then_raise_target(
    home, invoke, fake_engine, monkeypatch, tmp_path
):
    source = tmp_path / "review.txt"
    source.write_text("가져온 리뷰 본문", encoding="utf-8")
    with paths.config_path(home).open("a", encoding="utf-8") as settings:
        settings.write('\n[audio]\nbackend = "fake"\n')
    render = audio.render

    def convert(wav, m4a):
        assert wav.stat().st_size > 44
        m4a.write_bytes(b"converted")

    monkeypatch.setattr(
        audio,
        "render",
        lambda *args, **kwargs: render(*args, **kwargs, convert=convert),
    )

    item = invoke("import", "--title", "Test", "--review", str(source))["item"]

    assert (item["target"], item["status"]) == ("review", "ready")
    assert item["stages"] == {
        "fetch": IMPORTED,
        "review": IMPORTED,
        "script": {"state": "pending"},
        "audio": {"state": "pending"},
    }
    assert (home / item["files"]["review"]).read_bytes() == source.read_bytes()
    assert invoke("tick")["items"] == []
    assert invoke("target", item["id"], "audio")["item"]["status"] == "in_progress"
    assert invoke("tick")["items"] == [
        {"item": item["id"], "stages_done": ["script", "audio"], "status": "ready"}
    ]

    engine, _ = fake_engine
    assert [call.stage for call in engine.calls] == [WRITER, EDITOR]
    assert "가져온 리뷰 본문" in engine.calls[0].prompt
    item = invoke("show", item["id"])["item"]
    assert (home / item["files"]["audio"]).read_bytes() == b"converted"
    assert (home / item["files"]["script"]).is_file()
    assert (home / item["files"]["timings"]).is_file()


def test_import_both_with_metadata_and_reimport(home, invoke, tmp_path):
    episode = tmp_path / "episode.m4a"
    episode.write_bytes(b"audio")
    review = tmp_path / "review.md"
    review.write_bytes(b"review")
    args = (
        "import",
        "--title",
        "Test",
        "--audio",
        str(episode),
        "--review",
        str(review),
    )

    item = invoke(
        *args, "--authors", " A ; ; B ", "--year", "2026", "--venue", "Venue"
    )["item"]

    assert item["id"] == "import-" + sha256(b"Testaudioreview").hexdigest()[:12]
    assert (item["authors"], item["year"], item["venue"]) == (["A", "B"], 2026, "Venue")
    assert (item["target"], item["status"]) == ("audio", "ready")
    assert item["stages"] == {
        "fetch": IMPORTED,
        "review": IMPORTED,
        "script": SKIPPED,
        "audio": IMPORTED,
    }
    assert item["files"]["script"] is None
    assert item["files"]["timings"] is None
    directory = paths.library_dir(home) / item["id"]
    assert json.loads((directory / "meta.json").read_bytes()) == {
        "imported_parts": ["audio", "review"]
    }
    duplicate = invoke(*args, "--authors", "Different")
    assert duplicate == {"item": item, "created": False, "warnings": []}
    assert invoke("list")["total"] == 1


def test_import_review_with_pdf_uses_extracted_text(
    home, invoke, fake_engine, monkeypatch, tmp_path
):
    review = tmp_path / "review.md"
    review.write_bytes(b"review")
    paper = tmp_path / "paper.pdf"
    paper.write_bytes(PDF)
    extract_text = fetcher.extract_text
    monkeypatch.setattr(
        fetcher,
        "extract_text",
        lambda item_id, home: extract_text(item_id, home, run=fake_poppler()),
    )

    data = invoke(
        "import",
        "--title",
        "Test",
        "--review",
        str(review),
        "--pdf",
        str(paper),
        "--target",
        "script",
    )

    item = data["item"]
    directory = paths.library_dir(home) / item["id"]
    assert data["warnings"] == []
    assert (home / item["files"]["pdf"]).read_bytes() == PDF
    assert (directory / "paper.txt").read_text(encoding="utf-8") == TEXT
    assert json.loads((directory / "meta.json").read_bytes()) == {
        "imported_parts": ["review", "pdf"]
    }
    assert (item["target"], item["status"]) == ("script", "in_progress")
    assert invoke("tick")["items"][0]["stages_done"] == ["script"]
    engine, _ = fake_engine
    assert TEXT.strip() in engine.calls[0].prompt


def test_import_pdf_extraction_failure_still_allows_script(
    home, invoke, fake_engine, monkeypatch, tmp_path
):
    review = tmp_path / "review.md"
    review.write_bytes(b"Only the review is available.")
    paper = tmp_path / "paper.pdf"
    paper.write_bytes(PDF)
    monkeypatch.setattr(
        fetcher,
        "extract_text",
        lambda *_: fetcher.FetchResult("failed", error="no_text"),
    )

    data = invoke(
        "import",
        "--title",
        "Test",
        "--review",
        str(review),
        "--pdf",
        str(paper),
        "--target",
        "script",
    )

    item = data["item"]
    assert data["warnings"] == ["PDF text extraction failed: no_text"]
    assert (home / item["files"]["pdf"]).is_file()
    assert not (paths.library_dir(home) / item["id"] / "paper.txt").exists()
    assert invoke("tick")["items"] == [
        {"item": item["id"], "stages_done": ["script"], "status": "ready"}
    ]
    engine, _ = fake_engine
    assert "Only the review is available." in engine.calls[0].prompt


@pytest.mark.parametrize("suffix", [".mp3", ".wav"])
def test_import_converts_audio(home, invoke, monkeypatch, tmp_path, suffix):
    source = tmp_path / f"episode{suffix}"
    source.write_bytes(b"original audio")

    def convert(original, m4a):
        assert original.suffix == suffix
        assert original.read_bytes() == b"original audio"
        m4a.write_bytes(b"converted audio")

    monkeypatch.setattr(audio, "_convert", convert)

    item = invoke("import", "--title", "Test", "--audio", str(source))["item"]

    assert (home / item["files"]["audio"]).read_bytes() == b"converted audio"
    assert source.read_bytes() == b"original audio"


def test_import_conversion_failure_leaves_no_item(home, invoke, monkeypatch, tmp_path):
    source = tmp_path / "episode.wav"
    source.write_bytes(b"audio")
    monkeypatch.setattr(audio.shutil, "which", lambda _: None)

    payload = invoke("import", "--title", "Test", "--audio", str(source), exit_code=1)

    assert payload["error"]["message"] == "M4A conversion requires afconvert or ffmpeg"
    assert invoke("list")["total"] == 0
    assert not list(home.glob(".import-*"))
    assert not paths.library_dir(home).exists()


@pytest.mark.parametrize(
    ("args", "message"),
    [
        ([], "at least one of --audio or --review"),
        (["--pdf", "paper.pdf"], "at least one of --audio or --review"),
        (["--audio", "missing.m4a"], "File not found"),
        (["--review", "review.md", "--year", "999"], "between 1000 and 2999"),
        (["--review", "review.md", "--title", " "], "must not be blank"),
        (["--review", "review.md", "--pdf", "wrong.txt"], "--pdf expects .pdf"),
        (["--audio", "wrong.txt"], "--audio expects .m4a, .mp3, .wav"),
        (["--review", "wrong.pdf"], "--review expects .md, .txt"),
    ],
)
def test_import_usage_errors(invoke, monkeypatch, tmp_path, args, message):
    monkeypatch.chdir(tmp_path)
    (tmp_path / "review.md").touch()

    data = invoke("import", "--title", "Test", *args, exit_code=2)

    assert message in data["error"]["message"]
    assert invoke("list")["total"] == 0
