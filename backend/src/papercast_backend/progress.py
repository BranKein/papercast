from boto3.dynamodb.conditions import Attr

from .episodes import playable_episode
from .errors import not_found
from .request import choice, date_time, number, string
from .storage import episode_key, update_fields, utc_text


def read(request):
    return 200, {"progress": playable_episode(request).get("progress")}


def write(request):
    body = request.body(
        ("position_s", "state", "updated_at", "device_id"), ("duration_s",), allow_extra=True
    )
    position = number(body["position_s"], "position_s")
    duration = body.get("duration_s")
    if duration is not None:
        duration = number(duration, "duration_s", positive=True)
        position = min(position, duration)
    timestamp = utc_text(date_time(body["updated_at"], "updated_at"))
    progress = {
        "position_s": position,
        "duration_s": duration,
        "state": choice(body["state"], "state", ("in_progress", "finished")),
        "updated_at": timestamp,
        "device_id": string(body["device_id"], "device_id", limit=512),
    }
    db = request.service.store
    try:
        db.table.update_item(
            **update_fields(
                episode_key(request.user, request.id),
                {"progress": progress, "progress_updated_at": timestamp},
                Attr("artifacts.audio").exists()
                & (
                    Attr("progress_updated_at").not_exists()
                    | Attr("progress_updated_at").lte(timestamp)
                ),
            )
        )
    except db.exceptions.ConditionalCheckFailedException:
        record = playable_episode(request).get("progress")
        if record is None:
            raise not_found() from None
        return 200, {"applied": False, "progress": record}
    return 200, {"applied": True, "progress": progress}
