import json
from datetime import UTC, datetime
from typing import TextIO

from papercast import runlog

STARTED = "started"
ITEM = "item"
STAGE = "stage"
STOPPED = "stopped"
WARNING = "warning"
FINISHED = "finished"


class Emitter:
    def __init__(self, stream: TextIO, run_id: str) -> None:
        self.stream = stream
        self.run_id = run_id

    def emit(self, event: str, **fields) -> None:
        payload = {
            **fields,
            "v": 1,
            "ts": datetime.now(UTC).isoformat().replace("+00:00", "Z"),
            "run_id": self.run_id,
            "event": event,
        }
        self.stream.write(json.dumps(payload, allow_nan=False) + "\n")
        self.stream.flush()
        runlog.write(event, **fields)
