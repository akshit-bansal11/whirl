#!/usr/bin/env python3
"""The other programs of a desktop that the run needs, each a small stand-in.

  others.py grab <log> <keysym> [alt]   holds a global key, and writes down each press
  others.py secret <text>               owns the clipboard as a password manager does
  others.py offer <form>=<value>...     owns the clipboard with each of these forms
  others.py player <log>                a media player on the session bus
  others.py login <log>                 logind, on the bus DBUS_SYSTEM_BUS_ADDRESS names
  others.py portal <log> <file>         the desktop portal; its file chooser gives <file>
"""
import pathlib
import sys


def write(path, text):
    with open(path, "a", encoding="utf-8") as out:
        out.write(text + "\n")


def grab(log, keysym, *mods):
    from Xlib import X, XK, display

    XK.load_keysym_group("xf86")
    server = display.Display()
    root = server.screen().root
    code = server.keysym_to_keycode(XK.string_to_keysym(keysym))
    mask = X.Mod1Mask if mods else 0
    root.grab_key(code, mask, False, X.GrabModeAsync, X.GrabModeAsync)
    server.sync()
    write(log, f"holds {keysym} code={code}")
    while True:
        if server.next_event().type == X.KeyPress:
            write(log, "pressed")


def secret(text):
    offer(f"UTF8_STRING={text}", "x-kde-passwordManagerHint=secret")


def offer(*forms):
    from Xlib import X, display
    from Xlib.protocol import event

    server = display.Display()
    window = server.screen().root.create_window(0, 0, 1, 1, 0, X.CopyFromParent)
    atom = server.intern_atom
    clipboard, targets = atom("CLIPBOARD"), atom("TARGETS")
    held = {atom(name): value.encode() for name, value in (f.split("=", 1) for f in forms)}
    window.set_selection_owner(clipboard, X.CurrentTime)
    server.sync()
    while True:
        got = server.next_event()
        if got.type == X.SelectionClear:
            return
        if got.type != X.SelectionRequest:
            continue
        place = got.property
        if got.target == targets:
            got.requestor.change_property(place, atom("ATOM"), 32, [targets, *held])
        elif got.target in held:
            got.requestor.change_property(place, got.target, 8, held[got.target])
        else:
            place = X.NONE
        got.requestor.send_event(
            event.SelectionNotify(
                time=got.time,
                requestor=got.requestor,
                selection=got.selection,
                target=got.target,
                property=place,
            )
        )
        server.flush()


def serve(bus_type, name, objects):
    """Owns `name` and answers each of `objects`: (path, interface xml, handler)."""
    from gi.repository import Gio, GLib

    def acquired(bus, _name):
        for path, xml, handler in objects:
            for interface in Gio.DBusNodeInfo.new_for_xml(f"<node>{xml}</node>").interfaces:
                bus.register_object(path, interface, handler, handler.__dict__.get("get"), None)

    Gio.bus_own_name(bus_type, name, 0, acquired, None, None)
    GLib.MainLoop().run()


def player(log):
    from gi.repository import Gio, GLib

    methods = "".join(f'<method name="{m}"/>' for m in ("PlayPause", "Next", "Previous"))
    xml = (
        f'<interface name="org.mpris.MediaPlayer2.Player">{methods}'
        '<property name="PlaybackStatus" type="s" access="read"/></interface>'
    )

    def called(_bus, _sender, _path, _interface, method, _arguments, invocation):
        write(log, method)
        invocation.return_value(None)

    called.get = lambda *_: GLib.Variant("s", "Playing")
    serve(Gio.BusType.SESSION, "org.mpris.MediaPlayer2.stand_in", [("/org/mpris/MediaPlayer2", xml, called)])


def login(log):
    from gi.repository import Gio, GLib

    manager = '<interface name="org.freedesktop.login1.Manager">'
    for method in ("Suspend", "Reboot", "PowerOff"):
        manager += f'<method name="{method}"><arg type="b" direction="in"/></method>'
        manager += f'<method name="Can{method}"><arg type="s" direction="out"/></method>'
    manager += "</interface>"
    session = '<interface name="org.freedesktop.login1.Session"><method name="Lock"/></interface>'

    def called(_bus, _sender, _path, _interface, method, _arguments, invocation):
        write(log, method)
        invocation.return_value(GLib.Variant("(s)", ("yes",)) if method.startswith("Can") else None)

    serve(
        Gio.BusType.SYSTEM,
        "org.freedesktop.login1",
        [("/org/freedesktop/login1", manager, called), ("/org/freedesktop/login1/session/auto", session, called)],
    )


def portal(log, file):
    from gi.repository import Gio, GLib

    options = '<arg type="s" direction="in"/><arg type="a{sv}" direction="in"/>'
    handle = '<arg type="o" direction="out"/>'
    xml = (
        '<interface name="org.freedesktop.portal.Screenshot">'
        f'<method name="Screenshot">{options}{handle}</method></interface>'
        '<interface name="org.freedesktop.portal.FileChooser">'
        f'<method name="OpenFile"><arg type="s" direction="in"/>{options}{handle}</method>'
        '<property name="version" type="u" access="read"/></interface>'
    )

    xml += (
        '<interface name="org.freedesktop.portal.Settings"><method name="ReadOne">'
        '<arg type="s" direction="in"/><arg type="s" direction="in"/>'
        '<arg type="v" direction="out"/></method></interface>'
    )

    def called(bus, sender, _path, _interface, method, arguments, invocation):
        if method == "ReadOne":
            # 1 is dark and 2 is light, as the file beside the answer says.
            scheme = pathlib.Path(file + ".scheme")
            value = int(scheme.read_text()) if scheme.exists() else 0
            invocation.return_value(GLib.Variant("(v)", (GLib.Variant("u", value),)))
            return
        given = arguments.unpack()[-1]
        token = given.get("handle_token", "t")
        request = f"/org/freedesktop/portal/desktop/request/{sender[1:].replace('.', '_')}/{token}"
        write(log, f"{method} {sorted(given.items())}")
        invocation.return_value(GLib.Variant("(o)", (request,)))
        if method == "OpenFile":
            uris = GLib.Variant("as", [pathlib.Path(file).as_uri()])
            answer = GLib.Variant("(ua{sv})", (0, {"uris": uris}))
            bus.emit_signal(sender, request, "org.freedesktop.portal.Request", "Response", answer)

    called.get = lambda *_: GLib.Variant("u", 4)
    serve(Gio.BusType.SESSION, "org.freedesktop.portal.Desktop", [("/org/freedesktop/portal/desktop", xml, called)])


globals()[sys.argv[1]](*sys.argv[2:])
