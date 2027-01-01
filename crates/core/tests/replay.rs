//! Replays what the TypeScript wheel returned before it was deleted: `tests/fixtures/ts/`.
//! Each file holds one JSON array per line. The inputs came from a fixed seed, and the functions
//! were `hit`, `childArc`, `outerLabel`, `sectorPath` and `step` of `src/wheel/`.

use serde_json::Value;
use whirl_core::geometry::{self, Arc, Hit, Ring};
use whirl_core::view::{ItemRef, Mode, Note, ViewItem, ViewSet, WheelModel, is_converter};
use whirl_core::wheel_state::{
    Event, Intent, Key, State, announcement, current, expires, hit_at, hub_text, item_name,
    note_of, outer_text, shown, step,
};

fn rows(file: &str) -> Vec<Value> {
    file.lines()
        .map(|line| serde_json::from_str(line).expect("a JSON line"))
        .collect()
}

fn text(v: &Value) -> &str {
    v.as_str().expect("text")
}

/// Angles and positions are recorded as text, so that no digit is lost on the way.
fn float(v: &Value) -> f64 {
    text(v).parse().expect("a number")
}

fn number(v: &Value) -> usize {
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .expect("a whole number")
}

/// Fails with how many differ and the first few of them.
fn report(bad: &[String], total: usize) {
    assert!(total > 0, "nothing was recorded");
    let first = &bad[..bad.len().min(12)];
    assert!(
        bad.is_empty(),
        "{} of {total} differ: {first:#?}",
        bad.len()
    );
}

fn hit_name(hit: Hit) -> String {
    match hit {
        Hit::Hub => "hub".to_owned(),
        Hit::Slot(i) => format!("slot{i}"),
        Hit::Child(i) => format!("child{i}"),
        Hit::Page(i) => format!("page{i}"),
        Hit::Outside => "outside".to_owned(),
        Hit::None => "none".to_owned(),
    }
}

fn parse_hit(name: &str) -> Hit {
    let index = |i: &str| i.parse().expect("an index");
    match name {
        "hub" => Hit::Hub,
        "outside" => Hit::Outside,
        "none" => Hit::None,
        _ => match name.strip_prefix("slot") {
            Some(i) => Hit::Slot(index(i)),
            None => Hit::Child(index(name.strip_prefix("child").expect("a hit"))),
        },
    }
}

#[test]
fn hit_matches_the_recording() {
    let rows = rows(include_str!("fixtures/ts/hit.jsonl"));
    let mut bad = Vec::new();
    for row in &rows {
        let x: f32 = text(&row[0]).parse().expect("x");
        let y: f32 = text(&row[1]).parse().expect("y");
        let ring = row[3].as_u64().map(|_| Ring {
            slot: number(&row[3]),
            count: number(&row[4]),
        });
        let got = hit_name(geometry::hit(x, y, number(&row[2]), ring));
        if got != text(&row[5]) {
            bad.push(format!("{row} got {got}"));
        }
    }
    report(&bad, rows.len());
}

#[test]
fn child_arc_matches_the_recording() {
    let rows = rows(include_str!("fixtures/ts/child_arc.jsonl"));
    let mut bad = Vec::new();
    for row in &rows {
        let arc = geometry::child_arc(number(&row[0]), number(&row[1]), number(&row[2]));
        if (arc.width, arc.start) != (float(&row[3]), float(&row[4])) {
            bad.push(format!("{row} got {arc:?}"));
        }
    }
    report(&bad, rows.len());
}

#[test]
fn outer_label_matches_the_recording() {
    let rows = rows(include_str!("fixtures/ts/outer_label.jsonl"));
    let mut bad = Vec::new();
    let mut total = 0;
    for row in &rows {
        for (chars, expected) in (1..).zip(row[2].as_array().expect("labels")) {
            total += 1;
            let at = geometry::outer_label(float(&row[0]), float(&row[1]), chars);
            let got = format!(
                "{} {} {} {} {}",
                at.x, at.icon_y, at.text_top, at.text_y, at.font
            );
            if got != text(expected) {
                bad.push(format!(
                    "{} {} {chars}: {expected} got {got}",
                    row[0], row[1]
                ));
            }
        }
    }
    report(&bad, total);
}

