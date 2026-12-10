import base64
import re
from datetime import timedelta

from boto3.dynamodb.conditions import Attr
from botocore.exceptions import ClientError

from .auth import conditional_failure
from .episodes import METADATA_FIELDS
from .errors import ApiError, bad_request, not_found
from .request import choice, date_time, number, string
from .storage import (
    audit_item,
    episode_key,
    new_id,
    now,
    object_key,
    update_fields,
    user_key,
    utc_text,
)

PUT_LIFETIME = 600
ARTIFACTS = {
    "audio": ("episode.m4a", "audio/mp4", 256 * 1024 * 1024),
    "script": ("script.md", "text/markdown", 2 * 1024 * 1024),
    "timings": ("timings.json", "application/json", 4 * 1024 * 1024),
}


def upsert(request):
    metadata = request.body(METADATA_FIELDS, allow_extra=True)
    string(metadata["title"], "title")
    if not isinstance(metadata["authors"], list):
        raise bad_request("authors must be an array of strings.")
    for author in metadata["authors"]:
        string(author, "authors", empty=True)
    year = metadata["year"]
    if year is not None and (type(year) is not int or abs(year) >= 10**38):
        raise bad_request("year must be an integer or null.")
    if metadata["venue"] is not None:
        string(metadata["venue"], "venue", empty=True)
    if metadata["duration_s"] is not None:
        number(metadata["duration_s"], "duration_s", positive=True)
    if type(metadata["imported"]) is not bool:
        raise bad_request("imported must be a boolean.")
    metadata["created_at"] = utc_text(date_time(metadata["created_at"], "created_at"))
    episode_id = request.id
    request.service.store.table.update_item(
        Key=episode_key(request.user, episode_id),
        UpdateExpression="SET episode_id = :id, metadata = :metadata, "
        "artifacts = if_not_exists(artifacts, :empty)",
        ExpressionAttributeValues={":id": episode_id, ":metadata": metadata, ":empty": {}},
    )
    return 204, None


def _upload_key(user_id, upload_id):
    return user_key(user_id, f"UPLOAD#{upload_id}")


def sign(request):
    user_id, episode_id = request.user, request.id
    body = request.body(("kind", "sha256", "size", "content_type"))
    kind = choice(body["kind"], "kind", ARTIFACTS)
    filename, content_type, maximum = ARTIFACTS[kind]
    if body["content_type"] != content_type:
        raise bad_request("Content type does not match the artifact kind.")
    size = body["size"]
    if type(size) is not int or not 1 <= size <= maximum:
        raise bad_request("Size is outside the allowed range for this artifact.")
    digest = body["sha256"]
    if not isinstance(digest, str) or not re.fullmatch(r"[0-9a-f]{64}", digest):
        raise bad_request("sha256 must contain 64 lowercase hexadecimal digits.")
    svc = request.service
    db = svc.store
    if db.get(episode_key(user_id, episode_id)) is None:
        raise not_found()

    timestamp = now()
    upload_id = new_id()
    pending_key = object_key(user_id, episode_id, filename, upload_id=upload_id)
    checksum = base64.b64encode(bytes.fromhex(digest)).decode()
    url = svc.s3.generate_presigned_url(
        "put_object",
        Params={
            "Bucket": svc.bucket,
            "Key": pending_key,
            "ContentType": content_type,
            "ContentLength": size,
            "ChecksumSHA256": checksum,
        },
        ExpiresIn=PUT_LIFETIME,
    )
    finish_by = int((timestamp + timedelta(days=1)).timestamp())
    db.table.put_item(
        Item={
            **_upload_key(user_id, upload_id),
            "device_id": request.principal["device_id"],
            "episode_id": episode_id,
            "kind": kind,
            "sha256": digest,
            "checksum": checksum,
            "size": size,
            "key": pending_key,
            "state": "pending",
            "finish_by": finish_by,
            "ttl": finish_by,
        },
        ConditionExpression=Attr("PK").not_exists(),
    )
    return 200, {
        "upload_id": upload_id,
        "url": url,
        "expires_at": utc_text(timestamp + timedelta(seconds=PUT_LIFETIME)),
        "headers": {
            "Content-Type": content_type,
            "Content-Length": str(size),
            "x-amz-checksum-sha256": checksum,
        },
    }


