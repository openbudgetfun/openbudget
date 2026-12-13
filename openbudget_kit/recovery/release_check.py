"""Loopback HTTP, SMTP and model boundary for a recovered synthetic budget."""
from contextlib import contextmanager
from email import message_from_bytes, policy
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from queue import Queue
import re
import secrets
import socket
import subprocess
import threading
import time
from urllib.error import HTTPError
from urllib.request import ProxyHandler, Request, build_opener

from aiosmtpd.controller import Controller

from rehearse import BOOK, CASH, FOOD, ROOT, UNUSED

HOST = "127.0.0.1"
CONVERSATION = "f0000000-0000-4000-8000-000000000010"
VIEW = "f0000000-0000-4000-8000-000000000013"
PROJECT = "f0000000-0000-4000-8000-000000000014"


def port():
    with socket.socket() as sock:
        sock.bind((HOST, 0))
        return sock.getsockname()[1]


class Mailbox:
    def __init__(self):
        self.codes = Queue()

    async def handle_DATA(self, server, session, envelope):
        message = message_from_bytes(envelope.content, policy=policy.default)
        body = message.get_body(preferencelist=("plain",)).get_content()
        if match := re.search(r"\w{4}-\w{4}", body):
            self.codes.put(match[0])
        return "250 OK"


class Model(BaseHTTPRequestHandler):
    def do_POST(self):
        payload = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.server.calls.put((self.path, self.headers["Authorization"], payload))
        question = payload["messages"][-1]["content"]
        if question == "simulate outage":
            self.send_error(503)
            return
        if question == "simulate redirect":
            self.send_response(307)
            self.send_header("Location", "/forbidden")
            self.end_headers()
            return
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(b'{"choices":[{"message":{"content":"Local fixture answer"}}]}')

    def log_message(self, *_):
        pass


class Client:
    def __init__(self, origin, mailbox, model):
        self.origin, self.mailbox, self.model = origin, mailbox, model
        self.local = build_opener(ProxyHandler({}))

    def post(self, path, payload, token=None, expect=200):
        headers = {"Content-Type": "application/json"}
        if token:
            headers["Authorization"] = "Bearer " + token
        request = Request(self.origin + "/" + path, data=json.dumps(payload).encode(), headers=headers)
        try:
            with self.local.open(request, timeout=10) as response:
                assert response.status == expect, path
                return json.load(response)
        except HTTPError as error:
            if error.code != expect:
                raise AssertionError((path, error.code, expect)) from error

    def project(self, user, operation, request, expect=200):
        raw = self.post("project/forecast", dict(entityId=BOOK, operation=operation,
                        request=json.dumps(request)), user, expect)
        if expect == 200:
            return json.loads(raw)

    def login(self, index):
        address = f"10000000-0000-4000-8000-00000000000{index}@example.com"
        reset = self.post("emailIdp/startPasswordReset", {"email": address})
        proof = self.post("emailIdp/verifyPasswordResetCode", {
            "passwordResetRequestId": reset, "verificationCode": self.mailbox.codes.get(timeout=10)})
        password = secrets.token_urlsafe(28)
        self.post("emailIdp/finishPasswordReset", {"finishPasswordResetToken": proof, "newPassword": password})
        return self.post("emailIdp/login", {"email": address, "password": password})["token"]


