import re
from hashlib import file_digest, sha256
from pathlib import Path
from urllib.parse import unquote, urlsplit

_ARXIV = re.compile(
    r"(?P<id>[0-9]{4}\.[0-9]{4,5}|[a-z][a-z0-9.-]*/[0-9]{7})(?:v[0-9]+)?",
    re.IGNORECASE | re.ASCII,
)
_DOI = re.compile(r"10\.[0-9]{4,9}/[^\s\x00-\x1f\x7f]+")


def resolve(ref: str) -> tuple[str, str, str]:
    ref = ref.strip()
    url = urlsplit(ref)
    is_url = url.scheme in ("http", "https") and bool(url.hostname)
    arxiv_ref = re.sub(r"^arxiv:", "", ref, flags=re.IGNORECASE)
    doi_ref = ref

    if is_url:
        if url.hostname in ("arxiv.org", "www.arxiv.org", "export.arxiv.org"):
            path = unquote(url.path).strip("/")
            route, _, identifier = path.partition("/")
            if route in ("abs", "pdf"):
                arxiv_ref = (
                    identifier.removesuffix(".pdf") if route == "pdf" else identifier
                )
        elif url.hostname in ("doi.org", "dx.doi.org"):
            doi_ref = unquote(url.path).removeprefix("/")

    arxiv = _ARXIV.fullmatch(arxiv_ref)
    if arxiv:
        identifier = arxiv["id"]
        return "arxiv", identifier, f"arxiv-{identifier}"
    if _DOI.fullmatch(doi_ref):
        identifier = doi_ref.lower()
        return "doi", identifier, f"doi-{identifier.replace('/', '_')}"
    if is_url and not any(char.isspace() for char in ref):
        return "url", ref, f"url-{sha256(ref.encode()).hexdigest()[:12]}"

    path = Path(ref).expanduser()
    if path.suffix.lower() == ".pdf" and path.is_file():
        with path.open("rb") as paper:
            digest = file_digest(paper, "sha256").hexdigest()[:12]
        return "pdf", str(path.absolute()), f"pdf-{digest}"
    raise ValueError("Expected an arXiv ID, DOI, PDF file, or HTTP(S) URL")
