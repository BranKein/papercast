"""Register this Mac using Google OAuth and save its worker credentials."""

import base64
import hashlib
import json
import re
import secrets
import socket
import subprocess
import webbrowser
from contextlib import suppress
from http.client import HTTPException
from http.server import BaseHTTPRequestHandler, HTTPServer
from threading import Event, Thread
from time import monotonic
from urllib.error import HTTPError, URLError
from urllib.parse import parse_qs, quote, urlencode
from urllib.request import Request, build_opener

from papercast import sync
from papercast.config import Config

GOOGLE_AUTH_URL = "https://accounts.google.com/o/oauth2/v2/auth"
GOOGLE_TOKEN_URL = "https://oauth2.googleapis.com/token"


class PhoneError(Exception):
    def __init__(self, code: str, *, detail: str | None = None):
        self.category = code
        self.code = detail or code
        super().__init__(self.code)


def _receive_code(auth_url, client_id, challenge, state, open_browser, timeout_s, now):
    received = Event()
    code = error = None

    class Handler(BaseHTTPRequestHandler):
        timeout = 0.5  # Browsers can pre-open a connection without sending a request.

        def log_message(self, *_args):
            pass  # Callback URLs contain credentials.

        def do_GET(self):
            nonlocal code, error
            path, _, query = self.path.partition("?")
            params = parse_qs(query) if path == "/" else {}
            states = params.get("state", [])
            codes = params.get("code", [])
            errors = params.get("error", [])
            if (
                received.is_set()
                or now() >= deadline
                or len(states) != 1
                or not secrets.compare_digest(states[0].encode(), state.encode())
                or not (
                    len(codes) == 1 and not errors or len(errors) == 1 and not codes
                )
            ):
                self.send_error(404)
                return

            if codes:
                code = codes[0]
                message = "연결됐어요. 이 창은 닫아도 돼요."
            elif errors[0] == "access_denied":
                error = "login_cancelled"
                message = "로그인이 취소됐어요."
            else:
                error = "google_rejected"
                message = "로그인에 실패했어요."

            body = f'<!doctype html><html lang="ko"><p>{message}</p></html>'.encode()
            try:
                self.send_response(200)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Content-Length", str(len(body)))
                self.send_header("Cache-Control", "no-store")
                self.send_header("Referrer-Policy", "no-referrer")
                self.end_headers()
                self.wfile.write(body)
            except OSError:
                pass
            finally:
                received.set()

    try:
        server = HTTPServer(("127.0.0.1", 0), Handler)
    except OSError:
        raise PhoneError("loopback_unavailable") from None
    with server:
        redirect_uri = f"http://127.0.0.1:{server.server_port}"
        query = urlencode(
            {
                "client_id": client_id,
                "redirect_uri": redirect_uri,
                "response_type": "code",
                "scope": "openid email profile",
                "code_challenge": challenge,
                "code_challenge_method": "S256",
                "state": state,
            },
            quote_via=quote,
        )
        deadline = now() + timeout_s
        thread = Thread(
            target=server.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True
        )
        thread.start()
        try:
            try:
                opened = open_browser(f"{auth_url}?{query}")
            except (OSError, webbrowser.Error):
                raise PhoneError("browser_unavailable") from None
            if not opened:
                raise PhoneError("browser_unavailable")
            if not received.wait(max(0, deadline - now())):
                raise PhoneError("login_timeout")
        finally:
            server.shutdown()
            thread.join()
    if error:
        raise PhoneError(error)
    return code, redirect_uri


def _post(opener, url, payload, *, expected, access=None, google=False, errors=None):
    headers = {"Content-Type": "application/json"}
    if google:
        headers["Content-Type"] = "application/x-www-form-urlencoded"
        body = urlencode(payload).encode()
    else:
        body = json.dumps(payload).encode()
    if access:
        headers["Authorization"] = f"Bearer {access}"
    try:
        request = Request(url, body, headers, method="POST")
        with opener.open(request, timeout=30) as response:
            if response.status != expected:
                raise PhoneError("invalid_response")
            if expected == 204:
                return None
            data = json.loads(response.read(65536))
            if not isinstance(data, dict):
                raise PhoneError("invalid_response")
            return data
    except HTTPError as error:
        error.close()
        failure = (errors or {}).get(error.code, "server_error")
    except (URLError, OSError, HTTPException):
        failure = "offline"
    except ValueError:
        failure = "invalid_response"
    raise PhoneError(failure)


def _required_string(payload: dict, key: str) -> str:
    value = payload.get(key)
    if not isinstance(value, str) or not value:
        raise PhoneError("invalid_response")
    return value


def connect(
    settings: Config,
    *,
    name: str | None = None,
    open_browser=webbrowser.open,
    timeout_s: float = 300,
    google_auth_url: str = GOOGLE_AUTH_URL,
    google_token_url: str = GOOGLE_TOKEN_URL,
    run_keychain=subprocess.run,
    now=monotonic,
) -> dict:
    base_url = settings.sync.api_base_url
    client_id = settings.sync.google_desktop_client_id
    client_secret = settings.sync.google_desktop_client_secret
    for value, detail in (
        (base_url, "missing_api_base_url"),
        (client_id, "missing_client_id"),
        (client_secret, "missing_client_secret"),
    ):
        if not value:
            raise PhoneError("not_configured", detail=detail)

    device_name = (name or socket.gethostname().removesuffix(".local") or "Mac")[:80]
    verifier = secrets.token_urlsafe(64)
    challenge = (
        base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest())
        .decode()
        .rstrip("=")
    )
    state = secrets.token_urlsafe(32)
    code, redirect_uri = _receive_code(
        google_auth_url, client_id, challenge, state, open_browser, timeout_s, now
    )
    opener = build_opener(sync._NoRedirects())
    try:
        token = _post(
            opener,
            google_token_url,
            {
                "code": code,
                "client_id": client_id,
                "client_secret": client_secret,
                "code_verifier": verifier,
                "redirect_uri": redirect_uri,
                "grant_type": "authorization_code",
            },
            expected=200,
            google=True,
        )
        id_token = _required_string(token, "id_token")
    except PhoneError:
        raise PhoneError("google_exchange_failed") from None

    session = _post(
        opener,
        f"{base_url}/auth/google",
        {"id_token": id_token},
        expected=200,
        errors={401: "google_rejected", 403: "not_invited"},
    )
    access = _required_string(session, "access")
    _required_string(session, "refresh")
    if not re.fullmatch(r"[!-~]+", access):
        raise PhoneError("invalid_response")
    device = _post(
        opener,
        f"{base_url}/devices",
        {"name": device_name, "kind": "worker"},
        expected=201,
        access=access,
    )
    credentials = sync.Credentials(
        _required_string(device, "device_id"), _required_string(device, "device_secret")
    )
    try:
        sync.save_credentials(credentials, run=run_keychain)
    except OSError:
        raise PhoneError("keychain_write_failed") from None
    with suppress(PhoneError):
        _post(opener, f"{base_url}/auth/logout", {}, expected=204, access=access)
    return {"connected": True, "device_id": credentials.device_id}
