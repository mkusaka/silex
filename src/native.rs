//! Native desktop actions. Listing commands performs no I/O.
//! Only an explicit desktop action can enter the confirmed dispatch path.
pub mod application;
#[path = "native/devices.rs"]
pub mod devices;
#[path = "native/linux_settings.rs"]
mod linux_settings;
#[path = "native/uninstall.rs"]
pub mod uninstall;
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

pub const COMMANDS: &[(&str, &str)] = &[
    ("audio", "Audio & Volume"),
    ("bluetooth", "Bluetooth"),
    ("camera", "Camera"),
    ("audio-next-input", "Next Input Device"),
    ("audio-next-output", "Next Output Device"),
    ("mic-mute", "Toggle Microphone Mute"),
    ("copy-now-playing", "Copy Now Playing"),
    ("pick-color", "Pick Color"),
    ("sleep-displays", "Sleep Displays"),
    ("lock-screen", "Lock Screen"),
    ("screen-saver", "Start Screen Saver"),
    ("dark-mode", "Toggle Dark Mode"),
    ("keep-awake", "Keep Awake"),
    ("show-desktop", "Show Desktop"),
    ("hidden-files", "Toggle Hidden Files"),
    ("hide-others", "Hide All Apps Except Frontmost"),
    ("unhide-all", "Unhide All Apps"),
    ("open-trash", "Open Trash"),
    ("latest-open", "Open Latest Download"),
    ("latest-copy", "Copy Latest Download"),
    ("feedback", "Send Feedback"),
    ("check-updates", "Check for Updates"),
    ("empty-trash", "Empty Trash"),
    ("restart", "Restart"),
    ("shut-down", "Shut Down"),
    ("log-out", "Log Out"),
    ("sleep", "Sleep"),
    ("eject-all", "Eject All Disks"),
    ("restart-frontmost", "Restart Frontmost App"),
    ("dismiss-notifications", "Dismiss Notifications"),
];

pub fn requires_confirmation(key: &str) -> bool {
    matches!(
        key,
        "empty-trash"
            | "restart"
            | "shut-down"
            | "log-out"
            | "sleep"
            | "eject-all"
            | "latest-open"
            | "restart-frontmost"
            | "dismiss-notifications"
    )
}
type Result<T> = std::result::Result<T, String>;
const UNAVAILABLE: &str = "This desktop action is unavailable here";
fn cmd(program: &str, args: &[&str]) -> Command {
    let mut c = Command::new(program);
    c.args(args);
    c
}

fn osascript(script: &str) -> Command {
    cmd("/usr/bin/osascript", &["-e", script])
}
fn powershell(script: &str) -> Command {
    let script = format!(
        "$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); {script}"
    );
    cmd(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-STA", "-Command", &script],
    )
}
fn open(os: &str, target: &str) -> Result<Command> {
    match os {
        "linux" => Ok(cmd("xdg-open", &[target])),
        "macos" => Ok(cmd("/usr/bin/open", &[target])),
        "windows" => Ok(cmd("explorer.exe", &[target])),
        _ => Err(UNAVAILABLE.into()),
    }
}

fn linux(key: &str) -> Result<Command> {
    Ok(match key {
        "audio" | "bluetooth" | "camera" => linux_settings::candidates(key, "")
            .into_iter()
            .next()
            .ok_or(UNAVAILABLE)?,
        "mic-mute" => cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"]),
        "copy-now-playing" => cmd(
            "playerctl",
            &["metadata", "--format", "{{title}}\n{{artist}}"],
        ),
        "pick-color" => cmd("zenity", &["--color-selection", "--title=Pick Color"]),
        "sleep-displays" => cmd("xset", &["dpms", "force", "off"]),
        "lock-screen" => cmd("loginctl", &["lock-session"]),
        "screen-saver" => cmd("xdg-screensaver", &["activate"]),
        "show-desktop" => cmd("wmctrl", &["-k", "on"]),
        "unhide-all" => cmd("wmctrl", &["-k", "off"]),
        "open-trash" => open("linux", "trash:///")?,
        "empty-trash" => cmd("gio", &["trash", "--empty"]),
        "restart" => cmd("systemctl", &["reboot"]),
        "shut-down" => cmd("systemctl", &["poweroff"]),
        "log-out" => cmd("gnome-session-quit", &["--logout"]),
        "sleep" => cmd("systemctl", &["suspend"]),
        "keep-awake" => cmd(
            "systemd-inhibit",
            &[
                "--what=idle:sleep",
                "--who=Silex",
                "--why=Keep Awake",
                "/bin/cat",
            ],
        ),
        _ => return Err(UNAVAILABLE.into()),
    })
}