@contextmanager
def application(url):
    if not re.fullmatch(r"postgres://synthetic@127\.0\.0\.1:\d+/synthetic_cutover_[0-9a-f]{32}\?sslmode=disable", url):
        raise ValueError("expected disposable synthetic database")
    mailbox = Mailbox()
    smtp_port = port()
    smtp = Controller(mailbox, hostname=HOST, port=smtp_port)
    smtp.start()
    try:
        with ThreadingHTTPServer((HOST, 0), Model) as model:
            model.calls = Queue()
            threading.Thread(target=model.serve_forever, daemon=True).start()
            address = f"{HOST}:{port()}"
            origin = "http://" + address
            client = Client(origin, mailbox, model)
            env = dict(DATABASE_URL=url, AUTH_ENCRYPTION_KEYS="test:" + secrets.token_urlsafe(32),
                       OPENBUDGET_SMTP_URL=f"smtp://{HOST}:{smtp_port}", OPENBUDGET_API_URL=origin,
                       OPENBUDGET_MCP_PUBLIC_URL=origin + "/mcp", LEPTOS_SITE_ADDR=address,
                       OPENBUDGET_GUIDE_URL=f"http://{HOST}:{model.server_port}/v1/chat/completions",
                       OPENBUDGET_GUIDE_KEY="synthetic-only", OPENBUDGET_GUIDE_MODEL="fixture",
                       LEPTOS_SITE_ROOT=str(ROOT / "dist"))
            with subprocess.Popen([ROOT / "target/release/openbudget_kit"], cwd=ROOT, env=env) as app:
                try:
                    for _ in range(100):
                        if app.poll() is not None:
                            raise RuntimeError("release stopped before readiness")
                        try:
                            with client.local.open(origin + "/readyz", timeout=2) as response:
                                if response.status == 200:
                                    break
                        except OSError:
                            time.sleep(0.1)
                    else:
                        raise RuntimeError("release never became ready")
                    yield client
                finally:
                    model.shutdown()
                    app.terminate()
    finally:
        smtp.stop()


def exercise(client):
    post = client.post
    owner, viewer = client.login(1), client.login(2)
    scope = dict(entityId=BOOK)
    month = dict(**scope, month=202601)
    for actor, role in [(owner, "owner"), (viewer, "viewer")]:
        books = post("entity/listSummaries", {}, actor)
        assert next(v for v in books if v["entity"]["id"] == BOOK)["role"] == role
        assert post("budget/getMonth", month, actor)["summary"]["readyToAssignMinor"] == 7345
        assert post("goal/list", scope, actor)[0]["goal"]["targetMinor"] == 15000
        assert post("recurringTransaction/list", scope, actor)[0]["amountMinor"] == -325
        trial = post("ledger/trialBalance", dict(**scope, asOf="2026-01-31"), actor)
        assert trial["totalDebitMinor"] == trial["totalCreditMinor"] == 12345
        assert sum(a["balanceMinor"] for a in post("account/list", scope, actor)) == 12345
    post("entity/get", {"entityId": BOOK[:-1] + "2"}, owner, 404)
    post("category/create", dict(**scope, name="Forbidden"), viewer, 403)
    post("agent/getMessages", dict(conversationId=CONVERSATION), viewer, 404)
    post("agentView/get", dict(viewId=VIEW), viewer, 404)
    assert post("agent/getMessages", dict(conversationId=CONVERSATION), owner)[1]["content"] == "Check the plan."
    assert post("agentView/get", dict(viewId=VIEW), owner)["title"] == "Private table"

    base = client.project(owner, "baseline", {})
    assert base["openingMinor"] == 12345 and base["projects"] == [
        dict(projectId=PROJECT, title="Private move", revision=3)]
    assert client.project(viewer, "baseline", {})["projects"] == []
    client.project(viewer, "open", dict(projectId=PROJECT), 404)
    draft = client.project(owner, "open", dict(projectId=PROJECT))
    assert draft["plan"]["openingMinor"] == 230000 and draft["report"]["staged"]["endMinor"] == 132000
    draft["plan"]["bufferMinor"] = 145000
    update = dict(projectId=PROJECT, revision=3, plan=draft["plan"])
    assert "error" in client.project(viewer, "save", update)
    saved = client.project(owner, "save", update)
    assert saved["revision"] == 4 and saved["report"]["staged"]["gapMinor"] == 13000
    assert "error" in client.project(owner, "save", update)

    # A transport failure must roll back the conversation, without retries or
    # redirecting budget information. The mock never contacts a remote host.
    before = post("agent/listConversations", scope, owner)
    for prompt in ["simulate outage", "simulate redirect", "Read this month"]:
        conversation = post("agent/chatComplete", dict(**scope, message=prompt), owner,
                            200 if prompt == "Read this month" else 502)
        endpoint, authorization, body = client.model.calls.get(timeout=5)
        assert endpoint == "/v1/chat/completions" and authorization == "Bearer synthetic-only"
        assert body["model"] == "fixture" and "tools" not in body
        assert [v["role"] for v in body["messages"]] == ["system", "user"]
        assert body["messages"][1]["content"] == prompt
        assert "readyToAssignMinor" in body["messages"][0]["content"]
        for marker in (BOOK, CASH, owner, viewer, "Synthetic baker", "Private summary", "Check the plan."):
            assert marker not in json.dumps(body)
        if conversation:
            query = dict(conversationId=conversation)
            assert post("agent/getMessages", query, owner)[1]["content"] == "Local fixture answer"
            post("agent/getMessages", query, viewer, 404)
            post("agent/deleteConversation", query, owner)
        assert client.model.calls.empty() and post("agent/listConversations", scope, owner) == before

    # Introduce an actual insert, edit, deletion and changed allocation after
    # migration. Surviving lines get new IDs on transaction revision.
    movement = dict(accountId=CASH, date="2026-01-12", amountMinor=-800,
                    description="Fixture food", envelopeId=FOOD)
    created = post("transaction/create", dict(input=movement), owner)["transaction"]
    movement.update(amountMinor=-900, lines=[
        dict(amountMinor=-375, envelopeId=FOOD), dict(amountMinor=-525, envelopeId=FOOD)])
    updated = post("transaction/update", dict(transactionId=created["id"], input=movement), owner)
    assert updated["transaction"]["revision"] == 2
    post("budget/setAllocations", dict(**month, allocations=[dict(envelopeId=FOOD, allocatedMinor=6000)]), owner)
    post("category/delete", dict(categoryId=UNUSED), owner)
    summary = post("budget/getMonth", month, viewer)["summary"]
    assert (summary["readyToAssignMinor"], summary["availableMinor"]) == (6345, 5100)
    print("Verified recovered release API, private Guide history, mock provider and post-cutover writes")


