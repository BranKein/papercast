import hashlib
import json
import re
import secrets
import time
from base64 import b64decode, urlsafe_b64encode

from cryptography.hazmat.primitives.asymmetric.utils import (
    decode_dss_signature,
    encode_dss_signature,
)

from .errors import unauthorized

ACCESS_LIFETIME = 900
REFRESH_LIFETIME = 30 * 24 * 60 * 60
ALGORITHM = "ECDSA_SHA_256"


def random_secret():
    return secrets.token_urlsafe(32)


def token_hash(secret):
    return hashlib.sha256(secret.encode()).hexdigest()


def encode(value):
    return urlsafe_b64encode(value).rstrip(b"=")


def decode(value):
    return b64decode(value + b"=" * (-len(value) % 4), altchars=b"-_", validate=True)


def segment(value):
    return encode(json.dumps(value, separators=(",", ":"), allow_nan=False).encode())


class Tokens:
    def __init__(self, kms, key_id, issuer, audience):
        self.kms = kms
        self.key_id = key_id
        self.issuer = issuer
        self.audience = audience

    def issue(self, user_id, scope, *, binding):
        issued = int(time.time())
        claims = {
            "iss": self.issuer,
            "aud": self.audience,
            "sub": user_id,
            "scope": scope,
            "iat": issued,
            "exp": issued + ACCESS_LIFETIME,
            "sid" if scope == "user" else "device_id": binding,
        }
        signing_input = segment({"alg": "ES256", "typ": "JWT"}) + b"." + segment(claims)
        signature = self.kms.sign(**self._request(signing_input))["Signature"]
        r, s = decode_dss_signature(signature)
        return (
            signing_input + b"." + encode(r.to_bytes(32, "big") + s.to_bytes(32, "big"))
        ).decode()

    def verify(self, token, required_scope):
        try:
            if len(token) > 4096 or not re.fullmatch(
                r"[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+){2}", token
            ):
                raise ValueError
            head, payload, signature = token.encode().split(b".")
            header = json.loads(decode(head))
            claims = json.loads(decode(payload))
            raw = decode(signature)
            if not isinstance(header, dict) or header.get("alg") != "ES256" or len(raw) != 64:
                raise ValueError
            if not isinstance(claims, dict):
                raise ValueError
            binding = "sid" if required_scope == "user" else "device_id"
            if (
                claims.get("iss") != self.issuer
                or claims.get("aud") != self.audience
                or claims.get("scope") != required_scope
                or type(claims.get("exp")) is not int
                or type(claims.get("iat")) is not int
                or not claims["iat"] <= time.time() < claims["exp"]
                or any(
                    not isinstance(claims.get(k), str) or not claims[k] for k in ("sub", binding)
                )
            ):
                raise ValueError
        except (ValueError, UnicodeError, RecursionError):
            raise unauthorized() from None
        r = int.from_bytes(raw[:32], "big")
        s = int.from_bytes(raw[32:], "big")
        try:
            result = self.kms.verify(
                **self._request(head + b"." + payload), Signature=encode_dss_signature(r, s)
            )
        except self.kms.exceptions.KMSInvalidSignatureException:
            raise unauthorized() from None
        if not result["SignatureValid"]:
            raise unauthorized()
        return claims

    def _request(self, signing_input):
        return {
            "KeyId": self.key_id,
            "Message": hashlib.sha256(signing_input).digest(),
            "MessageType": "DIGEST",
            "SigningAlgorithm": ALGORITHM,
        }
