//! Operate on one running GUI application selected from the local catalog.
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Hide,
    Restart,
    Quit,
    ForceQuit,
}
impl Operation {
    pub fn title(self) -> &'static str {
        match self {
            Self::Hide => "Hide",
            Self::Restart => "Restart",
            Self::Quit => "Quit",
            Self::ForceQuit => "Force Quit",
        }
    }
}
/// Query or update the installed bundle's login registration. Keep bounded
/// process execution private to the library and accept only the helper protocol.
#[cfg(target_os = "macos")]
pub fn login_item(bundle: &std::path::Path, arguments: &[&str]) -> Result<String, &'static str> {
    if !matches!(
        arguments,
        ["status"] | ["enable", "off"] | ["disable", "on" | "approval"]
    ) || std::env::current_exe().ok().as_deref()
        != Some(bundle.join("Contents/MacOS/silex").as_path())
    {
        return Err("Invalid login item request.");
    }
    let helper = bundle.join("Contents/MacOS/silex-login");
    if !helper.symlink_metadata().is_ok_and(|meta| meta.is_file())
        || helper.canonicalize().as_ref().ok() != Some(&helper)
    {
        return Err("This build has no bundled login service. Use Open Login Items.");
    }
    let mut command = std::process::Command::new(helper);
    command.args(arguments);
    super::execute_bounded::<64>(command, None, true, 5)
        .map_err(|_| "Could not verify registration. Refresh startup status or open Login Items.")
}

const MAC: &str = include_str!("application_mac.js");
const WINDOWS: &str = r#"
$ErrorActionPreference = 'Stop'
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($env:SILEX_SELECTED_LINK)
$target = $link.TargetPath
if ($target -notmatch '^[A-Za-z]:\\.+\.exe$' -or [IO.Path]::GetFileName($target) -in @('explorer.exe','silex.exe','taskmgr.exe','powershell.exe','cmd.exe','pwsh.exe','conhost.exe')) {throw 'Unsupported shortcut'}
$items = @(Get-Process -Name ([Management.Automation.WildcardPattern]::Escape([IO.Path]::GetFileNameWithoutExtension($target))) -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 -and $_.Path -eq $target -and $_.SessionId -eq [Diagnostics.Process]::GetCurrentProcess().SessionId })
if ($items.Count -ne 1) {throw 'Select one running application'}
$p = $items[0]
switch ($env:SILEX_SELECTED_OPERATION) {
 'Hide' {
   Add-Type 'using System; using System.Runtime.InteropServices; public static class SilexWindow { [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hwnd,int cmd); }'
   if (![SilexWindow]::ShowWindowAsync($p.MainWindowHandle,6)) { throw 'Minimize failed' }
 }
 'Quit' { if (!$p.CloseMainWindow()) { throw 'Quit refused' } }
 'Force Quit' { $p.Kill() }
 'Restart' {
    if (!$p.CloseMainWindow() -or !$p.WaitForExit(8000)) {throw 'Restart cancelled'}
    Start-Process -FilePath $target
 }
 default {throw 'Unknown option'}
}
"#;
fn command(os: &str, path: &str, op: Operation) -> Result<Command, String> {
    if path.chars().any(char::is_control) {
        return Err("Invalid application path".into());
    }
    match os {
        "macos" if path.starts_with('/') && path.ends_with(".app") => {
            let mut c = Command::new("/usr/bin/osascript");
            let (policy, _) = include_str!("quit_mac.js")
                .split_once("function run(argv)")
                .ok_or("Missing application policy")?;
            c.args([
                "-l",
                "JavaScript",
                "-e",
                &format!("{policy}\n{MAC}"),
                "--",
                path,
                op.title(),
            ]);
            Ok(c)
        }
        "windows"
            if path.as_bytes().get(1..3) == Some(b":\\")
                && path.to_ascii_lowercase().ends_with(".lnk") =>
        {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-NonInteractive", "-Command", WINDOWS])
                .env("SILEX_SELECTED_LINK", path)
                .env("SILEX_SELECTED_OPERATION", op.title());
            Ok(c)
        }
        _ => Err("No supported application selected".into()),
    }
}
pub fn apply(path: &str, op: Operation) -> Result<String, String> {
    let cmd = command(std::env::consts::OS, path, op)?;
    super::execute_bounded::<1024>(cmd, None, false, 12)?;
    Ok(format!("{} requested", op.title()))
}
#[test]
fn commands_keep_paths_out_of_scripts() {
    for op in [
        Operation::Hide,
        Operation::Restart,
        Operation::Quit,
        Operation::ForceQuit,
    ] {
        let app = "/Applications/Example ' Test.app";
        let mac = command("macos", app, op).unwrap();
        let args = mac.get_args().collect::<Vec<_>>();
        let script = args[3].to_str().unwrap();
        assert_eq!(script.matches("function run(argv)").count(), 1);
        assert!(script.contains("function restartApplication("));
        assert!(!script.contains(app));
        assert_eq!(args[5], app);
        assert_eq!(args[6], op.title());
        let windows = command("windows", r"C:\Menu\a'b.lnk", op).unwrap();
        assert!(
            windows
                .get_args()
                .all(|x| !x.to_string_lossy().contains("a'b"))
        );
        for bad in ["", "Some.app", "/tmp\nA.app", "https://example.org/a.app"] {
            assert!(command("macos", bad, op).is_err());
        }
        assert!(command("windows", r"C:\Menu\test.exe", op).is_err());
        assert!(command("linux", app, op).is_err());
    }
}
