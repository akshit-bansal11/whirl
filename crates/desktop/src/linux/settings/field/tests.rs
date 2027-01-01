use super::*;

fn field(text: &str) -> TextField {
    TextField::new(text, 0, 1)
}

fn press(field: &mut TextField, key: Key) -> Edit {
    field.key(key, false, false)
}

fn ctrl(field: &mut TextField, key: Key) -> Edit {
    field.key(key, false, true)
}

fn shift(field: &mut TextField, key: Key) -> Edit {
    field.key(key, true, false)
}

#[test]
fn right_to_left_text_is_edited_in_its_own_order() {
    let mut f = field("שלום עולם");
    ctrl(&mut f, Key::Left);
    assert_eq!(&f.text[f.caret..], "עולם");
    press(&mut f, Key::Left);
    assert!(press(&mut f, Key::Backspace) == Edit::Changed);
    assert_eq!(f.text, "שלו עולם");
    press(&mut f, Key::Home);
    press(&mut f, Key::Right);
    assert_eq!(&f.text[..f.caret], "ש");
    assert!(f.insert("abc ") == Edit::Changed);
    assert_eq!(f.text, "שabc לו עולם");
}

#[test]
fn marks_and_emoji_go_one_code_point_at_a_time_and_never_apart_in_bytes() {
    // An e with a combining accent, and a family of three joined.
    let mut f = field("e\u{301}👨\u{200d}👩\u{200d}👧");
    assert!(press(&mut f, Key::Backspace) == Edit::Changed);
    assert_eq!(f.text, "e\u{301}👨\u{200d}👩\u{200d}");
    press(&mut f, Key::Home);
    press(&mut f, Key::Delete);
    assert!(f.text.starts_with('\u{301}'));
    // A click or a stored place inside a character goes to its start.
    let mut f = field("a👍b");
    f.place(3, false);
    assert_eq!(f.caret, 1);
    f.place(f.text.len(), true);
    assert_eq!(f.selection(), 1..f.text.len());
    f.set("é");
    assert_eq!((f.caret, f.anchor), (2, 0));
}

#[test]
fn the_limit_counts_characters_and_a_selection_makes_room() {
    let mut f = TextField::new("", 3, 1);
    assert!(f.insert("é👍אz") == Edit::Changed);
    assert_eq!(f.text, "é👍א");
    assert!(f.insert("x") == Edit::None);
    shift(&mut f, Key::Left);
    assert!(f.insert("xyz") == Edit::Changed);
    assert_eq!(f.text, "é👍x");
    // A value from a hand edit can be longer, and can only get shorter.
    f.set("abcdef");
    f.select_all();
    press(&mut f, Key::Right);
    assert!(f.insert("g") == Edit::None);
    assert!(press(&mut f, Key::Backspace) == Edit::Changed);
}

#[test]
fn selection_words_and_the_clipboard() {
    let mut f = field("one, two  three");
    f.key(Key::Left, true, true);
    assert!(ctrl(&mut f, Key::Letter('c')) == Edit::Copy("three".to_owned()));
    f.key(Key::Left, true, true);
    assert!(ctrl(&mut f, Key::Letter('x')) == Edit::Cut("two  three".to_owned()));
    assert_eq!(f.text, "one, ");
    assert!(ctrl(&mut f, Key::Letter('c')) == Edit::None);
    assert!(ctrl(&mut f, Key::Letter('x')) == Edit::None);
    assert!(ctrl(&mut f, Key::Letter('v')) == Edit::Paste);
    ctrl(&mut f, Key::Home);
    ctrl(&mut f, Key::Right);
    assert_eq!(f.caret, 3);
    ctrl(&mut f, Key::Right);
    assert_eq!(f.caret, 5);
    ctrl(&mut f, Key::Home);
    assert!(ctrl(&mut f, Key::Delete) == Edit::Changed);
    assert_eq!(f.text, ", ");
    ctrl(&mut f, Key::End);
    assert!(ctrl(&mut f, Key::Backspace) == Edit::Changed);
    assert_eq!(f.text, "");
    assert!(press(&mut f, Key::Backspace) == Edit::None);
    f.select_word(0);
    let mut f = field("say hello now");
    f.select_word(6);
    assert_eq!(&f.text[f.selection()], "hello");
    f.select_word(f.text.len());
    assert_eq!(&f.text[f.selection()], "now");
    // Left and Right end a selection at their own side.
    press(&mut f, Key::Left);
    assert_eq!(f.caret, 10);
    ctrl(&mut f, Key::Letter('a'));
    press(&mut f, Key::Right);
    assert_eq!(f.selection(), 13..13);
}

#[test]
fn one_line_takes_one_and_three_lines_take_them_all() {
    let mut f = field("");
    assert!(f.insert("a\tb\r\nc") == Edit::Changed);
    assert_eq!(f.text, "ab");
    assert!(press(&mut f, Key::Enter) == Edit::None);
    // Nothing to show does not take the selection away.
    f.select_all();
    assert!(f.insert("\u{7}") == Edit::None);
    assert_eq!(f.text, "ab");

    let mut f = TextField::new("long line\r\nab", 0, 3);
    assert_eq!(f.text, "long line\nab");
    assert!(press(&mut f, Key::Enter) == Edit::Changed);
    assert!(f.insert("third line") == Edit::Changed);
    press(&mut f, Key::Up);
    assert_eq!(&f.text[..f.caret], "long line\nab");
    press(&mut f, Key::Up);
    assert_eq!(&f.text[..f.caret], "lo");
    press(&mut f, Key::Up);
    assert_eq!(f.caret, 0);
    press(&mut f, Key::End);
    assert_eq!(&f.text[..f.caret], "long line");
    press(&mut f, Key::Down);
    press(&mut f, Key::Down);
    press(&mut f, Key::Down);
    assert_eq!(f.caret, f.text.len());
    press(&mut f, Key::Home);
    assert_eq!(&f.text[f.caret..], "third line");
    assert!(press(&mut f, Key::Escape) == Edit::None);
    for key in [Key::PageUp, Key::PageDown, Key::Space] {
        assert!(press(&mut f, key) == Edit::None);
    }
}
