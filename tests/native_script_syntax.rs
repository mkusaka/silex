//! Compile embedded desktop helpers without running their entry points.
//! The behavior mocks use synthetic hosts. These checks catch syntax that
//! Node accepts but JavaScript for Automation rejects and PowerShell 5 drift.
#![cfg(feature = "desktop")]

#[cfg(windows)]
#[test]
fn windows_powershell_parses_embedded_helpers_without_invoking_them() {
    // Run a single parser process. Read the actual scripts as UTF-8 data.
    let parser = r#"
$ErrorActionPreference = 'Stop'
function Check-Syntax([string]$label, [string]$source) {
    $tokens = $null
    $issues = $null
    [void][System.Management.Automation.Language.Parser]::ParseInput(
        $source, [ref]$tokens, [ref]$issues)
    if ($issues.Count -ne 0) {
        throw "$label line $($issues[0].Extent.StartLineNumber) $($issues[0].ErrorId)"
    }
}
foreach ($path in @('agenda/contacts.ps1','agenda/open_contact.ps1',
    'agenda/outlook.ps1','agenda/create.ps1','shell_prefs/tray.ps1')) {
    Check-Syntax $path ([IO.File]::ReadAllText($path))
}
$session = [IO.File]::ReadAllText('media/session.ps1')
Check-Syntax 'media/session.ps1' $session
Check-Syntax 'media/snapshot.ps1' ($session + "`n" + [IO.File]::ReadAllText('media/snapshot.ps1'))
[Console]::WriteLine('parsed')
"#;
    let output = std::process::Command::new("powershell.exe")
        .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"))
        .args(["-NoProfile", "-NonInteractive", "-Command", parser])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "parsed");
}

#[cfg(target_os = "macos")]
#[test]
fn jxa_helpers_compile_without_loading_apps_or_running_scripts() {
    use std::{fs, path::PathBuf, process::Command};
    struct Directory(PathBuf);
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let path = std::env::temp_dir().join(format!("silex-jxa-{}", getrandom::u64().unwrap()));
    fs::create_dir(&path).unwrap();
    let directory = Directory(path);
    let quit = include_str!("../src/native/quit_mac.js");
    let policy = quit.split_once("function run(argv)").unwrap().0;
    let front = format!("{policy}\n{}", include_str!("../src/native/front_mac.js"));
    let selected = format!(
        "{policy}\n{}",
        include_str!("../src/native/application_mac.js")
    );
    let contacts = include_str!("../src/agenda/contacts.js");
    let open = format!(
        "{contacts}\n{}",
        include_str!("../src/agenda/open_contact.js")
    );
    for (name, script) in [
        ("contacts", contacts),
        ("open-contact", open.as_str()),
        ("calendar", include_str!("../src/agenda/calendar.js")),
        ("create", include_str!("../src/agenda/create.js")),
        ("player", include_str!("../src/media/player.js")),
        ("snapshot", include_str!("../src/media/snapshot.js")),
        ("quit", quit),
        ("front", front.as_str()),
        ("selected", selected.as_str()),
        ("eject", include_str!("../src/native/eject.js")),
        (
            "notifications",
            include_str!("../src/native/notifications.js"),
        ),
        (
            "bluetooth",
            include_str!("../src/native/devices/bluetooth.js"),
        ),
        ("dialog", include_str!("../src/native/open_dialog/probe.js")),
        ("open-with", include_str!("../src/native/open_with/mac.js")),
        ("platform", include_str!("../src/platform/macos.js")),
        ("trash", include_str!("../src/system/storage_trash.js")),
        ("active", include_str!("../src/windows/active.js")),
        ("layout", include_str!("../src/windows/layouts/mac.js")),
    ] {
        let output = Command::new("/usr/bin/osacompile")
            .current_dir(&directory.0)
            .args([
                "-l",
                "JavaScript",
                "-o",
                &format!("{name}.scpt"),
                "-e",
                script,
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