#[test]
fn sector_matches_the_recording() {
    let rows = rows(include_str!("fixtures/ts/sector.jsonl"));
    let mut bad = Vec::new();
    for row in &rows {
        let [r0, r1, a0, a1, gap] = [0, 1, 2, 3, 4].map(|i| float(&row[i]));
        let drawn = geometry::sector(r0, r1, a0, a1, gap);
        let at = |(x, y): (f64, f64)| format!("{x},{y}");
        let arc = |a: Arc, sweep: u8| {
            let large = u8::from(a.large);
            format!("A{0} {0} 0 {large} {sweep} {1}", a.r, at(a.end))
        };
        let body = format!(
            "M{}{}L{}{}Z",
            at(drawn.outer.start),
            arc(drawn.outer, 1),
            at(drawn.inner.start),
            arc(drawn.inner, 0)
        );
        let rim = format!("M{}{}", at(drawn.rim.start), arc(drawn.rim, 1));
        if body != text(&row[5]) || rim != text(&row[6]) {
            bad.push(format!("{row} got {body} {rim}"));
        }
    }
    report(&bad, rows.len());
}

fn view_item(v: &Value) -> ViewItem {
    ViewItem {
        label: text(&v["label"]).to_owned(),
        icon: text(&v["icon"]).to_owned(),
        hold: v["hold"] == true,
        lazy: v["lazy"] == true,
        children: v["children"].as_array().map(|c| view_items(c)),
        default_child: v["defaultChild"]
            .as_u64()
            .and_then(|n| u8::try_from(n).ok()),
        direct: false,
        detail: v["detail"].as_str().map(str::to_owned),
        off: None,
    }
}

fn view_items(v: &[Value]) -> Vec<ViewItem> {
    v.iter().map(view_item).collect()
}

/// The recording has the old install wheel. It was titled as a converter wheel is, so it is one
/// here, under a page id the recording never uses; `observe` writes the old name back.
fn converter_id(id: &str) -> String {
    if id == "install" { "tools" } else { id }.to_owned()
}

fn wheel_model(v: &Value) -> WheelModel {
    let sets = v["sets"].as_array().expect("sets").iter().map(|s| ViewSet {
        id: converter_id(text(&s["id"])),
        name: text(&s["name"]).to_owned(),
        slots: s["slots"]
            .as_array()
            .expect("slots")
            .iter()
            .map(|i| (!i.is_null()).then(|| view_item(i)))
            .collect(),
    });
    WheelModel {
        session: 1,
        mode: if v["mode"] == "drag" {
            Mode::Drag
        } else {
            Mode::Hotkey
        },
        title: text(&v["title"]).to_owned(),
        waiting: v["waiting"] == true,
        sets: sets.collect(),
        active_set: u8::try_from(number(&v["activeSet"])).expect("a set"),
        note: v["note"]["text"]
            .as_str()
            .map(|t| Note { text: t.to_owned() }),
        loading: None,
    }
}

/// The key the window sends for the page's `KeyboardEvent.key`.
fn page_key(name: &str) -> Key {
    match name {
        "Escape" => Key::Escape,
        "Enter" => Key::Enter,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Backspace" => Key::Backspace,
        _ => Key::Char(name.chars().next().expect("a key")),
    }
}