fn macos(key: &str) -> Result<Command> {
    Ok(match key {
        "restart-frontmost" => cmd(
            "/usr/bin/osascript",
            &[
                "-l",
                "JavaScript",
                "-e",
                r#"
ObjC.import("AppKit");
const workspace=$.NSWorkspace.sharedWorkspace;
const app=workspace.frontmostApplication;
const url=app.bundleURL;
const name=ObjC.unwrap(app.localizedName).toLowerCase();
if (!url || name === "silex" || name === "finder" || app.activationPolicy !== 0) throw Error("Select a regular app");
if (!app.terminate) throw Error("Quit refused");
for (let i=0; i<50 && !app.terminated; i++) $.NSThread.sleepForTimeInterval(0.1);
if (!app.terminated) throw Error("Application is still running");
if (!workspace.openURL(url)) throw Error("Reopen failed");
"#,
            ],
        ),
        "audio" => open(
            "macos",
            "x-apple.systempreferences:com.apple.Sound-Settings.extension",
        )?,
        "bluetooth" => open(
            "macos",
            "x-apple.systempreferences:com.apple.BluetoothSettings",
        )?,
        "camera" => cmd("/usr/bin/open", &["-a", "Photo Booth"]),
        "mic-mute" => osascript(
            "if (input volume of (get volume settings)) > 0 then\n set volume input volume 0\nelse\n set volume input volume 75\nend if",
        ),
        "copy-now-playing" => cmd(
            "/usr/bin/osascript",
            &[
                "-l",
                "JavaScript",
                "-e",
                r#"
const players = [];
for (const name of ["Music", "Spotify"]) {
    try {
        const player = Application(name);
        if (player.running()) players.push(player);
    } catch (_) {}
}
if (!players.length) throw Error("No player");
const player = players.find(p => p.playerState() === "playing") || players[0];
const track = player.currentTrack();
track.name() + "\n" + (track.artist() || "");
"#,
            ],
        ),
        "pick-color" => osascript(
            "set rgb to choose color\nreturn ((item 1 of rgb) as text) & \",\" & (item 2 of rgb) & \",\" & (item 3 of rgb)",
        ),
        "sleep-displays" => cmd("/usr/bin/pmset", &["displaysleepnow"]),
        "lock-screen" => osascript(
            r#"tell application "System Events" to keystroke "q" using {command down, control down}"#,
        ),
        "screen-saver" => cmd("/usr/bin/open", &["-a", "ScreenSaverEngine"]),
        "dark-mode" => osascript(
            r#"tell application "System Events" to tell appearance preferences to set dark mode to not dark mode"#,
        ),
        "hidden-files" => osascript(
            r#"tell application "Finder" to activate
tell application "System Events" to keystroke "." using {command down, shift down}"#,
        ),
        "show-desktop" => osascript(r#"tell application "System Events" to key code 103"#),
        "hide-others" => osascript(
            r#"tell application "System Events"
set currentApp to first application process whose frontmost is true
if name of currentApp is "Silex" then error "Select a target application"
set visible of every application process whose background only is false and frontmost is false to false
end tell"#,
        ),
        "unhide-all" => osascript(
            r#"tell application "System Events" to set visible of every application process whose background only is false to true"#,
        ),
        "open-trash" => osascript(r#"tell application "Finder" to open trash"#),
        "empty-trash" => osascript(r#"tell application "Finder" to empty trash"#),
        "restart" => osascript(r#"tell application "System Events" to restart"#),
        "shut-down" => osascript(r#"tell application "System Events" to shut down"#),
        "log-out" => osascript(r#"tell application "System Events" to log out"#),
        "sleep" => osascript(r#"tell application "System Events" to sleep"#),
        "eject-all" => {
            osascript(r#"tell application "Finder" to eject every disk whose ejectable is true"#)
        }
        "keep-awake" => cmd("/usr/bin/caffeinate", &["-di", "/bin/cat"]),
        "dismiss-notifications" => osascript(
            r#"tell application "System Events" to tell process "NotificationCenter"
set dismissed to 0
repeat with entry in (entire contents of window 1)
try
if description of entry is "Close" or description of entry is "Clear All" then
click entry
set dismissed to dismissed + 1
end if
end try
end repeat
if dismissed is 0 then error "No notification controls"
end tell"#,
        ),
        _ => return Err(UNAVAILABLE.into()),
    })
}

const WINDOWS_TRACK: &str = r#"
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$manager = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager,Windows.Media.Control,ContentType=WindowsRuntime]
$properties = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties,Windows.Media.Control,ContentType=WindowsRuntime]
function Wait-SilexResult($op,$type) {
    $convert = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetGenericArguments().Length -eq 1 -and $_.GetParameters().Length -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
    $task = $convert.MakeGenericMethod($type).Invoke($null,@($op))
    $task.GetAwaiter().GetResult()
}
$session = (Wait-SilexResult ($manager::RequestAsync()) $manager).GetCurrentSession()
if (!$session) { throw 'No media session' }
$track = Wait-SilexResult ($session.TryGetMediaPropertiesAsync()) $properties
$track.Title
$track.Artist
"#;
const WINDOWS_KEEP: &str = r#"
Add-Type -MemberDefinition '[DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint flags);' -Name Awake -Namespace Silex
if (![Silex.Awake]::SetThreadExecutionState(2147483651)) { throw 'Unavailable' }
[void][Console]::ReadLine()
"#;
fn windows(key: &str) -> Result<Command> {
    Ok(match key {
        "restart-frontmost" => powershell(
            r#"Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();' -Name Window -Namespace Silex
$focus=[Silex.Window]::GetForegroundWindow()
if ($focus -eq [IntPtr]::Zero) {throw 'No window'}
$p=Get-Process | Where-Object { $_.MainWindowHandle -eq $focus } | Select-Object -First 1
if (!$p -or !$p.Path -or $p.ProcessName -in @('silex','explorer','powershell','pwsh','ApplicationFrameHost')) { throw 'Select a desktop app' }
$executable=$p.Path
if ([Silex.Window]::GetForegroundWindow() -ne $focus -or !$p.CloseMainWindow() -or !$p.WaitForExit(5000)) { throw 'Quit refused' }
Start-Process -FilePath $executable"#,
        ),
        "audio" => open("windows", "ms-settings:sound")?,
        "bluetooth" => open("windows", "ms-settings:bluetooth")?,
        "camera" => open("windows", "microsoft.windows.camera:")?,
        "mic-mute" => powershell("Set-AudioDevice -RecordingMuteToggle"),
        "audio-next-input" | "audio-next-output" => {
            let kind = if key == "audio-next-input" {
                "Recording"
            } else {
                "Playback"
            };
            powershell(&format!(
                r#"$devices = @(Get-AudioDevice -List | Where-Object {{ $_.Type -eq '{kind}' }})
if ($devices.Count -lt 2) {{ throw 'No other device' }}
$i = 0
for ($n=0; $n -lt $devices.Count; ++$n) {{ if ($devices[$n].Default) {{ $i=($n+1)%$devices.Count }} }}
Set-AudioDevice -ID $devices[$i].ID"#
            ))
        }
        "copy-now-playing" => powershell(WINDOWS_TRACK),
        "pick-color" => powershell(
            r#"Add-Type -AssemblyName System.Windows.Forms
$dlg=[Windows.Forms.ColorDialog]::new()
$dlg.FullOpen=$true
if ($dlg.ShowDialog() -ne 'OK') { exit 1 }
'{0},{1},{2}' -f $dlg.Color.R,$dlg.Color.G,$dlg.Color.B"#,
        ),
        "sleep-displays" | "screen-saver" => {
            let (id, arg) = if key == "sleep-displays" {
                ("0xF170", 2)
            } else {
                ("0xF140", 0)
            };
            powershell(&format!(
                r#"Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);' -Name Desktop -Namespace Silex
if (![Silex.Desktop]::PostMessage([IntPtr]65535, 274, [IntPtr]{id}, [IntPtr]{arg})) {{throw 'Unavailable'}}"#
            ))
        }
        "lock-screen" => cmd("rundll32.exe", &["user32.dll,LockWorkStation"]),
        "dark-mode" => powershell(
            r#"$p='HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
$v=1-[int](Get-ItemPropertyValue -Path $p -Name AppsUseLightTheme)
Set-ItemProperty -Path $p -Name AppsUseLightTheme -Value $v
Set-ItemProperty -Path $p -Name SystemUsesLightTheme -Value $v"#,
        ),
        "hidden-files" => powershell(
            r#"$p='HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
$v=3-[int](Get-ItemPropertyValue -Path $p -Name Hidden)
Set-ItemProperty -Path $p -Name Hidden -Value $v
(New-Object -ComObject Shell.Application).Windows() | ForEach-Object { $_.Refresh() }"#,
        ),
        "show-desktop" => powershell("(New-Object -ComObject Shell.Application).MinimizeAll()"),
        "unhide-all" => powershell("(New-Object -ComObject Shell.Application).UndoMinimizeALL()"),
        "hide-others" => powershell(
            r#"Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr w, int mode);' -Name Desktop -Namespace Silex
$focus=[Silex.Desktop]::GetForegroundWindow()
if ($focus -eq [IntPtr]::Zero -or (Get-Process -Name silex -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -eq $focus })) { throw 'Select a target application' }
Get-Process | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero -and $_.MainWindowHandle -ne $focus } | ForEach-Object { [void][Silex.Desktop]::ShowWindowAsync($_.MainWindowHandle,6) }"#,
        ),
        "open-trash" => open("windows", "shell:RecycleBinFolder")?,
        "empty-trash" => powershell("Clear-RecycleBin -Force"),
        "restart" => cmd("shutdown.exe", &["/r", "/t", "0"]),
        "shut-down" => cmd("shutdown.exe", &["/s", "/t", "0"]),
        "log-out" => cmd("shutdown.exe", &["/l"]),
        "sleep" => powershell(
            "Add-Type -AssemblyName System.Windows.Forms; if (![Windows.Forms.Application]::SetSuspendState('Suspend',$false,$false)){throw 'Suspend failed'}",
        ),
        "eject-all" => powershell(
            r#"$shell=New-Object -ComObject Shell.Application
Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=2' | ForEach-Object { $shell.Namespace(17).ParseName($_.DeviceID).InvokeVerb('Eject') }"#,
        ),
        "keep-awake" => powershell(WINDOWS_KEEP),
        _ => return Err(UNAVAILABLE.into()),
    })
}

fn plan(os: &str, key: &str) -> Result<Command> {
    match key {
        "feedback" => return open(os, "https://github.com/mkusaka/silex/issues/new"),
        "check-updates" => return open(os, "https://github.com/mkusaka/silex/releases/latest"),
        _ => (),
    }
    match os {
        "linux" => linux(key),
        "macos" => macos(key),
        "windows" => windows(key),
        _ => Err(UNAVAILABLE.into()),
    }
}

/// Desktop applications can stay in the foreground until the user closes
/// them. The command timeout is for short-lived providers only.
fn launch(command: Command) -> Result<String> {
    spawn_desktop(command).map_err(|_| "Could not open desktop application".into())
}
fn spawn_desktop(mut command: Command) -> std::io::Result<String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok("Requested application launch".into())
}

fn execute(command: Command, input: Option<&[u8]>, read: bool, timeout: u64) -> Result<String> {
    execute_bounded::<65536>(command, input, read, timeout)
}

pub(crate) fn execute_bounded<const LIMIT: u64>(
    mut command: Command,
    input: Option<&[u8]>,
    read: bool,
    timeout: u64,
) -> Result<String> {
    let mut child = command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(if read { Stdio::piped() } else { Stdio::null() })
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| {
            format!(
                "Could not start {}",
                command.get_program().to_string_lossy()
            )
        })?;
    let receiver = child.stdout.take().map(|output| {
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut text = String::new();
            let result = output.take(LIMIT + 1).read_to_string(&mut text);
            let _ = tx.send(result.ok().filter(|n| *n as u64 <= LIMIT).map(|_| text));
        });
        rx
    });
    if let Some(input) = input
        && !child
            .stdin
            .take()
            .is_some_and(|mut f| f.write_all(input).is_ok())
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Failed to provide clipboard input".into());
    }
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(code)) if code.success() => break,
            Ok(Some(_)) => {
                return Err(
                    "Action cancelled or unavailable. Check permissions and desktop services."
                        .into(),
                );
            }
            Ok(None) if start.elapsed() < Duration::from_secs(timeout) => {
                thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Desktop service timed out or disconnected".into());
            }
        }
    }
    if let Some(rx) = receiver {
        rx.recv_timeout(Duration::from_secs(1))
            .ok()
            .flatten()
            .ok_or_else(|| "Missing or invalid response".into())
    } else {
        Ok(String::new())
    }
}

