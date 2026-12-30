//! Prefer the bundled UI font, then use installed fonts for IPA and East Asian text.
use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use std::path::PathBuf;

fn candidates() -> Vec<PathBuf> {
    if cfg!(windows) {
        let Some(root) = std::env::var_os("SystemRoot") else {
            return vec![];
        };
        let base = PathBuf::from(root).join("Fonts");
        return ["meiryo.ttc", "YuGothR.ttc", "msyh.ttc"]
            .map(|p| base.join(p))
            .to_vec();
    }
    if cfg!(target_os = "macos") {
        return [
            "Hiragino Sans GB.ttc",
            "ヒラギノ角ゴシック W3.ttc",
            "PingFang.ttc",
        ]
        .map(|p| PathBuf::from("/System/Library/Fonts").join(p))
        .to_vec();
    }
    [
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansJP-Regular.ttf",
        "/usr/share/fonts/opentype/ipafont-gothic/ipag.ttf",
    ]
    .map(PathBuf::from)
    .to_vec()
}

fn phonetic_candidates() -> Vec<PathBuf> {
    if cfg!(windows) {
        let Some(root) = std::env::var_os("SystemRoot") else {
            return vec![];
        };
        let base = PathBuf::from(root).join("Fonts");
        return ["segoeui.ttf", "arial.ttf"].map(|p| base.join(p)).to_vec();
    }
    if cfg!(target_os = "macos") {
        let base = PathBuf::from("/System/Library/Fonts");
        return [
            "Supplemental/Arial.ttf",
            "Helvetica.ttc",
            "LucidaGrande.ttc",
        ]
        .map(|p| base.join(p))
        .to_vec();
    }
    [
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    ]
    .map(PathBuf::from)
    .to_vec()
}

fn load_font(fonts: &mut FontDefinitions, name: &str, paths: Vec<PathBuf>, required: &str) -> bool {
    for path in paths {
        if !path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= 40 * 1024 * 1024)
        {
            continue;
        }
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let Ok(face) = ttf_parser::Face::parse(&bytes, 0) else {
            continue;
        };
        if !required.chars().all(|ch| face.glyph_index(ch).is_some()) {
            continue;
        }
        fonts
            .font_data
            .insert(name.into(), FontData::from_owned(bytes).into());
        return true;
    }
    false
}

fn append_fallback(fonts: &mut FontDefinitions, name: &str, paths: Vec<PathBuf>, required: &str) {
    if load_font(fonts, name, paths, required) {
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.into());
        }
    }
}

fn serif_paths(bold: bool) -> Vec<PathBuf> {
    if cfg!(windows) {
        let Some(root) = std::env::var_os("SystemRoot") else {
            return vec![];
        };
        return vec![PathBuf::from(root).join("Fonts").join(if bold {
            "georgiab.ttf"
        } else {
            "georgiai.ttf"
        })];
    }
    if cfg!(target_os = "macos") {
        return vec![
            PathBuf::from("/System/Library/Fonts/Supplemental").join(if bold {
                "Georgia Bold.ttf"
            } else {
                "Georgia Italic.ttf"
            }),
        ];
    }
    let style = if bold { "Bold" } else { "Italic" };
    ["truetype/dejavu", "dejavu-serif-fonts"]
        .map(|dir| {
            PathBuf::from("/usr/share/fonts")
                .join(dir)
                .join(format!("DejaVuSerif-{style}.ttf"))
        })
        .to_vec()
}

pub(crate) fn dictionary_font(
    ctx: &Context,
    bold: bool,
    size: f32,
) -> Option<eframe::egui::FontId> {
    let name = if bold {
        "dictionary-headword"
    } else {
        "dictionary-example"
    };
    let family = FontFamily::Name(name.into());
    ctx.fonts(|fonts| fonts.definitions().families.contains_key(&family))
        .then(|| eframe::egui::FontId::new(size, family))
}

fn dictionary_faces(fonts: &mut FontDefinitions) {
    for (name, bold) in [("dictionary-headword", true), ("dictionary-example", false)] {
        if load_font(fonts, name, serif_paths(bold), "Aa") {
            let mut faces = fonts.families[&FontFamily::Proportional].clone();
            faces.insert(0, name.into());
            fonts.families.insert(FontFamily::Name(name.into()), faces);
        }
    }
}

pub(super) fn configure(ctx: &Context) {
    ctx.set_visuals(eframe::egui::Visuals::dark());
    let mut fonts = FontDefinitions::default();
    append_fallback(&mut fonts, "system-ipa", phonetic_candidates(), "əˈ");
    append_fallback(&mut fonts, "system-cjk", candidates(), "");
    dictionary_faces(&mut fonts);
    ctx.set_fonts(fonts);
}

#[test]
fn phonetic_fallback_preserves_the_bundled_font_order() {
    let original = FontDefinitions::default();
    let mut fonts = original.clone();
    append_fallback(&mut fonts, "system-ipa", phonetic_candidates(), "əˈ");
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        assert!(fonts.families[&family].starts_with(&original.families[&family]));
    }
    if fonts.font_data.contains_key("system-ipa") {
        let ctx = Context::default();
        ctx.set_fonts(fonts);
        let _ = ctx.run(Default::default(), |ctx| {
            assert!(ctx.fonts_mut(|f| {
                f.has_glyphs(&eframe::egui::FontId::proportional(14.), "əˈfem(ə)rəl")
            }));
        });
    }
}

#[test]
fn dictionary_faces_leave_ui_fonts_unchanged() {
    let mut fonts = FontDefinitions::default();
    let original = fonts.families.clone();
    dictionary_faces(&mut fonts);
    for (family, faces) in original {
        assert_eq!(fonts.families[&family], faces);
    }
    let ctx = Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        assert!(dictionary_font(ctx, true, 24.).is_none());
    });
    ctx.set_fonts(fonts);
    let _ = ctx.run(Default::default(), |ctx| {
        for bold in [true, false] {
            if let Some(font) = dictionary_font(ctx, bold, 14.) {
                assert!(ctx.fonts_mut(|f| f.has_glyphs(&font, "ephemeral")));
            }
        }
    });
}
