//! Prefer the bundled UI font, then use installed fonts for East Asian text.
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

pub(super) fn configure(ctx: &Context) {
    ctx.set_visuals(eframe::egui::Visuals::dark());
    for path in candidates() {
        if !path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= 40 * 1024 * 1024)
        {
            continue;
        }
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let mut fonts = FontDefinitions::default();
        fonts
            .font_data
            .insert("system-cjk".into(), FontData::from_owned(bytes).into());
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push("system-cjk".into());
        }
        ctx.set_fonts(fonts);
        break;
    }
}
