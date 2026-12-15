"""Exercise the compiled app twice against the test harness's isolated restore."""
from http.client import HTTPConnection
import json
from pathlib import Path
import socket
import subprocess
import time


def verify_server(binary, folder, database):
    binary = Path(binary).resolve(strict=True)
    if not database.startswith("synthetic_history_") or not Path(folder, "cluster").is_dir():
        raise RuntimeError("disposable history cluster required")
    url = f"postgres://synthetic@{folder.replace('/', '%2F')}:5432/{database}?sslmode=disable"
    for _ in range(2):
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            port = listener.getsockname()[1]
        # Do not inherit mail, provider, proxy, cloud or database configuration.
        env = dict(DATABASE_URL=url, LEPTOSKIT_SITE_ADDR=f"127.0.0.1:{port}",
                   OPENBUDGET_SIGNING_KEY="synthetic-offline-server-history-only",
                   opencodeZenApiKey="unused-fixture-no-provider-calls",
                   RUST_MIN_STACK="16777216", TOKIO_WORKER_THREADS="2")
        with subprocess.Popen([binary], cwd=folder, env=env, stdout=subprocess.DEVNULL) as process:
            try:
                for _attempt in range(100):
                    if process.poll() is not None:
                        raise RuntimeError("native application exited during startup")
                    try:
                        request(port, "/readyz")
                        break
                    except ConnectionRefusedError:
                        time.sleep(0.1)
                else:
                    raise RuntimeError("native application did not become ready")
                auth = request(port, "/emailIdp/login", {
                    "email": "alpha@example.com", "password": "synthetic-history-only",
                })
                accounts = request(port, "/ledger/listAccounts", {
                    "entityId": "20000000-0000-4000-8000-000000000001", "includeArchived": False,
                }, auth["token"])
                if len(accounts) != 1 or accounts[0]["type"] != "asset":
                    raise AssertionError("unexpected account response from compiled app")
            finally:
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        process.kill()
    print("Verified readiness, login and ledger reads on two compiled application starts")


def request(port, path, body=None, token=None):
    connection = HTTPConnection("127.0.0.1", port, timeout=10)
    try:
        headers = {"Content-Type": "application/json", "Accept": "application/json"}
        if token:
            headers["Authorization"] = "Bearer " + token
        if body is None:
            connection.request("GET", path, headers=headers)
        else:
            connection.request("POST", path, json.dumps(body), headers=headers)
        response = connection.getresponse()
        if response.status != 200:
            raise AssertionError(f"{path} returned HTTP {response.status}")
        payload = response.read()
        if body is not None:
            return json.loads(payload)
    finally:
        connection.close()
