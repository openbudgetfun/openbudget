"""Drives the Linux app through its accessibility tree and real pointer and
key events, keeping a screenshot of each screen.

usage: check_linux.py <executable> <output folder>
"""

import subprocess
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

EXECUTABLE, OUT = sys.argv[1:3]
EMAIL = "desktop-check@example.com"
STARTED = time.monotonic()


def run(*command):
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout.strip()


def nodes(app_pid):
    """Every accessible under the app, depth first."""
    desktop = Atspi.get_desktop(0)
    stack = [
        application
        for application in (
            desktop.get_child_at_index(i) for i in range(desktop.get_child_count())
        )
        if application and application.get_process_id() == app_pid
    ]
    while stack:
        node = stack.pop()
        yield node
        try:
            children = [node.get_child_at_index(i) for i in range(node.get_child_count())]
        except GLib.Error:
            continue
        stack.extend(child for child in reversed(children) if child)


def words(node):
    """What a screen reader would say for a node: its name, then its text."""
    said = []
    try:
        said = [node.get_name() or "", node.get_description() or ""]
        if "Text" in node.get_interfaces():
            said.append(Atspi.Text.get_text(node, 0, -1) or "")
    except GLib.Error:
        pass
    return " ".join(part for part in said if part)


class App:
    def __init__(self):
        self.log = open(f"{OUT}/app.log", "w")
        self.process = subprocess.Popen(
            [EXECUTABLE], stdout=self.log, stderr=subprocess.STDOUT
        )
        self.window = None

    def alive(self):
        if self.process.poll() is not None:
            raise SystemExit(f"FAIL: the app exited with {self.process.returncode}")

    def wait(self, what, find, seconds=60):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            self.alive()
            try:
                found = find()
            except GLib.Error:
                found = None
            if found:
                print(f"{time.monotonic() - STARTED:6.1f}s {what}", flush=True)
                return found
            time.sleep(0.5)
        run("import", "-window", "root", f"{OUT}/failure.png")
        self.tree("failure")
        raise SystemExit(f"FAIL: waited {seconds}s for {what}")

    def find(self, text, roles=()):
        for node in nodes(self.process.pid):
            if text in words(node) and (not roles or node.get_role_name() in roles):
                return node
        return None

    def says(self, text):
        return any(text in words(node) for node in nodes(self.process.pid))

    def tree(self, name):
        with open(f"{OUT}/{name}.tree.txt", "w") as file:
            for node in nodes(self.process.pid):
                file.write(f"{node.get_role_name()}: {words(node)!r}\n")

    def shot(self, name):
        path = f"{OUT}/{name}.png"
        run("import", "-window", "root", path)
        colours = int(run("identify", "-format", "%k", path))
        print(f"        {name}.png has {colours} colours", flush=True)
        # A window that drew nothing is a title bar over one flat colour.
        if colours < 200:
            raise SystemExit(f"FAIL: {name}.png looks blank ({colours} colours)")

    def box(self, field):
        """Where a field is drawn. GTK reports the field itself shifted down by
        its padding, so this asks for the element around it, which it fills."""
        area = Atspi.Component.get_extents(field.get_parent(), Atspi.CoordType.WINDOW)
        return area.x, area.y, area.width, area.height

    def middle(self, field):
        x, y, width, height = self.box(field)
        return x + width // 2, y + height // 2

    def click(self, x, y):
        run("xdotool", "mousemove", "--window", self.window, str(x), str(y))
        time.sleep(0.2)
        run("xdotool", "mousedown", "1")
        time.sleep(0.1)
        run("xdotool", "mouseup", "1")
        time.sleep(0.5)

    def press(self, node):
        area = Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)
        self.click(area.x + area.width // 2, area.y + area.height // 2)

    def type(self, field, text):
        self.click(*self.middle(field))
        run("xdotool", "type", "--delay", "40", text)
        time.sleep(0.5)

    def deaf_edges(self, field):
        """The edges of a field that ignore a click 6 pixels inside them."""
        x, y, width, height = self.box(field)
        deaf = []
        for edge, inside in (("top", 6), ("bottom", height - 6)):
            self.click(x + width // 2, y + inside)
            if not field.get_state_set().contains(Atspi.StateType.FOCUSED):
                deaf.append(edge)
        return deaf


def main():
    app = App()
    try:
        window = app.wait(
            "the window opened",
            lambda: subprocess.run(
                ["xdotool", "search", "--onlyvisible", "--name", "OpenBudget"],
                capture_output=True, text=True,
            ).stdout.split(),
        )
        app.window = window[0]
        entry = app.wait("the welcome drew", lambda: app.find("I already have an account"))
        time.sleep(2)
        app.shot("1-welcome")
        app.tree("1-welcome")

        app.press(entry)
        app.wait("a press opened sign-in", lambda: app.says("Forgot your password?"))
        # Drawn only from the server's own list, which needs no account.
        app.wait("the server answered", lambda: app.says("Continue with Google"))
        time.sleep(2)
        app.shot("2-sign-in")
        app.tree("2-sign-in")
        if app.says("This session lasts until you close OpenBudget."):
            raise SystemExit("FAIL: the app cannot keep a sign-in (secure-store)")

        fields = [
            node for node in nodes(app.process.pid)
            if node.get_role_name() in ("text", "entry", "password text")
        ]
        if len(fields) < 2:
            raise SystemExit(f"FAIL: expected two fields, found {len(fields)}")
        deaf = app.deaf_edges(fields[0])
        with open(f"{OUT}/results.txt", "w") as results:
            saw = f"A click near the {' and '.join(deaf)} of a field is ignored." if deaf else ""
            results.write(f"field-edges\t{'fault' if deaf else 'ok'}\t{saw}\n")
        # An email and no password: the form refuses that itself, so nothing
        # is ever sent. It would ask for the email had the typing been lost.
        app.type(fields[0], EMAIL)
        app.press(app.find("Sign in", roles=("push button", "button")))
        app.wait("the email was typed", lambda: app.says("Enter your password."))
        app.type(fields[1], "never sent")
        app.wait("the password was typed", lambda: not app.says("Enter your password."))
        time.sleep(1)
        app.shot("3-typed")
        app.tree("3-typed")
        app.alive()
        print("PASS")
    except Exception:
        run("import", "-window", "root", f"{OUT}/failure.png")
        raise
    finally:
        app.process.terminate()


main()