def verify_replayed(client):
    post = client.post
    owner, viewer = client.login(1), client.login(2)
    scope = dict(entityId=BOOK)
    for actor in (owner, viewer):
        summary = post("budget/getMonth", dict(**scope, month=202601), actor)["summary"]
        assert (summary["readyToAssignMinor"], summary["availableMinor"]) == (6345, 5100)
        assert sum(a["balanceMinor"] for a in post("account/list", scope, actor)) == 11445
        trial = post("ledger/trialBalance", dict(**scope, asOf="2026-01-31"), actor)
        assert trial["totalDebitMinor"] == trial["totalCreditMinor"] == 12345
    post("agent/getMessages", dict(conversationId=CONVERSATION), viewer, 404)
    post("agentView/get", dict(viewId=VIEW), viewer, 404)
    post("entity/get", {"entityId": BOOK[:-1] + "2"}, owner, 404)
    post("category/create", dict(**scope, name="Forbidden"), viewer, 403)
    assert post("agent/getMessages", dict(conversationId=CONVERSATION), owner)[1]["content"] == "Check the plan."
    saved = client.project(owner, "open", dict(projectId=PROJECT))
    assert saved["revision"] == 4 and saved["report"]["staged"]["gapMinor"] == 13000
    assert saved["plan"]["openingMinor"] == 230000
    assert client.project(owner, "baseline", {})["openingMinor"] == 11445
    client.project(viewer, "open", dict(projectId=PROJECT), 404)
    print("Verified balances, ledger, private project revision and isolation after re-importing the replayed physical tables")
