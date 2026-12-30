//! A camera command always opens a primer. Discovery, live preview, copying
//! and saving each require a separate user action.
mod actions;
mod scan;
mod stream;

use super::{Receiver, egui, mpsc};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use stream::{Device, Preview};

const W: usize = 960;
const H: usize = 540;

fn encode(rgba: &[u8]) -> Result<Vec<u8>, String> {
    if rgba.len() != W * H * 4 {
        return Err("Incomplete camera frame".into());
    }
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, W as u32, H as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgba).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
    }
    Ok(bytes)
}
fn photo_dir(home: &Path) -> PathBuf {
    if std::env::var_os("SILEX_HOME").is_none()
        && std::env::var_os("SWITCHBLADE_HOME").is_none()
        && let Some(parent) = home.parent()
        && home.ends_with(".silex")
    {
        parent.join("Pictures/Silex")
    } else {
        home.join("share/photos")
    }
}
fn save(dir: &Path, rgba: &[u8]) -> Result<PathBuf, String> {
    let bytes = encode(rgba)?;
    silex::private_dir(dir).map_err(|_| "Could not create photo folder")?;
    if dir.is_symlink() {
        return Err("Photo folder cannot be a symbolic link".into());
    }
    let name = format!(
        "Silex-{}-{:08x}.png",
        chrono::Local::now().format("%Y%m%d-%H%M%S"),
        getrandom::u32().map_err(|_| "Could not name the photo")?
    );
    let path = dir.join(name);
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|_| "Cannot create the photo")?;
    if file
        .write_all(&bytes)
        .and_then(|_| file.sync_all())
        .is_err()
    {
        drop(file);
        let _ = fs::remove_file(&path);
        return Err("Photo could not be saved".into());
    }
    Ok(path)
}

pub(super) struct Camera {
    demo: bool,
    menu: Option<actions::Menu>,
    devices: Vec<Device>,
    selected: usize,
    discovering: Option<Receiver<Result<Vec<Device>, String>>>,
    preview: Option<Preview>,
    frame: Option<egui::ColorImage>,
    texture: Option<egui::TextureHandle>,
    hit: Option<(scan::Hit, Instant)>,
    mirrored: bool,
    message: String,
    saved: Option<PathBuf>,
    shutter: Option<Instant>,
    count: u32,
}
impl Camera {
    #[cfg(feature = "capture")]
    pub(super) fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    pub(super) fn new(ctx: &egui::Context, demo: bool, scan: Option<&str>) -> Self {
        let mut panel = Self {
            demo,
            menu: None,
            devices: Vec::new(),
            selected: 0,
            discovering: None,
            preview: None,
            frame: None,
            texture: None,
            hit: None,
            mirrored: true,
            message: String::new(),
            saved: None,
            shutter: None,
            count: 0,
        };
        if demo && let Some(code) = scan {
            match code {
                "qr" => panel.sample(ctx, scan::qr_fixture()),
                "barcode" => panel.sample(ctx, scan::fixture()),
                _ => {
                    if let Some((kind, payload, bounds)) = crate::startup::camera_fixture(code) {
                        // Raw scanner records describe overlays, not encoded image data.
                        panel.update(ctx, &[35, 38, 42, 255].repeat(W * H));
                        panel.hit = Some((
                            scan::Hit {
                                kind,
                                payload,
                                bounds,
                            },
                            Instant::now(),
                        ));
                    }
                }
            }
        }
        panel
    }

    fn sample(&mut self, ctx: &egui::Context, rgba: Vec<u8>) {
        self.hit = scan::detect(&rgba).map(|hit| (hit, Instant::now()));
        self.update(ctx, &rgba);
    }

