import base64
import hashlib
import json
import re
from pathlib import Path
from urllib.parse import unquote, urlsplit

import boto3
import pytest
import yaml
from jsonschema import Draft202012Validator, FormatChecker
from moto import mock_aws

from papercast_backend import auth, authorizer, handler
from papercast_backend.config import services
from papercast_backend.storage import key

METADATA = {
    "title": "A Paper on Graphs",
    "authors": ["A. Listener"],
    "year": None,
    "venue": None,
    "duration_s": 900.5,
    "imported": True,
    "created_at": "2026-12-10T01:00:00Z",
}
CONTENT_TYPES = {"audio": "audio/mp4", "script": "text/markdown", "timings": "application/json"}


@pytest.fixture(scope="session")
def contract():
    return yaml.safe_load((Path(__file__).parents[1] / "openapi.yaml").read_text())


@pytest.fixture
def svc(monkeypatch):
    with mock_aws():
        monkeypatch.setenv("AWS_DEFAULT_REGION", "us-east-1")
        monkeypatch.setenv("TABLE_NAME", "papercast")
        monkeypatch.setenv("BUCKET_NAME", "papercast-playback-test")
        monkeypatch.setenv("ISSUER", "https://api.papercast.test")
        monkeypatch.setenv("AUDIENCE", "papercast-tests")
        monkeypatch.setenv("GOOGLE_CLIENT_IDS", "ios.example,desktop.example")
        monkeypatch.setenv("DEVICE_PEPPER", "0" * 32)
        kms_key = boto3.client("kms").create_key(KeyUsage="SIGN_VERIFY", KeySpec="ECC_NIST_P256")
        monkeypatch.setenv("JWT_KMS_KEY_ID", kms_key["KeyMetadata"]["KeyId"])
        attrs = ["PK", "SK", "GSI1PK", "GSI1SK", "GSI2PK", "GSI2SK"]
        boto3.resource("dynamodb").create_table(
            TableName="papercast",
            KeySchema=[
                {"AttributeName": "PK", "KeyType": "HASH"},
                {"AttributeName": "SK", "KeyType": "RANGE"},
            ],
            AttributeDefinitions=[{"AttributeName": name, "AttributeType": "S"} for name in attrs],
            GlobalSecondaryIndexes=[
                {
                    "IndexName": index,
                    "KeySchema": [
                        {"AttributeName": f"{index}PK", "KeyType": "HASH"},
                        {"AttributeName": f"{index}SK", "KeyType": "RANGE"},
                    ],
                    "Projection": {"ProjectionType": "ALL"},
                }
                for index in ("GSI1", "GSI2")
            ],
            BillingMode="PAY_PER_REQUEST",
        )
        boto3.client("dynamodb").update_time_to_live(
            TableName="papercast", TimeToLiveSpecification={"Enabled": True, "AttributeName": "ttl"}
        )
        services.cache_clear()
        app = services()
        app.s3.create_bucket(Bucket=app.bucket)
        app.s3.put_bucket_versioning(
            Bucket=app.bucket, VersioningConfiguration={"Status": "Enabled"}
        )
        yield app
        services.cache_clear()


class FakeGoogleVerifier:
    def verify(self, token):
        if token in {"alice", "bob", "uninvited"}:
            return auth.GoogleIdentity(f"google-{token}", f"{token}@example.com", token.title())
        raise auth.unauthorized()