/// The event of a row: its kind, its arguments, and last the hash of what was seen after it.
fn event(state: &State, args: &[Value], models: &[Value]) -> Event {
    // A pointer event is a named hit, or a point that both sides hit-test.
    let hit = || match args {
        [_, name] => parse_hit(text(name)),
        // The recording was made before page dots: a dot was then part of the middle.
        _ => match hit_at(state, number(&args[1]) as f32, number(&args[2]) as f32) {
            Hit::Page(_) => Hit::Hub,
            hit => hit,
        },
    };
    match text(&args[0]) {
        "model" => Event::Model(wheel_model(&models[number(&args[1])])),
        "closed" => Event::Closed,
        "hover" => Event::Hover(hit()),
        "press" => Event::Press(hit()),
        "drop" => Event::Drop(hit()),
        "dwell" => Event::Dwell(number(&args[1])),
        "release" => Event::Release,
        // The page ignored a key outside the basic plane; here it is typed (`wheel_state.rs` tests
        // that). A release changes nothing, so the rest of the recording still holds.
        "key" if text(&args[1]).chars().any(|c| c.len_utf16() > 1) => {
            Event::Keyup(page_key(text(&args[1])))
        }
        "key" => Event::Key {
            key: page_key(text(&args[1])),
            repeat: args[2] == true,
        },
        "keyup" => Event::Keyup(page_key(text(&args[1]))),
        "spin" => Event::Spin(args[1].as_f64().expect("a delta") as f32),
        "progress" => Event::Progress(args[1].as_f64().expect("a fraction") as f32),
        "expire" => Event::Expire,
        "children" => {
            // The items are the first ones of a model's first set.
            let items = models[number(&args[4])]["sets"][0]["slots"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|i| !i.is_null())
                .take(number(&args[5]))
                .map(view_item)
                .collect();
            Event::Children {
                session: u32::try_from(number(&args[1])).expect("a session"),
                item_ref: ItemRef {
                    set: text(&args[2]).to_owned(),
                    slot: u8::try_from(number(&args[3])).expect("a slot"),
                    child: None,
                    sub: None,
                },
                items,
            }
        }
        other => panic!("unknown event {other}"),
    }
}

/// Escape used to take one step back; now it closes. The recording is replayed with the events
/// that still take that step.
fn old_escape(mut state: State) -> (State, Intent) {
    let press = |key| Event::Key { key, repeat: false };
    if state.holding.is_some() {
        return step(state, Event::Release);
    }
    if state.progress.is_none() {
        if note_of(&state).is_some() {
            return step(state, Event::Press(Hit::Hub));
        }
        if !state.dropped {
            if !state.query.is_empty() {
                while state.query.chars().count() > 1 {
                    state = step(state, press(Key::Backspace)).0;
                }
                return step(state, press(Key::Backspace));
            }
            if state.ring.is_some() {
                return step(state, press(Key::Down));
            }
        }
    }
    step(state, press(Key::Escape))
}

/// A search now reaches the third level of every wheel and lists up to ten matches. The
/// recording has neither, so a sequence is compared up to the first such list.
fn past_the_recording(state: &State) -> bool {
    let found = shown(state);
    if state.query.is_empty() {
        return false;
    }
    let needle = state.query.to_lowercase();
    // The recording found a child that has options; its options are searched in its place now.
    let passed_over = state
        .model
        .iter()
        .flat_map(|m| &m.sets)
        .filter(|set| !is_converter(&set.id))
        .flat_map(|set| set.slots.iter().flatten())
        .flat_map(|slot| slot.children.iter().flatten())
        .any(|child| child.children.is_some() && child.label.to_lowercase().contains(&needle));
    passed_over
        || found.len() > 8
        || found
            .iter()
            .flatten()
            .any(|s| s.item_ref.sub.is_some() && !is_converter(&s.item_ref.set))
}

/// 9 and 0 used to start a search; now they pick the ninth and the tenth place. The recording is
/// replayed with what those keys did then.
fn old_digit(mut state: State, digit: char, repeat: bool) -> (State, Intent) {
    let typed = state.query.is_empty()
        && state.model.is_some()
        && state.holding.is_none()
        && state.progress.is_none()
        && note_of(&state).is_none();
    if !typed {
        let key = Key::Char(digit);
        return step(state, Event::Key { key, repeat });
    }
    state.query = digit.to_string();
    (state.on, state.ring, state.sub, state.kid) = (None, None, None, None);
    (state, Intent::None)
}