fn read(command: Command) -> Result<String> {
    execute(command, None, true, 8)
}
fn apply(command: Command) -> Result<String> {
    execute(command, None, false, 15)?;
    Ok("Request sent".into())
}

fn next_device<'a>(devices: &[&'a str], current: &str) -> Result<&'a str> {
    if devices.len() < 2 {
        return Err("No alternative device".into());
    }
    let next = devices
        .iter()
        .position(|&name| name == current)
        .map_or(0, |i| (i + 1) % devices.len());
    let device = devices[next];
    if device.starts_with('-') || device.is_empty() || device.chars().any(char::is_control) {
        return Err("Invalid device name".into());
    }
    Ok(device)
}

fn cycle(os: &str, key: &str) -> Result<String> {
    let input = key == "audio-next-input";
    match os {
        "windows" => apply(windows(key)?),
        "linux" => {
            let (kind, get, set) = if input {
                ("sources", "get-default-source", "set-default-source")
            } else {
                ("sinks", "get-default-sink", "set-default-sink")
            };
            let list = read(cmd("pactl", &["list", "short", kind]))?;
            let current = read(cmd("pactl", &[get]))?;
            let devices: Vec<_> = list
                .lines()
                .filter_map(|l| l.split('\t').nth(1))
                .filter(|name| !name.ends_with(".monitor"))
                .collect();
            apply(cmd("pactl", &[set, next_device(&devices, current.trim())?]))
        }
        "macos" => {
            let kind = if input { "input" } else { "output" };
            let list = read(cmd("SwitchAudioSource", &["-a", "-t", kind]))?;
            let current = read(cmd("SwitchAudioSource", &["-c", "-t", kind]))?;
            let devices: Vec<_> = list.lines().filter(|name| !name.is_empty()).collect();
            apply(cmd(
                "SwitchAudioSource",
                &["-t", kind, "-s", next_device(&devices, current.trim_end())?],
            ))
        }
        _ => Err(UNAVAILABLE.into()),
    }
}

