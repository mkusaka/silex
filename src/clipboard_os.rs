//! Foreground clipboard controls. Consent lasts at most one Clipboard view.
use eframe::egui;
use serde_json::{Value, json};
use silex::{Launcher, clipboard};
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

pub const SUPPORTED: bool = cfg!(any(target_os = "macos", target_os = "windows"));
const UNAVAILABLE: &str = "Clipboard service unavailable. Check permissions or paste manually.";
const DELAY: Duration = Duration::from_secs(3);
const MAX: usize = 262144;

#[derive(Clone)]
struct Pending {
    text: String,
    due: Instant,
}
fn pending_id() -> egui::Id {
    egui::Id::new("silex-pending-paste")
}

/// Explicitly copy a selection, then allow time to focus an editable field.
/// Defer the native action until focus has actually left the launcher.
pub fn paste_back(ctx: &egui::Context, app: &Launcher, text: &str) -> Result<(), String> {
    if !SUPPORTED
        || app.demo
        || app.mode != "clipboard"
        || text.is_empty()
        || text.len() > MAX
        || text.contains('\0')
    {
        return Err("Paste unavailable for this selection".into());
    }
    ctx.copy_text(text.into());
    ctx.data_mut(|d| {
        d.insert_temp(
            pending_id(),
            Pending {
                text: text.into(),
                due: Instant::now() + DELAY,
            },
        )
    });
    ctx.request_repaint();
    Ok(())
}

#[derive(Default)]
pub struct Monitor {
    source: String,
    enabled: bool,
    sequence: Option<u64>,
    next: Option<Instant>,
    read: Option<Receiver<Result<Value, String>>>,
    paste: Option<Receiver<Result<Value, String>>>,
    status: String,
}

impl Monitor {
    fn stop(&mut self) {
        self.enabled = false;
        self.sequence = None;
        self.next = None;
        self.read = None;
    }
    fn apply(&mut self, root: &Path, row: Value) -> Result<(), String> {
        let sequence = row["sequence"].as_u64().ok_or(UNAVAILABLE)?;
        let Some(last) = self.sequence.replace(sequence) else {
            self.status = "Ready for new copies".into();
            return Ok(());
        };
        if sequence == last {
            return Ok(());
        }
        let source = row["source"].as_str().unwrap_or("");
        if row["concealed"] != false
            || !source.eq_ignore_ascii_case(self.source.trim())
            || source.is_empty()
        {
            return Ok(());
        }
        if let Some(text) = row["text"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= MAX)
        {
            self.status = match clipboard::add_copy(root, text.into(), source.into(), false) {
                Ok(()) => "Saved a copy. Refresh history to view it.".into(),
                Err(e) => e,
            };
        }
        Ok(())
    }
    pub fn tick(&mut self, ctx: &egui::Context, app: &Launcher) {
        if app.demo
            || app.options.get("clipboard.enabled") == Some(&Value::Bool(false))
            || app.mode != "clipboard"
            || !SUPPORTED
        {
            *self = Self::default();
            ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
            return;
        }
        let now = Instant::now();
        if let Some(pending) = ctx.data_mut(|d| {
            let pending = d.get_temp::<Pending>(pending_id());
            d.remove::<Pending>(pending_id());
            pending
        }) {
            self.stop();
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.status = "Paste canceled".into();
            } else if now < pending.due {
                ctx.request_repaint_after((pending.due - now).min(Duration::from_millis(100)));
                ctx.data_mut(|d| d.insert_temp(pending_id(), pending));
            } else if paste_allowed(now, pending.due, ctx.input(|i| i.focused))
                && self.paste.is_none()
            {
                self.paste = Some(start(ctx, json!({"paste":pending.text})));
                self.status = "Checking paste destination…".into()
            } else {
                self.status = "Paste canceled. Use the system paste shortcut.".into()
            }
        }
        if let Some(result) = poll(&mut self.paste) {
            self.status = match result {
                Ok(v) if v["ok"] == true => "Paste requested".into(),
                _ => "Paste unavailable. Check focus and clipboard, then paste manually.".into(),
            }
        }
        if !self.enabled {
            return;
        }
        if let Some(result) = poll(&mut self.read)
            && let Err(error) = result.and_then(|v| self.apply(&app.home.join("share"), v))
        {
            self.stop();
            self.status = error;
            return;
        }
        if self.read.is_none() {
            let next = self.next.get_or_insert(now);
            if *next <= now {
                self.read = Some(start(
                    ctx,
                    json!({"source":self.source.trim(),"sequence":self.sequence}),
                ));
                *next = now + Duration::from_secs(2);
            } else {
                ctx.request_repaint_after(*next - now)
            }
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        if app.demo || !SUPPORTED {
            return;
        }
        if let Some(due) = ui
            .ctx()
            .data_mut(|d| d.get_temp::<Pending>(pending_id()).map(|p| p.due))
        {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "Focus the destination now. Paste in {:.1}s",
                    due.saturating_duration_since(Instant::now()).as_secs_f32()
                ));
                if ui.button("Cancel paste").clicked() {
                    ui.ctx().data_mut(|d| d.remove::<Pending>(pending_id()));
                    self.status = "Paste canceled".into()
                }
            });
            return;
        }
        if self.enabled {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Recording text from {}", self.source.trim()));
                if ui.button("Stop recording").clicked() {
                    self.stop();
                    self.status.clear()
                }
            });
        } else if self.paste.is_none() {
            ui.collapsing("Record new copies from one app",|ui|{
                ui.label("Saves text in local plaintext history while this view stays open. Privacy markers are imperfect. Avoid sensitive copies.");
                let hint=if cfg!(target_os="macos"){"Foreground bundle ID, e.g. com.apple.TextEdit"}else{"Clipboard owner process, e.g. notepad"};
                ui.add(egui::TextEdit::singleline(&mut self.source).hint_text(hint).char_limit(256));
                if ui.add_enabled(!self.source.trim().is_empty(),egui::Button::new("Start recording")).clicked(){
                    self.enabled=true;
                    self.status="Preparing…".into();
                    ui.ctx().request_repaint()
                }
            });
        }
        if !self.status.is_empty() {
            ui.weak(&self.status);
        }
    }
}

