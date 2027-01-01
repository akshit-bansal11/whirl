//! Which program a launch was for, so that what a later step types goes to it and to no other
//! that happens to come to the front.

use std::sync::{Mutex, PoisonError};

/// What tells the launched program: the process group it was started in, or a name of its window
/// class or process. A program that hands over to a running copy of itself is known by name only.
#[derive(Debug, Default)]
struct Expected {
    group: Option<i32>,
    names: Vec<String>,
}

static LAST: Mutex<Expected> = Mutex::new(Expected {
    group: None,
    names: Vec::new(),
});

pub fn set(group: Option<i32>, names: Vec<String>) {
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Expected { group, names };
}

fn matches(expected: &Expected, names: &[String], group: Option<i32>) -> bool {
    (group.is_some() && group == expected.group)
        || names
            .iter()
            .any(|name| expected.names.contains(&name.to_lowercase()))
}

/// Whether the window with these names and of this process group is of the launched program.
pub fn is(names: &[String], group: Option<i32>) -> bool {
    matches(
        &LAST.lock().unwrap_or_else(PoisonError::into_inner),
        names,
        group,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_launched_program_counts() {
        let editor = Expected {
            group: Some(7),
            names: vec!["gedit".to_owned()],
        };
        let class = |name: &str| [name.to_owned()];
        assert!(matches(&editor, &class("Gedit"), Some(9)));
        assert!(matches(&editor, &class("other"), Some(7)));
        assert!(!matches(&editor, &class("Firefox"), Some(9)));
        assert!(!matches(&Expected::default(), &[], None));
    }
}
