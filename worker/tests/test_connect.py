import base64
import hashlib
import json
import os
import signal
import stat
from contextlib import contextmanager
from dataclasses import replace
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from subprocess import CompletedProcess, TimeoutExpired
from threading import Thread
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlencode, urlsplit
from urllib.request import urlopen

import pytest

from papercast import connect, sync
from papercast.config import Config, SyncConfig
from papercast.connect import connect as connect_worker

CLIENT_ID = "mock-desktop-client-id"
CLIENT_SECRET = "mock-desktop-client-secret"
CODE = "mock-authorization-code"
ID_TOKEN = "mock-google-id-token"
ACCESS = "mock-user-access-token"
REFRESH = "mock-user-refresh-token"
DEVICE_ID = "mock-device-id"
DEVICE_SECRET = "mock-device-secret"
PRIVATE = (CLIENT_ID, CLIENT_SECRET, CODE, ID_TOKEN, ACCESS, REFRESH, DEVICE_SECRET)


@contextmanager
def serve(routes, requests):
    class Handler(BaseHTTPRequestHandler):
        def do_POST(self):
            body = self.rfile.read(int(self.headers["Content-Length"]))
            if self.headers.get_content_type() == "application/json":
                data = json.loads(body)
            else:
                data = {
                    key: values[0] for key, values in parse_qs(body.decode()).items()
                }
            requests.append((self.path, data, self.headers.get("Authorization")))
            result = routes.get(self.path, (404, None))
            status, response = result(data) if callable(result) else result
            self.send_response(status)
            self.end_headers()
            if response is not None:
                self.wfile.write(json.dumps(response).encode())

        def log_message(self, *_args):
            pass

    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = Thread(target=server.serve_forever, kwargs={"poll_interval": 0.01})
        thread.start()
        try:
            yield f"http://127.0.0.1:{server.server_port}"
        finally:
            server.shutdown()
            thread.join()


def callback(url, params):
    with urlopen(f"{url}?{urlencode(params)}", timeout=3) as response:
        return response.headers.get("Content-Type"), response.read().decode()


class Login:
    def __init__(self):
        self.requests = []
        self.auth_query = {}
        self.saved = None
        self.google_routes = {"/token": self.exchange}
        self.backend_routes = {
            "/auth/google": (200, {"access": ACCESS, "refresh": REFRESH}),
            "/devices": (201, {"device_id": DEVICE_ID, "device_secret": DEVICE_SECRET}),
            "/auth/logout": (204, None),
        }

    def exchange(self, form):
        verifier = form["code_verifier"].encode()
        challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier).digest()).rstrip(
            b"="
        )
        if challenge.decode() != self.auth_query["code_challenge"]:
            return 400, {"error": "invalid_grant"}
        return 200, {"id_token": ID_TOKEN, "access_token": "unused-google-access-token"}

    def open_browser(self, url):
        self.auth_query = {
            key: values[0] for key, values in parse_qs(urlsplit(url).query).items()
        }
        uri = self.auth_query["redirect_uri"]
        content_type, html = callback(
            uri, {"code": CODE, "state": self.auth_query["state"]}
        )
        assert content_type == "text/html; charset=utf-8"
        assert "연결됐어요. 이 창은 닫아도 돼요." in html
        return True

    def keychain(self, argv, **kwargs):
        assert argv == ["security", "-i"]
        assert all(secret not in " ".join(argv) for secret in PRIVATE)
        assert kwargs == {
            "input": kwargs["input"],
            "capture_output": True,
            "text": True,
            "timeout": 10,
        }
        prefix, hex_data = kwargs["input"].rstrip("\n").split(" -X ")
        assert prefix == "add-generic-password -U -s papercast.device -a worker"
        self.saved = json.loads(bytes.fromhex(hex_data).decode())
        self.requests.append(("keychain", None, None))
        return CompletedProcess(argv, 0)

    def connect(self, settings=None, **kwargs):
        options = {
            "open_browser": self.open_browser,
            "google_token_url": f"{self.google_url}/token",
            "run_keychain": self.keychain,
            "timeout_s": 3,
        }
        return connect_worker(settings or self.settings, **(options | kwargs))


