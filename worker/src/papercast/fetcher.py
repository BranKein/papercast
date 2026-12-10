import json
import os
import re
import subprocess
from dataclasses import dataclass
from http.client import HTTPException
from pathlib import Path
from sqlite3 import Connection
from tempfile import TemporaryDirectory
from typing import Literal
from urllib.error import HTTPError, URLError
from urllib.parse import quote, urlencode, urlsplit
from urllib.request import HTTPRedirectHandler, Request, build_opener
from xml.etree import ElementTree

from papercast import queue

MAX_PDF_BYTES = 50 * 1024 * 1024
MAX_PAGES = 80
_MIN_TEXT_CHARS = 200
_METADATA_BYTES = 1024 * 1024
_CHUNK_SIZE = 64 * 1024
_MAX_AUTHORS = 100
_PDF_MAGIC = b"%PDF-"
_ATOM = "{http://www.w3.org/2005/Atom}"


@dataclass(frozen=True)
class FetchResult:
    state: Literal["done", "needs_pdf", "failed"]
    title: str | None = None
    error: str | None = None
    authors: tuple[str, ...] | None = None
    year: int | None = None
    venue: str | None = None
    pdf_path: Path | None = None
    txt_path: Path | None = None


class FetchError(Exception):
    pass


def _check_url(url: str) -> None:
    parts = urlsplit(url)
    if parts.scheme not in ("http", "https") or not parts.hostname:
        raise FetchError("invalid_url")


class _HTTPOnlyRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        _check_url(newurl)
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def _open(url: str, opener):
    _check_url(url)
    request = Request(url, headers={"User-Agent": "papercast-worker"})
    return opener(request, timeout=30)


def _metadata(url: str, opener) -> bytes:
    with _open(url, opener) as response:
        data = response.read(_METADATA_BYTES + 1)
    if len(data) > _METADATA_BYTES:
        raise FetchError("invalid_metadata")
    return data


def _meta(title, authors, year, venue) -> dict:
    """Keep only values that look sure; unknown stays absent so it is never guessed."""
    names = [
        name.strip()
        for name in (authors if isinstance(authors, list) else [])
        if isinstance(name, str) and name.strip()
    ]
    meta = {
        "title": " ".join(title.split()) or None if isinstance(title, str) else None,
        "authors": tuple(names[:_MAX_AUTHORS]) or None,
        "year": year if type(year) is int and 1000 <= year <= 2999 else None,
        "venue": venue.strip() or None if isinstance(venue, str) else None,
    }
    return {key: value for key, value in meta.items() if value is not None}


def _arxiv_metadata(ref: str, opener, *, strict: bool = False) -> dict:
    """With strict=True a failed lookup raises instead of returning {}."""
    url = "http://export.arxiv.org/api/query?" + urlencode({"id_list": ref})
    try:
        root = ElementTree.fromstring(_metadata(url, opener))
    except HTTPError as error:
        error.close()
        if strict:
            raise
        return {}
    except (
        OSError,
        HTTPException,
        ValueError,
        LookupError,
        ElementTree.ParseError,
        FetchError,
    ) as error:
        if strict:
            raise FetchError("invalid_metadata") from error
        return {}
    # An unknown id comes back as an error entry whose id points at /api/errors.
    if "/api/errors" in root.findtext(f"{_ATOM}entry/{_ATOM}id", default=""):
        if strict:
            raise FetchError("unknown_paper")
        return {}
    published = root.findtext(f"{_ATOM}entry/{_ATOM}published", default="")[:4]
    return _meta(
        root.findtext(f"{_ATOM}entry/{_ATOM}title", default=""),
        [
            name.text or ""
            for name in root.findall(f"{_ATOM}entry/{_ATOM}author/{_ATOM}name")
        ],
        int(published) if published.isdigit() else None,
        None,  # arXiv's journal_ref is free text, so the venue stays unknown.
    )