fn paste_allowed(now: Instant, due: Instant, focused: bool) -> bool {
    !focused && now >= due && now - due < Duration::from_secs(1)
}
fn poll(slot: &mut Option<Receiver<Result<Value, String>>>) -> Option<Result<Value, String>> {
    let result = match slot.as_ref()?.try_recv() {
        Ok(v) => v,
        Err(TryRecvError::Empty) => return None,
        Err(TryRecvError::Disconnected) => Err(UNAVAILABLE.into()),
    };
    *slot = None;
    Some(result)
}
fn start(ctx: &egui::Context, payload: Value) -> Receiver<Result<Value, String>> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    thread::spawn(move || {
        let _ = tx.send(native(payload));
        ctx.request_repaint();
    });
    rx
}

// Fixed programs receive JSON over stdin. Neither clipboard text nor app
// identifiers appear in process arguments. Never relay service diagnostics.
fn native(payload: Value) -> Result<Value, String> {
    let mut cmd = if cfg!(target_os = "macos") {
        let mut cmd = Command::new("/usr/bin/osascript");
        cmd.args(["-l", "JavaScript", "-e", MAC]);
        cmd
    } else if cfg!(target_os = "windows") {
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-STA", "-Command", WIN]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd
    } else {
        return Err(UNAVAILABLE.into());
    };
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| UNAVAILABLE)?;
    let mut stdin = child.stdin.take().ok_or(UNAVAILABLE)?;
    let stdout = child.stdout.take().ok_or(UNAVAILABLE)?;
    let write = thread::spawn(move || stdin.write_all(payload.to_string().as_bytes()));
    let read = thread::spawn(move || {
        let mut buffer = Vec::new();
        stdout
            .take((6 * MAX + 4096) as u64)
            .read_to_end(&mut buffer)
            .map(|_| buffer)
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(code)) if code.success() => break,
            Ok(Some(_)) => return Err(UNAVAILABLE.into()),
            Ok(None) if start.elapsed() < Duration::from_secs(4) => {
                thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(UNAVAILABLE.into());
            }
        }
    }
    write
        .join()
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE)?;
    let bytes = read
        .join()
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE)?;
    serde_json::from_slice(&bytes).map_err(|_| UNAVAILABLE.into())
}

