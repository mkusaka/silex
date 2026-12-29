//! Check the public command map without opening a display or running any helper.
use silex::{media, native, windows};
use std::collections::BTreeSet;

#[test]
fn registered_actions_have_one_row_and_the_correct_review_gate() {
    let expected: BTreeSet<_> = native::COMMANDS
        .iter()
        .chain(media::COMMANDS)
        .map(|&(key, _)| key)
        .chain(windows::COMMANDS.iter().copied())
        .collect();
    let mut documented = BTreeSet::new();
    let table = include_str!("../docs/platform.md")
        .split_once("### Registered actions")
        .unwrap()
        .1
        .split_once("### Other platform-dependent surfaces")
        .unwrap()
        .0;
    for row in table.lines().filter(|line| line.starts_with("| `")) {
        let cells: Vec<_> = row.trim_matches('|').split('|').map(str::trim).collect();
        assert_eq!(cells.len(), 5, "{row}");
        assert!(cells[1..4].iter().all(|cell| !cell.is_empty()), "{row}");
        for id in cells[0].split_whitespace() {
            let id = id.trim_matches('`');
            assert!(documented.insert(id), "duplicate command {id}");
            assert_eq!(
                cells[4],
                if native::requires_confirmation(id) {
                    "Confirm"
                } else {
                    "Direct"
                },
                "{id}"
            );
        }
    }
    assert_eq!(documented, expected);
}