static INHIBITOR: Mutex<Option<Child>> = Mutex::new(None);

fn toggle_awake(os: &str) -> Result<String> {
    let mut state = INHIBITOR.lock().map_err(|_| "Keep Awake unavailable")?;
    if let Some(mut child) = state.take() {
        drop(child.stdin.take());
        let _ = child.kill();
        let _ = child.wait();
        return Ok("Keep Awake off".into());
    }
    // The child reads a dedicated pipe. It receives EOF when Silex exits.
    let mut child = plan(os, "keep-awake")?
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Keep Awake unavailable")?;
    thread::sleep(Duration::from_millis(250));
    if child.try_wait().ok() != Some(None) {
        return Err("Keep Awake failed to start".into());
    }
    *state = Some(child);
    Ok("Keep Awake requested".into())
}

fn color(os: &str, value: &str) -> Result<String> {
    let text = value.trim();
    if let Some(hex) = text.strip_prefix('#')
        && hex.len() == 6
        && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Ok(text.to_ascii_uppercase());
    }
    let list = text
        .strip_prefix("rgb(")
        .and_then(|v| v.strip_suffix(')'))
        .unwrap_or(text);
    let channels: Vec<_> = list
        .split(',')
        .map(|v| v.trim().parse::<u16>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| "Invalid color")?;
    let [r, g, b]: [u16; 3] = channels
        .try_into()
        .map_err(|_| "Expected three color channels")?;
    let [r, g, b] = [r, g, b].map(|v| {
        if os == "macos" {
            (u32::from(v) + 128) / 257
        } else {
            u32::from(v)
        }
    });
    if r.max(g).max(b) > 255 {
        return Err("Invalid color channel".into());
    }
    Ok(format!("#{r:02X}{g:02X}{b:02X}"))
}