const MAC: &str = r#"
ObjC.import('AppKit');
function run() {
    const arg=JSON.parse(ObjC.unwrap($.NSString.alloc.initWithDataEncoding($.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile,$.NSUTF8StringEncoding)));
    const board=$.NSPasteboard.generalPasteboard;
    const sequence=Number(board.changeCount);
    const skip=JSON.stringify({sequence});
    if (!arg.paste && (arg.sequence===null || arg.sequence===sequence)) return skip;
    const types=ObjC.deepUnwrap(board.types);
    if (!types || types.some(t=>/concealed|transient|autogenerated|restored|password|keepass|typeit4me|private|sensitive/i.test(t))) return skip;
    const front=()=>$.NSWorkspace.sharedWorkspace.frontmostApplication;
    const source=ObjC.unwrap(front().bundleIdentifier);
    const pid=front().processIdentifier;
    if (!source || /password|keepass|bitwarden|dashlane|roboform|protonpass|nordpass/i.test(source)) return skip;
    if (!arg.paste && source.toLowerCase()!==arg.source.toLowerCase()) return skip;
    if (types.includes('org.nspasteboard.source') && ObjC.unwrap(board.stringForType('org.nspasteboard.source'))!==source) return skip;
    const text=ObjC.unwrap(board.stringForType($.NSPasteboardTypeString));
    if (!text || text.length>262144 || board.changeCount!==sequence || front().processIdentifier!==pid) return skip;
    if (!arg.paste) return JSON.stringify({sequence,source,text,concealed:false});
    if (arg.paste!==text) return skip;
    const process=Application('System Events').applicationProcesses.whose({unixId:pid})[0];
    const focus=process.attributes.byName('AXFocusedUIElement').value();
    if (!['AXTextField','AXTextArea','AXComboBox'].includes(focus.role()) || focus.subrole()==='AXSecureTextField') return skip;
    for (const top of process.menuBars[0].menuBarItems()) {
        for (const item of top.menus[0].menuItems()) {
            try {
                if (item.attributes.byName('AXMenuItemCmdChar').value()!=='V' ||
                    item.attributes.byName('AXMenuItemCmdModifiers').value()!==0 || !item.enabled()) continue;
            } catch (_) {continue;}
            if (board.changeCount!==sequence || front().processIdentifier!==pid) return skip;
            item.click();
            return JSON.stringify({ok:true});
        }
    }
    return skip;
}
"#;

