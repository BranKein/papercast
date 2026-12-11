from collections import deque
from collections.abc import Callable, Mapping
from time import monotonic

from .base import EngineKind, EngineRequest, EngineResult, cancel


class FakeEngine:
    name = "fake"

    def __init__(
        self,
        responses: Mapping[str, str | list[str]]
        | Callable[[EngineRequest], str]
        | None = None,
        *,
        kind: EngineKind = "ok",
        wait_s: float = 0,
        model_used: str = "",
    ):
        self.calls: list[EngineRequest] = []
        self._kind = kind
        self._wait_s = wait_s
        self._model_used = model_used
        self._respond = responses if callable(responses) else None
        self._responses = (
            {
                stage: response if isinstance(response, str) else deque(response)
                for stage, response in responses.items()
            }
            if responses is not None and not callable(responses)
            else {}
        )

    def run(self, request: EngineRequest) -> EngineResult:
        started = monotonic()
        self.calls.append(request)
        text = ""
        kind = self._kind
        # Stand-in for a slow engine CLI: ends early when SIGTERM sets `cancel`.
        if self._wait_s and cancel.wait(self._wait_s):
            kind = "cancelled"
        ok = kind == "ok"
        if ok:
            if self._respond is not None:
                text = self._respond(request)
            else:
                response = self._responses.get(request.stage, "OK")
                if isinstance(response, deque):
                    response = response.popleft() if response else "OK"
                text = response
        return EngineResult(
            ok=ok,
            text=text,
            exit_code=0 if ok else None,
            error=None if ok else kind,
            kind=kind,
            engine=self.name,
            model=request.model,
            model_used=self._model_used,
            elapsed_s=monotonic() - started,
        )
