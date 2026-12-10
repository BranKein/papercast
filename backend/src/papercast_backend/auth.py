import hashlib
import hmac
import json
import logging
from dataclasses import dataclass
from functools import cache
from typing import Protocol

import jwt
from boto3.dynamodb.conditions import Attr
from jwt.exceptions import PyJWKClientConnectionError, PyJWTError

from .errors import ApiError, unauthorized
from .request import string
from .storage import (
    audit_item,
    device_key,
    key,
    new_id,
    now,
    session_key,
    update_fields,
    user_key,
    utc_text,
)
from .tokens import ACCESS_LIFETIME, REFRESH_LIFETIME, random_secret, token_hash

LOGGER = logging.getLogger(__name__)
GOOGLE_JWKS = "https://www.googleapis.com/oauth2/v3/certs"
PROFILE_FIELDS = ("user_id", "email", "name", "created_at", "status")


@dataclass(frozen=True)
class GoogleIdentity:
    subject: str
    email: str
    name: str | None = None


class GoogleVerifier(Protocol):
    def verify(self, id_token: str) -> GoogleIdentity: ...


class GoogleJWKSVerifier:
    def __init__(self, client_ids):
        self.client_ids = client_ids
        self.keys = jwt.PyJWKClient(GOOGLE_JWKS, lifespan=300, timeout=5)

    def verify(self, id_token):
        try:
            signing_key = self.keys.get_signing_key_from_jwt(id_token)
            claims = jwt.decode(
                id_token,
                signing_key,
                algorithms=["RS256"],
                audience=self.client_ids,
                issuer=("https://accounts.google.com", "accounts.google.com"),
                options={"require": ["exp", "iss", "aud", "sub", "email", "email_verified"]},
            )
        except PyJWKClientConnectionError:
            raise ApiError(503, "identity_unavailable", "Google keys are unavailable.") from None
        except (PyJWTError, TypeError, ValueError, RecursionError):
            raise unauthorized() from None

        email = claims["email"]
        subject = claims["sub"]
        name = claims.get("name")
        if (
            (claims["email_verified"] is not True and claims["email_verified"] != "true")
            or ("azp" in claims and claims["azp"] not in self.client_ids)
            or not isinstance(email, str)
            or not isinstance(subject, str)
            or not subject
            or email.count("@") != 1
            or not all(email.split("@"))
            or any(char.isspace() for char in email)
        ):
            raise unauthorized()
        return GoogleIdentity(subject, email, name if isinstance(name, str) else None)


@cache
def google_verifier(client_ids) -> GoogleVerifier:
    return GoogleJWKSVerifier(client_ids)


def device_secret_hash(secret, pepper):
    return hmac.new(pepper, secret.encode(), hashlib.sha256).hexdigest()


def _lookup_item(secret_hash, user_id, family_id, expiry):
    return {
        **key(f"RTOKEN#{secret_hash}", "SESSION"),
        "user_id": user_id,
        "family_id": family_id,
        "expires_at": expiry,
        "ttl": expiry,
    }


def _new_tokens(service, user_id, family_id, timestamp):
    refresh = random_secret()
    secret_hash = token_hash(refresh)
    expiry = int(timestamp.timestamp()) + REFRESH_LIFETIME
    return (
        {
            "access": service.tokens.issue(user_id, "user", binding=family_id),
            "refresh": refresh,
        },
        secret_hash,
        expiry,
    )


def conditional_failure(error):
    return any(
        reason.get("Code") == "ConditionalCheckFailed"
        for reason in error.response.get("CancellationReasons", [])
    )


