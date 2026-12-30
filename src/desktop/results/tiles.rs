//! Demo app fallback tiles, matching the Linux reference icon atlas.
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Stroke, vec2};

/// Top and bottom RGB stops in hundredths of the channel range.
type Stops = [u8; 6];
const PALETTE: [Stops; 6] = [
    [22, 52, 96, 12, 32, 74],
    [18, 74, 56, 10, 52, 38],
    [58, 38, 94, 38, 22, 72],
    [94, 46, 24, 76, 28, 14],
    [92, 32, 54, 72, 18, 38],
    [30, 34, 42, 18, 20, 26],
];

fn style(path: &str) -> (char, Stops) {
    let base = path.rsplit('/').next().unwrap_or_default();
    let has = |names: &[&str]| names.iter().any(|name| base.contains(name));
    let mut glyph = base
        .chars()
        .next()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .unwrap_or('A')
        .to_ascii_uppercase();
    let stops = if has(&["Safari", "Firefox", "Brave", "Chrome"]) {
        [15, 62, 98, 8, 36, 84]
    } else if has(&["Ghostty", "Terminal", "Alacritty", "Kitty"]) {
        glyph = '>';
        [18, 20, 26, 9, 10, 13]
    } else if has(&["Zed", "Code", "Xcode"]) {
        [25, 50, 96, 14, 30, 76]
    } else if has(&["Slack", "Discord", "Linear"]) {
        [44, 34, 92, 28, 20, 68]
    } else if has(&["Notes", "Calendar"]) {
        [96, 72, 18, 85, 52, 10]
    } else if has(&["Finder", "Files"]) {
        [22, 68, 98, 12, 42, 86]
    } else if has(&["Music", "Spotify"]) {
        [96, 28, 42, 78, 14, 32]
    } else {
        // FNV-1a includes the extension, independent of the enclosing directory.
        let hash = base.bytes().fold(0xcbf29ce484222325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        PALETTE[(hash % PALETTE.len() as u64) as usize]
    };
    (glyph, stops)
}

fn gradient(rect: Rect, radius: f32, stops: Stops) -> egui::Mesh {
    let [r, g, b, r2, g2, b2] = stops.map(|v| ((u16::from(v) * 255 + 50) / 100) as u8);
    let top = Color32::from_rgb(r, g, b);
    let bottom = Color32::from_rgb(r2, g2, b2);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), top.lerp_to_gamma(bottom, 0.5));
    let inner = rect.shrink(radius);
    let corners = [
        inner.right_top(),
        inner.right_bottom(),
        inner.left_bottom(),
        inner.left_top(),
    ];
    for (corner, center) in corners.into_iter().enumerate() {
        for step in 0..=6 {
            let angle = (corner as f32 - 1. + step as f32 / 6.) * std::f32::consts::FRAC_PI_2;
            let pos = center + vec2(angle.cos(), angle.sin()) * radius;
            let t = ((pos.y - rect.top()) / rect.height()).clamp(0., 1.);
            mesh.colored_vertex(pos, top.lerp_to_gamma(bottom, t));
        }
    }
    let last = mesh.vertices.len() as u32 - 1;
    for i in 1..=last {
        mesh.add_triangle(0, i, i % last + 1);
    }
    mesh
}

pub(super) fn demo_badge(p: &egui::Painter, center: Pos2, path: &str) {
    let (glyph, stops) = style(path);
    let side = 28_f32;
    let pixel = p.ctx().pixels_per_point().recip();
    let tile = Rect::from_center_size(center, vec2(side, side)).shrink(pixel.max(side * 0.04));
    let radius = tile.width() * 0.24;
    p.add(gradient(tile, radius, stops));
    p.rect_stroke(
        tile,
        radius,
        Stroke::new(pixel.max(side * 0.035), Color32::from_white_alpha(56)),
        egui::StrokeKind::Middle,
    );
    // Center the ink rather than the line box. Two adjacent impressions give
    // the bundled proportional face a heavier stem without a system font probe.
    let ink = Color32::from_white_alpha(245);
    let galley = p.layout_no_wrap(
        glyph.to_string(),
        FontId::proportional(tile.height() * 0.54),
        ink,
    );
    if galley.mesh_bounds.is_finite() {
        let origin = center - galley.mesh_bounds.center().to_vec2();
        let half = vec2((pixel.recip().round().max(1.) * pixel) * 0.5, 0.);
        p.galley(origin - half, galley.clone(), ink);
        p.galley(origin + half, galley, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_groups_match_basename_and_priority() {
        assert_eq!(style("Other/Terminal.app"), ('>', [18, 20, 26, 9, 10, 13]));
        assert_eq!(style("Chrome Terminal.app").1, style("Firefox.app").1);
        assert_eq!(style("Visual Studio Code.app").1, style("Zed.app").1);
        assert_eq!(style("Slack.app").1, style("Discord.app").1);
        assert_eq!(style("Notes.app").1, style("Calendar.app").1);
        assert_eq!(style("Finder.app").1, style("Files.app").1);
        assert_eq!(style("Music.app").1, style("Spotify.app").1);
        assert_eq!(style("lowercase.app").0, 'L');
        assert_eq!(style("").0, 'A');
    }

    #[test]
    fn app_extension_participates_in_reference_hash() {
        for (index, name) in [
            "Clock",
            "Settings",
            "Messages",
            "Activity Monitor",
            "Calculator",
            "Maps",
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(style(&format!("Terminal/{name}.app")).1, PALETTE[index]);
        }
        assert_ne!(style("Calculator"), style("Calculator.app"));
    }

    #[test]
    fn gradient_closes_the_rounded_perimeter_and_preserves_both_stops() {
        let rect = Rect::from_min_size(egui::pos2(10., 20.), vec2(25., 25.));
        let mesh = gradient(rect, 6., [100, 50, 0, 0, 0, 50]);
        assert!(mesh.is_valid());
        assert_eq!(mesh.vertices[1].color, Color32::from_rgb(255, 128, 0));
        assert_eq!(mesh.vertices[14].color, Color32::from_rgb(0, 0, 128));
        assert_eq!(mesh.indices.last(), Some(&1));
        for vertex in &mesh.vertices {
            assert!(rect.expand(0.001).contains(vertex.pos));
            assert!(vertex.pos.distance(rect.left_top()) > 2.);
        }
    }
}
