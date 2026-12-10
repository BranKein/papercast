import json
import logging
from decimal import Decimal

from . import auth, devices, episodes, progress, worker_upload
from .config import services
from .errors import ApiError, not_found, unauthorized
from .request import Request

LOGGER = logging.getLogger(__name__)

ROUTES = {
    "POST /auth/google": (None, auth.sign_in),
    "POST /auth/refresh": (None, auth.refresh),
    "POST /auth/logout": ("user", auth.logout),
    "POST /auth/device": (None, auth.authenticate_device),
    "GET /me": ("user", auth.profile),
    "GET /devices": ("user", devices.list_devices),
    "POST /devices": ("user", devices.register),
    "DELETE /devices/{id}": ("user", devices.revoke),
    "GET /episodes": ("user", episodes.list_episodes),
    "GET /episodes/{id}": ("user", episodes.detail),
    "GET /episodes/{id}/audio": ("user", episodes.audio),
    "GET /episodes/{id}/script": ("user", episodes.script),
    "GET /episodes/{id}/timings": ("user", episodes.timings),
    "GET /episodes/{id}/progress": ("user", progress.read),
    "PUT /episodes/{id}/progress": ("user", progress.write),
    "PUT /worker/episodes/{id}": ("worker", worker_upload.upsert),
    "POST /worker/episodes/{id}/artifacts": ("worker", worker_upload.sign),
    "POST /worker/episodes/{id}/artifacts/{kind}/complete": ("worker", worker_upload.complete),
}


def json_number(value):
    if isinstance(value, Decimal):
        return int(value) if value == value.to_integral_value() else float(value)
    raise TypeError(f"Cannot serialize {type(value).__name__}")


def response(status, body):
    if status == 204:
        return {"statusCode": status}
    return {
        "statusCode": status,
        "headers": {"content-type": "application/json"},
        "body": json.dumps(body, default=json_number, allow_nan=False, separators=(",", ":")),
    }


def handler(event, context):
    try:
        metadata = event.get("requestContext", {})
        route = event.get("routeKey") or metadata.get("routeKey")
        if route not in ROUTES:
            raise not_found()
        scope, action = ROUTES[route]
        principal = (metadata.get("authorizer") or {}).get("lambda") or {}
        if scope is not None:
            binding = "sid" if scope == "user" else "device_id"
            if (
                principal.get("scope") != scope
                or not principal.get("sub")
                or not principal.get(binding)
            ):
                raise unauthorized()
        return response(*action(Request(event, services(), principal)))
    except ApiError as error:
        return response(error.status, error.body())
    except Exception as error:
        # Exception text and request contents can contain credentials or signed URLs.
        LOGGER.error("Backend request failed (%s)", type(error).__name__)
        failure = ApiError(500, "internal_error", "The request could not be completed.")
        return response(failure.status, failure.body())
