import base64
import ipaddress
from datetime import UTC, datetime, timedelta
from uuid import uuid4

from boto3.dynamodb.conditions import Attr, ConditionExpressionBuilder, Key

from .errors import bad_request

GET_LIFETIME = 900


def now():
    return datetime.now(UTC)


def utc_text(timestamp):
    return timestamp.isoformat(timespec="microseconds").replace("+00:00", "Z")


def new_id():
    return str(uuid4())


def key(pk, sk):
    return {"PK": pk, "SK": sk}


def user_key(user_id, sk):
    return key(f"USER#{user_id}", sk)


def episode_key(user_id, episode_id):
    return user_key(user_id, f"EP#{episode_id}")


def device_key(user_id, device_id):
    return user_key(user_id, f"DEVICE#{device_id}")


def session_key(user_id, family_id):
    return user_key(user_id, f"SESSION#{family_id}")


def object_key(user_id, episode_id, filename, *, upload_id=None):
    if upload_id:
        return f"u/{user_id}/uploads/episodes/{upload_id}/{filename}"
    return f"u/{user_id}/episodes/{episode_id}/{filename}"


def signed_get(svc, artifact, *, download=False):
    params = {
        "Bucket": svc.bucket,
        "Key": artifact["key"],
        "VersionId": artifact["version_id"],
    }
    if download:
        params["ResponseContentDisposition"] = 'attachment; filename="episode.m4a"'
    return {
        "url": svc.s3.generate_presigned_url("get_object", Params=params, ExpiresIn=GET_LIFETIME),
        "expires_at": utc_text(now() + timedelta(seconds=GET_LIFETIME)),
    }


def audit_item(user_id, event, timestamp, ip, *, device_id=None, **summary):
    item = {
        **user_key(user_id, f"AUDIT#{utc_text(timestamp)}#{new_id()}"),
        "kind": event,
        "created_at": utc_text(timestamp),
        "ttl": int((timestamp + timedelta(days=365)).timestamp()),
        "summary": summary,
    }
    if device_id:
        item["device_id"] = device_id
    if ip:
        try:
            address = ipaddress.ip_address(ip)
            prefix = 24 if address.version == 4 else 48
            item["ip_prefix"] = str(ipaddress.ip_network((address, prefix), strict=False))
        except ValueError:
            pass
    return item


def update_fields(item_key, fields, condition):
    names = {f"#f{i}": name for i, name in enumerate(fields)}
    values = {f":set{i}": value for i, value in enumerate(fields.values())}
    assignments = ", ".join(f"{name} = {value}" for name, value in zip(names, values, strict=True))
    return {
        "Key": item_key,
        "UpdateExpression": f"SET {assignments}",
        "ExpressionAttributeNames": names,
        "ExpressionAttributeValues": values,
        "ConditionExpression": condition,
    }


def transaction_item(table_name, params):
    item = {"TableName": table_name, **params}
    if "ConditionExpression" in item:
        # The SDK installs generated placeholders at the request root by default.
        built = ConditionExpressionBuilder().build_expression(item["ConditionExpression"])
        item["ConditionExpression"] = built.condition_expression
        if built.attribute_name_placeholders:
            item["ExpressionAttributeNames"] = {
                **item.get("ExpressionAttributeNames", {}),
                **built.attribute_name_placeholders,
            }
        if built.attribute_value_placeholders:
            item["ExpressionAttributeValues"] = {
                **item.get("ExpressionAttributeValues", {}),
                **built.attribute_value_placeholders,
            }
    return item


class Store:
    def __init__(self, table):
        self.table = table
        self.client = table.meta.client
        self.exceptions = self.client.exceptions

    def get(self, item_key):
        return self.table.get_item(Key=item_key, ConsistentRead=True).get("Item")

    def write(self, *actions):
        self.client.transact_write_items(
            TransactItems=[
                {operation: transaction_item(self.table.name, params)}
                for operation, params in actions
            ]
        )

    def audit_download(self, user_id, timestamp):
        day = timestamp.strftime("%Y-%m-%dT00:00:00.000000Z")
        self.table.update_item(
            Key=user_key(user_id, f"AUDIT#{day}#audio_downloads"),
            UpdateExpression="SET #kind = :kind, #ttl = :ttl ADD #count :one",
            ExpressionAttributeNames={"#kind": "kind", "#count": "count", "#ttl": "ttl"},
            ExpressionAttributeValues={
                ":kind": "audio_downloads",
                ":ttl": int((datetime.fromisoformat(day) + timedelta(days=365)).timestamp()),
                ":one": 1,
            },
        )

    def page(self, user_id, prefix, query, *, playable=False):
        raw_limit = query.get("limit", "50")
        if not raw_limit.isascii() or not raw_limit.isdecimal() or len(raw_limit) > 3:
            raise bad_request("Limit must be an integer between 1 and 100.")
        limit = int(raw_limit)
        if not 1 <= limit <= 100:
            raise bad_request("Limit must be an integer between 1 and 100.")
        pk = user_key(user_id, "")["PK"]
        options = {
            "ConsistentRead": True,
            "KeyConditionExpression": Key("PK").eq(pk) & Key("SK").begins_with(prefix),
        }
        if playable:
            options["FilterExpression"] = Attr("artifacts.audio").exists()
        if "cursor" in query:
            try:
                cursor = query["cursor"]
                if not cursor or len(cursor) > 1024:
                    raise ValueError
                sk = base64.b64decode(cursor, altchars=b"-_", validate=True).decode("utf-8")
                if not sk.startswith(prefix):
                    raise ValueError
            except (ValueError, UnicodeError):
                raise bad_request("Cursor is invalid for this list.") from None
            options["ExclusiveStartKey"] = key(pk, sk)
        items = []
        while True:
            page = self.table.query(**options, Limit=limit - len(items))
            items.extend(page["Items"])
            last = page.get("LastEvaluatedKey")
            if not last or len(items) == limit:
                cursor = base64.urlsafe_b64encode(last["SK"].encode()).decode() if last else None
                return items, cursor
            options["ExclusiveStartKey"] = last
