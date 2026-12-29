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
        self.shot("failure")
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

    def press(self, node):
        """A real click in the middle of the node."""
        area = Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)
        run(
            "xdotool", "mousemove", "--window", self.window,
            str(area.x + area.width // 2), str(area.y + area.height // 2), "click", "1",
        )
        time.sleep(0.5)

    def type(self, node, text):
        """Real key presses, then a look at what the field holds."""
        self.press(node)
        run("xdotool", "type", "--delay", "40", text)
        time.sleep(1)
        held = Atspi.Text.get_character_count(node)
        if held != len(text):
            self.shot("failure")
            self.tree("failure")
            diagnose(self, node)
            raise SystemExit(f"FAIL: typed {len(text)} characters, the field holds {held}")


def diagnose(app, field):
    """Says where a click went, and what else can put text in the field."""
    def area(node):
        box = Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)
        return box.x, box.y, box.width, box.height

    def held():
        return Atspi.Text.get_text(field, 0, -1)

    label = app.find("Email", roles=("label",))
    print(f"field {area(field)}, its parent {area(field.get_parent())}, label {area(label)}")
    print(run("xdotool", "getmouselocation"), "|", run("xdotool", "getwindowgeometry", app.window))
    x, y, _, height = area(label)
    run("xdotool", "mousemove", "--window", app.window, str(x + 60), str(y + height + 25))
    time.sleep(0.3)
    run("xdotool", "mousedown", "1")
    time.sleep(0.1)
    run("xdotool", "mouseup", "1")
    time.sleep(0.5)
    run("xdotool", "type", "--delay", "40", "below-label")
    time.sleep(1)
    print(f"after a click below the label the field holds {held()!r}")
    app.shot("diagnose-click")
    for presses in range(1, 8):
        run("xdotool", "key", "Tab")
        time.sleep(0.3)
        run("xdotool", "type", "t")
        time.sleep(0.5)
        print(f"after {presses} Tab the field holds {held()!r}")
    app.shot("diagnose-tab")
    control = subprocess.run(
        [sys.executable, "-c", CONTROL], capture_output=True, text=True, timeout=30
    )
    print(f"a plain GTK entry holds {control.stdout.strip()!r} {control.stderr.strip()[-300:]}")


CONTROL = """
import subprocess, gi
gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Gtk
loop = GLib.MainLoop()
window, entry = Gtk.Window(title="control"), Gtk.Entry()
window.set_child(entry)
window.present()
def keys():
    entry.grab_focus()
    subprocess.Popen(["xdotool", "type", "--delay", "40", "control@example.com"])
def done():
    print(entry.get_text())
    loop.quit()
GLib.timeout_add(1500, keys)
GLib.timeout_add(4500, done)
loop.run()
"""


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
        app.type(fields[0], EMAIL)
        app.type(fields[1], "not-a-real-password")
        app.press(app.find("Sign in", roles=("push button", "button")))
        # Only the live server can say this. Without it the form says it
        # could not reach OpenBudget.
        app.wait("the server refused a made-up sign-in", lambda: app.says("do not match"))
        time.sleep(1)
        app.shot("3-answered")
        app.tree("3-answered")
        app.alive()
        print("PASS")
    except Exception:
        run("import", "-window", "root", f"{OUT}/failure.png")
        raise
    finally:
        app.process.terminate()


main()
