use super::*;

/// What the window shows of the panel.
pub(super) fn panel_items(items: Vec<Item>) -> Vec<Item> {
    items
        .into_iter()
        .map(|item| match item {
            Item::Label(label) if label == "Steps, drag to reorder" => {
                Item::Label("Steps, Option+Up or Down moves".into())
            }
            item => item,
        })
        .collect()
}

/// The places of the wheel, as a button each for the keyboard and a screen reader.
pub(super) fn row_items(rows: Vec<String>, selected: usize) -> Vec<Item> {
    rows.into_iter()
        .enumerate()
        .map(|(at, row)| Item::Button {
            cmd: Cmd::Wheel(at),
            text: row,
            enabled: true,
            checked: at == selected,
            style: Style::Nav(""),
        })
        .collect()
}

fn key_of(item: &Item) -> Key {
    let lines = match item {
        Item::Edit { lines, .. } => *lines,
        _ => 0,
    };
    (item.key(), lines)
}

fn make(win: &Win, column: usize, item: &Item) -> Obj {
    let target = &*win.target;
    match item {
        Item::Heading(_) => controls::label(Font::Heading, Ink::Plain),
        Item::Label(_) | Item::Hint(_) => controls::label(Font::Body, Ink::Quiet),
        Item::Error(_) => controls::label(Font::Body, Ink::Error),
        Item::Title { .. } | Item::Status { .. } => controls::label(Font::Body, Ink::Plain),
        Item::Edit { field, .. } if field.is_recorder() => controls::recorder(),
        Item::Edit { lines, .. } => controls::field(*lines, target),
        Item::Choice { .. } => controls::popup(target),
        Item::Steps { .. } => controls::steps(target),
        Item::Check { .. } => controls::button(Look::Check, target),
        Item::Button { style, .. } => {
            let look = match style {
                _ if column == ROWS => Look::Spot,
                Style::Nav(_) => Look::Row,
                Style::Icon => Look::Square,
                Style::Tile(_) if column == TRAY => Look::Tile,
                _ => Look::Push,
            };
            controls::button(look, target)
        }
        Item::Grid { .. } => controls::scroller().0,
        Item::Preview => controls::picture(),
        Item::Progress { .. } => controls::progress(),
    }
}

fn update(view: &AnyObject, item: &Item) {
    match item {
        Item::Heading(value) | Item::Hint(value) | Item::Error(value) => set_text(view, value),
        Item::Label(value) => set_text(view, value),
        Item::Title { name, size } => set_text(view, &format!("{name}  {size}")),
        Item::Status { text, error } => {
            set_text(view, text);
            controls::ink(view, if *error { Ink::Error } else { Ink::Plain });
        }
        // One that is typed in is left as it is, caret and composition and all.
        Item::Edit { value, .. } => {
            if !editing(view) {
                set_text(view, value);
            }
        }
        Item::Choice {
            names, selected, ..
        }
        | Item::Steps { names, selected } => controls::choices(view, names, *selected),
        // SAFETY: a check box.
        Item::Check { text, on, .. } => unsafe {
            let _: () = msg_send![view, setTitle: &*ns(text)];
            let _: () = msg_send![view, setState: isize::from(*on)];
        },
        // SAFETY: a button.
        Item::Button {
            text,
            enabled,
            checked,
            ..
        } => unsafe {
            let _: () = msg_send![view, setTitle: &*ns(text)];
            let _: () = msg_send![view, setEnabled: *enabled];
            let _: () = msg_send![view, setState: isize::from(*checked)];
        },
        // SAFETY: a progress indicator.
        Item::Progress { permille, .. } => unsafe {
            let _: () = msg_send![view, setDoubleValue: f64::from(*permille)];
        },
        Item::Grid { .. } | Item::Preview => {}
    }
}

/// Brings a column in line with `items`. A control of the same kind for the same thing stays, so
/// that the keyboard and what is typed stay with it.
pub(super) fn sync(win: &Win, at: usize, column: &mut Column, items: Vec<Item>) {
    let mut old: Vec<Option<(Key, Obj)>> = std::mem::take(&mut column.controls)
        .into_iter()
        .map(Some)
        .collect();
    let mut label = String::new();
    for (index, item) in items.iter().enumerate() {
        let key = key_of(item);
        let kept = old
            .iter_mut()
            .find(|slot| slot.as_ref().is_some_and(|(k, _)| *k == key))
            .and_then(Option::take);
        let view = match kept {
            Some((_, view)) => view,
            None => {
                let view = make(win, at, item);
                add(&column.document, &view);
                view
            }
        };
        update(&view, item);
        wheelview::decorate(win, at, &view, item);
        match item {
            Item::Label(value) => label = value.to_string(),
            Item::Heading(value) => label.clone_from(value),
            Item::Edit { .. } | Item::Choice { .. } | Item::Steps { .. } => {
                controls::name(&view, &label);
            }
            _ => {}
        }
        if !matches!(item, Item::Label(_) | Item::Heading(_) | Item::Hint(_)) {
            // SAFETY: labels have a tag as every control has.
            if unsafe { msg_send![&*view, respondsToSelector: sel!(setTag:)] } {
                let tag = at as isize * COLUMN + index as isize;
                // SAFETY: it takes one.
                unsafe {
                    let _: () = msg_send![&*view, setTag: tag];
                }
            }
        }
        column.controls.push((key, view));
    }
    for (_, view) in old.into_iter().flatten() {
        let first = first_responder(win);
        // The keyboard does not stay with what goes.
        if first == std::ptr::from_ref(&*view).cast_mut() {
            focus(win, None);
        }
        // SAFETY: a view of ours.
        unsafe {
            let _: () = msg_send![&*view, removeFromSuperview];
        }
    }
    column.items = items;
}

/// Places a column's controls inside `at`.
pub(super) fn arrange(column: &Column, kind: Kind, at: Rect, ruler: &Ruler) {
    let laid = layout::column(kind, &column.items, at.w, at.h, ruler);
    place(&column.scroll, at);
    place(
        &column.document,
        Rect {
            x: 0,
            y: 0,
            w: at.w,
            h: laid.height.max(at.h),
        },
    );
    // What has no place is not on screen. Each control is hidden or shown once: one that is
    // hidden even for a moment loses the keyboard.
    let mut shown = vec![false; column.controls.len()];
    for placed in &laid.places {
        let Some(((_, view), item)) = column
            .controls
            .get(placed.item)
            .zip(column.items.get(placed.item))
        else {
            continue;
        };
        let mut rect = placed.rect;
        match item {
            // The box and its words are one control here.
            // It is as wide as its words, as only they and the box take a click.
            Item::Check { text, .. } => {
                if !placed.beside {
                    continue;
                }
                rect.w = (ruler.text(Font::Body, text, 0).0 + 30).min(rect.w + rect.x - 10);
                rect.x = 10;
            }
            Item::Title { .. } if placed.beside => continue,
            Item::Title { .. } => rect.w = at.w - rect.x - 100,
            // The layout's height is that of an open list.
            Item::Choice { .. } => {
                rect.y += 2;
                rect.h = 26;
            }
            Item::Steps { .. } => rect.h = 26,
            // The rows of the sidebar start where their headings do.
            Item::Button { .. } if kind == Kind::Nav => {
                rect.x += 8;
                rect.w -= 8;
            }
            _ => {}
        }
        place(view, rect);
        shown[placed.item] = placed.shown;
    }
    for ((_, view), shown) in column.controls.iter().zip(shown) {
        hide(view, !shown);
    }
}
