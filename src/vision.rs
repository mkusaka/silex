//! Explicit, local OCR and screenshot discovery. Never capture on entry or while typing.
use eframe::egui::{self, Color32};
use silex::{
    Launcher,
    services::{Cancel, checked},
};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::Ordering,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::SystemTime,
};
const MAX: usize = 32 * 1024 * 1024;
type Res<T> = Result<T, String>;

fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpeg" | "jpg"))
}
pub(crate) fn file_bytes(path: &Path) -> Res<Vec<u8>> {
    if !path.is_absolute()
        || !supported(path)
        || !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= MAX as u64)
    {
        return Err("Choose an absolute PNG or JPEG file path up to 32 MiB.".into());
    }
    let mut data = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX as u64 + 1).read_to_end(&mut data))
        .map_err(|_| "Could not read the chosen image.")?;
    Ok(data)
}
fn dimensions(data: &[u8]) -> Option<(u32, u32)> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
        return Some((
            u32::from_be_bytes(data.get(16..20)?.try_into().ok()?),
            u32::from_be_bytes(data.get(20..24)?.try_into().ok()?),
        ));
    }
    let mut rest = data.strip_prefix(&[0xff, 0xd8])?;
    for _ in 0..512 {
        if rest.first() != Some(&0xff) {
            return None;
        }
        while rest.first() == Some(&0xff) {
            rest = &rest[1..];
        }
        let marker = *rest.first()?;
        let size = u16::from_be_bytes(rest.get(1..3)?.try_into().ok()?) as usize;
        if size < 2 {
            return None;
        }
        let segment = rest.get(1..=size)?;
        if matches!(marker,0xc0..=0xc3|0xc5..=0xc7|0xc9..=0xcb|0xcd..=0xcf) {
            return Some((
                u16::from_be_bytes(segment.get(5..7)?.try_into().ok()?).into(),
                u16::from_be_bytes(segment.get(3..5)?.try_into().ok()?).into(),
            ));
        }
        if marker == 0xda {
            return None;
        }
        rest = &rest[size + 1..];
    }
    None
}
fn language(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.split('+').all(|tag| {
            !tag.is_empty() && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}
pub(crate) fn recognize(data: Vec<u8>, lang: &str, flag: &Cancel) -> Res<String> {
    if !language(lang) {
        return Err("Enter a Tesseract language such as eng or jpn+eng.".into());
    }
    if data.len() > MAX
        || !dimensions(&data)
            .is_some_and(|(w, h)| w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 32_000_000)
    {
        return Err("Choose a PNG or JPEG up to 32 MiB and 32 megapixels.".into());
    }
    let mut cmd = Command::new(if cfg!(windows) {
        "tesseract.exe"
    } else {
        "tesseract"
    });
    cmd.args(["stdin", "stdout", "-l", lang])
        .env("OMP_THREAD_LIMIT", "2");
    let out = checked(&mut cmd, Some(data), 512 * 1024, flag, 30)
        .map_err(|_| "OCR failed. Check Tesseract and installed languages.")?;
    let text = String::from_utf8(out).map_err(|_| "Invalid OCR text.")?;
    if text.trim().is_empty() {
        return Err("No text recognized.".into());
    }
    Ok(text.trim().into())
}
fn geometry(text: &str) -> bool {
    let Some((xy, wh)) = text.trim().split_once(' ') else {
        return false;
    };
    let Some((x, y)) = xy.split_once(',') else {
        return false;
    };
    let Some((w, h)) = wh.split_once('x') else {
        return false;
    };
    let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) else {
        return false;
    };
    x.parse::<i32>().is_ok()
        && y.parse::<i32>().is_ok()
        && w > 0
        && h > 0
        && u64::from(w) * u64::from(h) <= 32_000_000
}
fn windows_picker() -> Command {
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-STA",
        "-Command",
    ]);
    cmd
}

const WINDOWS_PICKER: &str = concat!(
    "$ErrorActionPreference='Stop'\n",
    "Add-Type -ReferencedAssemblies System.Drawing,System.Windows.Forms -TypeDefinition @'\n",
    include_str!("vision/region.cs"),
    "\n'@\n"
);

