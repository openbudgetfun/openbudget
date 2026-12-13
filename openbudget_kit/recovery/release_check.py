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

from rehearse import BOOK, CASH, FOOD, ROOT, UNUSED, history_id, original

PAYEE = "f0000000-0000-4000-8000-000000000001"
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

    def enroll(self, index):
        address = f"10000000-0000-4000-8000-00000000000{index}@example.com"
        reset = self.post("emailIdp/startPasswordReset", {"email": address})
        proof = self.post("emailIdp/verifyPasswordResetCode", {
            "passwordResetRequestId": reset, "verificationCode": self.mailbox.codes.get(timeout=10)})
        password = secrets.token_urlsafe(28)
        self.post("emailIdp/finishPasswordReset", {"finishPasswordResetToken": proof, "newPassword": password})
        return address, password

    def login(self, index):
        address, password = self.enroll(index)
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


def fx_id(n):
    return f"aa000000-0000-4000-8000-{n:012}"


def archive_id(n):
    return f"bb000000-0000-4000-8000-{n:012}"


def archive_history(client, outsider, holder):
    post = client.post
    scope = dict(entityId=archive_id(1))
    account = dict(accountId=archive_id(2))
    child = dict(walletId=archive_id(4))
    post("wallet/list", scope, outsider, 404)
    post("wallet/getForAccount", account, outsider, 404)
    for method in ("listTransactions", "listTaxYearSummaries", "listHoldings"):
        post("wallet/" + method, child, outsider, 404)
        post("wallet/" + method, dict(**child, entityId=BOOK), outsider, 404)
    assert post("wallet/supportedNetworks", {}, holder) == []
    for method in ("sync", "connect", "disconnect", "preview", "setScanNetworks", "updateTransactionMetadata"):
        post("wallet/" + method, child, holder, 501)
    header = post("wallet/getForAccount", account, holder)
    assert header["archived"] and header["address"] == "" and header["id"] == child["walletId"]
    assert post("wallet/list", scope, holder) == [header]
    assert post("account/listValuations", account, holder)[0]["source"] == "wallet"
    post("account/setValuation", dict(**account, valueMinor=10, valuationDate="2026-05-01"), holder, 409)
    post("account/close", account, holder, 409)
    holdings = post("wallet/listHoldings", child, holder)
    assert [h["valueMinor"] for h in holdings] == [2100, 1235, 200, None]
    assert (holdings[1]["costBasisMinor"], holdings[1]["realizedPnlMinor"]) == (1002, 30)
    assert holdings[1]["quantityRaw"] == "1234500000000000000000"
    assert holdings[2]["position"] == "staked" and holdings[0]["spamVerdict"] == "hiddenByUser"
    assert post("report/netWorth", dict(**scope, asOf="2026-04-07"), holder)["netWorthMinor"] == 1435
    assert post("budget/getMonth", dict(**scope, month=202604), holder)["summary"]["readyToAssignMinor"] == 0
    events = post("wallet/listTransactions", child, holder)
    assert [e["slot"] for e in events] == [10, 9, 11]
    assert all(e["tags"] == ["test", "history"] and "rawJson" not in e for e in events)
    assert events[1]["memo"] == "Keep this note" and events[1]["category"] == "Archived"
    assert post("wallet/listTransactions", dict(**child, before=events[0]["occurredAt"], limit=1), holder) == [events[1]]
    post("wallet/listTransactions", dict(**child, limit=201), holder, 400)
    summaries = post("wallet/listTaxYearSummaries", child, holder)
    assert [(r["taxYear"], r["realizedPnlMinor"]) for r in summaries] == [(2026, 55), (2025, -25)]
    assert "fixture-address" not in json.dumps([header, holdings, events])
    history = "agent/usageHistory"
    post(history, dict(userId=header["entityId"]), holder, 400)
    post(history, {}, None, 401)
    guide = post(history, {}, outsider)
    assert guide["pageTotals"] == dict(promptTokens=182, cachedTokens=146, completionTokens=20, costMicroUsd=901)
    first = post(history, dict(limit=1), outsider)
    second = post(history, dict(limit=1, afterId=first["nextAfterId"]), outsider)
    assert first["records"] + second["records"] == guide["records"] and second["nextAfterId"] is None
    assert first["records"][0]["conversationId"] == CONVERSATION
    assert second["records"][0]["provider"] == "byo" and second["pageTotals"]["costMicroUsd"] == 0
    own = post(history, {}, holder)
    assert [r["provider"] for r in own["records"]] == ["enclave"]
    assert own["pageTotals"]["costMicroUsd"] == 204
    print("Verified isolated wallet holdings, fiscal estimates, blocked scanner and private usage history")


