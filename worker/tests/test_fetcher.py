import json
import subprocess
import urllib.request
from contextlib import closing
from io import BytesIO
from pathlib import Path
from urllib.error import HTTPError

import pytest

from papercast import db, fetcher, paths, queue

PDF = b"%PDF-1.4\nfake paper\n"
TEXT = "Extracted paper text. " * 20 + "\f"
ARXIV = "https://arxiv.org/pdf/2611.01234"
ARXIV_API = "http://export.arxiv.org/api/query?id_list=2611.01234"
DOI_API = "https://api.semanticscholar.org/graph/v1/paper/DOI:10.1234/paper?fields=title,openAccessPdf"
DIRECT = "https://example.test/paper"
ARXIV_FEED = (
    b'<feed xmlns="http://www.w3.org/2005/Atom"><title>Feed</title>'
    b"<entry><title>A\n  Paper</title></entry></feed>"
)


def unexpected(*args, **kwargs):
    pytest.fail("Unexpected request or subprocess")


@pytest.fixture(autouse=True)
def no_network(monkeypatch):
    monkeypatch.setattr(urllib.request, "urlopen", unexpected)
    monkeypatch.setattr(urllib.request.OpenerDirector, "open", unexpected)


def add_item(home, ref):
    with closing(db.connect(paths.db_path(home))) as connection:
        item, _ = queue.add(connection, home, ref, target="review", tier=1, note=None)
    return item


class Response(BytesIO):
    def __init__(self, body, **headers):
        super().__init__(body)
        self.headers = headers


def fake_opener(*responses):
    replies = iter(responses)

    def open_response(request, *, timeout):
        expected, response = next(replies)
        assert request.full_url == expected
        assert request.get_method() == "GET"
        assert request.header_items() == [("User-agent", "papercast-worker")]
        assert timeout == 30
        if isinstance(response, HTTPError):
            raise response
        return Response(response) if isinstance(response, bytes) else response

    return open_response


