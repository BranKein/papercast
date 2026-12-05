import io
import json
from datetime import UTC, datetime

from papercast.events import FINISHED, STARTED, Emitter


class Output(io.StringIO):
    def __init__(self):
        super().__init__()
        self.flushes = 0

    def flush(self):
        self.flushes += 1


def test_emits_and_flushes_one_json_line_per_event():
    stream = Output()
    emitter = Emitter(stream, "run-1")
    emitter.emit(STARTED, trigger="manual")
    assert stream.flushes == 1
    emitter.emit(FINISHED, exit_code=0)
    assert stream.flushes == 2
    started, finished = map(json.loads, stream.getvalue().splitlines())
    for event in (started, finished):
        assert datetime.fromisoformat(event.pop("ts")).utcoffset() == UTC.utcoffset(
            None
        )
        assert event.pop("v") == 1
        assert event.pop("run_id") == "run-1"
    assert started == {"event": "started", "trigger": "manual"}
    assert finished == {"event": "finished", "exit_code": 0}
