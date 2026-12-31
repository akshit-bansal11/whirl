#!/usr/bin/env python3
"""Stands in for a tray: owns the watcher's name and writes down who registers."""
import sys

from gi.repository import Gio, GLib

XML = """<node><interface name="org.kde.StatusNotifierWatcher">
<method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
</interface></node>"""


def called(_bus, _sender, _path, _interface, _method, arguments, invocation):
    with open(sys.argv[1], "w", encoding="utf-8") as out:
        out.write(arguments.unpack()[0])
    invocation.return_value(None)


def acquired(bus, _name):
    node = Gio.DBusNodeInfo.new_for_xml(XML)
    bus.register_object("/StatusNotifierWatcher", node.interfaces[0], called, None, None)


Gio.bus_own_name(Gio.BusType.SESSION, "org.kde.StatusNotifierWatcher", 0, acquired, None, None)
GLib.MainLoop().run()