def fake_poppler(*, text=TEXT, pages=None):
    def run(args, *, timeout, check, **kwargs):
        assert timeout == 60
        assert check is True
        if args[0] == "pdfinfo":
            if pages is None:
                raise FileNotFoundError("pdfinfo")
            assert kwargs["capture_output"] is True
            return subprocess.CompletedProcess(args, 0, f"Pages: {pages}\n".encode())
        assert args[:2] == ["pdftotext", "-layout"]
        assert kwargs == {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
        assert Path(args[2]).read_bytes() == PDF
        Path(args[3]).write_text(text, encoding="utf-8")
        return subprocess.CompletedProcess(args, 0)

    return run


@pytest.mark.parametrize(
    ("metadata", "title"),
    [
        (ARXIV_FEED, "A Paper"),
        (b"not XML", None),
        (HTTPError(ARXIV_API, 503, "Unavailable", None, None), None),
    ],
)
def test_fetch_arxiv(home, metadata, title):
    item = add_item(home, "arXiv:2611.01234v3")
    result = fetcher.fetch(
        item,
        home,
        opener=fake_opener((ARXIV, PDF), (ARXIV_API, metadata)),
        run=fake_poppler(),
    )
    directory = paths.library_dir(home) / item["id"]
    assert result == fetcher.FetchResult(
        "done",
        title=title,
        pdf_path=directory / "paper.pdf",
        txt_path=directory / "paper.txt",
    )
    assert result.pdf_path.read_bytes() == PDF
    assert result.txt_path.read_text(encoding="utf-8") == TEXT


@pytest.mark.parametrize(
    "access", [{}, {"openAccessPdf": None}, {"openAccessPdf": {"url": ""}}]
)
def test_fetch_doi_without_open_pdf(home, access):
    item = add_item(home, "10.1234/paper")
    response = json.dumps({"title": "DOI Paper", **access}).encode()
    result = fetcher.fetch(
        item, home, opener=fake_opener((DOI_API, response)), run=unexpected
    )
    assert result == fetcher.FetchResult(
        "needs_pdf", title="DOI Paper", error="pdf_required"
    )


def test_fetch_open_doi_pdf(home):
    item = add_item(home, "https://doi.org/10.1234/PAPER")
    response = json.dumps(
        {"title": "DOI Paper", "openAccessPdf": {"url": DIRECT}}
    ).encode()
    result = fetcher.fetch(
        item,
        home,
        opener=fake_opener((DOI_API, response), (DIRECT, PDF)),
        run=fake_poppler(pages=1),
    )
    assert result.state == "done"
    assert result.title == "DOI Paper"
    assert result.pdf_path.read_bytes() == PDF


@pytest.mark.parametrize(
    ("headers", "max_bytes", "error"),
    [
        ({"Content-Length": str(len(PDF))}, 8, "pdf_too_large"),
        ({}, 8, "pdf_too_large"),
        ({"Content-Length": str(len(PDF) + 1)}, 1024, "incomplete_download"),
    ],
)
def test_download_limits_and_incomplete_body(home, headers, max_bytes, error):
    item = add_item(home, DIRECT)
    response = Response(PDF, **headers)
    result = fetcher.fetch(
        item,
        home,
        opener=fake_opener((DIRECT, response)),
        run=unexpected,
        max_bytes=max_bytes,
    )
    assert result == fetcher.FetchResult("failed", error=error)
    assert list((paths.library_dir(home) / item["id"]).iterdir()) == []


def test_fetch_direct_pdf_at_limit(home):
    item = add_item(home, DIRECT)
    result = fetcher.fetch(
        item,
        home,
        opener=fake_opener((DIRECT, PDF)),
        run=fake_poppler(),
        max_bytes=len(PDF),
    )
    assert result.state == "done"
    assert result.pdf_path.read_bytes() == PDF


@pytest.mark.parametrize(
    ("ref", "url", "state", "error"),
    [
        ("2611.01234", ARXIV, "failed", "not_pdf"),
        (DIRECT, DIRECT, "needs_pdf", "pdf_required"),
    ],
)
def test_fetch_non_pdf(home, ref, url, state, error):
    item = add_item(home, ref)
    result = fetcher.fetch(
        item, home, opener=fake_opener((url, b"<html>")), run=unexpected
    )
    assert result == fetcher.FetchResult(state, error=error)
    assert list((paths.library_dir(home) / item["id"]).iterdir()) == []


def test_reject_non_http_doi_pdf_url(home):
    item = add_item(home, "10.1234/paper")
    response = b'{"openAccessPdf":{"url":"file:///private/paper.pdf"}}'
    result = fetcher.fetch(
        item, home, opener=fake_opener((DOI_API, response)), run=unexpected
    )
    assert result == fetcher.FetchResult("failed", error="invalid_url")


def test_extract_local_pdf_without_request(home, tmp_path):
    source = tmp_path / "source.pdf"
    source.write_bytes(PDF)
    item = add_item(home, str(source))
    source.unlink()
    result = fetcher.fetch(item, home, opener=unexpected, run=fake_poppler())
    assert result.state == "done"
    assert result.pdf_path.read_bytes() == PDF
    assert result.txt_path.read_text(encoding="utf-8") == TEXT


@pytest.mark.parametrize(
    ("pages", "text", "error"),
    [
        (1, "a" * 199 + " \t\n\f", "no_text"),
        (81, TEXT, "too_many_pages"),
        (None, TEXT + "\f" * 80, "too_many_pages"),
    ],
)
def test_reject_invalid_extraction(home, pages, text, error):
    item = add_item(home, DIRECT)
    result = fetcher.fetch(
        item,
        home,
        opener=fake_opener((DIRECT, PDF)),
        run=fake_poppler(text=text, pages=pages),
    )
    assert result == fetcher.FetchResult("failed", error=error)
    assert list((paths.library_dir(home) / item["id"]).iterdir()) == []


def test_missing_pdftotext(home):
    item = add_item(home, DIRECT)

    def missing(*args, **kwargs):
        raise FileNotFoundError

    result = fetcher.fetch(item, home, opener=fake_opener((DIRECT, PDF)), run=missing)
    assert result == fetcher.FetchResult("failed", error="not_installed")


def test_apply_fetch_results(home):
    item = add_item(home, "10.1234/paper")
    with closing(db.connect(paths.db_path(home))) as connection:
        transitions = [
            (fetcher.FetchResult("needs_pdf", error="pdf_required"), "blocked", None),
            (fetcher.FetchResult("failed", error="timeout"), "failed", 1),
            (fetcher.FetchResult("failed", error="timeout"), "failed", 2),
            (fetcher.FetchResult("done", title="Recovered Paper"), "in_progress", 2),
            (fetcher.FetchResult("done"), "in_progress", 2),
        ]
        for result, status, attempts in transitions:
            fetcher.apply(connection, item["id"], result)
            row = queue.item_json(home, queue.get_row(connection, item["id"]))
            stage = row["stages"]["fetch"]
            assert stage["state"] == result.state
            assert stage.get("attempts") == attempts
            assert stage.get("error") == result.error
            assert row["status"] == status
            assert row["stages"]["review"] == {"state": "pending"}
        assert row["title"] == "Recovered Paper"
