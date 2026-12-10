import json
import time

import jwt
import pytest
from boto3.dynamodb.conditions import Key
from conftest import register_worker
from cryptography.hazmat.primitives.asymmetric import rsa

from papercast_backend import authorizer
from papercast_backend.auth import GoogleJWKSVerifier, device_secret_hash
from papercast_backend.errors import ApiError
from papercast_backend.storage import key, session_key, user_key
from papercast_backend.tokens import token_hash


def test_sign_in_and_profile(api, account, svc):
    assert api("GET /me", token=account["access"])[1]["name"] == "Alice"
    status, second = api("POST /auth/google", body={"id_token": "alice"})
    assert status == 200
    assert api("GET /me", token=second["access"])[1]["user_id"] == account["sub"]
    assert svc.store.get(key("GOOGLE#google-alice", "USER"))["user_id"] == account["sub"]
    assert api("POST /auth/google", body={"id_token": "uninvited"})[0] == 403
    assert svc.store.get(key("GOOGLE#google-uninvited", "USER")) is None
    assert api("POST /auth/google", body={"id_token": "bad"})[0] == 401
    assert api("POST /auth/google", body={"id_token": "alice", "user_id": "bob"})[0] == 400
    assert api("POST /auth/google", raw="[]")[0] == 400
    assert (
        api("POST /auth/google", raw="not base64", event_extra={"isBase64Encoded": True})[0] == 400
    )


def test_suspended_user_cannot_sign_in_refresh_or_use_access(api, account, svc):
    profile = user_key(account["sub"], "PROFILE")
    svc.store.table.update_item(
        Key=profile,
        UpdateExpression="SET #status = :s",
        ExpressionAttributeNames={"#status": "status"},
        ExpressionAttributeValues={":s": "suspended"},
    )
    assert api("POST /auth/google", body={"id_token": "alice"})[0] == 403
    assert api("GET /me", token=account["access"])[0] == 401
    assert api("POST /auth/refresh", body={"refresh": account["refresh"]})[0] == 401


def test_refresh_rotation_and_reuse_revoke_only_that_family(api, svc, account, caplog):
    assert api("POST /auth/refresh", body={"refresh": "bad"})[0] == 401
    _, second_login = api("POST /auth/google", body={"id_token": "alice"})
    first_hash = token_hash(account["refresh"])
    token = svc.store.get(key(f"RTOKEN#{first_hash}", "SESSION"))
    family = session_key(account["sub"], token["family_id"])
    status, rotated = api("POST /auth/refresh", body={"refresh": account["refresh"]})
    assert status == 200
    assert rotated["refresh"] != account["refresh"]
    assert svc.store.get(family)["refresh_hash"] == token_hash(rotated["refresh"])
    assert svc.store.get(family)["rotation"] == 1
    assert api("GET /me", token=rotated["access"])[0] == 200
    for _ in range(2):
        status, failure = api("POST /auth/refresh", body={"refresh": account["refresh"]})
        assert status == 401
        assert failure["error"]["code"] == "unauthorized"
    assert api("POST /auth/refresh", body={"refresh": rotated["refresh"]})[0] == 401
    assert api("GET /me", token=rotated["access"])[0] == 401
    assert api("GET /me", token=second_login["access"])[0] == 200
    assert svc.store.get(family)["revoked_reason"] == "refresh_reuse"
    audit = svc.store.table.query(
        KeyConditionExpression=Key("PK").eq(f"USER#{account['sub']}")
        & Key("SK").begins_with("AUDIT#"),
    )["Items"]
    reuse = [item for item in audit if item["kind"] == "refresh_reuse"]
    assert len(reuse) == 1
    assert reuse[0]["ip_prefix"] == "192.0.2.0/24"
    assert reuse[0]["ttl"] > time.time() + 364 * 86400
    assert reuse[0]["summary"] == {"family_id": token["family_id"]}
    logged = [json.loads(record.message) for record in caplog.records]
    assert logged == [
        {"event": "refresh_reuse", "user_id": account["sub"], "family_id": token["family_id"]}
    ]


def test_expired_refresh_is_rejected_even_before_ttl_deletes_it(api, svc, account):
    first_hash = token_hash(account["refresh"])
    svc.store.table.update_item(
        Key=key(f"RTOKEN#{first_hash}", "SESSION"),
        UpdateExpression="SET expires_at = :expiry",
        ExpressionAttributeValues={":expiry": int(time.time()) - 1},
    )
    assert api("POST /auth/refresh", body={"refresh": account["refresh"]})[0] == 401


def test_logout_revokes_current_family(api, account):
    _, other = api("POST /auth/google", body={"id_token": "alice"})
    assert api("POST /auth/logout", token=account["access"]) == (204, None)
    assert api("POST /auth/refresh", body={"refresh": account["refresh"]})[0] == 401
    assert api("GET /me", token=account["access"])[0] == 401
    assert api("GET /me", token=other["access"])[0] == 200