def financial_history(client, outsider, holder, replayed=False):
    """Only the viewer of the shared book owns this separate ledger."""
    post = client.post
    scope = dict(entityId=fx_id(1))
    account = dict(accountId=fx_id(10))
    post("account/get", account, outsider, 404)
    post("report/netWorth", dict(**scope, asOf="2026-01-03"), outsider, 404)
    post("transaction/get", dict(transactionId=fx_id(12)), outsider, 404)
    banks = post("institution/list", dict(locationCode="gb"), outsider)
    assert [b["id"] for b in banks] == [fx_id(6), fx_id(7)]
    assert post("institution/list", dict(locationCode="US"), holder)[0]["id"] == fx_id(7)
    assert not any(k in json.dumps(banks) for k in ("accountId", "entityId", fx_id(10)))
    current = post("account/get", account, holder)
    assert current["balanceMinor"] == (150 if replayed else 152)
    assert current["institutionId"] == fx_id(6)
    quote = dict(fromCurrencyCode="JPY", toCurrencyCode="GBP")
    result = post("fxRate/quote", dict(**quote, date="2026-01-03"), holder)
    assert result["rate"] == "0.005" and result["source"] == "market"
    assert result["rateDate"].startswith("2026-01-01") and not result["isStale"]
    assert post("fxRate/quote", dict(**quote, date="2026-01-07"), holder)["isStale"]
    post("fxRate/quote", dict(**quote, date="2026-01-08"), holder, 404)
    post("fxRate/refresh", {}, holder, 501)
    assert post("fxRate/latest", {}, holder)["rates"] == [dict(currencyCode="GBP", rate="0.80")]
    assert post("fxRate/quote", dict(fromCurrencyCode="GBP", toCurrencyCode="GBP",
                                  date="2026-03-01"), holder)["rate"] == "1"
    worth = post("report/netWorth", dict(**scope, asOf="2026-01-03"), holder)
    assert worth["isComplete"] and not worth["hasStaleRates"]
    assert worth["netWorthMinor"] == (150 if replayed else 151)
    yen = next(c for c in worth["currencies"] if c["currencyCode"] == "JPY")
    assert yen["fxRate"] == "0.005" and yen["convertedMinor"] == (75 if replayed else 76)
    late = post("report/netWorth", dict(**scope, asOf="2026-01-07"), holder)
    assert late["hasStaleRates"] and late["isComplete"]
    missing = post("report/netWorth", dict(**scope, asOf="2026-01-08"), holder)
    assert not missing["isComplete"] and missing["missingCurrencyCodes"] == ["JPY"]
    assert next(c for c in missing["currencies"] if c["currencyCode"] == "JPY")["convertedMinor"] is None
    trial = post("ledger/trialBalance", dict(**scope, asOf="2026-01-03"), holder)
    assert trial["totalDebitMinor"] == trial["totalCreditMinor"] == 75
    transfer = post("transaction/get", dict(transactionId=fx_id(13)), holder)["transaction"]
    assert transfer["fxRateSource"] == "implied" and transfer["baseAmountMinor"] == -75
    restored = post("transaction/get", dict(transactionId=fx_id(12)), holder)
    assert [l["baseAmountMinor"] for l in restored["lines"]] == [150, 1]
    print("Verified catalog isolation, exchange rates, historical transfer, foreign splits, trial and net worth")


def post_foreign_split(client, outsider, holder):
    movement = dict(accountId=fx_id(10), date="2026-01-03", amountMinor=-2,
                    description="Two yen", lines=[dict(amountMinor=-1), dict(amountMinor=-1)])
    post = client.post
    post("transaction/create", dict(input=movement), outsider, 404)
    post("transaction/create", dict(input=dict(movement, date="2026-01-08")), holder, 404)
    post("transaction/create", dict(input=dict(movement, fxRate="1e-2")), holder, 400)
    saved = post("transaction/create", dict(input=movement), holder)
    assert saved["transaction"]["baseAmountMinor"] == -1
    assert saved["transaction"]["fxRateSource"] == "market"
    assert [l["baseAmountMinor"] for l in saved["lines"]] == [0, -1]


