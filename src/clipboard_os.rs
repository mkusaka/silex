//! Foreground clipboard controls. Consent lasts at most one Clipboard view.
#[cfg(target_os = "linux")]
mod x11;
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
fn recording_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        x11::available()
    }
    #[cfg(not(target_os = "linux"))]
    {
        SUPPORTED
    }
}
const UNAVAILABLE: &str = "Clipboard service unavailable. Check permissions or paste manually.";
const DELAY: Duration = Duration::from_secs(3);
const MAX: usize = 262144;

#[derive(Clone)]
struct Pending {
    png: Option<PngStage>,
    receipt: Option<mpsc::Sender<()>>,
    origin: String,
    text: String,
    due: Instant,
    sequence: Option<u64>,
}
#[derive(Clone)]
enum PngStage {
    Writing(std::sync::Arc<std::sync::Mutex<Receiver<Result<Value, String>>>>),
    Ready,
}

pub(crate) fn paste_png(
    ctx: &egui::Context,
    app: &Launcher,
    png: &[u8],
) -> Result<Receiver<()>, String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    if !SUPPORTED
        || app.demo
        || app.mode != "clipboard"
        || app.options.get("clipboard.enabled") == Some(&Value::Bool(false))
        || png.len() > clipboard::PNG_BYTES
        || !png.starts_with(b"\x89PNG\r\n\x1a\n")
    {
        return Err("Image paste unavailable".into());
    }
    let write = start(ctx, json!({"pngCopy":STANDARD.encode(png)}));
    let (sent, reply) = mpsc::channel();
    ctx.data_mut(|d| d.insert_temp(pending_id(), Pending::writing_png(write, sent)));
    ctx.request_repaint();
    Ok(reply)
}

fn pending_id() -> egui::Id {
    egui::Id::new("silex-pending-paste")
}

/// Explicitly copy a selection, then allow time to focus an editable field.
/// Defer the native action until focus has actually left the launcher.
pub fn paste_back(ctx: &egui::Context, app: &Launcher, text: &str) -> Result<(), String> {
    request_text(ctx, app, text, None)
}

/// The receiver disconnects on cancellation, replacement or a rejected request.
/// Only the native adapter's successful reply can consume a queued card.
pub(crate) fn paste_queued(
    ctx: &egui::Context,
    app: &Launcher,
    text: &str,
) -> Result<Receiver<()>, String> {
    let (sender, receiver) = mpsc::channel();
    request_text(ctx, app, text, Some(sender))?;
    Ok(receiver)
}

fn request_text(
    ctx: &egui::Context,
    app: &Launcher,
    text: &str,
    receipt: Option<mpsc::Sender<()>>,
) -> Result<(), String> {
    if !SUPPORTED
        || app.demo
        || !matches!(
            app.mode.as_str(),
            "clipboard" | "history" | "ai" | "snippets" | "emoji" | "plugin"
        )
        || app.options.get("clipboard.enabled") == Some(&Value::Bool(false))
        || text.is_empty()
        || text.len() > MAX
        || text.contains('\0')
    {
        return Err("Paste unavailable for this selection".into());
    }
    ctx.copy_text(text.into());
    schedule_with_receipt(ctx, text, None, &app.mode, receipt);
    Ok(())
}
/// Explicit file transfer only. Reading a clipboard history item never
/// creates a file request or resolves a path.
pub(crate) fn gif_allowed(app: &Launcher) -> bool {
    SUPPORTED
        && !app.demo
        && app.mode == "gif"
        && app.options.get("clipboard.enabled") != Some(&Value::Bool(false))
}
fn gif_path(path: &Path) -> Result<&str, String> {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("gif"))
        || !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= 16 * 1024 * 1024)
    {
        return Err("Choose a regular GIF up to 16 MiB.".into());
    }
    let mut magic = [0; 6];
    if std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_err()
        || !matches!(&magic, b"GIF87a" | b"GIF89a")
    {
        return Err("Expected a GIF file.".into());
    }
    path.to_str()
        .filter(|s| s.len() <= 4096 && !s.chars().any(char::is_control))
        .ok_or_else(|| "Unsupported GIF path.".into())
}
pub(crate) fn copy_gif(path: &Path) -> Result<u64, String> {
    let file = gif_path(path)?;
    let reply = native(json!({"gifCopy":file}))?;
    reply["sequence"]
        .as_u64()
        .filter(|n| *n > 0 && reply["ok"] == true)
        .ok_or_else(|| UNAVAILABLE.into())
}
pub(crate) fn queue_gif(
    ctx: &egui::Context,
    app: &Launcher,
    path: &Path,
    sequence: u64,
) -> Result<(), String> {
    if !gif_allowed(app) || sequence == 0 {
        return Err("GIF paste disabled.".into());
    }
    schedule(ctx, gif_path(path)?, Some(sequence), "gif");
    Ok(())
}
pub(crate) fn cancel_gif(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| {
        if d.get_temp::<Pending>(pending_id())
            .is_some_and(|p| p.origin == "gif")
        {
            d.remove::<Pending>(pending_id());
            true
        } else {
            false
        }
    })
}
impl Pending {
    fn writing_png(write: Receiver<Result<Value, String>>, sent: mpsc::Sender<()>) -> Self {
        Self {
            png: Some(PngStage::Writing(std::sync::Arc::new(
                std::sync::Mutex::new(write),
            ))),
            receipt: Some(sent),
            origin: "clipboard".into(),
            text: String::new(),
            sequence: None,
            due: Instant::now() + DELAY,
        }
    }

