//! Offline vocabulary and aliases from the pinned release's dictionary fixtures.
//! Explanations and examples are local demo text, never provider results.
use super::*;

pub(super) const SUGGESTIONS: [&str; 3] = ["ephemeral", "serendipity", "perspicacious"];

pub(super) use services::dictionary::{canonical, entry};

pub(super) fn suggestions(
    painter: &egui::Painter,
    bounds: Rect,
    scale: f32,
) -> Vec<(&'static str, Rect)> {
    let mut pos = bounds.min;
    let mut pills = Vec::new();
    for word in SUGGESTIONS {
        let text = painter.layout_no_wrap(
            word.into(),
            FontId::proportional(14. * scale),
            Color32::WHITE,
        );
        let width = (text.size().x + 24. * scale).min(bounds.width());
        if pos.x + width > bounds.right() {
            pos.x = bounds.left();
            pos.y += 36. * scale;
        }
        let area = Rect::from_min_size(pos, vec2(width, 28. * scale));
        if area.bottom() > bounds.bottom() {
            break;
        }
        pills.push((word, area));
        pos.x += width + 10. * scale;
    }
    pills
}

#[test]
fn every_alias_has_a_definition_and_origin_and_misses_offer_the_reference_words() {
    for (query, word) in [
        ("", "ephemeral"),
        ("SERENDIPITOUS", "serendipity"),
        ("perspicacity", "perspicacious"),
        ("pansies", "pansy"),
        ("switchblade", "switchblade"),
        ("blood", "blood"),
        ("anomalies", "anomaly"),
    ] {
        let hit = canonical(query).unwrap();
        assert_eq!(hit, word);
        let item = entry(hit);
        assert_eq!(item.word, word);
        assert!(!item.definitions.is_empty() && !item.etymology.is_empty());
    }
    assert_eq!(entry("serendipity").etymology[0], "1754");
    assert_eq!(entry("perspicacious").etymology.len(), 4);
    assert_eq!(canonical("zzqxx"), None);
    let ctx = egui::Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            for width in [145., 710.] {
                let rect = Rect::from_min_size(egui::pos2(19., 230.), vec2(width, 160.));
                let pills = suggestions(ui.painter(), rect, 1.);
                assert_eq!(pills.len(), 3);
                assert!(pills.iter().all(|(_, r)| rect.contains_rect(*r)));
                assert!(!pills.windows(2).any(|p| p[0].1.intersects(p[1].1)));
                assert_eq!(pills[0].1.top() < pills[2].1.top(), width < 200.);
            }
        });
    });
}
