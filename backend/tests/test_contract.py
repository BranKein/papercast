from conftest import publish, upsert

from papercast_backend.handler import ROUTES


def test_responses_for_all_v0_operations_match_openapi(contract, api, account, worker, svc):
    operations = {
        f"{method.upper()} {path}": operation
        for path, path_item in contract["paths"].items()
        for method, operation in path_item.items()
        if method in {"get", "post", "put", "delete"}
    }
    assert len(operations) == 18
    assert operations.keys() == ROUTES.keys()
    for route, operation in operations.items():
        security = operation.get("security", [])
        declared_scope = {"userAccess": "user", "workerAccess": "worker"}
        scope = declared_scope[next(iter(security[0]))] if security else None
        assert ROUTES[route][0] == scope

    status, rotated = api("POST /auth/refresh", body={"refresh": account["refresh"]})
    assert status == 200
    token = rotated["access"]
    assert api("GET /devices", token=token)[0] == 200
    upsert(api, worker)
    for kind in ("audio", "script", "timings"):
        publish(api, svc, worker, kind)

    path = {"id": "episode-123"}
    assert api("GET /episodes", token=token)[0] == 200
    assert api("GET /episodes/{id}", token=token, path=path)[0] == 200
    assert (
        api("GET /episodes/{id}/audio", token=token, path=path, query={"mode": "stream"})[0] == 200
    )
    assert api("GET /episodes/{id}/script", token=token, path=path)[0] == 200
    assert api("GET /episodes/{id}/timings", token=token, path=path)[0] == 200
    assert api("GET /episodes/{id}/progress", token=token, path=path)[0] == 200
    assert (
        api(
            "PUT /episodes/{id}/progress",
            token=token,
            path=path,
            body={
                "position_s": 0.5,
                "state": "in_progress",
                "device_id": "local-id",
                "updated_at": "2026-12-10T01:00:00Z",
            },
        )[0]
        == 200
    )
    assert api("DELETE /devices/{id}", token=token, path={"id": worker["device_id"]}) == (204, None)
    assert api("POST /auth/logout", token=token) == (204, None)

    expected = {
        (operation["operationId"], int(status))
        for operation in operations.values()
        for status in operation["responses"]
        if status.startswith("2")
    }
    assert api.seen == expected
