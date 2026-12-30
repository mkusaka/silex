//! Explicit clipboard media operations. Imported path references stay inert.
use super::{Clip, Kind, Launcher, clipboard, egui};
use base64::{Engine, engine::general_purpose::STANDARD};
use silex::services::Cancel;
use std::{
    io::Cursor,
    path::Path,
    sync::{
        atomic::Ordering,
        mpsc::{self, Receiver, TryRecvError},
    },
};

const INVALID: &str = "Choose a static PNG up to 4 MiB and 8 megapixels.";
type Result<T> = std::result::Result<T, String>;
type Size = [usize; 2];

fn decode(bytes: &[u8]) -> Result<(Size, Vec<u8>)> {
    if bytes.len() > clipboard::PNG_BYTES {
        return Err(INVALID.into());
    }
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let mut reader = decoder.read_info().map_err(|_| INVALID)?;
    let info = reader.info();
    if info.animation_control.is_some()
        || u64::from(info.width) * u64::from(info.height) > 8_000_000
        || info.width.max(info.height) > 8192
    {
        return Err(INVALID.into());
    }
    let size = [info.width as usize, info.height as usize];
    let mut raw = vec![
        0;
        reader
            .output_buffer_size()
            .filter(|n| *n <= 32_000_000)
            .ok_or(INVALID)?
    ];
    let frame = reader.next_frame(&mut raw).map_err(|_| INVALID)?;
    if frame.bit_depth != png::BitDepth::Eight {
        return Err(INVALID.into());
    }
    let mut pixels = Vec::with_capacity(size[0] * size[1] * 4);
    for p in raw[..frame.buffer_size()].chunks_exact(frame.color_type.samples()) {
        match p {
            [gray] => pixels.extend_from_slice(&[*gray, *gray, *gray, 255]),
            [gray, a] => pixels.extend_from_slice(&[*gray, *gray, *gray, *a]),
            [r, g, b] => pixels.extend_from_slice(&[*r, *g, *b, 255]),
            [r, g, b, a] => pixels.extend_from_slice(&[*r, *g, *b, *a]),
            _ => return Err(INVALID.into()),
        }
    }
    if pixels.len() != size[0] * size[1] * 4 {
        return Err(INVALID.into());
    }
    reader.finish().map_err(|_| INVALID)?;
    Ok((size, pixels))
}

// Keep pixels only. Drop text chunks, EXIF, color profiles and trailing bytes.
pub(super) fn encode([w, h]: Size, rgba: &[u8]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(rgba))
        .map_err(|_| INVALID)?;
    if bytes.len() > clipboard::PNG_BYTES {
        return Err(INVALID.into());
    }
    Ok(bytes)
}

pub(crate) fn image_clip(bytes: &[u8]) -> Result<Clip> {
    let (size, rgba) = decode(bytes)?;
    let png = encode(size, &rgba)?;
    Ok(Clip {
        kind: Kind::Image,
        width: size[0] as u32,
        height: size[1] as u32,
        bytes: png.len() as u64,
        text: format!("{}{}", clipboard::PNG_PREFIX, STANDARD.encode(png)),
        ..Default::default()
    })
}
pub(crate) fn native_image(encoded: &str) -> Result<Clip> {
    if encoded.len() > clipboard::PNG_BYTES.div_ceil(3) * 4 {
        return Err(INVALID.into());
    }
    image_clip(&STANDARD.decode(encoded).map_err(|_| INVALID)?)
}

