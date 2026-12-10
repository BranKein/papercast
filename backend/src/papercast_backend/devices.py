from boto3.dynamodb.conditions import Attr

from .auth import conditional_failure, device_secret_hash
from .errors import ApiError, not_found
from .request import choice, string
from .storage import (
    audit_item,
    device_key,
    key,
    new_id,
    now,
    session_key,
    update_fields,
    utc_text,
)
from .tokens import ACCESS_LIFETIME, random_secret

DEVICE_FIELDS = ("device_id", "name", "kind", "last_seen_at", "status")


def list_devices(request):
    records, cursor = request.service.store.page(request.user, "DEVICE#", request.query)
    return 200, {
        "items": [{field: record[field] for field in DEVICE_FIELDS} for record in records],
        "next_cursor": cursor,
    }


def register(request):
    body = request.body(("name", "kind"))
    name = string(body["name"], "name")
    kind = choice(body["kind"], "kind", ("iphone", "worker"))
    user_id = request.user
    device_id = new_id()
    timestamp = now()
    record = {
        **device_key(user_id, device_id),
        "device_id": device_id,
        "name": name,
        "kind": kind,
        "registered_at": utc_text(timestamp),
        "last_seen_at": None,
        "status": "active",
    }
    response = {"device_id": device_id}
    if kind == "worker":
        secret = random_secret()
        response["device_secret"] = secret
        digest = device_secret_hash(secret, request.service.device_pepper)
        record["secret_hash"] = digest
        bind = (
            "Put",
            {
                "Item": {
                    **key(f"DTOKEN#{digest}", "DEVICE"),
                    "user_id": user_id,
                    "device_id": device_id,
                },
                "ConditionExpression": Attr("PK").not_exists(),
            },
        )
    else:
        family_id = request.principal["sid"]
        record["family_id"] = family_id
        record["last_seen_at"] = utc_text(timestamp)
        bind = (
            "Update",
            update_fields(
                session_key(user_id, family_id),
                {"device_id": device_id},
                Attr("PK").exists()
                & Attr("revoked_at").not_exists()
                & Attr("device_id").not_exists(),
            ),
        )
    db = request.service.store
    try:
        db.write(
            ("Put", {"Item": record, "ConditionExpression": Attr("PK").not_exists()}),
            bind,
            (
                "Put",
                {
                    "Item": audit_item(
                        user_id,
                        "device_registered",
                        timestamp,
                        request.ip,
                        device_id=device_id,
                        device_kind=kind,
                    )
                },
            ),
        )
    except db.exceptions.TransactionCanceledException as error:
        if kind == "iphone" and conditional_failure(error):
            raise ApiError(
                409, "session_unavailable", "This session cannot bind a device."
            ) from None
        raise
    return 201, response


def revoke(request):
    user_id, device_id = request.user, request.id
    item_key = device_key(user_id, device_id)
    db = request.service.store
    record = db.get(item_key)
    if record is None:
        raise not_found()
    if record["status"] == "revoked":
        return 204, None

    timestamp = now()
    if record["kind"] == "worker":
        unbind = ("Delete", {"Key": key(f"DTOKEN#{record['secret_hash']}", "DEVICE")})
    else:
        unbind = (
            "Update",
            {
                "Key": session_key(user_id, record["family_id"]),
                "UpdateExpression": (
                    "SET revoked_at = if_not_exists(revoked_at, :now), "
                    "revoked_reason = if_not_exists(revoked_reason, :reason), "
                    "#ttl = if_not_exists(#ttl, :ttl)"
                ),
                "ExpressionAttributeNames": {"#ttl": "ttl"},
                "ExpressionAttributeValues": {
                    ":now": utc_text(timestamp),
                    ":reason": "device_revoked",
                    ":ttl": int(timestamp.timestamp()) + ACCESS_LIFETIME,
                },
            },
        )

    try:
        db.write(
            (
                "Update",
                update_fields(
                    item_key,
                    {"status": "revoked", "revoked_at": utc_text(timestamp)},
                    Attr("status").eq("active"),
                ),
            ),
            unbind,
            (
                "Put",
                {
                    "Item": audit_item(
                        user_id,
                        "device_revoked",
                        timestamp,
                        request.ip,
                        device_id=device_id,
                    )
                },
            ),
        )
    except db.exceptions.TransactionCanceledException as error:
        latest = db.get(item_key) if conditional_failure(error) else None
        if not latest or latest["status"] != "revoked":
            raise
    return 204, None