fn windows_region(stop: &Cancel) -> Res<Vec<u8>> {
    let mut cmd = windows_picker();
    cmd.arg(format!("{WINDOWS_PICKER}[SilexScreenRegion]::Choose()"));
    let data = checked(&mut cmd, None, MAX, stop, 60)?;
    if data.is_empty() {
        return Err("No screen region selected.".into());
    }
    Ok(data)
}

fn region(stop: &Cancel) -> Res<Vec<u8>> {
    match std::env::consts::OS {
        "windows" => windows_region(stop),
        "linux" if std::env::var_os("WAYLAND_DISPLAY").is_some() => {
            let bounds = checked(&mut Command::new("slurp"), None, 128, stop, 60)?;
            let bounds = std::str::from_utf8(&bounds)
                .map_err(|_| "Invalid selection.")?
                .trim();
            if !geometry(bounds) {
                return Err("Select a smaller region.".into());
            }
            checked(
                Command::new("grim").args(["-g", bounds, "-"]),
                None,
                MAX,
                stop,
                15,
            )
        }
        "linux" => checked(
            Command::new("import").args(["-silent", "png:-"]),
            None,
            MAX,
            stop,
            60,
        ),
        "macos" => {
            let nonce = getrandom::u64().map_err(|_| "No temporary path.")?;
            let root = std::env::temp_dir().join(format!("silex-ocr-{nonce:016x}"));
            let mut dir = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                dir.mode(0o700);
            }
            dir.recursive(false)
                .create(&root)
                .map_err(|_| "Cannot create capture folder.")?;
            let path = root.join("selection.png");
            let result = checked(
                Command::new("/usr/sbin/screencapture")
                    .args(["-i", "-s", "-t", "png"])
                    .arg(&path),
                None,
                4096,
                stop,
                60,
            )
            .and_then(|_| file_bytes(&path));
            let _ = fs::remove_file(path);
            let _ = fs::remove_dir(root);
            result
        }
        _ => Err("Save a selection to a file, then choose that file.".into()),
    }
}