fn playing(value: &str) -> Result<String> {
    let mut fields = value.lines().map(str::trim);
    let title = fields
        .next()
        .filter(|s| !s.is_empty())
        .ok_or("Nothing playing")?;
    let artist = fields.next().unwrap_or_default();
    if artist.is_empty() {
        Ok(title.into())
    } else {
        Ok(format!("{title} — {artist}"))
    }
}

fn completed(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    !low.starts_with('.')
        && !low.is_empty()
        && !matches!(low.as_str(), "thumbs.db" | "desktop.ini")
        && ![
            ".crdownload",
            ".download",
            ".part",
            ".tmp",
            ".opdownload",
            ".partial",
        ]
        .iter()
        .any(|s| low.ends_with(s))
}

fn latest(dir: &Path) -> Result<PathBuf> {
    fs::read_dir(dir)
        .map_err(|_| "Cannot open Downloads")?
        .filter_map(|e| {
            let entry = e.ok()?;
            let name = entry.file_name().into_string().ok()?;
            if !completed(&name) {
                return None;
            }
            let metadata = entry.path().symlink_metadata().ok()?;
            if !metadata.is_file() {
                return None;
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if metadata.file_attributes() & (2 | 1024) != 0 {
                    return None;
                }
            }
            Some((metadata.modified().ok()?, name, entry.path()))
        })
        .max()
        .map(|(_, _, path)| path)
        .ok_or_else(|| "No completed downloads".into())
}

