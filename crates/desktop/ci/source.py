#!/usr/bin/env python3
"""A plain other program that lets the file named as its argument be dragged."""
import pathlib
import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk  # noqa: E402

URI = pathlib.Path(sys.argv[1]).as_uri()
window = Gtk.Window(title="source")
window.connect("destroy", Gtk.main_quit)
box = Gtk.EventBox()
box.add(Gtk.Label(label="drag me"))
box.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY)
box.drag_source_add_uri_targets()
box.connect("drag-begin", lambda *_: print("drag began", flush=True))
box.connect("drag-failed", lambda w, c, why: print(f"drag failed {why}", flush=True))
box.connect("drag-data-get", lambda widget, context, data, *_: data.set_uris([URI]))
window.add(box)
window.set_default_size(250, 250)
window.maximize()
window.show_all()
window.move(0, 0)
Gtk.main()