def sign_in(request):
    id_token = string(request.body(("id_token",))["id_token"], "id_token")
    svc = request.service
    identity = google_verifier(svc.google_client_ids).verify(id_token)
    email = identity.email.lower()
    db = svc.store
    google_key = key(f"GOOGLE#{identity.subject}", "USER")
    invite_key = key(f"INVITE#{email}", "INVITE")
    invite = db.get(invite_key)
    if not invite:
        raise ApiError(403, "not_invited", "This email is not invited.")
    timestamp = now()
    linked = db.get(google_key)
    if linked is None:
        user_id = new_id()
        profile = {
            **user_key(user_id, "PROFILE"),
            "user_id": user_id,
            "email": email,
            "name": identity.name,
            "created_at": utc_text(timestamp),
            "status": "active",
            "GSI2PK": "USERS",
            "GSI2SK": email,
        }
        try:
            db.write(
                (
                    "Put",
                    {
                        "Item": {**google_key, "user_id": user_id},
                        "ConditionExpression": Attr("PK").not_exists(),
                    },
                ),
                ("Put", {"Item": profile, "ConditionExpression": Attr("PK").not_exists()}),
            )
        except db.exceptions.TransactionCanceledException as error:
            linked = db.get(google_key) if conditional_failure(error) else None
            if linked is None:
                raise
        else:
            linked = {"user_id": user_id}

    user_id = linked["user_id"]
    family_id = new_id()
    response, secret_hash, expiry = _new_tokens(svc, user_id, family_id, timestamp)
    try:
        db.write(
            (
                "ConditionCheck",
                {
                    "Key": user_key(user_id, "PROFILE"),
                    "ConditionExpression": Attr("status").eq("active"),
                },
            ),
            ("ConditionCheck", {"Key": invite_key, "ConditionExpression": Attr("PK").exists()}),
            (
                "Put",
                {
                    "Item": {
                        **session_key(user_id, family_id),
                        "refresh_hash": secret_hash,
                        "rotation": 0,
                        "created_at": utc_text(timestamp),
                        "last_used_at": utc_text(timestamp),
                        "expires_at": expiry,
                        "ttl": expiry + ACCESS_LIFETIME,
                    },
                    "ConditionExpression": Attr("PK").not_exists(),
                },
            ),
            (
                "Put",
                {
                    "Item": _lookup_item(secret_hash, user_id, family_id, expiry),
                    "ConditionExpression": Attr("PK").not_exists(),
                },
            ),
            (
                "Put",
                {"Item": audit_item(user_id, "login", timestamp, request.ip, family_id=family_id)},
            ),
        )
    except db.exceptions.TransactionCanceledException as error:
        if conditional_failure(error):
            raise ApiError(403, "sign_in_forbidden", "Sign-in is not allowed.") from None
        raise
    return 200, response


def _revoke_reused(request, user_id, family_id, secret_hash, session, timestamp):
    db = request.service.store
    try:
        db.write(
            (
                "Update",
                update_fields(
                    session_key(user_id, family_id),
                    {"revoked_at": utc_text(timestamp), "revoked_reason": "refresh_reuse"},
                    Attr("PK").exists()
                    & Attr("revoked_at").not_exists()
                    & Attr("refresh_hash").ne(secret_hash)
                    & Attr("expires_at").gt(int(timestamp.timestamp())),
                ),
            ),
            (
                "Put",
                {
                    "Item": audit_item(
                        user_id,
                        "refresh_reuse",
                        timestamp,
                        request.ip,
                        device_id=session.get("device_id"),
                        family_id=family_id,
                    )
                },
            ),
        )
    except db.exceptions.TransactionCanceledException as error:
        if not conditional_failure(error):
            raise
    else:
        LOGGER.warning(
            json.dumps(
                {
                    "event": "refresh_reuse",
                    "user_id": user_id,
                    "family_id": family_id,
                }
            )
        )


def refresh(request):
    svc = request.service
    db = svc.store
    secret = string(request.body(("refresh",))["refresh"], "refresh")
    secret_hash = token_hash(secret)
    timestamp = now()
    epoch = int(timestamp.timestamp())
    lookup = db.get(key(f"RTOKEN#{secret_hash}", "SESSION"))
    if not lookup or lookup["expires_at"] <= epoch:
        raise unauthorized()
    user_id, family_id = lookup["user_id"], lookup["family_id"]
    family = session_key(user_id, family_id)
    session = db.get(family)
    if not session or "revoked_at" in session or session["expires_at"] <= epoch:
        raise unauthorized()
    if session["refresh_hash"] != secret_hash:
        _revoke_reused(request, user_id, family_id, secret_hash, session, timestamp)
        raise unauthorized()

    response, new_hash, expiry = _new_tokens(svc, user_id, family_id, timestamp)
    try:
        db.write(
            (
                "ConditionCheck",
                {
                    "Key": user_key(user_id, "PROFILE"),
                    "ConditionExpression": Attr("status").eq("active"),
                },
            ),
            (
                "Update",
                update_fields(
                    family,
                    {
                        "refresh_hash": new_hash,
                        "rotation": session["rotation"] + 1,
                        "last_used_at": utc_text(timestamp),
                        "expires_at": expiry,
                        "ttl": expiry + ACCESS_LIFETIME,
                    },
                    Attr("refresh_hash").eq(secret_hash)
                    & Attr("revoked_at").not_exists()
                    & Attr("expires_at").gt(epoch),
                ),
            ),
            (
                "Put",
                {
                    "Item": _lookup_item(new_hash, user_id, family_id, expiry),
                    "ConditionExpression": Attr("PK").not_exists(),
                },
            ),
        )
    except db.exceptions.TransactionCanceledException as error:
        if not conditional_failure(error):
            raise
        latest = db.get(family)
        if latest and "revoked_at" not in latest and latest["refresh_hash"] != secret_hash:
            _revoke_reused(request, user_id, family_id, secret_hash, latest, timestamp)
        raise unauthorized() from None
    return 200, response