const WIN: &str = r#"
$ErrorActionPreference='Stop'
[Console]::InputEncoding=[Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$q=[Console]::In.ReadToEnd() | ConvertFrom-Json
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public class Paste {
 [StructLayout(LayoutKind.Sequential)]
 public struct Gui { public int size,flags; public IntPtr active,focus,capture,menu,move,caret; public int l,t,r,b; }
 [DllImport("user32")] public static extern uint GetClipboardSequenceNumber();
 [DllImport("user32")] public static extern IntPtr GetClipboardOwner();
 [DllImport("user32")] public static extern uint GetWindowThreadProcessId(IntPtr w,out int pid);
 [DllImport("user32")] static extern bool GetGUIThreadInfo(uint id, ref Gui gui);
 [DllImport("user32",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr w,StringBuilder name,int len);
 [DllImport("user32")] static extern int GetWindowLong(IntPtr w,int index);
 [DllImport("user32")] static extern IntPtr SendMessageTimeout(IntPtr w,uint msg,IntPtr a,IntPtr b,uint flags,uint wait,out IntPtr result);
 public static bool Apply(uint seq) {
   Gui g=new Gui();g.size=Marshal.SizeOf(g);
   if (!GetGUIThreadInfo(0,ref g) || g.focus==IntPtr.Zero) return false;
   var s=new StringBuilder(128);
   if (GetClassName(g.focus,s,128)==0) return false;
   var n=s.ToString().ToLowerInvariant();
   if (n!="edit" && !n.StartsWith("richedit")) return false;
   if ((GetWindowLong(g.focus,-16)&0x2020)!=0 || seq!=GetClipboardSequenceNumber()) return false;
   IntPtr result;
   return SendMessageTimeout(g.focus,0x302,IntPtr.Zero,IntPtr.Zero,2,300,out result)!=IntPtr.Zero;
 }
}
'@
function Read-Copy {
 $seq=[Paste]::GetClipboardSequenceNumber()
 if (!$seq) { throw 'Clipboard unavailable' }
 $skip=@{sequence=$seq}
 if (!$q.paste) {
   if ($null -eq $q.sequence -or $q.sequence -eq $seq) { return $skip }
   $owner=0
   $null=[Paste]::GetWindowThreadProcessId([Paste]::GetClipboardOwner(),[ref]$owner)
   if (!$owner) {return $skip}
   $source=(Get-Process -Id $owner).ProcessName
   if ($source -ne $q.source -or $source -match 'password|keepass|bitwarden|dashlane|roboform|protonpass|nordpass') { return $skip }
 }
 $data=[Windows.Forms.Clipboard]::GetDataObject()
 if (!$data -or ($data.GetFormats($false) -match 'ExcludeClipboardContentFromMonitorProcessing|CanIncludeInClipboardHistory|CanUploadToCloudClipboard|Clipboard Viewer Ignore|concealed|transient|password|private|sensitive')) { return $skip }
 if (!$data.GetDataPresent('UnicodeText',$false)) {return $skip}
 $text=$data.GetData('UnicodeText',$false)
 if (!$text -or $text.Length -gt 262144 -or $seq -ne [Paste]::GetClipboardSequenceNumber()) {return $skip}
 if ($q.paste) { return @{ok=($text.Equals($q.paste) -and [Paste]::Apply($seq))} }
 return @{sequence=$seq;source=$source;text=$text;concealed=$false}
}
Read-Copy | ConvertTo-Json -Compress
"#;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_history_starts_at_baseline_and_rejects_private_or_unattributed_copies() {
        let root = std::env::temp_dir().join(format!("silex-copies-{}", std::process::id()));
        let mut m = Monitor {
            source: "Editor".into(),
            enabled: true,
            ..Monitor::default()
        };
        for (sequence, source, concealed) in [
            (5, "Editor", false),
            (5, "Editor", false),
            (6, "Editor", true),
            (7, "", false),
            (8, "Other", false),
        ] {
            m.apply(&root,json!({"sequence":sequence,"source":source,"concealed":concealed,"text":"excluded"})).unwrap();
        }
        m.apply(
            &root,
            json!({"sequence":9,"source":"Editor","text":"missing flag"}),
        )
        .unwrap();
        assert!(!root.exists());
        m.apply(
            &root,
            json!({"sequence":10,"source":"Editor","concealed":false,"text":"sample"}),
        )
        .unwrap();
        assert!(clipboard::add_copy(&root, "ignored".into(), "Editor".into(), true).is_err());
        assert!(clipboard::add_copy(&root, "ignored".into(), "Keepass".into(), false).is_err());
        let history = clipboard::snapshot(&root).unwrap();
        assert_eq!(history.items.len(), 1);
        assert_eq!(history.items[0].text, "sample");
        assert_eq!(history.items[0].app, "Editor");
        std::fs::remove_dir_all(root).unwrap()
    }

    #[test]
    fn revocation_drops_results_and_late_pastes() {
        let mut m = Monitor {
            enabled: true,
            sequence: Some(5),
            ..Default::default()
        };
        let (tx, rx) = mpsc::channel();
        m.read = Some(rx);
        m.stop();
        assert!(!m.enabled && m.sequence.is_none());
        assert!(tx.send(Ok(json!({"sequence":6}))).is_err());
        let now = Instant::now();
        assert!(paste_allowed(now, now, false));
        assert!(!paste_allowed(now, now, true));
        assert!(!paste_allowed(now, now + DELAY, false));
        assert!(!paste_allowed(now + DELAY, now, false));
    }
}