@pytest.fixture
def login():
    flow = Login()
    with (
        serve(flow.google_routes, flow.requests) as flow.google_url,
        serve(flow.backend_routes, flow.requests) as backend_url,
    ):
        flow.settings = Config(sync=SyncConfig(backend_url, CLIENT_ID, CLIENT_SECRET))
        yield flow


def test_connect_flow(login, monkeypatch, home):
    monkeypatch.setattr(connect.socket, "gethostname", lambda: "Listening Mac.local")
    pid_file = home / connect.PID_FILE
    stale_homes = []
    monkeypatch.setattr(connect, "cancel_stale", stale_homes.append)

    def browser(url):
        assert stale_homes == [home]
        assert pid_file.read_text() == str(os.getpid())
        assert stat.S_IMODE(pid_file.stat().st_mode) == 0o600
        return login.open_browser(url)

    assert login.connect(home=home, open_browser=browser) == {
        "connected": True,
        "device_id": DEVICE_ID,
    }
    assert not pid_file.exists()
    form = login.requests[0][1]
    state = login.auth_query["state"]
    redirect_uri = login.auth_query["redirect_uri"]
    assert urlsplit(redirect_uri).hostname == "127.0.0.1"
    assert login.auth_query == {
        "client_id": CLIENT_ID,
        "redirect_uri": redirect_uri,
        "response_type": "code",
        "scope": "openid email profile",
        "code_challenge": login.auth_query["code_challenge"],
        "code_challenge_method": "S256",
        "state": state,
    }
    assert state and len(form["code_verifier"]) >= 43
    assert form == {
        "code": CODE,
        "client_id": CLIENT_ID,
        "client_secret": CLIENT_SECRET,
        "code_verifier": form["code_verifier"],
        "redirect_uri": redirect_uri,
        "grant_type": "authorization_code",
    }
    assert login.requests == [
        ("/token", form, None),
        ("/auth/google", {"id_token": ID_TOKEN}, None),
        ("/devices", {"name": "Listening Mac", "kind": "worker"}, f"Bearer {ACCESS}"),
        ("keychain", None, None),
        ("/auth/logout", {}, f"Bearer {ACCESS}"),
    ]
    assert login.saved == {"device_id": DEVICE_ID, "device_secret": DEVICE_SECRET}


def test_callback_ignores_unrelated_path_and_wrong_state(login):
    def browser(url):
        query = parse_qs(urlsplit(url).query)
        uri = query["redirect_uri"][0]
        state = query["state"][0]
        for path, candidate in [("/favicon.ico", state), ("/", "틀린-state")]:
            with pytest.raises(HTTPError) as rejected:
                callback(uri + path, {"code": "wrong-code", "state": candidate})
            assert rejected.value.code == 404
            rejected.value.close()
        return login.open_browser(url)

    assert login.connect(open_browser=browser)["connected"] is True


def test_login_cancelled(login):
    def browser(url):
        query = parse_qs(urlsplit(url).query)
        callback(
            query["redirect_uri"][0],
            {"error": "access_denied", "state": query["state"][0]},
        )
        return True

    with pytest.raises(connect.PhoneError, match="^login_cancelled$"):
        login.connect(open_browser=browser)
    assert login.requests == []


@pytest.mark.parametrize(
    "opened, code", [(True, "login_timeout"), (False, "browser_unavailable")]
)
def test_missing_callback(login, home, opened, code):
    pid_file = home / connect.PID_FILE

    def browser(_url):
        assert pid_file.read_text() == str(os.getpid())
        return opened

    with pytest.raises(connect.PhoneError, match=f"^{code}$"):
        login.connect(home=home, open_browser=browser, timeout_s=0.02)
    assert not pid_file.exists()
    assert login.requests == []


