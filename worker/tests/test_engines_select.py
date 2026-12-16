import pytest

from papercast.config import EngineConfig, EngineLimits
from papercast.engines.select import Choice, Unavailable, choose
from papercast.engines.usage import Usage, Window

_STAGE = EngineConfig("claude", "codex", "sonnet")
_LIMITS = EngineLimits()
_SHORT_RESET = "2026-12-06T14:00:00Z"
_WEEKLY_RESET = "2026-12-10T14:00:00Z"


def available(engine):
    return True


def unexpected(engine):
    pytest.fail(f"Unexpected check for {engine}")


def windows(short, weekly, *, limit_reached=False):
    return Usage(
        (Window("5h", short, _SHORT_RESET), Window("7d", weekly, _WEEKLY_RESET)),
        limit_reached,
    )


@pytest.mark.parametrize(
    ("short", "weekly", "expected"),
    [
        (14, 25, Unavailable("claude", "usage_low", 14, 15, _SHORT_RESET)),
        (25, 14, Unavailable("claude", "usage_low", 14, 15, _WEEKLY_RESET)),
        (15, 25, Choice("claude", "sonnet", False, ())),
        (25, 15, Choice("claude", "sonnet", False, ())),
    ],
)
def test_each_window_uses_strict_threshold(short, weekly, expected):
    assert (
        choose(
            EngineConfig("claude", "", "sonnet"),
            _LIMITS,
            installed=available,
            read_usage=lambda engine: windows(short, weekly),
        )
        == expected
    )


@pytest.mark.parametrize(
    ("models", "expected_model"), [(None, ""), ({"codex": "gpt"}, "gpt")]
)
def test_fallback_uses_its_own_threshold_and_model(models, expected_model):
    assert choose(
        _STAGE,
        EngineLimits(claude_min_remaining_pct=20, codex_min_remaining_pct=17),
        installed=available,
        read_usage=lambda engine: windows(17, 30),
        fallback_models=models,
    ) == Choice("codex", expected_model, True, ())


def test_both_blocked_report_primary_and_latest_blocking_reset():
    latest_reset = "2026-12-06T16:00:00Z"
    primary = Usage(
        (Window("5h", 5, "2026-12-06T18:00:00+03:00"), Window("7d", 12, latest_reset)),
        False,
    )
    readings = {"claude": primary, "codex": windows(2, 3)}
    assert choose(
        _STAGE, _LIMITS, installed=available, read_usage=readings.__getitem__
    ) == Unavailable("claude", "usage_low", 5, 15, latest_reset)


@pytest.mark.parametrize(
    ("stage", "expected"),
    [
        (EngineConfig("fake", "codex", "stub"), Choice("fake", "stub", False, ())),
        (EngineConfig("claude", "fake"), Choice("fake", "", True, ())),
    ],
)
def test_fake_skips_install_and_usage_checks(stage, expected):
    def installed(engine):
        assert engine == "claude"
        return False

    assert (
        choose(stage, _LIMITS, installed=installed, read_usage=unexpected) == expected
    )


@pytest.mark.parametrize("primary_installed", [True, False])
def test_unknown_usage_is_allowed_on_either_engine(primary_installed):
    engine = "claude" if primary_installed else "codex"

    def read_usage(selected) -> None:
        assert selected == engine

    assert choose(
        _STAGE,
        _LIMITS,
        installed=lambda selected: selected == engine,
        read_usage=read_usage,
    ) == Choice(
        engine,
        "sonnet" if primary_installed else "",
        not primary_installed,
        ("usage_unknown",),
    )


def test_not_installed_skips_usage():
    assert choose(
        _STAGE, _LIMITS, installed=lambda engine: False, read_usage=unexpected
    ) == Unavailable("claude", "not_installed", None, 15, None)


@pytest.mark.parametrize(
    ("reading", "remaining", "reset"),
    [
        (windows(25, 30, limit_reached=True), 25, _WEEKLY_RESET),
        (windows(8, 30, limit_reached=True), 8, _SHORT_RESET),
        (Usage((), True), None, None),
    ],
)
def test_explicit_limit_blocks_even_if_above_threshold(reading, remaining, reset):
    assert choose(
        _STAGE, _LIMITS, installed=available, read_usage=lambda engine: reading
    ) == Unavailable("claude", "limit_reached", remaining, 15, reset)


def test_explicit_limit_can_fall_back():
    readings = {
        "claude": windows(80, 80, limit_reached=True),
        "codex": windows(30, 40),
    }
    assert choose(
        _STAGE, _LIMITS, installed=available, read_usage=readings.__getitem__
    ) == Choice("codex", "", True, ())
