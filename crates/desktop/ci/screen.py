#!/usr/bin/env python3
"""The whole screen of KWin or GNOME Shell into a PNG: `screen.py kwin|gnome FILE`."""
import os
import sys

from gi.repository import Gio, GLib

kind, path = sys.argv[1], sys.argv[2]
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
if kind == "gnome":
    bus.call_sync("org.gnome.Shell.Screenshot", "/org/gnome/Shell/Screenshot",
                  "org.gnome.Shell.Screenshot", "Screenshot",
                  GLib.Variant("(bbs)", (False, False, path)), None, 0, 5000, None)
else:
    import gi

    gi.require_version("GdkPixbuf", "2.0")
    from gi.repository import GdkPixbuf

    read, write = os.pipe()
    fds = Gio.UnixFDList.new()
    index = fds.append(write)
    os.close(write)
    reply, _ = bus.call_with_unix_fd_list_sync(
        "org.kde.KWin.ScreenShot2", "/org/kde/KWin/ScreenShot2", "org.kde.KWin.ScreenShot2",
        "CaptureArea", GLib.Variant("(iiuua{sv}h)", (0, 0, 1280, 800, {}, index)),
        None, 0, 5000, fds, None)
    del fds
    data = b""
    size = reply.unpack()[0]
    want = size["stride"] * size["height"]
    while len(data) < want:
        more = os.read(read, want - len(data))
        if not more:
            break
        data += more
    # BGRA as KWin gives it.
    pixels = bytearray(data)
    pixels[0::4], pixels[2::4] = pixels[2::4], pixels[0::4]
    GdkPixbuf.Pixbuf.new_from_bytes(
        GLib.Bytes.new(bytes(pixels)), GdkPixbuf.Colorspace.RGB, True, 8,
        size["width"], size["height"], size["stride"]).savev(path, "png", [], [])