def test_sigterm_during_callback_wait(login, home):
    pid_file = home / connect.PID_FILE
    previous_term = signal.getsignal(signal.SIGTERM)
    previous_alarm = signal.signal(
        signal.SIGALRM, lambda *_: signal.raise_signal(signal.SIGTERM)
    )

    def browser(_url):
        assert pid_file.exists()
        signal.setitimer(signal.ITIMER_REAL, 0.02)
        return True

    try:
        with pytest.raises(connect.PhoneError, match="^login_cancelled$"):
            login.connect(home=home, open_browser=browser)
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, previous_alarm)

    assert signal.getsignal(signal.SIGTERM) == previous_term
    assert not pid_file.exists()
    assert login.requests == []


@pytest.mark.parametrize(
    "field, code",
    [
        ("api_base_url", "missing_api_base_url"),
        ("google_desktop_client_id", "missing_client_id"),
        ("google_desktop_client_secret", "missing_client_secret"),
    ],
)
def test_missing_settings(login, field, code):
    settings = Config(sync=replace(login.settings.sync, **{field: ""}))
    with pytest.raises(connect.PhoneError, match=f"^{code}$") as failure:
        login.connect(settings)
    assert failure.value.category == "not_configured"
    assert failure.value.code == code
    assert login.requests == []


@pytest.mark.parametrize(
    "path, status, body, code",
    [
        ("/auth/google", 403, {"error": ID_TOKEN}, "not_invited"),
        ("/auth/google", 401, {"error": ID_TOKEN}, "google_rejected"),
        ("/auth/google", 429, {"error": ID_TOKEN}, "server_error"),
        ("/devices", 503, {"error": ACCESS}, "server_error"),
        ("/devices", 201, {"device_id": DEVICE_ID}, "invalid_response"),
        (
            "/auth/google",
            200,
            {"access": f"{ACCESS}\r\n{REFRESH}", "refresh": REFRESH},
            "invalid_response",
        ),
    ],
)
def test_backend_error(login, path, status, body, code):
    login.backend_routes[path] = (status, body)
    with pytest.raises(connect.PhoneError, match=f"^{code}$"):
        login.connect()
    assert login.saved is None
    assert not any(path == "/auth/logout" for path, *_ in login.requests)


def test_offline_backend(login):
    with ThreadingHTTPServer(("127.0.0.1", 0), BaseHTTPRequestHandler) as unused:
        port = unused.server_port
    settings = Config(
        sync=replace(login.settings.sync, api_base_url=f"http://127.0.0.1:{port}")
    )
    with pytest.raises(connect.PhoneError, match="^offline$"):
        login.connect(settings)
    assert login.saved is None


@pytest.mark.parametrize(
    "result", [(400, {"error": CLIENT_SECRET}), (200, {"error": CODE})]
)
def test_google_exchange_failure(login, result):
    login.google_routes["/token"] = result
    with pytest.raises(connect.PhoneError, match="^google_exchange_failed$"):
        login.connect()
    assert len(login.requests) == 1


def test_keychain_write_failure(login):
    def run(argv, **kwargs):
        raise TimeoutExpired(argv, kwargs["timeout"], stderr=DEVICE_SECRET)

    with pytest.raises(connect.PhoneError, match="^keychain_write_failed$"):
        login.connect(run_keychain=run)
    assert [path for path, *_ in login.requests] == [
        "/token",
        "/auth/google",
        "/devices",
    ]


def test_logout_failure_keeps_connection(login, monkeypatch):
    login.backend_routes["/auth/logout"] = (503, {"error": ACCESS})
    monkeypatch.setattr(connect.socket, "gethostname", lambda: ".local")
    assert login.connect()["connected"] is True
    assert login.requests[2][1]["name"] == "Mac"
    assert login.saved["device_secret"] == DEVICE_SECRET


def test_keychain_nonzero_result():
    def run(argv, **_kwargs):
        return CompletedProcess(argv, 1, stderr=DEVICE_SECRET)

    with pytest.raises(OSError, match="^keychain_write_failed$"):
        sync.save_credentials(sync.Credentials(DEVICE_ID, DEVICE_SECRET), run=run)