#[derive(Default)]
struct Shot {
    path: PathBuf,
    name: String,
    bytes: u64,
    modified: Option<SystemTime>,
}
fn shot(path: PathBuf) -> Option<Shot> {
    let name = path.file_name()?.to_str()?.to_owned();
    if !supported(&path) || name.starts_with('.') || name.chars().any(char::is_control) {
        return None;
    }
    let m = path.symlink_metadata().ok()?;
    if !m.is_file() {
        return None;
    }
    Some(Shot {
        path,
        name,
        bytes: m.len(),
        modified: m.modified().ok(),
    })
}
fn screenshots(folder: &Path, query: &str, spotlight: bool, stop: &Cancel) -> Res<Vec<Shot>> {
    let mut items = Vec::new();
    if spotlight && cfg!(target_os = "macos") {
        let mut predicate = String::from("kMDItemIsScreenCapture == 1");
        if !query.trim().is_empty() {
            if query.len() > 96
                || !query
                    .chars()
                    .all(|c| c.is_alphanumeric() || " -_.".contains(c))
            {
                return Err("Use a plain word or phrase for Spotlight.".into());
            }
            predicate.push_str(&format!(
                " && (kMDItemFSName == '*{query}*'cd || kMDItemTextContent == '*{query}*'cd)"
            ));
        }
        let bytes = checked(
            Command::new("/usr/bin/mdfind").arg("-0").arg(predicate),
            None,
            2 * 1024 * 1024,
            stop,
            12,
        )?;
        for path in bytes
            .split(|b| *b == 0)
            .filter_map(|p| std::str::from_utf8(p).ok())
            .take(4096)
        {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if let Some(s) = shot(path.into()) {
                items.push(s);
            }
        }
    } else {
        if !folder.is_absolute() || !folder.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err("Choose an absolute folder path without a final symlink.".into());
        }
        for entry in fs::read_dir(folder)
            .map_err(|_| "Cannot read that folder.")?
            .take(4096)
            .flatten()
        {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if let Some(s) = shot(entry.path()) {
                items.push(s);
            }
        }
    }
    items.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
    Ok(items)
}
enum Reply {
    Text(String),
    List(Vec<Shot>, bool),
}
struct Pending {
    flag: Cancel,
    rx: Receiver<Res<Reply>>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.flag.store(true, Ordering::Relaxed);
    }
}
#[derive(Default)]
pub struct Vision {
    mode: String,
    demo: bool,
    location: String,
    query: String,
    lang: String,
    notice: String,
    text: String,
    items: Vec<Shot>,
    spotlight: bool,
    pending: Option<Pending>,
}
impl Vision {
    fn run(
        &mut self,
        ctx: &egui::Context,
        job: impl FnOnce(&Cancel) -> Res<Reply> + Send + 'static,
    ) {
        if self.demo || self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let flag = Cancel::default();
        let cancel = flag.clone();
        let ctx = ctx.clone();
        self.notice.clear();
        self.text.clear();
        match std::thread::Builder::new()
            .name("silex-vision".into())
            .spawn(move || {
                let _ = tx.send(job(&cancel));
                ctx.request_repaint();
            }) {
            Ok(_) => self.pending = Some(Pending { flag, rx }),
            Err(_) => self.notice = "Could not start a worker.".into(),
        }
    }
    fn poll(&mut self) {
        let Some(p) = &self.pending else { return };
        let reply = match p.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(_) => Err("Worker stopped.".into()),
        };
        self.pending = None;
        match reply {
            Ok(Reply::Text(t)) => self.text = t,
            Ok(Reply::List(items, spotlight)) => {
                self.items = items;
                self.spotlight = spotlight;
                if self.items.is_empty() {
                    self.notice = "No images found.".into();
                }
            }
            Err(e) => self.notice = e,
        }
    }
    fn open(&mut self, app: &Launcher) {
        *self = Self {
            mode: app.mode.clone(),
            demo: app.demo,
            lang: "eng".into(),
            ..Default::default()
        };
        if app.demo {
            if app.mode == "ocr" {
                self.text = "Design review\nWednesday · 10:30\nRoom 4".into();
            } else {
                self.items = [
                    "Screenshot — Design review.png",
                    "Screenshot — Agenda.jpg",
                    "Screenshot — Roadmap.png",
                ]
                .into_iter()
                .map(|name| Shot {
                    name: name.into(),
                    bytes: 748000,
                    ..Default::default()
                })
                .collect();
            }
        }
    }
    fn read(&mut self, ctx: &egui::Context, path: Option<PathBuf>) {
        if !language(&self.lang) {
            self.notice = "Use installed language IDs, for example eng+jpn.".into();
            return;
        }
        let lang = self.lang.clone();
        self.run(ctx, move |flag| {
            let bytes = match path {
                Some(file) => file_bytes(&file)?,
                None => region(flag)?,
            };
            recognize(bytes, &lang, flag).map(Reply::Text)
        });
    }
    pub fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        if self.mode != app.mode || self.demo != app.demo {
            self.open(app);
        }
        self.poll();
        let shots = self.mode == "screenshots";
        ui.horizontal_wrapped(|ui| {
            ui.heading(if shots {
                "Search Screenshots"
            } else {
                "Screen OCR"
            });
            if app.demo {
                ui.weak("Demo · synthetic example");
            }
            if self.pending.is_some() {
                ui.spinner();
                if ui.button("Cancel").clicked() {
                    self.pending = None;
                }
            }
        });
        if !self.notice.is_empty() {
            ui.colored_label(Color32::from_rgb(252, 188, 132), &self.notice);
        }
        ui.add_enabled_ui(self.pending.is_none(), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.weak("Local Tesseract language");
                ui.add(
                    egui::TextEdit::singleline(&mut self.lang)
                        .desired_width(100.)
                        .char_limit(64),
                );
                if ui.button("Clear").clicked() {
                    self.open(app);
                }
            });
            ui.add(
                egui::TextEdit::singleline(&mut self.location)
                    .desired_width(f32::INFINITY)
                    .hint_text(if shots {
                        "Absolute screenshots folder"
                    } else {
                        "Absolute path to a PNG or JPEG"
                    }),
            );
            if shots {
                self.list(ui);
            } else {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !self.demo && !self.location.is_empty(),
                            egui::Button::new("Read image"),
                        )
                        .clicked()
                    {
                        self.read(ui.ctx(), Some(self.location.clone().into()));
                    }
                    if cfg!(any(target_os = "linux", target_os = "macos", windows))
                        && ui
                            .add_enabled(!self.demo, egui::Button::new("Select screen region"))
                            .clicked()
                    {
                        self.read(ui.ctx(), None);
                    }
                });
                if cfg!(windows) && !self.demo {
                    ui.weak("Drag a region, then press Enter to capture or Esc to cancel.");
                }
                ui.weak("Processing stays on this computer. Text is copied only on request.");
            }
        });
        if !self.text.is_empty() {
            ui.separator();
            if ui
                .add_enabled(!self.demo, egui::Button::new("Copy text"))
                .clicked()
            {
                ui.ctx().copy_text(self.text.clone());
            }
            egui::ScrollArea::vertical()
                .id_salt("ocr-text")
                .show(ui, |ui| {
                    ui.add(egui::Label::new(&self.text).wrap().selectable(true))
                });
        }
    }
    fn list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Name or Spotlight text")
                    .char_limit(96),
            );
            for (label, spotlight) in [("Scan folder", false), ("Search Spotlight", true)] {
                if spotlight && !cfg!(target_os = "macos") {
                    continue;
                }
                if ui
                    .add_enabled(
                        !self.demo && (spotlight || !self.location.is_empty()),
                        egui::Button::new(label),
                    )
                    .clicked()
                {
                    let path = PathBuf::from(&self.location);
                    let query = self.query.clone();
                    self.run(ui.ctx(), move |flag| {
                        screenshots(&path, &query, spotlight, flag)
                            .map(|items| Reply::List(items, spotlight))
                    });
                }
            }
        });
        let query = self.query.to_lowercase();
        let mut selected = None;
        egui::ScrollArea::vertical()
            .id_salt("shots")
            .max_height(if self.text.is_empty() { 230. } else { 88. })
            .show(ui, |ui| {
                for item in &self.items {
                    let name = item.name.to_lowercase();
                    if !self.spotlight && !query.split_whitespace().all(|part| name.contains(part))
                    {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!self.demo, egui::Button::new("Read text"))
                            .clicked()
                        {
                            selected = Some(item.path.clone());
                        }
                        if ui
                            .add_enabled(!self.demo, egui::Button::new("Copy path"))
                            .clicked()
                        {
                            ui.ctx().copy_text(item.path.to_string_lossy().into_owned());
                        }
                        ui.weak(format!("{} KiB", item.bytes.div_ceil(1024)));
                        ui.add(egui::Label::new(&item.name).truncate());
                    });
                }
            });
        if let Some(path) = selected {
            self.read(ui.ctx(), Some(path));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Requires FFmpeg with drawtext and Tesseract with English data"]
    fn synthetic_ocr() {
        let flag = Cancel::default();
        let data=checked(Command::new("ffmpeg").args([
            "-v","error","-f","lavfi","-i",
            "color=c=white:s=900x150,drawtext=text=HELLO WORLD:fontcolor=black:fontsize=80:x=40:y=20",
            "-threads","1","-frames:v","1","-f","image2pipe","-vcodec","png","pipe:1",
        ]),None,MAX,&flag,15).unwrap();
        assert_eq!(recognize(data, "eng", &flag).unwrap(), "HELLO WORLD");
    }
    #[test]
    fn windows_capture_requires_an_explicit_selection_and_review() {
        let canceled = Cancel::default();
        canceled.store(true, Ordering::Relaxed);
        assert!(windows_region(&canceled).is_err());
        assert!(!WINDOWS_PICKER.contains("Clipboard"));
        assert!(!WINDOWS_PICKER.contains("::Choose()"));
        let confirm = WINDOWS_PICKER
            .find("form.ShowDialog() != DialogResult.OK")
            .unwrap();
        let capture = WINDOWS_PICKER
            .find("graphics.CopyFromScreen(selection.Location")
            .unwrap();
        assert!(confirm < capture);
        assert_eq!(WINDOWS_PICKER.matches("CopyFromScreen").count(), 1);
        assert!(WINDOWS_PICKER.contains("Keys.Enter && !dragging && SilexSelection.Valid(box)"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_picker_geometry_without_opening_a_window() {
        let script = r#"
$a=[SilexSelection]::Fit(140,80,5,7,120,100)
if ($a.X -ne 5 -or $a.Y -ne 7 -or $a.Width -ne 115 -or $a.Height -ne 73) { exit 1 }
$b=[SilexSelection]::Fit(-40,-10,30,20,100,100)
if ($b.X -ne 0 -or $b.Y -ne 0 -or $b.Width -ne 30 -or $b.Height -ne 20) { exit 2 }
if ([SilexSelection]::Valid([SilexSelection]::Fit(1,2,1,3,4,5))) { exit 3 }
if ([SilexSelection]::Valid([SilexSelection]::Fit(0,0,8000,4001,9000,6000))) { exit 4 }
if (-not [SilexSelection]::Valid([SilexSelection]::Fit(0,0,8000,4000,9000,6000))) { exit 5 }
"#;
        let mut command = windows_picker();
        command.arg(format!("{WINDOWS_PICKER}{script}"));
        let out = checked(&mut command, None, 1024, &Cancel::default(), 30).unwrap();
        assert!(out.is_empty());
    }

    #[test]
    fn input_guards_and_jpeg_segment_boundaries() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x12\0\0\0\x34";
        let jpeg = b"\xff\xd8\xff\xe0\0\x04ab\xff\xc0\0\x07\x08\0\x34\0\x12";
        for image in [png.as_slice(), jpeg.as_slice()] {
            assert_eq!(dimensions(image), Some((18, 52)));
            for n in 0..image.len() {
                assert_eq!(dimensions(&image[..n]), None);
            }
        }
        for invalid in ["", "eng+", "-h", "eng/jpn", "en;us", "a b"] {
            assert!(!language(invalid));
        }
        assert!(language("eng+jpn"));
        assert!(geometry("-50,10 100x100"));
        for invalid in ["a,b 20x30", "1,2 0x50", "1,2 9x3 extra", "1,2 10000x10000"] {
            assert!(!geometry(invalid));
        }
        assert!(recognize(b"bad".to_vec(), "eng", &Cancel::default()).is_err());
    }
    #[test]
    fn demo_never_dispatches_and_clears_text_on_navigation() {
        let mut app = Launcher::new(PathBuf::new(), true);
        app.set_mode("ocr").unwrap();
        let mut v = Vision::default();
        let ctx = egui::Context::default();
        for mode in ["ocr", "screenshots"] {
            app.set_mode(mode).unwrap();
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| v.show(ui, &app));
            });
            v.run(&ctx, |_| panic!("unexpected dispatch"));
            assert!(v.pending.is_none());
            assert_eq!(v.text.is_empty(), mode == "screenshots");
        }
        assert_eq!(v.items.len(), 3);
    }
    #[test]
    fn local_listing_never_recurses_or_follows_links() {
        let root = std::env::temp_dir().join(format!("silex-vision-{}", getrandom::u64().unwrap()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("nested.png")).unwrap();
        for file in [
            "a.png",
            "b.JPEG",
            ".private.jpg",
            "text.txt",
            "nested.png/no.jpg",
        ] {
            fs::write(root.join(file), "not an image").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("a.png"), root.join("link.png")).unwrap();
        let result = screenshots(&root, "", false, &Default::default()).unwrap();
        assert_eq!(result.len(), 2);
        let flag = Cancel::default();
        flag.store(true, Ordering::Relaxed);
        assert!(screenshots(&root, "", false, &flag).unwrap().is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
