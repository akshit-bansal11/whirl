#!/usr/bin/env python3
"""A plain other program with a text field: `target.py <class> <prefix> [--password]`.

Writes what the field holds to <prefix>.text and every key it gets to <prefix>.keys."""
import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GLib, Gtk  # noqa: E402

name, prefix = sys.argv[1], sys.argv[2]
GLib.set_prgname(name)
Gdk.set_program_class(name)
window = Gtk.Window(title=name)
window.connect("destroy", Gtk.main_quit)
entry = Gtk.Entry()
entry.set_visibility("--password" not in sys.argv)


def write(suffix, mode, text):
    with open(f"{prefix}.{suffix}", mode, encoding="utf-8") as out:
        out.write(text)


def pressed(_widget, event):
    held = [
        word
        for word, mask in (("ctrl", Gdk.ModifierType.CONTROL_MASK), ("shift", Gdk.ModifierType.SHIFT_MASK))
        if event.state & mask
    ]
    write("keys", "a", "+".join(held + [(Gdk.keyval_name(event.keyval) or "").lower()]) + "\n")
    return False


entry.connect("changed", lambda *_: write("text", "w", entry.get_text()))
window.connect("key-press-event", pressed)
window.add(entry)
window.set_default_size(300, 80)
window.show_all()
entry.grab_focus()
write("text", "w", "")
write("keys", "w", "")
Gtk.main()
