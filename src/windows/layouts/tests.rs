use super::*;
#[test]
fn snapshot_and_named_profile_preserve_relative_geometry_only() {
    let mut state = Layouts::demo();
    assert_eq!(state.windows().len(), 3);
    assert_eq!(state.skipped(), 1);
    assert_eq!(state.suggest(), "Terminal + Safari + 1");
    assert_eq!(
        state.capture_summary(),
        "Terminal, Safari, Notes · 1 display"
    );
    state.save("Desk").unwrap();
    assert!(state.save(" DESK ").is_err());
    assert!(state.source.starts_with("SWITCHBLADE_WIN_LAYOUTS_V1\nL\tDesk\t1\nS\tcom.apple.Terminal\tTerminal\t0\t0\t0\t0\t5000\t10000\n"));
    for private in ["2001", "2002", "Music", "WFRAME", "PRIMARY"] {
        assert!(!state.source.contains(private));
    }
    assert_eq!(store::decode(&state.source).unwrap(), state.saved);
    assert!(
        store::decode("SWITCHBLADE_WIN_LAYOUTS_V1\nL\tA\t1\nS\tb\tB\t0\t1\t0\t0\t1\t1\n").is_err()
    );
    assert_eq!(state.preview(0).unwrap().unchanged, 3);
    state.snapshot.screens[0].w *= 2;
    assert_eq!(state.preview(0).unwrap().changes[0].target.w, 1440);
    state
        .snapshot
        .screens
        .push(Rect::checked([-1440, 0, 1440, 900]).unwrap());
    assert!(state.preview(0).is_err());
    state.remove(0).unwrap();
    assert!(state.names().is_empty());
}
#[test]
fn pairing_and_restore_use_actual_positions_and_reject_drift() {
    let mut state = Layouts::demo();
    let before = state.snapshot.clone();
    assert!(state.pair(0, 0, 0).is_err());
    assert!(state.pair(0, 3, 0).is_err());
    let split = state.pair(0, 2, 12).unwrap();
    assert_eq!(split.changes[0].source.wid, 103);
    assert_eq!(
        split.changes[1].target,
        Rect::checked([12, 37, 702, 781]).unwrap()
    );
    state.execute(&split).unwrap();
    let saved = state.snapshot.clone();
    state.snapshot.windows[0].frame.x += 9;
    assert!(state.restore().is_err());
    state.snapshot = saved;
    let undo = state.restore().unwrap();
    state.execute(&undo).unwrap();
    assert_eq!(state.snapshot, before);
    assert!(!state.can_restore());
}
#[test]
fn ordinal_is_independent_of_focus_and_ambiguous_bundles_are_rejected() {
    let mut state = Layouts::demo();
    let extra = "\nWFRAME\t91\t2001\tcom.apple.Terminal\tTerminal\t100\t50\t700\t500\t60";
    let raw = format!("{DEMO}{extra}");
    state.snapshot = Snapshot::parse(&raw).unwrap();
    state.save("Desk").unwrap();
    assert_eq!(state.saved[0].slots[0].ordinal, 1);
    state.snapshot.windows.reverse();
    assert_eq!(state.preview(0).unwrap().unchanged, 4);
    for altered in [
        raw.replace("91\t2001", "91\t2002"),
        raw.replace("91\t2001", "101\t2001"),
        format!("{raw}\nWAMBIG\tcom.apple.Terminal"),
    ] {
        state.snapshot = Snapshot::parse(&altered).unwrap();
        assert!(state.preview(0).is_err());
        assert_eq!(state.windows().len(), 2);
    }
}

#[test]
fn saved_profile_requires_unchanged_snapshot_and_review_is_session_bound() {
    let dir = std::env::temp_dir().join(format!("silex-layouts-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut state = Layouts::demo();
    let mut other = Layouts::demo();
    let review = state.pair(0, 1, 8).unwrap();
    assert!(other.execute(&review).is_err());
    state.config = Some(dir.clone());
    state.save("Desk").unwrap();
    let path = dir.join("window-layouts.tsv");
    let disk = std::fs::read_to_string(&path).unwrap();
    assert!(valid_profile(&disk));
    let external = format!("{disk}# edited elsewhere\n");
    std::fs::write(&path, &external).unwrap();
    assert!(state.remove(0).is_err());
    assert_eq!(std::fs::read_to_string(path).unwrap(), external);
    assert_eq!(state.names(), ["Desk"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn name_cap_duplicate_checks_and_rescaling_across_signed_displays() {
    let mut state = Layouts::demo();
    assert!(state.save(" \n ").is_err());
    assert!(state.save(&"🍏".repeat(13)).is_err());
    for i in 0..16 {
        assert!(state.save(&format!("Desk {i}")).is_ok());
    }
    assert!(state.save("One more").is_err());
    let display = Rect::checked([-1600, -500, 1600, 900]).unwrap();
    for r in [
        display,
        Rect::checked([-1600, -500, 800, 450]).unwrap(),
        Rect::checked([-800, -50, 800, 450]).unwrap(),
    ] {
        assert_eq!(absolute(relative(r, display), display), r);
    }
    let clipped = relative(Rect::checked([-1900, -510, 1100, 910]).unwrap(), display);
    assert_eq!(clipped, Rect::checked([0, 0, 5000, 10000]).unwrap());
}

#[test]
fn capture_labels_and_suffixes_respect_utf8_limits_and_skip_minimized_windows() {
    let mut state = Layouts::demo();
    let mut sample = state.snapshot.windows[0].clone();
    for index in 4..=7 {
        sample.wid += 100;
        sample.pid += 100;
        sample.app = format!("App {index}");
        sample.bundle = format!("org.example.app{index}");
        state.snapshot.windows.push(sample.clone());
    }
    assert_eq!(
        state.capture_summary(),
        "Terminal, Safari, Notes, App 4 +3 · 1 display"
    );
    state.snapshot.windows[0].app = "X".repeat(60);
    state.save(&"X".repeat(48)).unwrap();
    assert_eq!(state.suggest(), format!("{} 2", "X".repeat(45)));
    state.snapshot.windows[0].app = "語".repeat(31);
    let name = state.suggest();
    assert_eq!(name.len(), 48);
    state.save(&name).unwrap();
    assert_eq!(state.suggest(), format!("{} 2", "語".repeat(15)));
}
