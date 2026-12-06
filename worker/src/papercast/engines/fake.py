from collections import deque
from collections.abc import Callable, Mapping
from time import monotonic

from .base import EngineKind, EngineRequest, EngineResult


class FakeEngine:
    name = "fake"

    def __init__(
        self,
        responses: Mapping[str, str | list[str]]
        | Callable[[EngineRequest], str]
        | None = None,
        *,
        kind: EngineKind = "ok",
    ):
        self.calls: list[EngineRequest] = []
        self._kind = kind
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
        ok = self._kind == "ok"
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
            error=None if ok else self._kind,
            kind=self._kind,
            engine=self.name,
            model=request.model,
            elapsed_s=monotonic() - started,
        )