@pytest.fixture
def api(svc, monkeypatch, contract):
    for person in ("alice", "bob"):
        svc.store.table.put_item(Item=key(f"INVITE#{person}@example.com", "INVITE"))
    monkeypatch.setattr(auth, "google_verifier", lambda ids: FakeGoogleVerifier())
    seen = set()
    request_types = re.compile(r"{([^}]+)}")

    def call(route, *, token=None, path=None, query=None, body=None, raw=None, event_extra=None):
        method, template = route.split(" ", 1)
        params = path or {}
        actual = request_types.sub(lambda match: params[match[1]], template)
        event = {
            "version": "2.0",
            "routeKey": route,
            "rawPath": actual,
            "headers": {"Authorization": f"Bearer {token}"} if token else {},
            "pathParameters": params,
            "queryStringParameters": query,
            "requestContext": {
                "http": {"sourceIp": "192.0.2.154", "method": method, "path": actual}
            },
            **(event_extra or {}),
        }
        if raw is not None or body is not None:
            event["body"] = raw if raw is not None else json.dumps(body)
        operation = contract["paths"][template][method.lower()]
        decision = None
        if operation.get("security"):
            decision = authorizer.handler(event, None)
            if decision != {"errorMessage": "Unauthorized"}:
                assert decision["isAuthorized"] is True
                event["requestContext"]["authorizer"] = {"lambda": decision["context"]}
        if decision == {"errorMessage": "Unauthorized"}:
            result = {
                "statusCode": 401,
                "headers": {"content-type": "application/json"},
                "body": '{"message":"Unauthorized"}',
            }
        else:
            result = handler.handler(event, None)
        status = result["statusCode"]
        responses = operation["responses"]
        spec = responses.get(str(status), responses.get("default"))
        if "$ref" in spec:
            spec = contract["components"]["responses"][spec["$ref"].rsplit("/", 1)[-1]]
        assert status < 500, result
        if "content" not in spec:
            assert "body" not in result
            payload = None
        else:
            assert result["headers"]["content-type"] == "application/json"
            payload = json.loads(result["body"])
            schema = spec["content"]["application/json"]["schema"]
            Draft202012Validator(
                {**schema, "components": contract["components"]}, format_checker=FormatChecker()
            ).validate(payload)
        seen.add((operation["operationId"], status))
        return status, payload

    call.seen = seen
    return call


@pytest.fixture
def account(api):
    status, tokens = api("POST /auth/google", body={"id_token": "alice"})
    assert status == 200
    status, profile = api("GET /me", token=tokens["access"])
    assert status == 200
    return {**tokens, "sub": profile["user_id"]}


def register_worker(api, account):
    status, device = api(
        "POST /devices", token=account["access"], body={"name": "My Mac", "kind": "worker"}
    )
    assert status == 201
    status, worker = api("POST /auth/device", body=device)
    assert status == 200
    return {**device, **worker}


@pytest.fixture
def worker(api, account):
    return register_worker(api, account)


def upsert(api, worker, episode="episode-123", **changes):
    assert api(
        "PUT /worker/episodes/{id}",
        token=worker["access"],
        path={"id": episode},
        body={**METADATA, **changes},
    ) == (204, None)


def sign_upload(api, worker, kind="audio", data=b"example audio", episode="episode-123"):
    status, upload = api(
        "POST /worker/episodes/{id}/artifacts",
        token=worker["access"],
        path={"id": episode},
        body={
            "kind": kind,
            "sha256": hashlib.sha256(data).hexdigest(),
            "size": len(data),
            "content_type": CONTENT_TYPES[kind],
        },
    )
    assert status == 200
    return upload


def put_pending(svc, upload, data):
    path = unquote(urlsplit(upload["url"]).path.lstrip("/"))
    if path.startswith(f"{svc.bucket}/"):
        path = path.removeprefix(f"{svc.bucket}/")
    return svc.s3.put_object(
        Bucket=svc.bucket,
        Key=path,
        Body=data,
        ContentType=upload["headers"]["Content-Type"],
        # Moto needs the SDK algorithm header to record the checksum on the object.
        ChecksumAlgorithm="SHA256",
        ChecksumSHA256=base64.b64encode(hashlib.sha256(data).digest()).decode(),
    )


def finish(api, worker, upload, kind="audio", episode="episode-123"):
    return api(
        "POST /worker/episodes/{id}/artifacts/{kind}/complete",
        token=worker["access"],
        path={"id": episode, "kind": kind},
        body={"upload_id": upload["upload_id"]},
    )


def publish(api, svc, worker, kind="audio", data=b"example audio", episode="episode-123"):
    upload = sign_upload(api, worker, kind, data, episode)
    put_pending(svc, upload, data)
    assert finish(api, worker, upload, kind, episode) == (204, None)
    return upload


@pytest.fixture
def playable(api, svc, worker):
    upsert(api, worker)
    publish(api, svc, worker)
    return {"id": "episode-123"}
