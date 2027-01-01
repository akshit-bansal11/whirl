#!/usr/bin/env python3
"""The whole screen of GNOME Shell into a PNG: `screen.py FILE`."""
import sys

from gi.repository import Gio, GLib

bus = Gio.bus_get_sync(Gio.BusType.SESSION)
bus.call_sync("org.gnome.Shell.Screenshot", "/org/gnome/Shell/Screenshot",
              "org.gnome.Shell.Screenshot", "Screenshot",
              GLib.Variant("(bbs)", (False, False, sys.argv[1])), None, 0, 5000, None)