fn file_uri(path: &str) -> String {
    let mut value = String::from("file://");
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            value.push(char::from(b))
        } else {
            value.push_str(&format!("%{b:02X}"))
        }
    }
    value.push_str("\r\n");
    value
}

fn downloads(os: &str) -> Result<PathBuf> {
    let home = env::var_os(if os == "windows" {
        "USERPROFILE"
    } else {
        "HOME"
    })
    .ok_or("Home directory unavailable")?;
    let dir = PathBuf::from(home).join("Downloads");
    if !dir.is_absolute() {
        return Err("Expected absolute Downloads directory".into());
    }
    Ok(dir)
}

/// Hold a specific file selection across an explicit confirmation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadChoice {
    path: PathBuf,
    modified: std::time::SystemTime,
    size: u64,
}
impl DownloadChoice {
    fn from_dir(dir: &Path) -> Result<Self> {
        let path = latest(dir)?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Invalid file name")?;
        if name
            .chars()
            .any(|c| c.is_control() || matches!(c as u32,0x202a..=0x202e|0x2066..=0x2069))
        {
            return Err("Cannot safely display this filename".into());
        }
        let meta = path
            .symlink_metadata()
            .map_err(|_| "Download no longer available")?;
        if !meta.is_file() {
            return Err("Download changed".into());
        }
        Ok(Self {
            path,
            modified: meta.modified().map_err(|_| "Unknown modification time")?,
            size: meta.len(),
        })
    }
    pub fn resolve() -> Result<Self> {
        Self::from_dir(&downloads(env::consts::OS)?)
    }
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    pub fn open(&self) -> Result<String> {
        if Self::resolve()? != *self {
            return Err("Download changed. Select the command again.".into());
        }
        launch(open(
            env::consts::OS,
            self.path.to_str().ok_or("Unsupported filename")?,
        )?)
    }
}

/// Copy an existing file after the user selects the file-copy action.
pub fn copy_file(file: &Path) -> Result<String> {
    if !file.is_absolute() || !file.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err("Choose an existing regular file".into());
    }
    copy_file_for(env::consts::OS, file)
}

fn copy_file_for(os: &str, file: &Path) -> Result<String> {
    let path = file.to_str().ok_or("Unsupported filename")?;
    match os {
        "macos" => apply(cmd(
            "/usr/bin/osascript",
            &[
                "-e",
                "on run argv",
                "-e",
                "set the clipboard to (POSIX file (item 1 of argv))",
                "-e",
                "end run",
                path,
            ],
        )),
        "windows" => {
            let mut c = powershell(
                "Add-Type -AssemblyName System.Windows.Forms; $files=[Collections.Specialized.StringCollection]::new(); [void]$files.Add($env:SILEX_SELECTED_FILE); [Windows.Forms.Clipboard]::SetFileDropList($files)",
            );
            c.env("SILEX_SELECTED_FILE", path);
            apply(c)
        }
        "linux" => {
            let c = if env::var_os("WAYLAND_DISPLAY").is_some() {
                cmd("wl-copy", &["--type", "text/uri-list"])
            } else {
                cmd(
                    "xclip",
                    &["-selection", "clipboard", "-t", "text/uri-list", "-i"],
                )
            };
            execute(c, Some(file_uri(path).as_bytes()), false, 8)?;
            Ok("Copied file".into())
        }
        _ => Err(UNAVAILABLE.into()),
    }
}

