from hashlib import sha256

import pytest

from papercast.resolver import resolve


@pytest.mark.parametrize(
    ("ref", "identifier"),
    [
        ("2611.01234", "2611.01234"),
        ("arXiv:2611.01234v2", "2611.01234"),
        ("https://arxiv.org/abs/2611.01234v2?foo=bar", "2611.01234"),
        ("https://arxiv.org/pdf/2611.01234v3.pdf", "2611.01234"),
        ("cs/0112017", "cs/0112017"),
        ("http://arxiv.org/pdf/hep-th/9901001v1", "hep-th/9901001"),
    ],
)
def test_arxiv(ref, identifier):
    assert resolve(ref) == ("arxiv", identifier, f"arxiv-{identifier}")


@pytest.mark.parametrize(
    "ref", ["10.1145/AB.CD", "https://doi.org/10.1145/AB%2ECD?x=1"]
)
def test_doi(ref):
    assert resolve(ref) == ("doi", "10.1145/ab.cd", "doi-10.1145_ab.cd")


def test_pdf(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    paper = tmp_path / "paper.PDF"
    content = b"%PDF-test"
    paper.write_bytes(content)
    assert resolve("paper.PDF") == (
        "pdf",
        str(paper),
        f"pdf-{sha256(content).hexdigest()[:12]}",
    )


@pytest.mark.parametrize(
    "ref",
    [
        "https://example.com/paper.pdf?download=true",
        "http://arxiv.org.example/abs/2611.01234",
    ],
)
def test_other_url(ref):
    assert resolve(ref) == ("url", ref, f"url-{sha256(ref.encode()).hexdigest()[:12]}")


@pytest.mark.parametrize(
    "ref", ["invalid", "ftp://example.com/paper", "https://", "missing.pdf", ""]
)
def test_invalid_ref(ref):
    with pytest.raises(ValueError, match="Expected an arXiv ID"):
        resolve(ref)
