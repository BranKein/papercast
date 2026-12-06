from dataclasses import replace

import pytest

from papercast.engines.base import EngineRequest, cancel
from papercast.engines.fake import FakeEngine


def test_responses_are_consumed_per_stage_and_calls_are_recorded(tmp_path):
    review = EngineRequest("review", "summarize this", "model", tmp_path, 2)
    script = replace(review, stage="script_writer")
    responses = ["first review", "second review"]
    engine = FakeEngine({"review": responses, "script_writer": "script"})

    first = engine.run(review)
    assert (first.ok, first.kind, first.text) == (True, "ok", "first review")
    assert (first.engine, first.model, first.error, first.exit_code) == (
        "fake",
        "model",
        None,
        0,
    )
    assert engine.run(script).text == "script"
    assert engine.run(review).text == "second review"
    assert engine.run(review).text == "OK"
    assert engine.calls == [review, script, review, review]
    assert responses == ["first review", "second review"]


def test_callable_and_failure_modes(tmp_path):
    request = EngineRequest("review", "prompt", "", tmp_path, 2)
    assert FakeEngine(lambda req: req.prompt).run(request).text == "prompt"

    def unexpected_callback(_request):
        pytest.fail("A configured failure should skip the response callback")

    engine = FakeEngine(unexpected_callback, kind="limit_reached")
    result = engine.run(request)
    assert not result.ok
    assert (result.kind, result.text, result.error) == (
        "limit_reached",
        "",
        "limit_reached",
    )
    assert engine.calls == [request]


def test_wait_ends_as_cancelled_when_the_cancel_flag_is_set(tmp_path):
    request = EngineRequest("review", "p", "model", tmp_path, 2)
    cancel.set()
    try:
        result = FakeEngine(wait_s=30).run(request)
    finally:
        cancel.clear()
    assert (result.ok, result.kind) == (False, "cancelled")