def additional_writes(client, outsider, holder):
    # A separate exercise after the replay checks. These operations are not
    # in the rollback allowlist and this database is discarded afterwards.
    post = client.post
    scope = dict(entityId=fx_id(1))
    transfer = dict(fromAccountId=fx_id(11), toAccountId=fx_id(10), date="2026-01-08",
                    fromAmountMinor=100, toAmountMinor=200, status="cleared")
    post("transaction/createTransfer", dict(input=transfer), outsider, 404)
    legs = post("transaction/createTransfer", dict(input=transfer), holder)
    assert [r["transaction"]["baseAmountMinor"] for r in legs] == [-100, 100]
    assert legs[1]["transaction"]["fxRateSource"] == "implied"
    assert legs[1]["transaction"]["fxRate"] == "0.005"
    account = dict(**scope, name="Test vehicle", kind="vehicle", currencyCode="GBP", onBudget=False,
                   openingBalanceMinor=45000, openingDate="2026-01-03")
    post("account/create", dict(account, institutionId=fx_id(1)), holder, 404)
    post("account/create", dict(account, onBudget=True), holder, 400)
    value = post("account/create", dict(account, institutionId=fx_id(7)), holder)
    assert value["balanceSource"] == "valuations" and value["balanceMinor"] == 45000
    assert post("account/listValuations", dict(accountId=value["id"]), holder)[0]["valueMinor"] == 45000
    post("transaction/create", dict(input=dict(accountId=value["id"], date="2026-01-04",
                                                amountMinor=1)), holder, 409)
    lines = post("ledger/listJournalLines", dict(journalId=fx_id(22)), holder)
    draft = dict(**scope, date="2026-01-03", lines=lines, source="manual")
    post("ledger/saveDraftJournal", dict(draft, lines=[dict(lines[0], fxRateDate="2026-01-05"),
                                                       lines[1]]), holder, 400)
    post("ledger/saveDraftJournal", dict(draft, lines=[dict(lines[0], fxRateSource="identity"),
                                                       lines[1]]), holder, 400)
    assert post("ledger/saveDraftJournal", draft, holder)["baseTotalMinor"] == 75
    print("Verified new implied transfer, institution and valuation account, and foreign ledger draft")


def historical_reads(client, owner, viewer, replayed=False):
    post = client.post
    scope = dict(entityId=BOOK)
    journal = "f0000000-0000-4000-8000-000000000008"
    invoice = dict(invoiceId=history_id(2))
    inbox = dict(**scope, receiptId=history_id(10))
    doc = dict(**scope, documentId=history_id(10))
    actor = "10000000-0000-4000-8000-000000000001"
    financial_history(client, owner, viewer, replayed)
    archive_history(client, owner, viewer)
    other = dict(entityId=BOOK[:-1] + "2")
    bike = dict(accountId=history_id(21))
    post("account/listValuations", bike, owner, 404)
    values = post("account/listValuations", bike, viewer)
    assert [v["valueMinor"] for v in values] == ([75000] if replayed else []) + [80000, 90000]
    for when, expected in [("2026-01-31", 90000), ("2026-02-01", 80000),
                           ("2026-03-31", 75000 if replayed else 80000)]:
        assert post("report/netWorth", dict(**other, asOf=when), viewer)["netWorthMinor"] == expected
    points = post("report/netWorthHistory", dict(**other, fromDate="2026-01-01",
                  toDate="2026-03-31", granularity="month"), viewer)["points"]
    assert [p["netWorthMinor"] for p in points] == [90000, 80000, 75000 if replayed else 80000]
    assert post("settings/get", {}, owner)["reportingCurrencyCode"] == ("USD" if replayed else "GBP")
    private = post("settings/get", {"userId": actor}, viewer)
    assert private["reportingCurrencyCode"] == "EUR" and private["privateGuide"] is True
    post("agent/chatComplete", dict(**scope, message="Private turn"), viewer, 501)
    assert client.model.calls.empty()
    events = post("ledger/listAuditEvents", scope, viewer)
    assert [e["action"] for e in events] == (["lockSet"] if replayed else []) + ["journalPosted"]
    assert all(e["actorId"] == actor for e in events)
    assert events[-1]["payloadJson"] == '{ "reference": "Opening" }'
    assert post("ledger/listAuditEvents", dict(**scope, before=events[-1]["createdAt"]), viewer) == []
    assert post("invoice/list", scope, viewer)["totals"] == [
        dict(currencyCode="GBP", outstandingMinor=9000, overdueMinor=9000, draftMinor=0)]
    assert post("invoice/expectedIncome", scope, viewer)[0]["amountMinor"] == 9000
    assert post("invoice/profile", scope, owner)["nextNumberPreview"] == "INV-0043"
    assert post("invoice/contacts", scope, owner)[0]["name"] == "Fixture Bakery Ltd"
    post("invoice/get", invoice, viewer, 403)
    detail = post("invoice/get", invoice, owner)
    assert detail["amountDueMinor"] == 9000 and detail["payments"][0]["amountMinor"] == 3000
    assert detail["taxSummary"][0]["taxMinor"] == 2000 and detail["lines"][0]["grossMinor"] == 12000
    assert detail["deliveries"][0]["kind"] == "markedSent" and "pdfPath" not in detail["invoice"]
    assert post("dataImport/list", scope, owner)[0]["userId"] == actor
    assert post("dataImport/get", dict(importId=history_id(8)), owner)["fileNames"] == ["cash.csv"]
    post("dataImport/list", scope, viewer, 403)
    assert post("notice/list", dict(**scope, includeClosed=True), owner)[0]["paidMinor"] == 500
    assert post("imagine/list", scope, owner)[0]["leftOverMonthlyMinor"] == 45000
    assert json.loads(post("tax/getProfile", scope, owner)["profileJson"])["jurisdiction"] == "GB"
    assert post("agent/listProposals", dict(**scope, pendingOnly=False), owner)[0]["status"] == "dismissed"
    assert post("agent/listProposals", dict(**scope, pendingOnly=False), viewer) == []
    assert post("transactionRule/findMatchingEnvelope", dict(payeeId=PAYEE), owner) == FOOD
    post("document/listLinks", doc, viewer, 403)
    links = post("document/listLinks", doc, owner)
    assert len(links) == (2 if replayed else 1) and any(l["amountMinor"] == 12345 for l in links if "amountMinor" in l)
    item, = post("receipt/listInbox", scope, viewer)
    assert item["linkCount"] == len(links) and item["title"] == ("Statement" if replayed else "Archive")
    assert post("receipt/listForJournal", dict(**scope, journalId=journal), owner)[0]["id"] == history_id(11)
    assert not set(item).intersection({"storagePath", "digest", "review"})
    post("receipt/getDownload", inbox, viewer, 404)
    post("receipt/getInboxDownload", dict(entityId=BOOK[:-1]+"2", receiptId=history_id(10)), viewer, 404)
    for number, method in [(11, "getDownload"), (10, "getInboxDownload")]:
        url = post("receipt/" + method, dict(**scope, receiptId=history_id(number)), viewer)
        assert url.startswith(client.origin + "/private_files?") and history_id(number) not in url
        with client.local.open(url, timeout=5) as response:
            assert response.read() == original(number)
            assert response.headers["Cache-Control"] == "private, no-store"
            assert response.headers["Content-Type"] == "application/pdf"
    print("Verified audit actors, invoices, imports, proposal privacy, document links and exact original bytes")
    return url