def _doi_metadata(ref: str, opener) -> tuple[dict, str | None]:
    url = (
        "https://api.semanticscholar.org/graph/v1/paper/DOI:"
        f"{quote(ref, safe='/')}?fields=title,openAccessPdf,authors,year,venue"
    )
    try:
        paper = json.loads(_metadata(url, opener))
    except HTTPError as error:
        if error.code != 404:
            raise
        error.close()
        return {}, None
    except (ValueError, RecursionError) as error:
        raise FetchError("invalid_metadata") from error
    if not isinstance(paper, dict):
        raise FetchError("invalid_metadata")
    access = paper.get("openAccessPdf")
    pdf_url = access.get("url") if isinstance(access, dict) else None
    authors = paper.get("authors")
    return (
        _meta(
            paper.get("title"),
            [a.get("name") for a in authors if isinstance(a, dict)]
            if isinstance(authors, list)
            else None,
            paper.get("year"),
            paper.get("venue"),
        ),
        pdf_url if isinstance(pdf_url, str) else None,
    )


def metadata(item: dict, *, opener=None) -> dict:
    """Title, authors, year and venue for an arXiv or DOI paper; {} if unknown."""
    kind, ref = item["source"]["kind"], item["source"]["ref"]
    opener = opener or build_opener(_HTTPOnlyRedirect()).open
    if kind == "arxiv":
        return _arxiv_metadata(ref, opener, strict=True)
    if kind == "doi":
        return _doi_metadata(ref, opener)[0]
    return {}


def _download(url: str, destination: Path, opener, max_bytes: int) -> None:
    with _open(url, opener) as response:
        content_length = response.headers.get("Content-Length")
        expected = int(content_length) if content_length is not None else None
        if expected is not None and expected > max_bytes:
            raise FetchError("pdf_too_large")
        magic = response.read(len(_PDF_MAGIC))
        if magic != _PDF_MAGIC:
            raise FetchError("not_pdf")
        size = len(magic)
        if size > max_bytes:
            raise FetchError("pdf_too_large")
        with destination.open("wb") as output:
            output.write(magic)
            while chunk := response.read(min(_CHUNK_SIZE, max_bytes - size + 1)):
                size += len(chunk)
                if size > max_bytes:
                    raise FetchError("pdf_too_large")
                output.write(chunk)
        if expected is not None and size != expected:
            raise FetchError("incomplete_download")


def _page_count(pdf_path: Path, run) -> int | None:
    try:
        info = run(
            ["pdfinfo", str(pdf_path)], capture_output=True, check=True, timeout=60
        )
    except FileNotFoundError:
        return None
    match = re.search(rb"^Pages:\s+([0-9]+)$", info.stdout, re.MULTILINE)
    if match is None:
        raise FetchError("invalid_pdf")
    return int(match[1])


