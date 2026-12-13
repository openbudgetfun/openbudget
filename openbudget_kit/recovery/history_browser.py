"""Open a restored historical invoice and original in local Chromium."""
import argparse
from pathlib import Path
import shutil
import tempfile

from playwright.sync_api import sync_playwright

from rehearse import BOOK, audit_source, database, load, provision, script, setup
from release_check import application, archive_id, fx_id


def browse(client, index):
    address, password = client.enroll(index)
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(
            executable_path=shutil.which("chromium") or shutil.which("google-chrome"),
            headless=True, args=["--disable-background-networking"])
        context = browser.new_context(
            viewport={"width": 1440, "height": 960}, timezone_id="Europe/London",
            locale="en-GB", service_workers="block")
        context.route("**/*", lambda route: route.continue_()
                      if route.request.url.startswith(client.origin + "/") else route.abort())
        page = context.new_page()
        page.set_default_timeout(15000)
        errors = []
        page.on("pageerror", lambda e: errors.append(type(e).__name__))
        context.on("response", lambda r: errors.append(r.status) if r.status >= 400 else None)

        def label(text):
            return page.get_by_text(text, exact=True).filter(visible=True).first

        page.goto(client.origin + "/login", wait_until="networkidle")
        page.locator("input[type=email]:visible").fill(address)
        page.locator("input[type=password]:visible").fill(password)
        page.locator("input[type=password]:visible").press("Enter")
        if index == 2:
            # This member owns both a personal and a business book. Start
            # from the default personal plan and switch through the app.
            label("Bike").wait_for()
            label("Second book").click()
            label("International").click()
            label("JPY register").click()
            for refresh in (False, True):
                if refresh:
                    page.reload(wait_until="networkidle")
                for text in ("Foreign 12", "Foreign 13", "¥302", "¥150", "¥152", "Split · 2 categories"):
                    label(text).wait_for()
                assert fx_id(1) in page.url
                assert not label("Bike").is_visible()
            label("International").click()
            label("Historical assets").click()
            label("Saved portfolio").click()
            for refresh in (False, True):
                if refresh:
                    page.reload(wait_until="networkidle")
                for text in ("Archived wallet", "Example units", "Example stake", "Unpriced rewards"):
                    label(text).wait_for()
                assert archive_id(2) in page.url
                body = page.locator("body").inner_text()
                assert "14.35" in body and "12.35" in body and "staked" in body
                for text in ("Excluded asset", "fixture-address", "Read again", "Stop watching"):
                    assert text not in body
            print("Chromium verified the archived wallet, visible marks and disabled live actions across reload")
            assert not errors, errors
            browser.close()
            print("Chromium verified the budget switcher and restored JPY split, transfer and balance across reload")
            return
        label("Synthetic").wait_for()
        base = f"{client.origin}/budgets/{BOOK}/more/"
        page.goto(base + "invoices", wait_until="networkidle")
        label("£90.00").wait_for()
        assert not label("New invoice").is_visible()
        label("INV-0042").click()
        for text in ("Service", "£20.00", "Part payment", "Marked as sent on 1 Jan 2026"):
            label(text).wait_for()
        for text in ("Email to customer", "Record a payment", "Send payment reminders"):
            assert not label(text).is_visible()

        page.goto(base + "receipts", wait_until="networkidle")
        label("Archive").wait_for()
        with context.expect_event("request", predicate=lambda req:
                                  req.url.startswith(client.origin + "/private_files?")) as request:
            label("Open scan").click()
        assert request.value.method == "GET"
        assert not errors, errors
        browser.close()
    print("Chromium verified sign-in, historical invoice detail and the original download request")


def run(port):
    with tempfile.TemporaryDirectory() as folder:
        receipt = audit_source(port, Path(folder))
        with database(port) as (db, url), application(url) as client:
            setup(db, migrated=True)
            load(db, Path(folder), receipt)
            provision(db)
            db.execute(script("forward"))
            browse(client, 1)
            browse(client, 2)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--port", type=int, required=True)
    run(parser.parse_args().port)