    fn poll_png(&mut self, now: Instant) -> Result<(), ()> {
        let Some(PngStage::Writing(rx)) = &self.png else {
            return Ok(());
        };
        let result = rx.lock().map_err(|_| ())?.try_recv();
        match result {
            Err(TryRecvError::Empty) => Ok(()),
            Ok(Ok(v)) if v["ok"] == true => {
                let seq = v["sequence"].as_u64().filter(|s| *s > 0).ok_or(())?;
                self.sequence = Some(seq);
                self.png = Some(PngStage::Ready);
                self.due = now + DELAY;
                Ok(())
            }
            _ => Err(()),
        }
    }

    fn payload(&self) -> Option<Value> {
        if let Some(stage) = &self.png {
            if !matches!(stage, PngStage::Ready) || self.origin != "clipboard" {
                return None;
            }
            let seq = self.sequence.filter(|s| *s > 0)?;
            return Some(json!({"pngPaste":true,"paste":true,"expected":seq}));
        }
        if self.origin == "gif" {
            let sequence = self.sequence.filter(|n| *n > 0)?;
            let file = gif_path(Path::new(&self.text)).ok()?;
            Some(json!({"paste":file,"gif":true,"expected":sequence}))
        } else {
            Some(json!({"paste":self.text,"expected":self.sequence}))
        }
    }
}
pub(crate) fn queue_paste(ctx: &egui::Context, text: &str, sequence: Option<u64>) {
    schedule(ctx, text, sequence, "clipboard");
}

fn schedule(ctx: &egui::Context, text: &str, sequence: Option<u64>, origin: &str) {
    schedule_with_receipt(ctx, text, sequence, origin, None);
}
fn schedule_with_receipt(
    ctx: &egui::Context,
    text: &str,
    sequence: Option<u64>,
    origin: &str,
    receipt: Option<mpsc::Sender<()>>,
) {
    ctx.data_mut(|d| {
        d.insert_temp(
            pending_id(),
            Pending {
                png: None,
                receipt,
                origin: origin.into(),
                text: text.into(),
                due: Instant::now() + DELAY,
                sequence,
            },
        )
    });
    ctx.request_repaint();
}

#[derive(Default)]
pub struct Monitor {
    source: String,
    rich: bool,
    images: bool,
    enabled: bool,
    sequence: Option<u64>,
    next: Option<Instant>,
    read: Option<Receiver<Result<Value, String>>>,
    paste: Option<Receiver<Result<Value, String>>>,
    receipt: Option<mpsc::Sender<()>>,
    status: String,
}

