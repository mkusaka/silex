use super::*;
#[test]
fn rows_deduplicate_and_retain_exactly_one_default() {
    let apps = parse(
        "0\tEditor.exe\tfs/Editor.exe/\nwrong\tName\tpath\n0\tViewer.app\tfs/Viewer.app\r\n1\tViewer.app\tfs/Viewer.app/\n1\tOther.lnk\toptional\n0\t\tbad",
    );
    assert_eq!(apps.len(), 3);
    assert_eq!(apps[0].name, "Viewer");
    assert!(apps[0].default);
    assert_eq!(apps[1].name, "Editor");
    assert!(!apps[2].default);
}
#[test]
fn exact_prefix_word_substring_filename_and_initials_have_stable_ranks() {
    let choices = Choices {
        demo: true,
        file: String::new(),
        apps: parse(
            "1\tDefault Code\tA\n0\tCode Studio\tB\n0\tTranscoder\tC\n0\tCode\tD\n0\tVisual Studio Code\tE\n0\tEditor\tcode.exe",
        ),
    };
    assert_eq!(choices.filter("  CODE "), [3, 1, 0, 4, 2, 5]);
    assert_eq!(choices.filter("vsc"), [4]);
    assert_eq!(choices.filter("stu vis"), [4]);
    assert_eq!(choices.filter("code studio"), [1, 4]);
    assert!(choices.filter("missing").is_empty());
    assert_eq!(choices.filter(""), [0, 1, 2, 3, 4, 5]);
}
#[test]
fn demo_never_reads_a_path_or_dispatches() {
    let demo = || Choices::discover("not a path".into(), true).unwrap();
    assert!(demo().open(99).is_err());
    assert!(demo().open(0).unwrap().starts_with("Demo"));
    assert!(Choices::discover("not a path".into(), false).is_err());
}

#[cfg(windows)]
#[test]
fn windows_bridge_compiles_and_invokes_synthetic_handlers_only() {
    let source = concat!(
        include_str!("windows.cs"),
        "\n",
        include_str!("windows_mock.cs")
    );
    let mut command = std::process::Command::new("powershell.exe");
    let script = include_str!("windows.ps1").replace(
        "[FileHandlers]::Run($env:SILEX_OPEN_FILE,$env:SILEX_OPEN_HANDLER)",
        "[MockFileHandlers]::Test()",
    );
    assert!(!script.contains("[FileHandlers]::Run"));
    command.args(["-NoProfile", "-NonInteractive", "-STA", "-Command", &script]);
    let result =
        crate::native::execute_bounded::<65536>(command, Some(source.as_bytes()), true, 30)
            .unwrap();
    assert_eq!(result, "ok");
}
