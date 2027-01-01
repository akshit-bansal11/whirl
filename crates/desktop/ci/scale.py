#!/usr/bin/env python3
"""Sets the scale of GNOME's first screen, the nearest it offers, and prints it."""
import sys

from gi.repository import Gio, GLib

bus = Gio.bus_get_sync(Gio.BusType.SESSION)
NAME = "org.gnome.Mutter.DisplayConfig"


def call(method, args=None):
    return bus.call_sync(NAME, "/org/gnome/Mutter/DisplayConfig", NAME, method, args,
                         None, 0, 5000, None).unpack()


wanted = float(sys.argv[1])
serial, monitors, logical, _ = call("GetCurrentState")
screens, x = [], 0
for number, ((connector, *_), modes, _) in enumerate(monitors):
    mode = next(m for m in modes if m[6].get("is-current"))
    scale = min(mode[5], key=lambda s: abs(s - wanted)) if number == 0 else 1.0
    if number == 0:
        print(scale)
    screens.append((x, 0, scale, 0, number == 0, [(connector, mode[0], {})]))
    x += round(mode[1] / scale)
call("ApplyMonitorsConfig",
     GLib.Variant("(uua(iiduba(ssa{sv}))a{sv})", (serial, 1, screens, {})))