impl Monitor {
    fn stop(&mut self) {
        self.enabled = false;
        self.images = false;
        self.rich = false;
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
        if self.images
            && let Some(png) = row["png"].as_str()
        {
            let image = crate::deck::media::native_image(png)?;
            clipboard::add_content(root, image, source.into(), false)?;
            self.status = "Saved a PNG. Refresh history to view it.".into();
        } else if let Some(text) = row["text"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= MAX)
        {
            let mut clip = clipboard::Clip::text(text.into(), 0);
            if self.rich {
                let field = |key: &str| {
                    row[key]
                        .as_str()
                        .filter(|s| s.len() <= MAX && !s.contains('\0'))
                        .unwrap_or_default()
                        .to_owned()
                };
                clip.rtf = field("rtf");
                clip.html = field("html");
            }
            self.status = match clipboard::add_content(root, clip, source.into(), false) {
                Ok(()) => "Saved a copy. Refresh history to view it.".into(),
                Err(e) => e,
            };
        }
        Ok(())
    }
    pub fn tick(&mut self, ctx: &egui::Context, app: &Launcher) {
        if app.demo
            || app.options.get("clipboard.enabled") == Some(&Value::Bool(false))
            || !matches!(
                app.mode.as_str(),
                "clipboard" | "history" | "ai" | "gif" | "snippets" | "emoji" | "plugin"
            )
            || !recording_available()
        {
            *self = Self::default();
            ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
            return;
        }
        if app.mode != "clipboard" {
            // A paste request grants no permission to monitor other views.
            self.stop();
            self.source.clear();
        }
        let now = Instant::now();
        if let Some(mut pending) = ctx.data_mut(|d| {
            let pending = d.get_temp::<Pending>(pending_id());
            d.remove::<Pending>(pending_id());
            pending
        }) {
            self.stop();
            if pending.origin != app.mode || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.status = "Paste canceled".into();
            } else if pending.poll_png(now).is_err() {
                self.status = "Could not copy the image".into();
            } else if matches!(pending.png, Some(PngStage::Writing(_))) {
                ctx.request_repaint_after(Duration::from_millis(100));
                ctx.data_mut(|d| d.insert_temp(pending_id(), pending));
            } else if now < pending.due {
                ctx.request_repaint_after((pending.due - now).min(Duration::from_millis(100)));
                ctx.data_mut(|d| d.insert_temp(pending_id(), pending));
            } else if paste_allowed(now, pending.due, ctx.input(|i| i.focused))
                && self.paste.is_none()
                && let Some(payload) = pending.payload()
            {
                self.receipt = pending.receipt;
                self.paste = Some(start(ctx, payload));
                self.status = "Checking paste destination…".into()
            } else {
                self.status = "Paste canceled. Use the system paste shortcut.".into()
            }
        }
        if let Some(result) = poll(&mut self.paste) {
            self.finish_paste(result);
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
                    json!({"source":self.source.trim(),"sequence":self.sequence,"rich":self.rich,"images":self.images}),
                ));
                *next = now + Duration::from_secs(2);
            } else {
                ctx.request_repaint_after(*next - now)
            }
        }
    }
    fn finish_paste(&mut self, result: Result<Value, String>) {
        let receipt = self.receipt.take();
        self.status = match result {
            Ok(v) if v["ok"] == true => {
                if let Some(sender) = receipt {
                    let _ = sender.send(());
                }
                "Paste requested".into()
            }
            _ => "Paste unavailable. Check focus and clipboard, then paste manually.".into(),
        };
    }
    pub fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        if app.demo
            || !recording_available()
            || app.options.get("clipboard.enabled") == Some(&Value::Bool(false))
        {
            return;
        }
        if let Some((due, writing)) = ui.ctx().data_mut(|d| {
            d.get_temp::<Pending>(pending_id())
                .map(|p| (p.due, matches!(p.png, Some(PngStage::Writing(_)))))
        }) {
            ui.horizontal_wrapped(|ui| {
                if writing {
                    ui.label("Copying image…");
                } else {
                    ui.label(format!(
                        "Focus the destination now. Paste in {:.1}s",
                        due.saturating_duration_since(Instant::now()).as_secs_f32()
                    ));
                }
                if ui.button("Cancel paste").clicked() {
                    ui.ctx().data_mut(|d| d.remove::<Pending>(pending_id()));
                    self.status = "Paste canceled".into()
                }
            });
            return;
        }
        if self.enabled {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Recording copies from {}", self.source.trim()));
                if ui.button("Stop recording").clicked() {
                    self.stop();
                    self.status.clear()
                }
            });
        } else if self.paste.is_none() {
            ui.collapsing("Record new copies from one app",|ui|{
                ui.label("Saves text in local plaintext history while this view stays open. Privacy markers are imperfect. Avoid sensitive copies.");
                let hint=if cfg!(target_os="macos"){"Foreground bundle ID, e.g. com.apple.TextEdit"}else if cfg!(target_os="linux"){"X11 window class, e.g. Mousepad"}else{"Clipboard owner process, e.g. notepad"};
                ui.add(egui::TextEdit::singleline(&mut self.source).hint_text(hint).char_limit(256));
                ui.checkbox(&mut self.rich,"Include RTF and HTML (may contain hidden data)");
                ui.checkbox(&mut self.images,"Include PNG images (pixels are stored without OCR)");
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
pub fn copy_rich(ctx: &egui::Context, clip: &clipboard::Clip) -> Receiver<Result<Value, String>> {
    start(
        ctx,
        json!({"formatted":true,"text":clip.text,"rtf":clip.rtf,"html":clip.html}),
    )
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
    #[cfg(target_os = "linux")]
    if payload.get("source").is_some() {
        return x11::read(&payload);
    }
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
            .take((24 * MAX + 4096) as u64)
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
    if (arg.pngCopy) {
        const bytes=$.NSData.alloc.initWithBase64EncodedStringOptions(arg.pngCopy,0);
        if (!bytes || bytes.length>4194304) return JSON.stringify({ok:false});
        const item=$.NSPasteboardItem.alloc.init;
        if (!item.setDataForType(bytes,'public.png')) return JSON.stringify({ok:false});
        board.clearContents;
        return JSON.stringify({ok:!!board.writeObjects([item]),sequence:Number(board.changeCount)});
    }
    if (arg.gifCopy) {
        const url=$.NSURL.fileURLWithPath(arg.gifCopy);
        board.clearContents;
        return JSON.stringify({ok:!!board.writeObjects([url]),sequence:Number(board.changeCount)});
    }
    if (arg.formatted) {
        const item=$.NSPasteboardItem.alloc.init;
        if (!item.setStringForType(arg.text,$.NSPasteboardTypeString)) return JSON.stringify({ok:false});
        for (const [type,value] of [['public.rtf',arg.rtf],['public.html',arg.html]]) {
            if (value && !item.setDataForType($(value).dataUsingEncoding($.NSUTF8StringEncoding),type)) return JSON.stringify({ok:false});
        }
        board.clearContents;
        return JSON.stringify({ok:!!board.writeObjects([item]),sequence:Number(board.changeCount)});
    }
    const sequence=Number(board.changeCount);
    const skip=JSON.stringify({sequence});
    if (arg.paste && arg.expected!=null && arg.expected!==sequence) return skip;
    if (!arg.paste && (arg.sequence===null || arg.sequence===sequence)) return skip;
    const types=ObjC.deepUnwrap(board.types);
    if (!types || types.some(t=>/concealed|transient|autogenerated|restored|password|keepass|typeit4me|private|sensitive/i.test(t))) return skip;
    const front=()=>$.NSWorkspace.sharedWorkspace.frontmostApplication;
    const source=ObjC.unwrap(front().bundleIdentifier);
    const pid=front().processIdentifier;
    if (!source || /password|keepass|bitwarden|dashlane|roboform|protonpass|nordpass/i.test(source)) return skip;
    if (!arg.paste && source.toLowerCase()!==arg.source.toLowerCase()) return skip;
    if (types.includes('org.nspasteboard.source') && ObjC.unwrap(board.stringForType('org.nspasteboard.source'))!==source) return skip;
    if (arg.images && types.includes('public.png')) {
        const data=board.dataForType('public.png');
        if (!data || data.length>4194304 || board.changeCount!==sequence || front().processIdentifier!==pid) return skip;
        return JSON.stringify({sequence,source,png:ObjC.unwrap(data.base64EncodedStringWithOptions(0)),concealed:false});
    }
    if (arg.pngPaste) {
        if (!arg.expected || !types.includes('public.png') || board.pasteboardItems.count!==1) return skip;
    } else if (arg.gif) {
        if (!arg.expected || !types.includes('public.file-url') || board.pasteboardItems.count!==1) return skip;
        const file=$.NSURL.URLWithString(board.stringForType('public.file-url'));
        if (!file || !file.isFileURL || ObjC.unwrap(file.path)!==arg.paste) return skip;
    } else {
        function flavor(type) {
            if (!arg.rich || !types.includes(type)) return '';
            const value=board.dataForType(type);
            if (!value || value.length>262144) return '';
            return ObjC.unwrap($.NSString.alloc.initWithDataEncoding(value,$.NSUTF8StringEncoding)) || '';
        }
        const rtf=flavor('public.rtf'),html=flavor('public.html');
        const text=ObjC.unwrap(board.stringForType($.NSPasteboardTypeString));
        if (!text || text.length>262144 || board.changeCount!==sequence || front().processIdentifier!==pid) return skip;
        if (!arg.paste) return JSON.stringify({sequence,source,text,rtf,html,concealed:false});
        if (arg.paste!==text) return skip;
    }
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
 if ($q.pngCopy) {
   Add-Type -AssemblyName System.Drawing
   $bytes=[Convert]::FromBase64String($q.pngCopy)
   if ($bytes.Length -gt 4194304) {return @{ok=$false}}
   $stream=[IO.MemoryStream]::new($bytes)
   try {
     $bitmap=[Drawing.Bitmap]::new($stream)
     try {
       [Windows.Forms.Clipboard]::SetImage($bitmap)
       return @{ok=$true;sequence=[Paste]::GetClipboardSequenceNumber()}
     } finally { $bitmap.Dispose() }
   } finally { $stream.Dispose() }
 }
 if ($q.gifCopy) {
   $files=[Collections.Specialized.StringCollection]::new()
   [void]$files.Add([string]$q.gifCopy)
   [Windows.Forms.Clipboard]::SetFileDropList($files)
   return @{ok=$true;sequence=[Paste]::GetClipboardSequenceNumber()}
 }
 if ($q.formatted) {
   $out=[Windows.Forms.DataObject]::new()
   $out.SetData('UnicodeText',$false,[string]$q.text)
   if ($q.rtf) { $out.SetData('Rich Text Format',$false,[string]$q.rtf) }
   if ($q.html) { $out.SetData('HTML Format',$false,[string]$q.html) }
   [Windows.Forms.Clipboard]::SetDataObject($out,$true)
   return @{ok=$true;sequence=[Paste]::GetClipboardSequenceNumber()}
 }
 $seq=[Paste]::GetClipboardSequenceNumber()
 if (!$seq) { throw 'Clipboard unavailable' }
 $skip=@{sequence=$seq}
 if ($q.paste -and $null -ne $q.expected -and $q.expected -ne $seq) {return $skip}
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
 if ($q.pngPaste) {
   if (!$q.expected -or ![Windows.Forms.Clipboard]::ContainsImage()) {return $skip}
   return @{ok=[Paste]::Apply($seq)}
 }
 if ($q.gif) {
   if (!$q.expected -or !$data.GetDataPresent('FileDrop',$false)) {return $skip}
   $files=$data.GetData('FileDrop',$false)
   if ($files.Length -ne 1 -or $files[0] -cne $q.paste) {return $skip}
   return @{ok=[Paste]::Apply($seq)}
 }
 if ($q.images -and $data.GetDataPresent('Bitmap',$false)) {
   Add-Type -AssemblyName System.Drawing
   $image=[Windows.Forms.Clipboard]::GetImage()
   if (!$image) {return $skip}
   $stream=[IO.MemoryStream]::new()
   try {
     if (([long]$image.Width * $image.Height) -gt 8000000) {return $skip}
     $image.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
     if ($stream.Length -gt 4194304 -or $seq -ne [Paste]::GetClipboardSequenceNumber()) {return $skip}
     return @{sequence=$seq;source=$source;png=[Convert]::ToBase64String($stream.ToArray());concealed=$false}
   } finally { $image.Dispose();$stream.Dispose() }
 }
 if (!$data.GetDataPresent('UnicodeText',$false)) {return $skip}
 $rtf=''; $html=''
 if ($q.rich -and $data.GetDataPresent('Rich Text Format',$false)) { $rtf=$data.GetData('Rich Text Format',$false) }
 if ($q.rich -and $data.GetDataPresent('HTML Format',$false)) { $html=$data.GetData('HTML Format',$false) }
 if ($rtf -isnot [string] -or $rtf.Length -gt 262144) { $rtf='' }
 if ($html -isnot [string] -or $html.Length -gt 262144) { $html='' }
 $text=$data.GetData('UnicodeText',$false)
 if (!$text -or $text.Length -gt 262144 -or $seq -ne [Paste]::GetClipboardSequenceNumber()) {return $skip}
 if ($q.paste) { return @{ok=($text.Equals($q.paste) -and [Paste]::Apply($seq))} }
 return @{sequence=$seq;source=$source;text=$text;rtf=$rtf;html=$html;concealed=$false}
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
    fn chat_cannot_inherit_capture_consent_or_pending_clipboard_paste() {
        let mut app = Launcher::new(Default::default(), true);
        let ctx = egui::Context::default();
        app.mode = "ai".into();
        assert!(paste_back(&ctx, &app, "Example").is_err());
        app.demo = false;
        let mut monitor = Monitor {
            source: "Editor".into(),
            enabled: true,
            images: true,
            rich: true,
            ..Default::default()
        };
        queue_paste(&ctx, "Example", None);
        monitor.tick(&ctx, &app);
        assert!(!monitor.enabled && !monitor.images && !monitor.rich && monitor.source.is_empty());
        assert!(ctx.data(|d| d.get_temp::<Pending>(pending_id())).is_none());
        schedule(&ctx, "Example", None, "ai");
        app.mode = "clipboard".into();
        monitor.tick(&ctx, &app);
        assert!(ctx.data(|d| d.get_temp::<Pending>(pending_id())).is_none());
        app.mode = "ai".into();
        app.options.insert("clipboard.enabled".into(), false.into());
        assert!(paste_back(&ctx, &app, "Example").is_err());
    }

    #[test]
    fn plugin_paste_requires_consent_and_expires_on_mode_change() {
        let mut app = Launcher::new(Default::default(), true);
        let ctx = egui::Context::default();
        app.mode = "plugin".into();
        assert!(paste_back(&ctx, &app, "sample").is_err());
        app.demo = false;
        app.options.insert("clipboard.enabled".into(), false.into());
        assert!(paste_back(&ctx, &app, "sample").is_err());
        app.options.insert("clipboard.enabled".into(), true.into());
        assert_eq!(paste_back(&ctx, &app, "sample").is_ok(), SUPPORTED);
        app.mode = "clipboard".into();
        Monitor::default().tick(&ctx, &app);
        assert!(ctx.data(|d| d.get_temp::<Pending>(pending_id())).is_none());
    }

    #[test]
    fn gif_file_requests_are_scoped_and_never_monitor() {
        let home = std::env::temp_dir().join(format!("silex-paste-gif-{}", std::process::id()));
        std::fs::create_dir(&home).unwrap();
        let file = home.join("Demo file.GIF");
        std::fs::write(&file, b"GIF89a synthetic").unwrap();
        let mut app = Launcher::new(home.clone(), true);
        app.mode = "gif".into();
        let ctx = egui::Context::default();
        assert!(queue_gif(&ctx, &app, &file, 47).is_err());
        app.demo = false;
        assert!(queue_gif(&ctx, &app, &file, 0).is_err());
        let mut pending = Pending {
            png: None,
            receipt: None,
            origin: "gif".into(),
            text: file.to_string_lossy().into_owned(),
            sequence: Some(47),
            due: Instant::now() + DELAY,
        };
        assert_eq!(
            pending.payload().unwrap(),
            json!({"paste":file,"gif":true,"expected":47})
        );
        pending.sequence = None;
        assert!(pending.payload().is_none());
        schedule(&ctx, &pending.text, Some(47), "gif");
        assert!(cancel_gif(&ctx));
        assert!(!cancel_gif(&ctx));
        schedule(&ctx, &pending.text, Some(47), "gif");
        let mut monitor = Monitor {
            enabled: true,
            rich: true,
            images: true,
            source: "Editor".into(),
            ..Default::default()
        };
        monitor.tick(&ctx, &app);
        assert!(!monitor.enabled && !monitor.images && !monitor.rich && monitor.source.is_empty());
        app.mode = "ai".into();
        monitor.tick(&ctx, &app);
        assert!(ctx.data(|d| d.get_temp::<Pending>(pending_id())).is_none());
        assert!(queue_gif(&ctx, &app, &file, 47).is_err());
        app.mode = "gif".into();
        app.options.insert("clipboard.enabled".into(), false.into());
        assert!(queue_gif(&ctx, &app, &file, 47).is_err());
        std::fs::write(&file, b"renamed non-GIF").unwrap();
        assert!(gif_path(&file).is_err());
        std::fs::remove_dir_all(home).unwrap();
        pending.sequence = Some(47);
        assert!(pending.payload().is_none());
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

    #[test]
    fn native_formats_are_separate_opt_ins() {
        let root =
            std::env::temp_dir().join(format!("silex-formats-{}", getrandom::u64().unwrap()));
        let mut m = Monitor {
            enabled: true,
            source: "Editor".into(),
            sequence: Some(5),
            ..Default::default()
        };
        let row = |seq: u64| json!({"sequence":seq,"source":"Editor","text":"note","html":"<b>note</b>","rtf":"{\\rtf1 note}","concealed":false});
        m.apply(&root, row(6)).unwrap();
        let plain = clipboard::snapshot(&root).unwrap().items.remove(0);
        assert!(plain.html.is_empty() && plain.rtf.is_empty());
        m.rich = true;
        m.apply(&root, row(7)).unwrap();
        let rich = clipboard::snapshot(&root).unwrap().items.remove(0);
        assert_eq!(rich.html, "<b>note</b>");
        assert_eq!(rich.rtf, "{\\rtf1 note}");
        let mut private = row(8);
        private["html"] = "-----BEGIN TEST PRIVATE KEY-----".into();
        m.apply(&root, private).unwrap();
        assert_eq!(clipboard::snapshot(&root).unwrap().items[0], rich);
        m.apply(
            &root,
            json!({"sequence":9,"source":"Editor","png":"invalid","concealed":false}),
        )
        .unwrap();
        m.images = true;
        m.apply(
            &root,
            json!({"sequence":10,"source":"Editor","png":"invalid","concealed":true}),
        )
        .unwrap();
        assert!(
            m.apply(
                &root,
                json!({"sequence":11,"source":"Editor","png":"invalid","concealed":false})
            )
            .is_err()
        );
        m.stop();
        assert!(!m.images && !m.rich);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn queued_receipts_require_positive_reply_and_drop_on_replacement() {
    let ctx = egui::Context::default();
    let (sent, received) = mpsc::channel();
    schedule_with_receipt(&ctx, "one", None, "clipboard", Some(sent));
    schedule(&ctx, "two", None, "clipboard");
    assert_eq!(received.try_recv(), Err(TryRecvError::Disconnected));
    let mut monitor = Monitor::default();
    for (result, success) in [
        (Err("failure".into()), false),
        (Ok(json!({"ok":false})), false),
        (Ok(json!({"ok":true})), true),
    ] {
        let (sent, received) = mpsc::channel();
        monitor.receipt = Some(sent);
        monitor.finish_paste(result);
        assert_eq!(received.try_recv().is_ok(), success);
        assert_eq!(received.try_recv(), Err(TryRecvError::Disconnected));
    }
}

#[test]
fn png_delay_begins_only_after_a_valid_sequence_and_cancellation_drops_receipt() {
    for response in [
        json!({"ok":false}),
        json!({"ok":true,"sequence":0}),
        json!({"ok":true,"sequence":41}),
    ] {
        let (tx, rx) = mpsc::channel();
        let (sent, receipt) = mpsc::channel();
        let mut pending = Pending::writing_png(rx, sent);
        let now = Instant::now() + DELAY;
        assert!(pending.poll_png(now).is_ok());
        assert!(pending.payload().is_none());
        tx.send(Ok(response.clone())).unwrap();
        let result = pending.poll_png(now);
        if response["sequence"] == 41 {
            assert!(result.is_ok());
            assert_eq!(pending.due, now + DELAY);
            assert_eq!(
                pending.payload().unwrap(),
                json!({"paste":true,"pngPaste":true,"expected":41})
            );
            pending.sequence = None;
        } else {
            assert!(result.is_err());
        }
        assert!(pending.payload().is_none());
        drop(pending);
        assert_eq!(receipt.try_recv(), Err(TryRecvError::Disconnected));
    }
}