def logout(request):
    user_id, family_id = request.user, request.principal["sid"]
    db = request.service.store
    timestamp = now()
    try:
        db.write(
            (
                "Update",
                update_fields(
                    session_key(user_id, family_id),
                    {"revoked_at": utc_text(timestamp), "revoked_reason": "logout"},
                    Attr("PK").exists() & Attr("revoked_at").not_exists(),
                ),
            ),
            (
                "Put",
                {
                    "Item": audit_item(
                        user_id,
                        "logout",
                        timestamp,
                        request.ip,
                        device_id=request.principal.get("device_id"),
                        family_id=family_id,
                    )
                },
            ),
        )
    except db.exceptions.TransactionCanceledException as error:
        if not conditional_failure(error):
            raise
    return 204, None


def authenticate_device(request):
    svc = request.service
    body = request.body(("device_id", "device_secret"))
    device_id = string(body["device_id"], "device_id", limit=512)
    secret_hash = device_secret_hash(
        string(body["device_secret"], "device_secret"), svc.device_pepper
    )
    db = svc.store
    binding = db.get(key(f"DTOKEN#{secret_hash}", "DEVICE"))
    if not binding or binding["device_id"] != device_id:
        raise unauthorized()
    user_id = binding["user_id"]
    device = device_key(user_id, device_id)
    record = db.get(device)
    if (
        not record
        or record["status"] != "active"
        or record["kind"] != "worker"
        or not hmac.compare_digest(record["secret_hash"], secret_hash)
    ):
        raise unauthorized()

    access = svc.tokens.issue(user_id, "worker", binding=device_id)
    timestamp = now()
    active = Attr("status").eq("active") & Attr("secret_hash").eq(secret_hash)
    fields = {"last_seen_at": utc_text(timestamp)}
    try:
        if record.get("last_seen_at") is None:
            db.write(
                (
                    "ConditionCheck",
                    {
                        "Key": user_key(user_id, "PROFILE"),
                        "ConditionExpression": Attr("status").eq("active"),
                    },
                ),
                ("Update", update_fields(device, fields, active & Attr("last_seen_at").eq(None))),
                (
                    "Put",
                    {
                        "Item": audit_item(
                            user_id,
                            "device_first_connection",
                            timestamp,
                            request.ip,
                            device_id=device_id,
                        )
                    },
                ),
            )
        else:
            db.write(
                (
                    "ConditionCheck",
                    {
                        "Key": user_key(user_id, "PROFILE"),
                        "ConditionExpression": Attr("status").eq("active"),
                    },
                ),
                ("Update", update_fields(device, fields, active)),
            )
    except db.exceptions.TransactionCanceledException as error:
        if not conditional_failure(error):
            raise
        current = db.get(device)
        profile = db.get(user_key(user_id, "PROFILE"))
        if (
            record.get("last_seen_at") is not None
            or not current
            or not current.get("last_seen_at")
            or current["status"] != "active"
            or not profile
            or profile["status"] != "active"
        ):
            raise unauthorized() from None
    return 200, {"access": access}


def profile(request):
    record = request.service.store.get(user_key(request.user, "PROFILE"))
    if not record:
        raise unauthorized()
    return 200, {field: record[field] for field in PROFILE_FIELDS}
