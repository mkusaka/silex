use silex::{Launcher, search::Profile};

#[test]
fn reorder_persists_both_directions_and_rolls_back_failed_writes() {
    let dir = std::env::temp_dir().join(format!("silex-reorder-{}", getrandom::u64().unwrap()));
    std::fs::create_dir(&dir).unwrap();
    let mut app = Launcher::new(dir.clone(), true);
    app.demo = false;
    app.profile = Profile::default();
    for id in ["app:C", "app:B", "app:A"] {
        app.pin(id, true).unwrap();
    }
    app.move_pin("app:A", "app:C").unwrap();
    let read = || {
        Profile::from_tsv(
            "",
            &std::fs::read_to_string(dir.join("config/overrides.tsv")).unwrap(),
        )
    };
    assert_eq!(read().pins(), ["app:B", "app:C", "app:A"]);
    app.move_pin("app:A", "app:B").unwrap();
    assert_eq!(read().pins(), ["app:A", "app:B", "app:C"]);
    assert!(app.move_pin("app:A", "app:missing").is_err());
    assert!(app.move_pin("app:missing", "app:C").is_err());
    app.home = dir.join("config/overrides.tsv");
    assert!(app.move_pin("app:B", "app:A").is_err());
    assert_eq!(app.profile.pins(), read().pins());
    std::fs::remove_dir_all(dir).unwrap();
}