/// Call only on deliberate user activation.
pub fn run(key: &str) -> Result<String> {
    if requires_confirmation(key) {
        return Err("Explicit confirmation required".into());
    }
    dispatch(env::consts::OS, key)
}

/// Call only after a separate confirmation tied to the selected command.
pub fn run_confirmed(key: &str) -> Result<String> {
    if !requires_confirmation(key) {
        return Err("Unexpected confirmation".into());
    }
    dispatch(env::consts::OS, key)
}

fn dispatch(os: &str, key: &str) -> Result<String> {
    match key {
        "camera" | "audio" | "bluetooth" if os == "linux" => linux_settings::open(
            key,
            &env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
            spawn_desktop,
        ),
        "camera" | "audio" | "bluetooth" | "open-trash" | "feedback" | "check-updates" => {
            launch(plan(os, key)?)
        }
        "latest-copy" => copy_file_for(os, &latest(&downloads(os)?)?),
        "latest-open" => Err("Confirm a specific download before opening".into()),
        "audio-next-input" | "audio-next-output" => cycle(os, key),
        "keep-awake" => toggle_awake(os),
        "copy-now-playing" => playing(&read(plan(os, key)?)?),
        "pick-color" => color(os, &execute(plan(os, key)?, None, true, 120)?),
        "dark-mode" | "hidden-files" if os == "linux" => {
            let (schema, name, enabled, disabled) = if key == "dark-mode" {
                (
                    "org.gnome.desktop.interface",
                    "color-scheme",
                    "'prefer-dark'",
                    "'default'",
                )
            } else {
                (
                    "org.gtk.Settings.FileChooser",
                    "show-hidden",
                    "true",
                    "false",
                )
            };
            let value = read(cmd("gsettings", &["get", schema, name]))?;
            let new = if value.trim() == enabled {
                disabled
            } else {
                enabled
            };
            apply(cmd("gsettings", &["set", schema, name, new]))
        }
        _ => apply(plan(os, key)?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn args(os: &str, key: &str) -> Vec<String> {
        let c = plan(os, key).unwrap();
        std::iter::once(c.get_program())
            .chain(c.get_args())
            .map(|v| v.to_string_lossy().into_owned())
            .collect()
    }
    #[test]
    fn registration_is_unique_and_maps_every_static_action() {
        let mut ids = BTreeSet::new();
        let mut titles = BTreeSet::new();
        for &(key, title) in COMMANDS {
            assert!(ids.insert(key));
            assert!(titles.insert(title));
            let mut found = false;
            for os in ["windows", "linux", "macos"] {
                if matches!(key, "latest-open" | "latest-copy")
                    || (os != "windows" && matches!(key, "audio-next-input" | "audio-next-output"))
                    || (os == "linux" && matches!(key, "dark-mode" | "hidden-files"))
                {
                    found = true;
                    continue;
                }
                if (key == "dismiss-notifications" && os != "macos")
                    || (os == "linux"
                        && matches!(key, "eject-all" | "hide-others" | "restart-frontmost"))
                {
                    assert!(plan(os, key).is_err());
                } else {
                    let command = args(os, key);
                    assert!(!command[0].is_empty(), "{os} {key}");
                    assert!(!matches!(command[0].as_str(), "sh" | "/bin/sh" | "cmd.exe"));
                    found = true;
                }
            }
            assert!(found);
        }
        assert!(plan("other", "feedback").is_err());
        for os in ["linux", "macos", "windows"] {
            for bad in [
                "",
                "restart ",
                "--help",
                "open-trash\n",
                "Restart",
                "mic-mute;",
                "sleep|other",
            ] {
                assert!(plan(os, bad).is_err());
            }
        }
    }

    #[test]
    fn confirmation_paths_are_disjoint() {
        for &(key, _) in COMMANDS {
            let guarded = matches!(
                key,
                "restart"
                    | "shut-down"
                    | "log-out"
                    | "empty-trash"
                    | "eject-all"
                    | "sleep"
                    | "latest-open"
                    | "restart-frontmost"
                    | "dismiss-notifications"
            );
            assert_eq!(requires_confirmation(key), guarded, "{key}");
        }
        assert_eq!(args("linux", "empty-trash"), ["gio", "trash", "--empty"]);
        assert_eq!(
            args("windows", "restart"),
            ["shutdown.exe", "/r", "/t", "0"]
        );
        assert_eq!(args("macos", "lock-screen")[0], "/usr/bin/osascript");
        assert_eq!(
            args("windows", "open-trash"),
            ["explorer.exe", "shell:RecycleBinFolder"]
        );
    }

    #[test]
    fn color_formats_are_normalized() {
        for (os, sample, expected) in [
            ("linux", "rgb(255, 0, 128)\n", "#FF0080"),
            ("linux", "#12ef34", "#12EF34"),
            ("windows", "0,1,242\r\n", "#0001F2"),
            ("macos", "65535, 32768, 0", "#FF8000"),
            ("macos", "0, 128, 129", "#000001"),
        ] {
            assert_eq!(color(os, sample).unwrap(), expected)
        }
        for invalid in [
            "",
            "#1a",
            "#FFFFFG",
            "rgb(256,2,1)",
            "1,2",
            "0,0,0,1",
            "12,-1,2",
        ] {
            assert!(color("linux", invalid).is_err());
        }
    }
    #[test]
    fn now_playing_follows_title_artist_format() {
        assert!(playing("\nunknown").is_err());
        assert_eq!(
            playing("Track 1\r\n Artist A \r\n").unwrap(),
            "Track 1 — Artist A"
        );
        assert_eq!(playing("タイトル\n").unwrap(), "タイトル");
    }
    #[test]
    fn audio_wraps_and_tolerates_a_missing_default() {
        let devices = ["Built-in", "Wireless", "Cable"];
        assert_eq!(next_device(&devices, "Cable").unwrap(), "Built-in");
        assert_eq!(next_device(&devices, "Built-in").unwrap(), "Wireless");
        assert_eq!(next_device(&devices, "missing").unwrap(), "Built-in");
        assert!(next_device(&["Only"], "Only").is_err());
        assert!(next_device(&["Normal", "--help"], "Normal").is_err());
        assert!(next_device(&["Normal", "bad\nname"], "Normal").is_err());
    }
    #[test]
    fn copying_a_relative_file_or_folder_fails_before_opening_the_clipboard() {
        assert!(copy_file(Path::new("Cargo.toml")).is_err());
        assert!(copy_file(&env::temp_dir()).is_err());
    }

    #[test]
    fn newest_regular_download_uses_name_to_break_ties() {
        let base = env::temp_dir().join(format!("silex-download-fixture-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _guard = Cleanup(base.clone());
        for ignored in [
            ".hidden",
            "Thumbs.db",
            "desktop.ini",
            "f.crdownload",
            "f.part",
            "f.tmp",
            "f.opdownload",
            "f.partial",
            "f.DOWNLOAD",
        ] {
            fs::write(base.join(ignored), b"partial").unwrap();
        }
        fs::create_dir(base.join("directory")).unwrap();
        assert!(latest(&base).is_err());
        let stamp = std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        for (name, delta) in [("a", 2), ("b", 2), ("c", 0)] {
            fs::File::create(base.join(name))
                .unwrap()
                .set_modified(stamp + Duration::from_secs(delta))
                .unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(base.join("b"), base.join("z")).unwrap();
        let original = DownloadChoice::from_dir(&base).unwrap();
        assert_eq!(original.name(), "b");
        fs::write(base.join("b"), b"changed").unwrap();
        assert_ne!(original, DownloadChoice::from_dir(&base).unwrap());
        assert_eq!(latest(&base).unwrap(), base.join("b"));
        assert_eq!(
            file_uri("/example/a 日本#.txt"),
            "file:///example/a%20%E6%97%A5%E6%9C%AC%23.txt\r\n"
        );
    }
}