def test_worker_credentials_and_revocation(api, svc, account, worker):
    stored = svc.store.get(user_key(account["sub"], f"DEVICE#{worker['device_id']}"))
    assert stored["secret_hash"] == device_secret_hash(worker["device_secret"], svc.device_pepper)
    assert worker["device_secret"] not in repr(stored)
    assert stored["last_seen_at"]
    credentials = {k: worker[k] for k in ("device_id", "device_secret")}
    assert api("POST /auth/device", body={**credentials, "device_secret": "wrong"})[0] == 401
    assert api("POST /auth/device", body={**credentials, "device_id": "wrong"})[0] == 401
    assert api("POST /auth/device", body=credentials)[0] == 200
    assert api(
        "DELETE /devices/{id}", token=account["access"], path={"id": worker["device_id"]}
    ) == (204, None)
    assert api("POST /auth/device", body=credentials)[0] == 401
    assert api("PUT /worker/episodes/{id}", token=worker["access"], path={"id": "a"})[0] == 401


def test_iphone_revoke_from_another_session(api, account):
    _, other = api("POST /auth/google", body={"id_token": "alice"})
    status, phone = api(
        "POST /devices", token=account["access"], body={"name": "Phone", "kind": "iphone"}
    )
    assert status == 201
    assert "device_secret" not in phone
    assert (
        api(
            "POST /devices",
            token=account["access"],
            body={"name": "Another phone", "kind": "iphone"},
        )[0]
        == 409
    )
    assert api("DELETE /devices/{id}", token=other["access"], path={"id": phone["device_id"]}) == (
        204,
        None,
    )
    assert api("GET /me", token=account["access"])[0] == 401
    assert api("POST /auth/refresh", body={"refresh": account["refresh"]})[0] == 401
    assert api("GET /me", token=other["access"])[0] == 200


def test_device_pages_and_owner_isolation(api, account, worker):
    another = register_worker(api, account)
    status, first = api("GET /devices", token=account["access"], query={"limit": "1"})
    assert status == 200
    status, second = api(
        "GET /devices",
        token=account["access"],
        query={"limit": "1", "cursor": first["next_cursor"]},
    )
    assert status == 200
    devices = [item for page in (first, second) for item in page["items"]]
    assert {device["device_id"] for device in devices} == {
        worker["device_id"],
        another["device_id"],
    }
    assert all("device_secret" not in device for device in devices)
    assert api("GET /devices", token=account["access"], query={"cursor": "broken"})[0] == 400
    assert api("GET /devices", token=account["access"], query={"limit": "0"})[0] == 400
    _, bob = api("POST /auth/google", body={"id_token": "bob"})
    assert api("GET /devices", token=bob["access"])[1] == {"items": [], "next_cursor": None}
    assert (
        api("DELETE /devices/{id}", token=bob["access"], path={"id": worker["device_id"]})[0] == 404
    )


def test_authorizer_rejects_expired_wrong_scope_and_bad_signature(
    api,
    svc,
    account,
    worker,
    monkeypatch,
):
    assert api("GET /me")[0] == 401
    assert api("GET /me", token="invalid")[0] == 401
    assert api("GET /me", token=worker["access"])[0] == 401
    assert api("PUT /worker/episodes/{id}", token=account["access"], path={"id": "test"})[0] == 401
    token = account["access"]
    prefix, signature = token.rsplit(".", 1)
    wrong = ("A" if signature[0] != "A" else "B") + signature[1:]
    assert api("GET /me", token=f"{prefix}.{wrong}")[0] == 401
    claims = jwt.decode(token, options={"verify_signature": False})
    assert claims["exp"] - claims["iat"] == 900
    wrong_issuer = jwt.decode(token, options={"verify_signature": False})["iss"]
    monkeypatch.setattr(svc.tokens, "issuer", wrong_issuer + "/other")
    assert api("GET /me", token=token)[0] == 401
    monkeypatch.setattr(svc.tokens, "issuer", wrong_issuer)
    monkeypatch.setattr(svc.tokens, "audience", "another-backend")
    assert api("GET /me", token=token)[0] == 401
    monkeypatch.setattr(svc.tokens, "audience", "papercast-tests")
    monkeypatch.setattr("papercast_backend.tokens.time.time", lambda: claims["exp"])
    assert api("GET /me", token=token)[0] == 401
    assert authorizer.handler({"routeKey": "$default"}, None) == {"errorMessage": "Unauthorized"}


@pytest.fixture(scope="module")
def google_keypair():
    key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    return key, jwt.PyJWK.from_json(jwt.algorithms.RSAAlgorithm.to_jwk(key.public_key()))


@pytest.mark.parametrize(
    "changes",
    [
        {"iss": "https://other.example"},
        {"aud": "wrong-client"},
        {"azp": "wrong-presenter"},
        {"email_verified": False},
        {"exp": 1},
    ],
)
def test_google_jwks_verifier_checks_claims(monkeypatch, google_keypair, changes):
    private_key, public_jwk = google_keypair
    verifier = GoogleJWKSVerifier(["expected-client"])
    monkeypatch.setattr(verifier.keys, "get_signing_key_from_jwt", lambda token: public_jwk)
    claims = {
        "iss": "https://accounts.google.com",
        "aud": "expected-client",
        "exp": int(time.time()) + 300,
        "sub": "123",
        "email": "alice@example.com",
        "email_verified": True,
    }
    valid = jwt.encode(claims, private_key, algorithm="RS256", headers={"kid": "fake"})
    assert verifier.verify(valid).email == "alice@example.com"
    invalid = jwt.encode({**claims, **changes}, private_key, algorithm="RS256")
    with pytest.raises(ApiError, match="Credentials are invalid"):
        verifier.verify(invalid)
