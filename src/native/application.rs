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
const MAC: &str = r#"
ObjC.import('AppKit');
function run(argv) {
 const apps = $.NSWorkspace.sharedWorkspace.runningApplications;
 const matches = [];
 for(let i=0;i<apps.count;i++){
   const a=apps.objectAtIndex(i);
   if(a.activationPolicy!==0 || !a.bundleURL) continue;
   const path=ObjC.unwrap(a.bundleURL.path);
   if(path===argv[0]) matches.push(a);
 }
 if(matches.length!==1) throw Error("Select a single running application");
 const app=matches[0], id=ObjC.unwrap(app.bundleIdentifier);
 if(!id || id==='com.apple.finder' || ObjC.unwrap(app.localizedName).toLowerCase()==='silex') throw Error("Protected application");
 const url=app.bundleURL;
 if(argv[1]==='Hide'){ if(!app.hide) throw Error("Cannot hide"); return; }
 if(!(argv[1]==='Force Quit'?app.forceTerminate:app.terminate)) throw Error("Quit refused");
 if(argv[1]==='Restart'){
    for(let i=0;i<80 && !app.terminated;i++) $.NSThread.sleepForTimeInterval(0.1);
    if(!app.terminated || !$.NSWorkspace.sharedWorkspace.openURL(url)) throw Error("Restart cancelled");
 }
}
"#;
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
            c.args(["-l", "JavaScript", "-e", MAC, "--", path, op.title()]);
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
