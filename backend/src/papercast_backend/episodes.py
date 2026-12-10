from .errors import not_found
from .request import choice
from .storage import episode_key, now, signed_get

METADATA_FIELDS = ("title", "authors", "year", "venue", "duration_s", "imported", "created_at")
SUMMARY_FIELDS = ("position_s", "duration_s", "state", "updated_at")


def playable_episode(request):
    row = request.service.store.get(episode_key(request.user, request.id))
    if row is None or "audio" not in row.get("artifacts", {}):
        raise not_found()
    return row


def summary(row):
    progress = row.get("progress")
    return {
        "id": row["episode_id"],
        **{field: row["metadata"][field] for field in METADATA_FIELDS},
        "listening": {field: progress[field] for field in SUMMARY_FIELDS} if progress else None,
    }


def list_episodes(request):
    records, cursor = request.service.store.page(request.user, "EP#", request.query, playable=True)
    return 200, {"items": [summary(row) for row in records], "next_cursor": cursor}


def detail(request):
    row = playable_episode(request)
    return 200, {
        **summary(row),
        "has_script": "script" in row["artifacts"],
        "has_timings": "timings" in row["artifacts"],
    }


def audio(request):
    mode = choice(request.query.get("mode"), "mode", ("stream", "download"))
    artifact = playable_episode(request)["artifacts"]["audio"]
    result = signed_get(request.service, artifact, download=(mode == "download"))
    if mode == "download":
        request.service.store.audit_download(request.user, now())
    return 200, {**result, "size": artifact["size"], "sha256": artifact["sha256"]}


def _subtitle_url(request, kind):
    artifact = playable_episode(request)["artifacts"].get(kind)
    if artifact is None:
        raise not_found()
    return 200, signed_get(request.service, artifact)


def script(request):
    return _subtitle_url(request, "script")


def timings(request):
    return _subtitle_url(request, "timings")