def historical_writes(client, db, owner, viewer):
    url = historical_reads(client, owner, viewer)
    post_foreign_split(client, owner, viewer)

    def refused():
        try:
            client.local.open(url, timeout=5)
        except HTTPError as error:
            assert error.code == 404
        else:
            raise AssertionError("download grant remained usable")

    db.execute("CREATE TEMP TABLE prior_members AS TABLE memberships; DELETE FROM memberships")
    refused()
    db.execute("INSERT INTO memberships TABLE prior_members")
    db.execute("UPDATE file_grants SET expires_unix=0")
    refused()
    post = client.post
    bike = dict(accountId=history_id(21))
    value = dict(**bike, valuationDate="2026-03-01", valueMinor=75000, note="Estimate")
    post("account/setValuation", value, owner, 404)
    post("account/setValuation", dict(**bike, valuationDate="2026-01-01", valueMinor=1), viewer, 409)
    post("transaction/create", dict(input=dict(**bike, date="2026-02-10", amountMinor=10)), viewer, 409)
    assert post("account/setValuation", value, viewer)["valueMinor"] == 75000
    assert post("account/get", bike, viewer)["balanceMinor"] == 75000
    assert post("settings/setReportingCurrency", dict(currencyCode="USD"), owner)["reportingCurrencyCode"] == "USD"
    doc = dict(entityId=BOOK, documentId=history_id(10))
    post("document/rename", dict(**doc, title="Forbidden"), viewer, 403)
    assert post("document/rename", dict(**doc, title="Statement"), owner)["title"] == "Statement"
    link = post("document/link", dict(**doc, accountId=CASH), owner)
    assert link["label"] == "Cash" and post("document/link", dict(**doc, accountId=CASH), owner) == link
    post("ledger/setLockDate", dict(entityId=BOOK, lockDate="2026-01-05"), viewer, 403)
    post("ledger/setLockDate", dict(entityId=BOOK, lockDate="2026-01-05"), owner)
    assert post("ledger/listAuditEvents", dict(entityId=BOOK, limit=1), owner)[0]["action"] == "lockSet"


def exercise(client, db):
    post = client.post
    owner, viewer = client.login(1), client.login(2)
    scope = dict(entityId=BOOK)
    historical_writes(client, db, owner, viewer)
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
                    description="Fixture food", payeeId=PAYEE)
    created = post("transaction/create", dict(input=movement), owner)["transaction"]
    assert created["lines"][0]["envelopeId"] == FOOD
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
    historical_reads(client, owner, viewer, replayed=True)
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
    additional_writes(client, owner, viewer)
    print("Verified balances, ledger, private project revision and isolation after re-importing the replayed physical tables")
