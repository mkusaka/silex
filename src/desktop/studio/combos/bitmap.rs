//! Lazy, bounded display of the installed font's bitmap strikes.
use super::egui;
use std::{collections::VecDeque, io::Cursor, sync::OnceLock};
use ttf_parser::{Face, GlyphId, RasterImageFormat, gsub::SubstitutionSubtable};

fn font() -> Option<&'static Face<'static>> {
    static DATA: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    static FACE: OnceLock<Option<Face<'static>>> = OnceLock::new();
    FACE.get_or_init(|| {
        let bytes = DATA
            .get_or_init(|| {
                let mut paths: Vec<std::path::PathBuf> = [
                    "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
                    "/usr/share/fonts/noto/NotoColorEmoji.ttf",
                    "/usr/share/fonts/google-noto-color-emoji-fonts/NotoColorEmoji.ttf",
                    "/System/Library/Fonts/Apple Color Emoji.ttc",
                ]
                .into_iter()
                .map(Into::into)
                .collect();
                if cfg!(windows)
                    && let Some(root) = std::env::var_os("SystemRoot")
                {
                    paths.insert(
                        0,
                        std::path::PathBuf::from(root)
                            .join("Fonts")
                            .join("seguiemj.ttf"),
                    );
                }
                paths.into_iter().find_map(|path| {
                    let m = path.metadata().ok()?;
                    if !m.is_file() || m.len() > 256 * 1024 * 1024 {
                        return None;
                    }
                    std::fs::read(path).ok()
                })
            })
            .as_deref()?;
        Face::parse(bytes, 0).ok()
    })
    .as_ref()
}
fn glyph(face: &Face<'_>, s: &str) -> Option<GlyphId> {
    let ids = s
        .chars()
        .filter(|c| !matches!(*c, '\u{fe0f}' | '\u{fe0e}'))
        .map(|c| face.glyph_index(c))
        .collect::<Option<Vec<_>>>()?;
    let (head, rest) = ids.split_first()?;
    if rest.is_empty() {
        return Some(*head);
    }
    for lookup in face.tables().gsub?.lookups {
        for sub in lookup.subtables.into_iter::<SubstitutionSubtable<'_>>() {
            if let SubstitutionSubtable::Ligature(lig) = sub
                && let Some(i) = lig.coverage.get(*head)
                && let Some(set) = lig.ligature_sets.get(i)
            {
                for candidate in set {
                    if candidate.components.into_iter().eq(rest.iter().copied()) {
                        return Some(candidate.glyph);
                    }
                }
            }
        }
    }
    None
}
fn bitmap(s: &str) -> Option<egui::ColorImage> {
    let face = font()?;
    let strike = face.glyph_raster_image(glyph(face, s)?, 72)?;
    if strike.format != RasterImageFormat::PNG || strike.data.len() > 1024 * 1024 {
        return None;
    }
    let mut decoder = png::Decoder::new(Cursor::new(strike.data));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let mut reader = decoder.read_info().ok()?;
    if reader.info().width.max(reader.info().height) > 512 {
        return None;
    }
    let mut bytes = vec![0; reader.output_buffer_size()?.min(512 * 512 * 4)];
    let frame = reader.next_frame(&mut bytes).ok()?;
    let size = [frame.width as usize, frame.height as usize];
    let raw = &bytes[..frame.buffer_size()];
    match frame.color_type {
        png::ColorType::Rgba => Some(egui::ColorImage::from_rgba_unmultiplied(size, raw)),
        png::ColorType::Rgb => Some(egui::ColorImage::from_rgb(size, raw)),
        _ => None,
    }
}
fn parts(s: &str) -> Vec<&str> {
    let mut remain = s.to_string();
    let mut parts = vec![];
    while !remain.is_empty() {
        let end = remain.len();
        silex::emoji::combos::pop(&mut remain);
        if end == remain.len() {
            return vec![s];
        }
        parts.push(&s[remain.len()..end]);
    }
    parts.reverse();
    parts
}
#[derive(Default, Clone)]
pub(super) struct Cache(VecDeque<(String, Option<egui::TextureHandle>)>);
impl Cache {
    fn get(&mut self, ctx: &egui::Context, s: &str) -> Option<&egui::TextureHandle> {
        if let Some(index) = self.0.iter().position(|(key, _)| key == s) {
            return self.0[index].1.as_ref();
        }
        let image =
            bitmap(s).map(|image| ctx.load_texture("emoji", image, egui::TextureOptions::LINEAR));
        if self.0.len() >= 128 {
            self.0.pop_front();
        }
        self.0.push_back((s.into(), image));
        self.0.back()?.1.as_ref()
    }
    pub(super) fn paint(
        &mut self,
        p: &egui::Painter,
        rect: egui::Rect,
        s: &str,
        size: f32,
        ink: egui::Color32,
    ) {
        let parts = parts(s);
        let (w, pitch) = run_size(rect.width(), size, parts.len());
        let left = rect.center().x - pitch * parts.len() as f32 / 2.;
        for (i, s) in parts.into_iter().enumerate() {
            let center = egui::pos2(left + (0.5 + i as f32) * pitch, rect.center().y);
            if let Some(texture) = self.get(p.ctx(), s) {
                let dims = texture.size_vec2();
                let size = dims * (w / dims.y.max(1.));
                p.image(
                    texture.id(),
                    egui::Rect::from_center_size(center, size),
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                    egui::Color32::WHITE,
                );
            } else {
                p.text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    s,
                    egui::FontId::proportional(w),
                    ink,
                );
            }
        }
    }
}
#[test]
fn combo_sequences_use_one_cell_per_cluster() {
    assert_eq!(parts("🌍👨‍🚀🔫👨‍🚀"), ["🌍", "👨‍🚀", "🔫", "👨‍🚀"]);
    assert_eq!(parts("🇯🇵👍🏼"), ["🇯🇵", "👍🏼"]);
    assert_eq!(parts("⌘"), ["⌘"]);
}
#[test]
fn installed_linux_bitmap_strikes() {
    if !cfg!(target_os = "linux")
        || !std::path::Path::new("/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf").is_file()
    {
        return;
    }
    for icon in ["😀", "👨‍🚀", "🇯🇵", "👍🏼"] {
        let image = bitmap(icon).unwrap_or_else(|| panic!("missing strike for {icon}"));
        assert!(image.pixels.iter().any(|p| p.r() != p.b()));
    }
}

// A combo advances by 1.12 em per cluster. Only shrink when the complete
// run would exceed the available slot, keeping joined marks together.
fn run_size(width: f32, size: f32, count: usize) -> (f32, f32) {
    if count < 2 {
        let side = size.min(width.max(0.));
        return (side, side);
    }
    let pitch = (1.12 * size).min(width.max(0.) / count as f32);
    (pitch / 1.12, pitch)
}

#[test]
fn combo_pitch_is_bounded_and_independent_of_codepoint_count() {
    assert_eq!(run_size(73.5, 38.5, 1), (38.5, 38.5));
    for s in ["🇯🇵👍🏼", "🌍👨‍🚀🔫👨‍🚀"] {
        let n = parts(s).len();
        let (size, pitch) = run_size(73.5, 38.5, n);
        assert!((pitch * n as f32 - 73.5).abs() < 0.01);
        assert!((size * 1.12 - pitch).abs() < 0.01);
    }
}