/// The same line `record.mjs` built from the TypeScript state.
fn observe(state: &State, intent: &Intent) -> String {
    fn num<T: ToString>(v: Option<T>) -> String {
        v.map_or_else(|| "-".to_owned(), |v| v.to_string())
    }
    let name = |r: Option<&ItemRef>| {
        r.map_or_else(
            || "-".to_owned(),
            |r| {
                let set = if r.set == "tools" { "install" } else { &r.set };
                format!("{set}.{}.{}", r.slot, num(r.child))
            },
        )
    };
    let (kind, of) = match intent {
        Intent::None => ("none", None),
        Intent::Activate(r) => ("activate", Some(r)),
        Intent::Hold(r) => ("hold", Some(r)),
        Intent::CancelHold => ("cancelHold", None),
        Intent::CancelConvert => ("cancelConvert", None),
        Intent::Close => ("close", None),
        Intent::LetGo => ("letGo", None),
    };
    let items: Vec<String> = shown(state)
        .iter()
        .map(|s| {
            s.as_ref().map_or_else(
                || "-".to_owned(),
                |s| {
                    let named = name(Some(&s.item_ref));
                    format!("{named}={}={}", outer_text(s.item), item_name(s.item))
                },
            )
        })
        .collect();
    let sets: Vec<String> = state
        .model
        .iter()
        .flat_map(|m| &m.sets)
        .map(|set| {
            let counts: Vec<String> = set
                .slots
                .iter()
                .map(|i| num(i.as_ref().and_then(|i| i.children.as_ref().map(Vec::len))))
                .collect();
            counts.join(",")
        })
        .collect();
    let [top, middle, mut low] = hub_text(state);
    // The recording was made before page dots replaced these hub lines.
    if let Some(model) = state.model.as_ref().filter(|m| m.sets.len() > 1)
        && state.query.is_empty()
        && state.progress.is_none()
        && model.loading.is_none()
        && !model.waiting
        && current(state).is_none()
    {
        if middle == "Empty wheel" {
            low = "Scroll for more".to_owned();
        } else if low.is_empty() {
            low = if !model.sets.iter().all(|s| is_converter(&s.id)) {
                format!("set {} of {}", state.set + 1, model.sets.len())
            } else if model.mode == Mode::Drag && !state.dropped && !state.taken {
                "Drop here for more".to_owned()
            } else {
                "Scroll for more".to_owned()
            };
        }
    }
    [
        state.set.to_string(),
        num(state.on),
        num(state.ring),
        num(state.kid),
        state.query.clone(),
        name(state.holding.as_ref()),
        state.dismissed.to_string(),
        num(state.progress),
        state.dropped.to_string(),
        kind.to_owned(),
        name(of),
        items.join(";"),
        name(current(state).as_ref().map(|s| &s.item_ref)),
        note_of(state).map_or_else(|| "-".to_owned(), |n| n.text.clone()),
        expires(state).to_string(),
        top,
        middle,
        low,
        announcement(state).unwrap_or_default(),
        sets.join(";"),
    ]
    .join("|")
}

/// 32-bit FNV-1a, as in `record.mjs`.
fn fnv(text: &str) -> u64 {
    u64::from(text.bytes().fold(0x811c_9dc5_u32, |n, byte| {
        (n ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    }))
}

#[test]
fn step_matches_the_recording() {
    let models = rows(include_str!("fixtures/ts/models.jsonl"));
    let sequences = rows(include_str!("fixtures/ts/step.jsonl"));
    let mut bad = Vec::new();
    let mut total = 0;
    let mut left_out = 0;
    for (q, sequence) in sequences.iter().enumerate() {
        let mut state = State::default();
        let steps = sequence.as_array().expect("a sequence");
        total += steps.len();
        for (i, row) in steps.iter().enumerate() {
            let (hash, args) = row
                .as_array()
                .and_then(|row| row.split_last())
                .expect("a step");
            let (next, intent) = match event(&state, args, &models) {
                Event::Key {
                    key: Key::Escape, ..
                } => old_escape(state.clone()),
                Event::Key {
                    key: Key::Char(digit @ ('9' | '0')),
                    repeat,
                } => old_digit(state.clone(), digit, repeat),
                event => step(state.clone(), event),
            };
            state = next;
            if past_the_recording(&state) {
                left_out += steps.len() - i;
                break;
            }
            let seen = observe(&state, &intent);
            if hash.as_u64() != Some(fnv(&seen)) {
                // What follows a difference differs too.
                bad.push(format!("sequence {q} step {i} {row} got {seen}"));
                break;
            }
        }
    }
    assert!(left_out * 2 < total, "{left_out} of {total} left out");
    report(&bad, total);
    println!("{} steps match, {left_out} left out", total - left_out);
}
