use super::*;

impl Win {
    /// The text of a selection, the clipboard or the primary one.
    pub(super) fn selected(&self, primary: bool) -> String {
        let x = x::get();
        let selection = if primary {
            AtomEnum::PRIMARY.into()
        } else {
            x.atoms.CLIPBOARD
        };
        // Asked of itself, this thread would wait for itself.
        if x.owner(selection) == self.window {
            let held = if primary { &self.primary } else { &self.copied };
            return held.clone();
        }
        let bytes = x.selection(selection, x.atoms.UTF8_STRING);
        String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned()
    }

    pub(super) fn paste(&mut self, primary: bool) {
        if self.edit().is_none() {
            return;
        }
        let text = self.selected(primary);
        if let Some((column, _)) = self.item()
            && !text.is_empty()
        {
            let act = self.widgets[column].text(&text);
            self.act(column, act);
        }
    }

    /// What is marked in a field is the primary selection, as Linux users expect.
    pub(super) fn own_primary(&mut self) {
        let marked = self.item().and_then(|(column, item)| {
            let field = self.widgets[column].field(item)?;
            let range = field.selection();
            (!range.is_empty()).then(|| field.text[range].to_owned())
        });
        if let Some(text) = marked
            && text != self.primary
        {
            self.primary = text;
            let _ =
                self.conn
                    .set_selection_owner(self.window, AtomEnum::PRIMARY.into(), CURRENT_TIME);
        }
    }

    /// By the wheel's connection, which keeps it after this window has gone. On Wayland there
    /// is no wheel window to own it and nobody reads that connection, so this one does.
    pub(super) fn copy(&mut self, text: String) {
        let x = x::get();
        let done = if x.wheel() == NONE {
            self.copied = text;
            self.conn
                .set_selection_owner(self.window, self.atoms.CLIPBOARD, CURRENT_TIME)
                .is_ok()
        } else {
            x.set_clipboard(&text).is_ok()
        };
        if !done {
            tracing::warn!("nothing copied");
        }
    }

    pub(super) fn give_selection(&self, e: &SelectionRequestEvent) {
        let a = &self.atoms;
        let property = if e.property == NONE {
            e.target
        } else {
            e.property
        };
        let held = if e.selection == a.CLIPBOARD {
            &self.copied
        } else {
            &self.primary
        };
        let text = [a.UTF8_STRING, a.TEXT_PLAIN, AtomEnum::STRING.into()];
        let given = if e.target == a.TARGETS {
            let all = [a.TARGETS, text[0], text[1], text[2]];
            self.conn
                .change_property32(
                    PropMode::REPLACE,
                    e.requestor,
                    property,
                    AtomEnum::ATOM,
                    &all,
                )
                .is_ok()
        } else if text.contains(&e.target) {
            self.conn
                .change_property8(
                    PropMode::REPLACE,
                    e.requestor,
                    property,
                    e.target,
                    held.as_bytes(),
                )
                .is_ok()
        } else {
            false
        };
        let note = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: e.time,
            requestor: e.requestor,
            selection: e.selection,
            target: e.target,
            property: if given { property } else { NONE },
        };
        let _ = self
            .conn
            .send_event(false, e.requestor, EventMask::NO_EVENT, note);
    }
}
