"""Exercise the release as a new user with disposable loopback services only."""
from email import message_from_bytes, policy
from pathlib import Path
from queue import Queue
import os
import re
import secrets
import shutil
import socket
import subprocess
import time
import urllib.request
from uuid import uuid4

from aiosmtpd.controller import Controller
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
HOST = "127.0.0.1"


class LocalMailbox:
    def __init__(self):
        self.codes = Queue()

    async def handle_DATA(self, server, session, envelope):
        message = message_from_bytes(envelope.content, policy=policy.default)
        body = message.get_body(preferencelist=("plain",)).get_content()
        if match := re.search(r"\w{4}-\w{4}", body):
            self.codes.put(match[0])
        return "250 OK"


def port():
    with socket.socket() as sock:
        sock.bind((HOST, 0))
        return sock.getsockname()[1]


def check(base, mailbox):
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(
            executable_path=shutil.which("chromium") or shutil.which("google-chrome"),
            headless=True,
            args=["--disable-background-networking"],
        )
        page = browser.new_page(
            viewport={"width": 1440, "height": 960},
            timezone_id="Europe/London",
            locale="en-GB",
            service_workers="block",
        )
        page.set_default_timeout(15000)
        page.route("**/*", lambda route: route.continue_()
                   if route.request.url.startswith(base + "/") else route.abort())
        errors = []
        page.on("pageerror", lambda error: errors.append(type(error).__name__))
        page.on("response", lambda r: errors.append((r.request.method, r.status))
                if r.status >= 400 else None)

        def visible(label, exact=True):
            return page.get_by_text(label, exact=exact).filter(visible=True).first

        def tap(label):
            visible(label).click()

        page.goto(base + "/register", wait_until="networkidle")
        page.locator("input[type=email]:visible").fill(f"fixture-{uuid4().hex}@example.com")
        tap("Send a code")
        visible("Continue").wait_for()
        page.locator("input:visible").first.fill(mailbox.codes.get(timeout=10))
        tap("Continue")
        page.locator("input[type=password]:visible").first.fill(secrets.token_urlsafe(24))
        tap("Create account")
        page.get_by_label("Budget name", exact=True).wait_for()
        tap("Continue")
        page.get_by_label("Balance right now", exact=True).fill("2500")
        tap("Continue")
        visible("Create budget with", exact=False).click()
        tap("Travel more")
        page.get_by_label("Name it", exact=True).fill("Coast trip")
        page.get_by_label("How many trips or countries").fill("2")
        page.get_by_label("What one trip costs", exact=False).fill("180")
        tap("Show what it takes")
        tap("Save this goal")
        visible("has its own envelope", exact=False).wait_for()
        tap("Not now, open my plan")
        visible("Coast trip").wait_for()
        tap("Current account")
        tap("Import")
        page.get_by_label("Paste CSV").fill(
            "Date,Description,Amount\n2026-12-07,Stationery,-12.10\n"
        )
        tap("Review import")
        tap("Import 1")
        visible("Imported 1 into Current account", exact=False).wait_for()
        tap("Done")
        visible("Stationery").wait_for()
        # The register, sidebar and subtotal must agree before and after refresh.
        for refresh in (False, True):
            if refresh:
                page.reload(wait_until="networkidle")
                visible("Stationery").wait_for()
            page.get_by_text("£2,487.90", exact=True).filter(visible=True).nth(3).wait_for()
        tap("More")
        tap("Project forecast")
        tap("New project")
        page.get_by_label("Project", exact=True).fill("Studio move")
        tap("Add milestone")
        page.get_by_label("Phase", exact=True).fill("Move")
        page.get_by_label("Item", exact=True).fill("Furniture")
        page.get_by_label("Amount", exact=True).fill("2500")
        tap("Compare")
        visible("Buffer shortfall").wait_for()
        visible("£12.10").wait_for()
        tap("Save draft")
        visible("Private draft · revision 1").wait_for()
        page.reload(wait_until="networkidle")
        tap("Open saved drafts")
        tap("Open Studio move · v1")
        visible("Private draft · revision 1").wait_for()
        visible("£12.10").wait_for()
        tap("Money Guide")
        page.locator("textarea:visible").first.fill("How much is ready to assign?")
        tap("Send")
        visible("This local summary", exact=False).wait_for()
        tap("Sign out")
        page.locator("input[type=email]:visible").wait_for()
        if errors:
            raise RuntimeError(errors)
        browser.close()


def main():
    db = os.environ["SYNTHETIC_DATABASE_URL"]
    if not re.fullmatch(r"postgres://synthetic@127\.0\.0\.1:[0-9]+/postgres\?sslmode=disable", db):
        raise ValueError("Expected the documented loopback synthetic database")
    mailbox = LocalMailbox()
    smtp_port = port()
    smtp = Controller(mailbox, hostname=HOST, port=smtp_port)
    smtp.start()
    try:
        address = f"{HOST}:{port()}"
        base = f"http://{address}"
        env = dict(DATABASE_URL=db, AUTH_ENCRYPTION_KEYS="test:" + secrets.token_urlsafe(32),
                   OPENBUDGET_SMTP_URL=f"smtp://{HOST}:{smtp_port}", OPENBUDGET_API_URL=base,
                   OPENBUDGET_MCP_PUBLIC_URL=base + "/mcp", LEPTOS_SITE_ADDR=address,
                   LEPTOS_SITE_ROOT=str(ROOT / "dist"))
        with subprocess.Popen([ROOT / "target/release/openbudget_kit"], env=env, cwd=ROOT) as app:
            try:
                opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
                for _ in range(100):
                    if app.poll() is not None:
                        raise RuntimeError("Release exited on startup")
                    try:
                        with opener.open(base + "/readyz", timeout=2) as response:
                            if response.status == 200:
                                break
                    except OSError:
                        time.sleep(0.1)
                else:
                    raise RuntimeError("Release did not become ready")
                check(base, mailbox)
            finally:
                app.terminate()
    finally:
        smtp.stop()
    print("Verified signup, budget, goal, CSV, balances, reload, project comparison and reopening, local guide and sign-out")


if __name__ == "__main__":
    main()