    fn update(&mut self, ctx: &egui::Context, rgba: &[u8]) {
        let image = egui::ColorImage::from_rgba_unmultiplied([W, H], rgba);
        if let Some(texture) = &mut self.texture {
            texture.set(image.clone(), egui::TextureOptions::LINEAR)
        } else {
            self.texture = Some(ctx.load_texture(
                "camera-preview",
                image.clone(),
                egui::TextureOptions::LINEAR,
            ));
        }
        self.frame = Some(image);
    }
    fn stop(&mut self) {
        self.preview = None;
        self.texture = None;
        self.frame = None;
        self.hit = None;
        self.shutter = None;
    }
    fn discover(&mut self, ctx: &egui::Context) {
        if self.demo || self.discovering.is_some() || self.preview.is_some() {
            return;
        }
        self.message.clear();
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.discovering = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(stream::discover());
            ctx.request_repaint();
        });
    }
    fn start(&mut self, ctx: &egui::Context) {
        if self.demo || self.preview.is_some() {
            return;
        }
        let Some(device) = self.devices.get(self.selected) else {
            return;
        };
        match Preview::start(ctx, device) {
            Ok(preview) => {
                self.message.clear();
                self.preview = Some(preview);
            }
            Err(e) => self.message = e,
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.discovering {
            match rx.try_recv() {
                Ok(Ok(devices)) => {
                    self.devices = devices;
                    self.selected = 0;
                    self.discovering = None;
                }
                Ok(Err(e)) => {
                    self.message = e;
                    self.discovering = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.message = "Discovery interrupted".into();
                    self.discovering = None;
                }
                _ => {}
            }
        }
        if let Some(preview) = &self.preview {
            if preview.stopped() || !ctx.input(|i| i.focused) {
                self.stop();
                self.message = "Camera stopped while the panel was inactive.".into();
                return;
            }
            if let Ok(e) = preview.error.try_recv() {
                self.stop();
                self.message = e;
                return;
            }
            if let Ok(hit) = preview.hits.try_recv() {
                self.hit = Some(hit);
            }
            if let Ok(frame) = preview.frames.try_recv() {
                self.update(ctx, &frame);
            }
        }
        if !self.demo
            && let Some((_, at)) = &self.hit
        {
            let remaining = Duration::from_millis(1500).saturating_sub(at.elapsed());
            if remaining.is_zero() {
                self.hit = None;
            } else {
                ctx.request_repaint_after(remaining);
            }
        }
    }

    fn snap(&mut self, ctx: &egui::Context, home: &Path, to_disk: bool) {
        if self.demo || self.preview.is_none() {
            return;
        }
        let Some(image) = &self.frame else { return };
        if to_disk {
            let rgba: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
            match save(&photo_dir(home), &rgba) {
                Ok(path) => self.saved = Some(path),
                Err(e) => {
                    self.message = e;
                    return;
                }
            }
        }
        ctx.copy_image(image.clone());
        self.shutter = Some(Instant::now());
        self.count += 1;
        self.message = if to_disk {
            "Saved and copied"
        } else {
            "Photo copied"
        }
        .into();
    }

    fn viewfinder(&self, ui: &mut egui::Ui) {
        let Some(texture) = &self.texture else { return };
        let width = ui
            .available_width()
            .min(ui.available_height().max(90.) * W as f32 / H as f32);
        let size = egui::vec2(width, width * H as f32 / W as f32);
        let uv = if self.mirrored {
            egui::Rect {
                min: egui::pos2(1., 0.),
                max: egui::pos2(0., 1.),
            }
        } else {
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.))
        };
        let rect = ui.add(egui::Image::new((texture.id(), size)).uv(uv)).rect;
        if let Some((hit, _)) = &self.hit {
            let [left, top, right, bottom] = hit.corners(self.mirrored);
            let bounds = egui::Rect::from_min_max(
                rect.min + egui::vec2(left * size.x, top * size.y),
                rect.min + egui::vec2(right * size.x, bottom * size.y),
            );
            ui.painter().rect_stroke(
                bounds,
                4.,
                (2., egui::Color32::LIGHT_GREEN),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(at) = self.shutter
            && at.elapsed().as_millis() < 220
        {
            let alpha = 1. - at.elapsed().as_secs_f32() / 0.22;
            ui.painter().rect_filled(
                rect,
                0.,
                egui::Color32::from_white_alpha((alpha * 255.) as u8),
            );
            ui.ctx().request_repaint();
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui, home: &Path) {
        let ctx = ui.ctx().clone();
        use actions::Action;
        let mut selected = None;
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.mirrored, "Mirror preview");
            if !self.demo {
                if ui.button("Copy photo").clicked() {
                    selected = Some(Action::Photo);
                } else if ui.button("Save and copy").clicked() {
                    selected = Some(Action::Save);
                }
                ui.weak(format!("{} taken", self.count));
            }
        });
        if let Some((hit, _)) = &self.hit {
            ui.horizontal_wrapped(|ui| {
                ui.strong(hit.kind);
                ui.label(egui::RichText::new(hit.preview(70)).monospace());
                let url = hit.url();
                if ui
                    .button(if url.is_none() {
                        "Copy code ↵"
                    } else if cfg!(target_os = "macos") {
                        "Copy code ⌘C"
                    } else {
                        "Copy code Ctrl+C"
                    })
                    .clicked()
                {
                    selected = Some(Action::Copy);
                } else if let Some(url) = url
                    && ui
                        .button("Open URL ↵")
                        .on_hover_text(url.as_str())
                        .clicked()
                {
                    selected = Some(Action::Open);
                }
            });
        }
        if let Some(action) = selected {
            self.run_action(&ctx, home, action);
        }
        if let Some(path) = &self.saved
            && !self.demo
            && ui.button("Open last photo").clicked()
            && let Some(file) = path.to_str()
            && let Err(e) = silex::platform::open(file)
        {
            self.message = e;
        }
    }

    pub(super) fn show(&mut self, ctx: &egui::Context, home: &Path, escape: bool) -> bool {
        if escape {
            return self.menu.take().is_none();
        }
        self.poll(ctx);
        let was_open = self.menu.is_some();
        self.camera_keys(ctx, home);
        let mut close = false;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(if ctx.style().visuals.dark_mode {
                        egui::Color32::from_rgb(15, 15, 16)
                    } else {
                        egui::Color32::from_gray(247)
                    })
                    .corner_radius(18)
                    .inner_margin(14),
            )
            .show(ctx, |ui| {
                if was_open || self.menu.is_some() {
                    ui.disable();
                }
                if self.demo && self.frame.is_none() {
                    if ui.button(" ‹ ").on_hover_text("Back").clicked() {
                        close = true;
                    }
                    let p = ui.painter();
                    let c = ctx.content_rect().center() - egui::vec2(0., 12.);
                    let stroke = egui::Stroke::new(1.6_f32, egui::Color32::from_gray(95));
                    for x in [-1., 1.] {
                        for y in [-1., 1.] {
                            let corner = c + egui::vec2(109. * x, 109. * y);
                            p.line_segment([corner, corner - egui::vec2(17. * x, 0.)], stroke);
                            p.line_segment([corner, corner - egui::vec2(0., 17. * y)], stroke);
                        }
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Demo Camera");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Actions").clicked() {
                                        self.open_menu();
                                    }
                                    for (label, qr) in [("Barcode", false), ("QR scan", true)] {
                                        if ui.button(label).clicked() {
                                            let rgba = if qr {
                                                scan::qr_fixture()
                                            } else {
                                                scan::fixture()
                                            };
                                            self.sample(ctx, rgba);
                                        }
                                    }
                                },
                            );
                        });
                    });
                    return;
                }
                ui.horizontal(|ui| {
                    if ui.button("Back").clicked() {
                        close = true
                    }
                    ui.heading("Camera");
                    if ui.button("Actions").clicked() {
                        self.open_menu();
                    }
                    if self.demo {
                        ui.menu_button("Sample code", |ui| {
                            if ui.button("QR").clicked() {
                                self.sample(ctx, scan::qr_fixture());
                                ui.close();
                            }
                            if ui.button("EAN-13").clicked() {
                                self.sample(ctx, scan::fixture());
                                ui.close();
                            }
                            for &(kind, _, modules) in scan::samples::SAMPLES {
                                if ui.button(kind).clicked() {
                                    self.sample(ctx, scan::samples::render(kind, modules));
                                    ui.close();
                                }
                            }
                        });
                    }
                    if self.preview.is_some() && ui.button("Stop preview").clicked() {
                        self.stop();
                    }
                });
                if self.demo {
                    ui.label("Demo · synthetic frame · camera, clipboard and saving disabled");
                } else if self.preview.is_none() {
                    ui.label("Find cameras lists local video devices.");
                    ui.label("Preview uses FFmpeg and may ask for camera access. Audio is off.");
                    ui.label("Frames and scans stay local. Only Save writes a photo to disk.");
                    ui.horizontal_wrapped(|ui| {
                        if self.discovering.is_some() {
                            ui.spinner();
                        } else if ui.button("Find cameras").clicked() {
                            self.discover(ctx);
                        }
                        if let Some(device) = self.devices.get(self.selected) {
                            egui::ComboBox::from_id_salt("camera-device")
                                .selected_text(&device.name)
                                .show_ui(ui, |ui| {
                                    for (i, d) in self.devices.iter().enumerate() {
                                        ui.selectable_value(&mut self.selected, i, &d.name);
                                    }
                                });
                            if self.discovering.is_none() && ui.button("Start preview").clicked() {
                                self.start(ctx);
                            }
                        }
                        if ui.button("Open system camera app").clicked() {
                            self.message = silex::native::run("camera").unwrap_or_else(|e| e);
                        }
                    });
                } else if self.frame.is_none() {
                    ui.spinner();
                    ui.label("Waiting for a camera frame…");
                }
                if !self.message.is_empty() {
                    ui.label(&self.message);
                }
                if self.frame.is_some() {
                    self.controls(ui, home);
                    ui.vertical_centered(|ui| self.viewfinder(ui));
                }
            });
        close
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn primer_and_demo_never_start_capture() {
        let ctx = egui::Context::default();
        let home = std::env::temp_dir().join(format!(
            "silex-disabled-camera-{}",
            getrandom::u64().unwrap()
        ));
        for demo in [true, false] {
            let mut camera = Camera::new(&ctx, demo, Some("barcode"));
            let frame = ctx.run(Default::default(), |ctx| {
                assert!(!camera.show(ctx, &home, false));
            });
            assert!(!frame.shapes.is_empty());
            assert_eq!(camera.frame.is_some(), demo);
            assert_eq!(camera.hit.is_some(), demo);
            if demo {
                camera.discover(&ctx);
                camera.start(&ctx);
                camera.snap(&ctx, &home, true);
            }
            assert!(camera.preview.is_none() && camera.discovering.is_none());
            assert_eq!(camera.count, 0);
            assert!(!home.exists());
            assert!(camera.show(&ctx, &home, true));
        }
    }
    #[test]
    fn expired_scan_is_removed_even_without_a_new_frame() {
        let ctx = egui::Context::default();
        let mut camera = Camera::new(&ctx, false, None);
        camera.hit = Some((
            scan::Hit {
                kind: "QR",
                payload: "https://example.org".into(),
                bounds: [0.; 4],
            },
            Instant::now() - Duration::from_millis(1500),
        ));
        camera.poll(&ctx);
        assert!(camera.hit.is_none());
    }
    #[test]
    fn save_uses_original_frame_and_distinct_png_names() {
        let root = std::env::temp_dir().join(format!("silex-photo-{}", getrandom::u64().unwrap()));
        let rgba = scan::fixture();
        assert!(save(&root, &rgba[..10]).is_err());
        let first = save(&root, &rgba).unwrap();
        let second = save(&root, &rgba).unwrap();
        assert_ne!(first, second);
        let bytes = fs::read(first).unwrap();
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut frame = vec![0; W * H * 4];
        decoder.next_frame(&mut frame).unwrap();
        assert_eq!(frame, rgba);
        fs::remove_dir_all(root).unwrap();
    }
}
