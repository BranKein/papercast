from .config import services
from .errors import ApiError, unauthorized
from .storage import device_key, session_key, user_key


def authorize(event, svc):
    route = event.get("routeKey") or event.get("requestContext", {}).get("routeKey", "")
    _, space, path = route.partition(" ")
    if not space or not path.startswith("/"):
        raise unauthorized()
    scope = "worker" if path.startswith("/worker/") else "user"
    headers = event.get("headers") or {}
    authorization = next(
        (value for name, value in headers.items() if name.lower() == "authorization"), ""
    )
    scheme, _, token = authorization.partition(" ")
    if scheme.lower() != "bearer" or not token:
        raise unauthorized()

    claims = svc.tokens.verify(token, scope)
    user_id = claims["sub"]
    profile = svc.store.get(user_key(user_id, "PROFILE"))
    if not profile or profile["status"] != "active":
        raise unauthorized()
    principal = {"sub": user_id, "scope": scope}
    if scope == "worker":
        device_id = claims["device_id"]
        device = svc.store.get(device_key(user_id, device_id))
        if not device or device["kind"] != "worker" or device["status"] != "active":
            raise unauthorized()
        principal["device_id"] = device_id
    else:
        family_id = claims["sid"]
        family = svc.store.get(session_key(user_id, family_id))
        if not family or "revoked_at" in family:
            raise unauthorized()
        principal["sid"] = family_id
        if device_id := family.get("device_id"):
            principal["device_id"] = device_id
    return {"isAuthorized": True, "context": principal}


def handler(event, context):
    try:
        return authorize(event, services())
    except ApiError as error:
        if error.status != 401:
            raise
        return {"errorMessage": "Unauthorized"}
