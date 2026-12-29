"""Temporary: which click on a sign-in field is lost, and when?

Every case starts a fresh app, opens sign-in, does one thing to one field,
types, and reads the field back from a new look at the tree before anything
else is pressed. "Sign in" is never pressed, so nothing is sent.
"""

import subprocess
import sys
import time

from check_linux import OUT, Atspi, App, nodes, run

ENTRIES = ("text", "entry", "password text")


def fields(pid):
    return [node for node in nodes(pid) if node.get_role_name() in ENTRIES]


def look(pid, when):
    """Which node has focus, and which objects the two fields are."""
    focused = [
        f"{node.get_role_name()} {node.get_name()!r}"
        for node in nodes(pid)
        if node.get_state_set().contains(Atspi.StateType.FOCUSED)
    ]
    paths = [str(getattr(node, "path", "?")).rsplit("/", 1)[-1][-12:] for node in fields(pid)]
    print(f"    {when:<18} focus={focused} fields={paths}", flush=True)


def click(app, index, pid):
    app.press(fields(pid)[index])


def case(name, index, act):
    print(f"{name}", flush=True)
    app = App()
    pid = app.process.pid
    try:
        app.window = app.wait(
            "window",
            lambda: subprocess.run(
                ["xdotool", "search", "--onlyvisible", "--pid", str(pid), "--name", "OpenBudget"],
                capture_output=True, text=True,
            ).stdout.split(),
        )[0]
        entry = app.wait("welcome", lambda: app.find("I already have an account"))
        time.sleep(1)
        app.press(entry)
        app.wait("sign-in", lambda: app.says("Forgot your password?"))
        time.sleep(2)
        look(pid, "before")
        act(app, index, pid)
        look(pid, "before typing")
        run("xdotool", "type", "--delay", "40", "abcdef")
        time.sleep(1)
        look(pid, "after typing")
        held = [
            (Atspi.Text.get_character_count(node), Atspi.Text.get_text(node, 0, 99))
            for node in fields(pid)
        ]
        print(f"  RESULT {name}: email, password hold {held}", flush=True)
        run("import", "-window", "root", f"{OUT}/probe-{name}.png")
    finally:
        app.process.kill()
        app.process.wait()


def once(app, index, pid):
    click(app, index, pid)
    look(pid, "0.5s after click")


def twice(app, index, pid):
    once(app, index, pid)
    click(app, index, pid)
    look(pid, "0.5s after second")


def late(app, index, pid):
    time.sleep(5)
    once(app, index, pid)


def elsewhere_first(app, index, pid):
    """A click on the page's own words, which take no focus."""
    app.press(app.find("Welcome back."))
    look(pid, "after the page")
    once(app, index, pid)


def tab(app, index, pid):
    for _ in range(8):
        run("xdotool", "key", "Tab")
        time.sleep(0.4)
        states = fields(pid)[index].get_state_set()
        if states.contains(Atspi.StateType.FOCUSED):
            break


CONTROL = """
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Gtk
window = Gtk.Window(title="plain-control", default_width=400, default_height=200)
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
button, entry = Gtk.Button(label="first"), Gtk.Entry()
for child in (button, entry):
    child.set_vexpand(True)
    box.append(child)
window.set_child(box)
window.present()
button.grab_focus()
loop = GLib.MainLoop()
GLib.timeout_add(7000, lambda: (print(repr(entry.get_text()), flush=True), loop.quit()))
loop.run()
"""


def control():
    """The same single click on a plain GTK window's entry."""
    process = subprocess.Popen(
        [sys.executable, "-c", CONTROL], stdout=subprocess.PIPE, text=True
    )
    time.sleep(2.5)
    window = run("xdotool", "search", "--onlyvisible", "--name", "plain-control").split()[0]
    run("xdotool", "mousemove", "--window", window, "200", "150")
    time.sleep(0.3)
    run("xdotool", "mousedown", "1")
    time.sleep(0.1)
    run("xdotool", "mouseup", "1")
    time.sleep(0.5)
    run("xdotool", "type", "--delay", "40", "abcdef")
    print(f"  RESULT plain GTK entry, one click: {process.communicate()[0].strip()}", flush=True)


control()
for label, index in (("email", 0), ("password", 1)):
    case(f"{label}-one-click", index, once)
    case(f"{label}-two-clicks", index, twice)
    case(f"{label}-one-click-after-5s", index, late)
    case(f"{label}-page-then-one-click", index, elsewhere_first)
    case(f"{label}-tab", index, tab)
