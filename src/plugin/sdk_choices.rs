//! Exercise a Rust guest's list, selected action, detail and back navigation.
use super::{Event, Session, install};
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Home(PathBuf);
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "requires the compiled choices SDK example"]
fn sdk_choices_round_trip() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("sdk/target/wasm32-unknown-unknown/release/examples/choices.wasm");
    let root =
        std::env::temp_dir().join(format!("silex-sdk-choices-{}", getrandom::u64().unwrap()));
    fs::create_dir(&root).unwrap();
    let _home = Home(root.clone());
    let source = root.join("fixture");
    fs::create_dir(&source).unwrap();
    fs::copy(example, source.join("plugin.wasm")).unwrap();
    fs::write(
        source.join("switchblade.toml"),
        include_str!("../../sdk/choices/switchblade.toml"),
    )
    .unwrap();
    install(&root, &source).unwrap();
    let (mut session, view) = Session::open(&root, "ext:rust-choices/planets").unwrap();
    assert_eq!(view["view"], "list");
    assert_eq!(view["metadata"]["filter"], "host");
    assert_eq!(view["items"][1]["title"], "Venus");
    assert_eq!(view["items"][1]["actions"][0]["shortcut"], "Enter");
    assert_eq!(view["items"][1]["actions"][0]["id"], "inspect");
    assert_eq!(
        session.send(Event::Select("venus")).unwrap()["metadata"]["selected"],
        "venus"
    );
    assert_eq!(
        session.send(Event::Action("unknown", "venus")).unwrap()["view"],
        "list"
    );
    let shown = session.send(Event::Action("inspect", "venus")).unwrap();
    assert_eq!(shown["view"], "detail");
    assert_eq!(shown["metadata"]["title"], "Venus");
    assert_eq!(shown["metadata"]["attributes"][0]["value"], "2");
    assert_eq!(shown["metadata"]["back"], true);
    let back = session.send(Event::Back).unwrap();
    assert_eq!(back["view"], "list");
    assert_eq!(back["metadata"]["selected"], "venus");
    let layout = session.send(Event::Action("layout", "")).unwrap();
    assert_eq!(layout["view"], "form");
    assert_eq!(layout["metadata"]["submit"], "Apply");
    let mut field = layout["metadata"]["fields"][0].clone();
    assert_eq!(field["type"], "check");
    assert_eq!(field["value"], false);
    field["value"] = true.into();
    let changed = session.send(Event::Field(&field)).unwrap();
    assert_eq!(changed["metadata"]["fields"][0]["value"], true);
    let cancelled = session.send(Event::Back).unwrap();
    assert_eq!(cancelled["view"], "list");
    let layout = session.send(Event::Action("layout", "")).unwrap();
    assert_eq!(layout["metadata"]["fields"][0]["value"], false);
    let grid = session.send(Event::Submit(&[field])).unwrap();
    assert_eq!(grid["view"], "grid");
    assert_eq!(grid["metadata"]["columns"], 2);
    assert_eq!(grid["metadata"]["selected"], "venus");
    assert_eq!(grid["items"][1]["actions"][0]["id"], "inspect");
}

#[test]
#[ignore = "requires the compiled timer SDK example"]
fn sdk_timer_round_trip() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("sdk/target/wasm32-unknown-unknown/release/examples/timer.wasm");
    let root = std::env::temp_dir().join(format!("silex-sdk-timer-{}", getrandom::u64().unwrap()));
    fs::create_dir(&root).unwrap();
    let _home = Home(root.clone());
    let source = root.join("fixture");
    fs::create_dir(&source).unwrap();
    fs::copy(example, source.join("plugin.wasm")).unwrap();
    fs::write(
        source.join("switchblade.toml"),
        include_str!("../../sdk/timer/switchblade.toml"),
    )
    .unwrap();
    install(&root, &source).unwrap();

    let (mut session, initial) = Session::open(&root, "ext:rust-timer/paced").unwrap();
    assert_eq!(initial["metadata"]["title"], "Waiting");
    assert!(initial["metadata"]["wake_ms"].is_u64());
    for (expected, repeat) in [
        ("Counting", false),
        ("First tick", true),
        ("Resuming", true),
    ] {
        // Advance the deadline only. The guest still receives the real encoded
        // wake event, even when the machine is too busy for precise timeouts.
        let schedule = &mut session.store.data_mut().schedule;
        assert_eq!(schedule.timers.len(), 1);
        assert_eq!(schedule.timers[0].repeat, repeat);
        schedule.timers[0].due = 0;
        let next = session.send(Event::Wake).unwrap();
        assert_eq!(next["metadata"]["title"], expected);
        assert!(next["metadata"]["wake_ms"].is_u64());
    }
    let schedule = &mut session.store.data_mut().schedule;
    assert!(schedule.timers.is_empty());
    assert!(schedule.resume.is_some());
    schedule.resume = Some(0);
    let last = session.send(Event::Wake).unwrap();
    assert_eq!(last["metadata"]["title"], "Finished");
    assert!(last["metadata"]["wake_ms"].is_null());
    let remaining = last["metadata"]["attributes"][0]["value"]
        .as_str()
        .unwrap()
        .parse::<u64>()
        .unwrap();
    assert!((1..super::EVENT).contains(&remaining));
}
