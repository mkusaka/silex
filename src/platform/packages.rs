//! Start-menu application IDs are namespace items, not filesystem paths.
//! Accept only identities returned by a successful catalog scan.
use std::collections::HashSet;

const PREFIX: &str = "shell:AppsFolder\\";
type Row = (String, String, bool);
#[cfg(windows)]
static CURRENT: std::sync::RwLock<Vec<Row>> = std::sync::RwLock::new(Vec::new());

fn valid_id(id: &str) -> bool {
    let Some((family, app)) = id.split_once('!') else {
        return false;
    };
    let Some((package, publisher)) = family.rsplit_once('_') else {
        return false;
    };
    id.len() <= 255
        && [package, publisher, app].iter().all(|piece| {
            piece
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
                && piece
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        })
}

pub(super) fn valid(target: &str) -> bool {
    target.strip_prefix(PREFIX).is_some_and(valid_id)
}

fn decode(text: &str) -> Vec<Row> {
    let mut seen = HashSet::new();
    text.lines()
        .take(4096)
        .filter_map(|line| {
            let (id, name) = line.split_once('\t')?;
            let name = name.trim();
            if !valid_id(id)
                || name.is_empty()
                || name.len() > 1024
                || name.chars().any(char::is_control)
                || name
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|word| word.eq_ignore_ascii_case("uninstall"))
                || !seen.insert(id.to_ascii_lowercase())
            {
                return None;
            }
            Some((name.into(), format!("{PREFIX}{id}"), false))
        })
        .collect()
}

fn approved(rows: &[Row], target: &str) -> bool {
    valid(target) && rows.iter().any(|(_, id, _)| target == id)
}

#[cfg(windows)]
pub(super) fn known(target: &str) -> bool {
    CURRENT.read().is_ok_and(|rows| approved(&rows, target))
}

#[cfg(windows)]
fn query(script: &str, timeout: u64) -> Result<String, String> {
    use std::{os::windows::process::CommandExt, process::Command};
    let mut command = Command::new("powershell.exe");
    command
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(0x08000000);
    crate::native::execute_bounded::<1_048_576>(command, None, true, timeout)
}

#[cfg(windows)]
pub(super) fn catalog(refresh: bool) -> Vec<Row> {
    if refresh {
        let rows = query(include_str!("packages.ps1"), 5)
            .map(|text| decode(&text))
            .unwrap_or_default();
        if let Ok(mut current) = CURRENT.write() {
            current.clone_from(&rows);
            return rows;
        }
        return Vec::new();
    }
    CURRENT.read().map(|rows| rows.clone()).unwrap_or_default()
}

#[test]
fn packaged_ids_are_typed_and_cached_membership_is_required() {
    let rows = decode(
        "Demo_abc!App\tExample App\r\ndemo_abc!App\tSame package\nDemo_xyz!App\tExample App\nBad_foo!App\tUninstall Example\nBad_foo!App\tA\tB\n",
    );
    assert_eq!(rows.len(), 2);
    let first = format!("{PREFIX}Demo_abc!App");
    assert!(approved(&rows, &first));
    assert!(!approved(&rows, &format!("{PREFIX}Unknown_test!App")));
    assert!(valid(&format!("{PREFIX}Example.Widget_a123!App.1")));
    for bad in [
        "",
        "demo",
        "demo!app",
        "demo_!app",
        "_abc!app",
        "demo_abc!",
        "demo_abc!a!b",
        "demo_abc!args.exe /p",
        "demo_abc!cmd:",
        "demo_abc!app\n",
        "demo_abc!a\\b",
        "demo_abc!a,b",
    ] {
        assert!(!valid(&format!("{PREFIX}{bad}")));
    }
    let reloaded = decode("Demo_xyz!App\tOther\nNew_abc!App\tNew");
    assert!(!approved(&reloaded, &first));
    assert!(approved(&reloaded, &format!("{PREFIX}New_abc!App")));
}

#[cfg(windows)]
#[test]
fn script_handles_unicode_and_skips_injected_lines_without_reading_start_apps() {
    let script=include_str!("packages.ps1").replace("Get-StartApps",r#"@([pscustomobject]@{Name='Demo 例';AppID='Demo_abc!App'},[pscustomobject]@{Name="Bad`nDemo_bad!App`tBad";AppID='Bad_abc!App'})"#);
    assert!(!script.contains("Get-StartApps"));
    // Parallel CI can spend the live inventory budget just starting PowerShell.
    let raw = query(&script, 60).unwrap();
    assert_eq!(
        decode(&raw),
        vec![("Demo 例".into(), format!("{PREFIX}Demo_abc!App"), false)]
    );
}