def _finished_response(svc, upload):
    if upload["state"] == "rejected":
        svc.s3.delete_object(
            Bucket=svc.bucket,
            Key=upload["key"],
            VersionId=upload["rejected_version"],
        )
        raise ApiError(422, "checksum_mismatch", "Uploaded size or checksum does not match.")
    return 204, None


def complete(request):
    user_id, episode_id = request.user, request.id
    device_id = request.principal["device_id"]
    kind = choice(request.path("kind"), "kind", ARTIFACTS)
    upload_id = string(request.body(("upload_id",))["upload_id"], "upload_id", limit=512)
    svc = request.service
    db = svc.store
    item_key = _upload_key(user_id, upload_id)
    upload = db.get(item_key)
    if not upload or (upload["episode_id"], upload["kind"], upload["device_id"]) != (
        episode_id,
        kind,
        device_id,
    ):
        raise not_found()
    if upload["state"] != "pending":
        return _finished_response(svc, upload)
    timestamp = now()
    epoch = int(timestamp.timestamp())
    if upload["finish_by"] <= epoch:
        raise not_found()
    try:
        head = svc.s3.head_object(Bucket=svc.bucket, Key=upload["key"], ChecksumMode="ENABLED")
    except ClientError as error:
        # HeadObject reports HTTP 404 without a modeled NoSuchKey error.
        if error.response["ResponseMetadata"]["HTTPStatusCode"] == 404:
            raise not_found() from None
        raise
    version_id = head.get("VersionId")
    if not version_id or version_id == "null":
        raise RuntimeError("The artifact bucket must have S3 Versioning enabled")

    pending = Attr("state").eq("pending") & Attr("finish_by").gt(epoch)
    mismatch = (
        head["ContentLength"] != upload["size"]
        or head.get("ChecksumSHA256") != (upload["checksum"])
    )
    actions = []
    if mismatch:
        upload = {**upload, "state": "rejected", "rejected_version": version_id}
        actions.append(
            (
                "Update",
                update_fields(
                    item_key,
                    {"state": "rejected", "rejected_version": version_id},
                    pending,
                ),
            )
        )
        audit_event = "artifact_rejected"
    else:
        filename, content_type, _ = ARTIFACTS[kind]
        published_key = object_key(user_id, episode_id, filename)
        copy = svc.s3.copy_object(
            Bucket=svc.bucket,
            Key=published_key,
            CopySource={"Bucket": svc.bucket, "Key": upload["key"], "VersionId": version_id},
            MetadataDirective="REPLACE",
            ContentType=content_type,
        )
        published_version = copy.get("VersionId")
        if not published_version or published_version == "null":
            raise RuntimeError("The artifact bucket must have S3 Versioning enabled")
        actions.extend(
            (
                (
                    "Update",
                    {
                        "Key": item_key,
                        "UpdateExpression": "SET #state = :verified REMOVE #ttl",
                        "ExpressionAttributeNames": {"#state": "state", "#ttl": "ttl"},
                        "ExpressionAttributeValues": {":verified": "verified"},
                        "ConditionExpression": pending,
                    },
                ),
                (
                    "Update",
                    {
                        "Key": episode_key(user_id, episode_id),
                        "UpdateExpression": "SET artifacts.#kind = :artifact",
                        "ExpressionAttributeNames": {"#kind": kind},
                        "ExpressionAttributeValues": {
                            ":artifact": {
                                "key": published_key,
                                "version_id": published_version,
                                "sha256": upload["sha256"],
                                "size": upload["size"],
                            }
                        },
                        "ConditionExpression": Attr("PK").exists(),
                    },
                ),
            )
        )
        upload = {**upload, "state": "verified"}
        audit_event = "artifact_verified"

    actions.append(
        (
            "Put",
            {
                "Item": audit_item(
                    user_id,
                    audit_event,
                    timestamp,
                    request.ip,
                    device_id=device_id,
                    episode_id=episode_id,
                    upload_id=upload_id,
                    artifact_kind=kind,
                )
            },
        )
    )
    try:
        db.write(*actions)
    except db.exceptions.TransactionCanceledException as error:
        if not conditional_failure(error):
            raise
        latest = db.get(item_key)
        if not latest:
            raise not_found() from None
        if latest["state"] == "pending":
            raise
        upload = latest
    return _finished_response(svc, upload)