pub(super) struct Image {
    pub(super) texture: egui::TextureHandle,
    pub(super) pixels: egui::ColorImage,
    pub(super) png: Vec<u8>,
}
pub(super) fn pixels(data: &str, expected: [usize; 2]) -> Result<Vec<u8>> {
    if data.len() > clipboard::PNG_BYTES.div_ceil(3) * 4 {
        return Err(INVALID.into());
    }
    let bytes = STANDARD.decode(data).map_err(|_| INVALID)?;
    let (size, rgba) = decode(&bytes)?;
    if size != expected {
        return Err(INVALID.into());
    }
    Ok(rgba)
}
impl Image {
    pub(super) fn load(ctx: &egui::Context, clip: &Clip) -> Result<Self> {
        let size = [clip.width as usize, clip.height as usize];
        let rgba = pixels(&clip.png_data()?, size)?;
        let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
        if size.into_iter().max().unwrap_or_default() > ctx.input(|i| i.max_texture_side) {
            return Err("Image exceeds the display limit.".into());
        }
        Ok(Self {
            texture: ctx.load_texture("clip-preview", pixels.clone(), Default::default()),
            pixels,
            png: encode(size, &rgba)?,
        })
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RichAction {
    Copy,
    Paste,
}

fn rich_allowed(app: &Launcher, clip: &Clip, supported: bool) -> bool {
    supported
        && !app.demo
        && app.mode == "clipboard"
        && app.options.get("clipboard.enabled") != Some(&serde_json::Value::Bool(false))
        && clip.kind != Kind::Image
        && !clip.text.is_empty()
        && (!clip.html.is_empty() || !clip.rtf.is_empty())
        && [&clip.text, &clip.html, &clip.rtf]
            .into_iter()
            .all(|part| part.len() <= 262_144 && !part.contains('\0'))
}

#[derive(Default)]
pub(super) struct Media {
    pub import: bool,
    path: String,
    pub index: Option<usize>,
    image: Option<Image>,
    actual_size: bool,
    pub notice: String,
    lang: String,
    result: Option<String>,
    cancel: Cancel,
    pending: Option<Receiver<Result<String>>>,
    copy: Option<Receiver<Result<serde_json::Value>>>,
    paste: bool,
    review: Option<RichAction>,
}
impl Drop for Media {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl Media {
    pub fn open(&mut self, ctx: &egui::Context, i: usize, clip: &Clip) {
        *self = Self::default();
        self.index = Some(i);
        self.lang = "eng".into();
        if clip.kind == Kind::Image {
            match Image::load(ctx, clip) {
                Ok(image) => self.image = Some(image),
                Err(e) => self.notice = e,
            }
        }
    }
    pub(super) fn review_rich(
        &mut self,
        ctx: &egui::Context,
        app: &Launcher,
        i: usize,
        clip: &Clip,
        action: RichAction,
    ) -> bool {
        if !rich_allowed(app, clip, crate::clipboard_os::SUPPORTED) {
            return false;
        }
        self.open(ctx, i, clip);
        self.review = Some(action);
        true
    }

    fn format_buttons(&mut self, ui: &mut egui::Ui, app: &Launcher, clip: &Clip) {
        if self.copy.is_some() {
            ui.weak("Writing formatted text…");
            return;
        }
        if !rich_allowed(app, clip, crate::clipboard_os::SUPPORTED) {
            return;
        }
        let mut request = None;
        for (action, label) in [
            (RichAction::Copy, "Copy with formatting"),
            (RichAction::Paste, "Paste formatted in 3s"),
        ] {
            if self.review.is_none_or(|desired| desired == action) && ui.button(label).clicked() {
                request = Some(action);
            }
        }
        match self.review {
            Some(RichAction::Copy) if ui.button("Copy plain text").clicked() => {
                ui.ctx().copy_text(clip.text.clone());
                self.notice = "Copied plain text.".into();
                self.review = None;
            }
            Some(RichAction::Paste) if ui.button("Paste plain text in 3s").clicked() => {
                self.notice = crate::clipboard_os::paste_back(ui.ctx(), app, &clip.text)
                    .map_or_else(
                        |e| e,
                        |()| "Focus the destination within three seconds.".into(),
                    );
                self.review = None;
            }
            _ => {}
        }
        if let Some(action) = request {
            self.paste = action == RichAction::Paste;
            self.copy = Some(crate::clipboard_os::copy_rich(ui.ctx(), clip));
            self.review = None;
            self.notice.clear();
        }
    }
    pub fn import(&mut self, ui: &mut egui::Ui, app: &Launcher) -> bool {
        ui.heading("Save local PNG");
        ui.label("Use a nonsensitive image. Pixel data is saved in local, unencrypted clipboard history.");
        ui.add(
            egui::TextEdit::singleline(&mut self.path)
                .hint_text("Absolute path to a PNG")
                .char_limit(4096),
        );
        if ui.button("Cancel").clicked() {
            *self = Self::default();
            return false;
        }
        if !app.demo && ui.button("Save image").clicked() {
            match crate::vision::file_bytes(Path::new(&self.path))
                .and_then(|bytes| image_clip(&bytes))
                .and_then(|c| {
                    clipboard::add_content(&app.home.join("share"), c, "Local PNG".into(), false)
                }) {
                Ok(()) => return true,
                Err(e) => self.notice = e,
            }
        }
        ui.weak(&self.notice);
        false
    }
    fn close_image(ui: &egui::Ui) -> bool {
        if ui.memory(|m| m.has_focus(egui::Id::new("clipboard-ocr-language")))
            || ui
                .ctx()
                .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
                .unwrap_or(false)
        {
            return false;
        }
        let allow_space = ui.memory(|m| m.focused().is_none());
        ui.input_mut(|i| {
            if !i.focused || i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))) {
                return false;
            }
            let mut close = false;
            i.events.retain(|event| {
                if let egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat: false,
                    ..
                } = event
                    && ((*key == egui::Key::Y && modifiers.matches_exact(egui::Modifiers::COMMAND))
                        || (allow_space
                            && *key == egui::Key::Space
                            && modifiers.matches_exact(egui::Modifiers::NONE)))
                {
                    close = true;
                    return false;
                }
                true
            });
            close
        })
    }

    fn picture(&mut self, ui: &mut egui::Ui, height: f32) {
        let Some(image) = &self.image else { return };
        let size = image.texture.size_vec2();
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!(
                "{} × {} px",
                image.pixels.size[0], image.pixels.size[1]
            ));
            ui.selectable_value(&mut self.actual_size, false, "Fit");
            ui.selectable_value(&mut self.actual_size, true, "100%");
        });
        let fit = (ui.available_width() / size.x).min(height / size.y).min(1.);
        let scale = if self.actual_size { 1. } else { fit };
        egui::ScrollArea::both()
            .id_salt("clipboard-image-view")
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let response = ui.add(
                    egui::Image::new((image.texture.id(), size * scale))
                        .fit_to_exact_size(size * scale)
                        .sense(egui::Sense::click()),
                );
                if response.clicked() {
                    self.actual_size = !self.actual_size;
                }
            });
    }

    pub fn inspect(
        &mut self,
        ui: &mut egui::Ui,
        app: &Launcher,
        index: usize,
        clip: &Clip,
    ) -> bool {
        if (clip.kind == Kind::Image && Self::close_image(ui))
            || ui.button("Close preview").clicked()
        {
            *self = Self::default();
            return false;
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                result => {
                    self.pending = None;
                    match result {
                        Ok(Ok(text)) => self.result = Some(text),
                        Ok(Err(e)) => self.notice = e,
                        Err(_) => self.notice = "OCR unavailable.".into(),
                    }
                }
            }
        }
        if (self.copy.is_some() || self.review.is_some())
            && !rich_allowed(app, clip, crate::clipboard_os::SUPPORTED)
        {
            *self = Self::default();
            return false;
        }
        if let Some(rx) = &self.copy {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                result => {
                    self.copy = None;
                    self.notice = match result {
                        Ok(Ok(v)) if v["ok"] == true => {
                            if self.paste
                                && !app.demo
                                && let Some(seq) = v["sequence"].as_u64()
                            {
                                crate::clipboard_os::queue_paste(ui.ctx(), &clip.text, Some(seq));
                                "Focus the destination within three seconds."
                            } else {
                                "Copied formatted text."
                            }
                        }
                        _ => "Could not copy formatting.",
                    }
                    .into();
                    self.paste = false;
                }
            }
        }
        if !self.notice.is_empty() {
            ui.weak(&self.notice);
        }
        let root = app.home.join("share");
        let mut reload = false;
        let height = (ui.available_height() - 128.).max(80.);
        egui::ScrollArea::vertical().show(ui,|ui|{
            self.picture(ui,height);
            if let Some(image)=&self.image{
                if !app.demo && ui.button("Copy image").clicked(){
                    ui.ctx().copy_image(image.pixels.clone());
                }
                if self.pending.is_some(){ui.label("Reading text locally…");}
                else if !app.demo{
                    ui.horizontal(|ui|{
                        ui.add(egui::TextEdit::singleline(&mut self.lang).id(egui::Id::new("clipboard-ocr-language")).desired_width(85.).char_limit(64));
                        if ui.button("Read text locally").clicked(){
                            let bytes=image.png.clone();
                            let lang=self.lang.clone();
                            let cancel=self.cancel.clone();
                            let (tx,rx)=mpsc::channel();
                            self.pending=Some(rx);
                            self.result=None;
                            self.notice.clear();
                            let ctx=ui.ctx().clone();
                            std::thread::spawn(move ||{
                                let _=tx.send(crate::vision::recognize(bytes,&lang,&cancel));
                                ctx.request_repaint();
                            });
                        }
                    });
                }
            }
            if let Some(text)=self.result.as_ref().or(clip.ocr.as_ref()){
                if !app.demo && ui.button("Copy recognized text").clicked(){ui.ctx().copy_text(text.clone());}
                if self.result.is_some() && !app.demo && ui.button("Save OCR to history").clicked(){
                    match clipboard::save_ocr(&root,index,clip,text.clone()){
                        Ok(())=>reload=true,
                        Err(e)=>self.notice=e
                    }
                }
                ui.label(text.chars().take(8192).collect::<String>());
            }
            if clip.kind!=Kind::Image {
                ui.label("Only copy markup from trusted sources. Opening it in another application can load remote content.");
                for (label,raw) in [("RTF",&clip.rtf),("HTML",&clip.html)]{
                    if !raw.is_empty(){
                        ui.collapsing(format!("{label} · {} bytes",raw.len()),|ui|{
                            if !app.demo && ui.button("Copy source as text").clicked(){ui.ctx().copy_text(raw.clone());}
                            ui.monospace(raw.chars().take(8192).collect::<String>());
                        });
                    }
                }
                self.format_buttons(ui,app,clip);
            }
        });
        reload
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatted_transfer_requires_active_history_and_an_eligible_text_clip() {
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "clipboard".into();
        let mut clip = clipboard::demo::samples(1_000_000).items.remove(0);
        assert!(!rich_allowed(&app, &clip, true));
        app.demo = false;
        app.options.insert("clipboard.enabled".into(), true.into());
        assert!(rich_allowed(&app, &clip, true));
        assert!(!rich_allowed(&app, &clip, false));
        app.mode = "history".into();
        assert!(!rich_allowed(&app, &clip, true));
        app.mode = "clipboard".into();
        app.options.insert("clipboard.enabled".into(), false.into());
        assert!(!rich_allowed(&app, &clip, true));
        app.options.insert("clipboard.enabled".into(), true.into());
        clip.kind = Kind::Image;
        assert!(!rich_allowed(&app, &clip, true));
        clip.kind = Kind::Code;
        clip.html.clear();
        assert!(rich_allowed(&app, &clip, true));
        clip.rtf.push('\0');
        assert!(!rich_allowed(&app, &clip, true));
        clip.rtf.clear();
        assert!(!rich_allowed(&app, &clip, true));
        clip.html = "a".repeat(262_145);
        assert!(!rich_allowed(&app, &clip, true));
    }

    #[test]
    fn review_never_writes_and_revocation_discards_a_pending_reply() {
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "clipboard".into();
        app.demo = false;
        app.options.insert("clipboard.enabled".into(), true.into());
        let clip = clipboard::demo::samples(1_000_000).items.remove(0);
        let ctx = egui::Context::default();
        let mut media = Media::default();
        for action in [RichAction::Copy, RichAction::Paste] {
            assert_eq!(
                media.review_rich(&ctx, &app, 0, &clip, action),
                crate::clipboard_os::SUPPORTED
            );
            assert!(media.copy.is_none() && !media.paste);
            assert_eq!(media.review == Some(action), crate::clipboard_os::SUPPORTED);
        }
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(serde_json::json!({"ok":true,"sequence":1})))
            .unwrap();
        media.copy = Some(rx);
        media.paste = true;
        app.options.insert("clipboard.enabled".into(), false.into());
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                assert!(!media.inspect(ui, &app, 0, &clip));
            });
        });
        assert!(output.platform_output.commands.is_empty());
        assert!(media.copy.is_none() && media.index.is_none() && !media.paste);
    }

    #[test]
    fn png_roundtrip_stale_ocr_and_inert_legacy_paths() {
        let root = std::env::temp_dir().join(format!("silex-media-{}", getrandom::u64().unwrap()));
        let rgba = [255, 0, 0, 255, 0, 0, 0, 127];
        let bytes = encode([2, 1], &rgba).unwrap();
        let clip = native_image(&STANDARD.encode(&bytes)).unwrap();
        assert_eq!(clip, image_clip(&bytes).unwrap());
        assert_eq!(
            decode(&STANDARD.decode(clip.png().unwrap()).unwrap()).unwrap(),
            ([2, 1], rgba.to_vec())
        );
        assert!(image_clip(b"not png").is_err());
        assert!(native_image("!").is_err());
        assert!(image_clip(&bytes[..bytes.len() / 2]).is_err());
        assert!(clipboard::add_content(&root, clip.clone(), "Editor".into(), true).is_err());
        assert!(!root.exists());
        clipboard::add_content(&root, clip.clone(), "Editor".into(), false).unwrap();
        let before = clipboard::snapshot(&root).unwrap().items.remove(0);
        assert!(before.has_png() && before.png().is_none());
        assert_eq!(before.png_data().unwrap().as_ref(), clip.png().unwrap());
        let listing = clipboard::cli(&["list".into()], &root).unwrap();
        assert!(listing.contains("PNG 2x1") && !listing.contains("PNG1:"));
        assert!(clipboard::save_ocr(&root, 0, &before, " ".into()).is_err());
        assert!(
            clipboard::save_ocr(&root, 0, &before, "-----BEGIN TEST PRIVATE KEY-----".into())
                .is_err()
        );
        assert!(clipboard::snapshot(&root).unwrap().items[0].ocr.is_none());
        clipboard::save_ocr(&root, 0, &before, "Synthetic note".into()).unwrap();
        assert!(clipboard::save_ocr(&root, 0, &before, "stale".into()).is_err());
        clipboard::add_content(&root, clip, "Editor".into(), false).unwrap();
        let history = clipboard::snapshot(&root).unwrap();
        assert_eq!(history.items.len(), 1);
        assert_eq!(history.search("type:image synthetic", 0, 0), [0]);
        assert!(history.search("iVBOR", 0, 0).is_empty());
        let legacy = Clip {
            kind: Kind::Image,
            text: "some-image.png".into(),
            ..Default::default()
        };
        assert!(Image::load(&egui::Context::default(), &legacy).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn clicking_the_image_card_and_pressing_the_preview_chord_toggles_in_place() {
        let app = Launcher::new(Default::default(), true);
        let ctx = egui::Context::default();
        let mut deck = crate::deck::Deck::default();
        deck.load(&app);
        deck.history.items[0] = image_clip(&encode([1, 1], &[255, 0, 0, 255]).unwrap()).unwrap();
        let draw = |deck: &mut crate::deck::Deck, events| {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800., 500.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| deck.show(ui, &app));
                },
            );
            assert!(output.platform_output.commands.is_empty());
        };
        draw(&mut deck, vec![]);
        let pos = ctx
            .read_response(egui::Id::new("clipboard-image-card"))
            .unwrap()
            .rect
            .center();
        for pressed in [true, false] {
            draw(
                &mut deck,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
        assert_eq!(deck.media.index, Some(0));
        assert!(deck.media.image.is_some());
        draw(&mut deck, vec![]);
        let preview = || {
            [true, false]
                .map(|pressed| egui::Event::Key {
                    key: egui::Key::Y,
                    modifiers: egui::Modifiers::COMMAND,
                    pressed,
                    repeat: false,
                    physical_key: None,
                })
                .to_vec()
        };
        draw(&mut deck, preview());
        assert!(deck.media.index.is_none());
        draw(&mut deck, preview());
        assert_eq!(deck.media.index, Some(0));
        assert!(deck.back());
        assert!(deck.media.image.is_none() && deck.queue.is_empty());
        assert_eq!(deck.selected, Some(0));
    }

    #[test]
    fn preview_close_ignores_ocr_typing_and_ime_confirmation() {
        let ctx = egui::Context::default();
        for (editing, ime, expected) in [
            (false, false, true),
            (true, false, false),
            (false, true, false),
        ] {
            let input = egui::RawInput {
                events: [true, false]
                    .map(|pressed| egui::Event::Key {
                        key: egui::Key::Space,
                        physical_key: None,
                        modifiers: Default::default(),
                        pressed,
                        repeat: false,
                    })
                    .to_vec(),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("silex-ime-preedit"), ime));
                let id = egui::Id::new("clipboard-ocr-language");
                ctx.memory_mut(|m| {
                    if editing {
                        m.request_focus(id)
                    } else {
                        m.surrender_focus(id)
                    }
                });
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert_eq!(Media::close_image(ui), expected);
                });
            });
        }
    }

    #[test]
    fn closing_preview_revokes_pending_ocr() {
        let media = Media::default();
        let cancel = media.cancel.clone();
        drop(media);
        assert!(cancel.load(Ordering::Relaxed));
    }

    #[test]
    #[ignore = "Requires FFmpeg with drawtext and Tesseract English data"]
    fn synthetic_clipboard_ocr() {
        let flag = Cancel::default();
        let data=silex::services::checked(std::process::Command::new("ffmpeg").args([
            "-v","error","-f","lavfi","-i",
            "color=c=white:s=900x150,drawtext=text=HELLO WORLD:fontcolor=black:fontsize=80:x=40:y=20",
            "-threads","1","-frames:v","1","-f","image2pipe","-vcodec","png","pipe:1",
        ]),None,clipboard::PNG_BYTES,&flag,15).unwrap();
        let clip = image_clip(&data).unwrap();
        let ctx = egui::Context::default();
        let mut media = Media::default();
        let _ = ctx.run(Default::default(), |c| media.open(c, 0, &clip));
        assert!(media.pending.is_none());
        let png = media.image.as_ref().unwrap().png.clone();
        assert_eq!(
            crate::vision::recognize(png, "eng", &flag).unwrap(),
            "HELLO WORLD"
        );
    }
}
