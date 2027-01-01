#!/usr/bin/env python3
"""GNOME input from stdin (move X Y, down, up, kd K, ku K) through Mutter's own interface."""
import sys
import time

from gi.repository import Gio, GLib

bus = Gio.bus_get_sync(Gio.BusType.SESSION)
NAME = "org.gnome.Mutter.RemoteDesktop"


def call(path, interface, method, args=None):
    return bus.call_sync(NAME, path, interface, method, args, None, 0, 5000, None)


session = call("/org/gnome/Mutter/RemoteDesktop", NAME, "CreateSession").unpack()[0]


def do(method, signature, *args):
    call(session, NAME + ".Session", method, GLib.Variant(signature, args))


call(session, NAME + ".Session", "Start")
print("mutter: input session started", flush=True)
for line in sys.stdin:
    word, *numbers = line.split()
    numbers = [int(n) for n in numbers]
    if word == "move":
        # only relative motion without a screen stream: to the top left corner, then out
        do("NotifyPointerMotionRelative", "(dd)", -9000.0, -9000.0)
        time.sleep(0.2)
        do("NotifyPointerMotionRelative", "(dd)", float(numbers[0]), float(numbers[1]))
    elif word in ("down", "up"):
        do("NotifyPointerButton", "(ib)", 272, word == "down")
    else:
        do("NotifyKeyboardKeycode", "(ub)", numbers[0], word == "kd")