def _extract_text(pdf_path: Path, txt_path: Path, run) -> None:
    pages = _page_count(pdf_path, run)
    if pages is not None and pages > MAX_PAGES:
        raise FetchError("too_many_pages")
    try:
        run(
            ["pdftotext", "-layout", str(pdf_path), str(txt_path)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=True,
            timeout=60,
        )
    except FileNotFoundError as error:
        raise FetchError("not_installed") from error

    chars = 0
    with txt_path.open(encoding="utf-8") as extracted:
        # shortcut: page count approximated by form feeds, require pdfinfo if this undercounts PDFs in use.
        fallback_pages = 0
        while chunk := extracted.read(_CHUNK_SIZE):
            if pages is None:
                fallback_pages += chunk.count("\f")
                if fallback_pages > MAX_PAGES:
                    raise FetchError("too_many_pages")
            if chars < _MIN_TEXT_CHARS:
                chars += sum(not char.isspace() for char in chunk)
            if pages is not None and chars >= _MIN_TEXT_CHARS:
                break
    if chars < _MIN_TEXT_CHARS:
        raise FetchError("no_text")


def extract_text(item_id: str, home: Path, *, run=subprocess.run) -> FetchResult:
    """Extract text from an already imported PDF without updating its queue state."""
    try:
        directory = queue._writable_item_dir(home, item_id)
        pdf_path = directory / "paper.pdf"
        txt_path = directory / "paper.txt"
        if not pdf_path.is_file():
            return FetchResult("needs_pdf", error="pdf_required")
        if pdf_path.stat().st_size > MAX_PDF_BYTES:
            return FetchResult("failed", error="pdf_too_large")
        with pdf_path.open("rb") as pdf:
            if pdf.read(len(_PDF_MAGIC)) != _PDF_MAGIC:
                return FetchResult("failed", error="not_pdf")
        with TemporaryDirectory(dir=directory) as temporary:
            extracted = Path(temporary) / "paper.txt"
            _extract_text(pdf_path, extracted, run)
            os.replace(extracted, txt_path)
        return FetchResult("done", pdf_path=pdf_path, txt_path=txt_path)
    except FetchError as error:
        return FetchResult("failed", error=str(error))
    except (TimeoutError, subprocess.TimeoutExpired):
        return FetchResult("failed", error="timeout")
    except subprocess.CalledProcessError:
        return FetchResult("failed", error="pdf_tool_failed")
    except (OSError, ValueError):
        return FetchResult("failed", error="fetch_error")


def fetch(
    item: dict,
    home: Path,
    *,
    opener=None,
    run=subprocess.run,
    max_bytes: int = MAX_PDF_BYTES,
) -> FetchResult:
    kind, ref = item["source"]["kind"], item["source"]["ref"]
    meta: dict = {}
    if opener is None:
        opener = build_opener(_HTTPOnlyRedirect()).open
    try:
        url = None
        if kind == "arxiv":
            url = f"https://arxiv.org/pdf/{ref}"
        elif kind == "doi":
            meta, url = _doi_metadata(ref, opener)
            if not url:
                return FetchResult("needs_pdf", error="pdf_required", **meta)
        elif kind == "url":
            url = ref
        elif kind != "pdf":
            raise FetchError("invalid_source")

        directory = queue._writable_item_dir(home, item["id"])
        pdf_path = directory / "paper.pdf"
        txt_path = directory / "paper.txt"
        if kind == "pdf":
            if not pdf_path.is_file():
                return FetchResult("needs_pdf", error="pdf_required")
            if pdf_path.stat().st_size > max_bytes:
                raise FetchError("pdf_too_large")
            with pdf_path.open("rb") as local_pdf:
                if local_pdf.read(len(_PDF_MAGIC)) != _PDF_MAGIC:
                    raise FetchError("not_pdf")
        directory.mkdir(parents=True, exist_ok=True)
        with TemporaryDirectory(dir=directory) as temporary:
            extracted = Path(temporary) / "paper.txt"
            downloaded = Path(temporary) / "paper.pdf"
            if url is not None:
                _download(url, downloaded, opener, max_bytes)
            _extract_text(pdf_path if url is None else downloaded, extracted, run)
            if url is not None:
                os.replace(downloaded, pdf_path)
            os.replace(extracted, txt_path)
        if kind == "arxiv":
            meta = _arxiv_metadata(ref, opener)
        return FetchResult("done", pdf_path=pdf_path, txt_path=txt_path, **meta)
    except FetchError as error:
        if kind == "url" and str(error) == "not_pdf":
            return FetchResult("needs_pdf", error="pdf_required")
        return FetchResult("failed", **meta, error=str(error))
    except HTTPError as error:
        error.close()
        if kind == "url" and error.code in (401, 403, 404, 410):
            return FetchResult("needs_pdf", error="pdf_required")
        return FetchResult("failed", **meta, error="http_error")
    except (TimeoutError, subprocess.TimeoutExpired):
        return FetchResult("failed", **meta, error="timeout")
    except (URLError, HTTPException):
        return FetchResult("failed", **meta, error="network_error")
    except subprocess.CalledProcessError:
        return FetchResult("failed", **meta, error="pdf_tool_failed")
    except (OSError, ValueError):
        return FetchResult("failed", **meta, error="fetch_error")


def apply(connection: Connection, item_id: str, result: FetchResult) -> None:
    queue.set_fetch_result(
        connection, item_id, state=result.state, title=result.title, error=result.error
    )
    queue.set_metadata(
        connection,
        item_id,
        authors=result.authors,
        year=result.year,
        venue=result.venue,
    )
