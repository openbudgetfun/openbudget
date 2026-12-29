"""Temporary: which part of a sign-in field takes a click?

Clicks down the drawn height of the email field, moving focus away before
each, then does the same to a plain GTK entry with and without the padding
the app gives its fields. "Sign in" is never pressed, so nothing is sent.
"""

import subprocess
import sys
import time

from check_linux import OUT, Atspi, App, nodes, run

CONTROL = """
import subprocess, sys, gi
gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Graphene, Gtk
padding = sys.argv[1]
css = Gtk.CssProvider()
css.load_from_data("entry { border: 0; min-height: 20px; padding: %spx 0; }" % padding, -1)
window = Gtk.Window(title="plain-control", default_width=400, default_height=200)
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
button, entry = Gtk.Button(label="first"), Gtk.Entry(valign=Gtk.Align.START)
entry.get_style_context().add_provider(css, 900)
if padding == "0":
    entry.set_size_request(-1, 44)
box.append(button)
box.append(entry)
window.set_child(box)
window.present()
loop = GLib.MainLoop()
found, steps = [], list(range(2, 44, 4))
def click():
    if not steps:
        print("height", entry.get_height(), " ".join(found), flush=True)
        loop.quit()
        return False
    y = steps.pop(0)
    button.grab_focus()
    _, point = entry.compute_point(window, Graphene.Point().init(150, y))
    name = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "plain-control"],
                          capture_output=True, text=True).stdout.split()[0]
    subprocess.Popen("xdotool mousemove --window %s %d %d; sleep 0.1; xdotool mousedown 1; "
                     "sleep 0.1; xdotool mouseup 1" % (name, point.x, point.y), shell=True)
    def read():
        found.append("%d:%s" % (y, "yes" if entry.has_focus() or entry.get_delegate().has_focus() else "no"))
        click()
        return False
    GLib.timeout_add(700, read)
    return False
GLib.timeout_add(1500, click)
loop.run()
"""


def control(padding):
    done = subprocess.run(
        [sys.executable, "-c", CONTROL, padding], capture_output=True, text=True, timeout=60
    )
    print(f"RESULT plain GTK entry, padding {padding}: {done.stdout.strip()} {done.stderr[-400:]}", flush=True)


def fields(app):
    return [
        node for node in nodes(app.process.pid)
        if node.get_role_name() in ("text", "entry", "password text")
    ]


def focused(node):
    return node.get_state_set().contains(Atspi.StateType.FOCUSED)


def sweep(app, index, other):
    x, y, width, height = app.box(fields(app)[index])
    found = []
    for step in range(2, height, 4):
        app.click(*app.middle(fields(app)[other]))
        away = focused(fields(app)[other]) and not focused(fields(app)[index])
        app.click(x + width // 2, y + step)
        hit = "yes" if focused(fields(app)[index]) else "no"
        found.append(f"{step}:{hit}{'' if away else '?'}")
    print(f"RESULT app field {index}, drawn {(x, y, width, height)}: {' '.join(found)}", flush=True)


control("0")
control("12")
app = App()
try:
    app.window = app.wait(
        "window",
        lambda: subprocess.run(
            ["xdotool", "search", "--onlyvisible", "--pid", str(app.process.pid), "--name", "OpenBudget"],
            capture_output=True, text=True,
        ).stdout.split(),
    )[0]
    entry = app.wait("welcome", lambda: app.find("I already have an account"))
    time.sleep(1)
    app.press(entry)
    app.wait("sign-in", lambda: app.says("Forgot your password?"))
    time.sleep(2)
    sweep(app, 0, 1)
    sweep(app, 1, 0)
    run("import", "-window", "root", f"{OUT}/probe-sweep.png")
finally:
    app.process.kill()
    app.process.wait()
