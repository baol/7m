# Work on a model together in an open Blender window.
#
# Run once in the window (Scripting tab: Text > Open, then Run Script; or paste into the
# Python console:  exec(open("<this file>").read())  ). From then on Blender looks into
# a folder twice a second:
#
#   BRIDGE/inbox/NAME.py    a command file: run in the open session, as one undo step
#   BRIDGE/outbox/NAME.txt  what it printed, or the error
#   BRIDGE/outbox/NAME.png  the 3D view after it ran
#   BRIDGE/done/NAME.py     the command file, moved here once run
#
# A command file is plain Blender Python with `bpy` at hand; what it prints goes to its
# .txt. Ctrl+Z in the window undoes a command. A file named `stop` in the inbox ends the
# watching, and so does closing Blender.
#
# Every .py put in the inbox is run with the window's full rights: keep the folder on
# this machine and to yourself.
#
# BRIDGE is the folder in the environment variable M7_BLENDER_BRIDGE, or the one named
# below.

import contextlib
import io
import os
import traceback

import bpy

BRIDGE = os.environ.get("M7_BLENDER_BRIDGE") or os.path.expanduser("~/.7m-blender-bridge")
INBOX, OUTBOX, DONE = (os.path.join(BRIDGE, d) for d in ("inbox", "outbox", "done"))
PERIOD_S = 0.5

# Pictures still to take: (file, ticks to wait so the view has been redrawn).
_pictures = []


def _view():
    """The first 3D view of the first window: (window, area, region), or None."""
    for window in bpy.context.window_manager.windows:
        for area in window.screen.areas:
            if area.type == "VIEW_3D":
                for region in area.regions:
                    if region.type == "WINDOW":
                        return window, area, region
    return None


def _run(path):
    name = os.path.splitext(os.path.basename(path))[0]
    out = io.StringIO()
    view = _view()
    try:
        with open(path, encoding="utf-8") as f:
            code = compile(f.read(), path, "exec")
        with contextlib.redirect_stdout(out):
            if view:
                window, area, region = view
                with bpy.context.temp_override(window=window, area=area, region=region):
                    exec(code, {"bpy": bpy, "__name__": "__bridge__"})
                    bpy.ops.ed.undo_push(message="bridge: " + name)
            else:
                exec(code, {"bpy": bpy, "__name__": "__bridge__"})
        status = "ok"
    except Exception:
        out.write(traceback.format_exc())
        status = "error"
    with open(os.path.join(OUTBOX, name + ".txt"), "w", encoding="utf-8") as f:
        f.write(status + "\n" + out.getvalue())
    os.replace(path, os.path.join(DONE, os.path.basename(path)))
    if view:
        view[1].tag_redraw()
        _pictures.append([os.path.join(OUTBOX, name + ".png"), 2])


def _picture(path):
    view = _view()
    if not view:
        return
    window, area, region = view
    try:
        with bpy.context.temp_override(window=window, area=area, region=region):
            bpy.ops.screen.screenshot_area(filepath=path)
    except Exception:
        with open(path + ".txt", "w", encoding="utf-8") as f:
            f.write(traceback.format_exc())


def _tick():
    if os.path.exists(os.path.join(INBOX, "stop")):
        os.remove(os.path.join(INBOX, "stop"))
        print("bridge: stopped")
        return None
    for p in _pictures[:]:
        p[1] -= 1
        if p[1] <= 0:
            _pictures.remove(p)
            _picture(p[0])
    for name in sorted(os.listdir(INBOX)):
        if name.endswith(".py"):
            _run(os.path.join(INBOX, name))
    return PERIOD_S


def start():
    for d in (INBOX, OUTBOX, DONE):
        os.makedirs(d, exist_ok=True)
    if not bpy.app.timers.is_registered(_tick):
        bpy.app.timers.register(_tick, first_interval=PERIOD_S, persistent=True)
    print("bridge: watching", INBOX)


start()
