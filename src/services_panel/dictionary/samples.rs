//! Offline vocabulary and aliases from the pinned release's dictionary fixtures.
//! Explanations and examples are local demo text, never provider results.
use super::*;

pub(super) const SUGGESTIONS: [&str; 3] = ["ephemeral", "serendipity", "perspicacious"];

pub(super) fn canonical(raw: &str) -> Option<&'static str> {
    Some(match raw.trim().to_ascii_lowercase().as_str() {
        "" | "ephemeral" => "ephemeral",
        "serendipity" | "serendipitous" => "serendipity",
        "perspicacious" | "perspicacity" => "perspicacious",
        "pansy" | "pansies" => "pansy",
        "switchblade" => "switchblade",
        "blood" => "blood",
        "anomaly" | "anomalies" => "anomaly",
        _ => return None,
    })
}

pub(super) fn entry(word: &str) -> Entry {
    let mut item = Entry {
        word: word.into(),
        source: "Demo".into(),
        ..Default::default()
    };
    let (syllables, pronunciation, definition) = match word {
        "serendipity" => {
            item.synonyms = [
                "chance",
                "happy chance",
                "good fortune",
                "luck",
                "providence",
                "fortuity",
                "fluke",
                "kismet",
            ]
            .map(String::from)
            .into();
            item.antonyms = ["misfortune", "design", "bad luck"]
                .map(String::from)
                .into();
            item.derivatives = ["serendipitous  adjective", "serendipitously  adverb"]
                .map(String::from)
                .into();
            item.etymology = [
                "1754",
                "Horace Walpole coined the word after reading The Three Princes of Serendip.",
                "Serendip · an old name for Sri Lanka",
            ]
            .map(String::from)
            .into();
            (
                "ser·en·dip·i·ty",
                "ˌserənˈdipədē",
                "a fortunate discovery made by chance — By serendipity, the next box held the missing map.",
            )
        }
        "perspicacious" => {
            item.synonyms = [
                "discerning",
                "shrewd",
                "perceptive",
                "astute",
                "keen",
                "sharp",
                "incisive",
                "sagacious",
            ]
            .map(String::from)
            .into();
            item.antonyms = ["obtuse", "unobservant", "dull"].map(String::from).into();
            item.derivatives = ["perspicacity  noun", "perspicaciously  adverb"]
                .map(String::from)
                .into();
            item.etymology = [
                "Mid 17th century",
                "Latin · per- · through",
                "Latin · specere · to look",
                "Latin · perspicax · sharp-sighted",
            ]
            .map(String::from)
            .into();
            (
                "per·spi·ca·cious",
                "ˌpərspəˈkāSHəs",
                "quick to notice and understand things — Her perspicacious question exposed the flaw.",
            )
        }
        "pansy" => {
            item.etymology = [
                "Late Middle English",
                "French · pensée · thought, pansy",
                "French · penser · to think",
                "Latin · pendere · weigh, consider",
            ]
            .map(String::from)
            .into();
            (
                "pan·sy",
                "ˈpanzē",
                "a cultivated violet with broad, often multicolored petals — A yellow pansy bloomed in the window box.",
            )
        }
        "switchblade" => {
            item.etymology = [
                "Early 20th century",
                "English · switch · release, turn",
                "Old English · blæd · leaf, edge",
            ]
            .map(String::from)
            .into();
            (
                "switch·blade",
                "ˈswiCHˌblād",
                "a folding knife whose blade opens by spring action — The museum had a switchblade in its collection.",
            )
        }
        "blood" => {
            item.etymology = [
                "Old English",
                "Old English · blōd · blood, lineage",
                "Related forms include Dutch bloed and German Blut.",
            ]
            .map(String::from)
            .into();
            (
                "blood",
                "bləd",
                "the fluid that circulates through the heart and blood vessels — The heart pumps blood around the body.",
            )
        }
        "anomaly" => {
            item.etymology = [
                "Late 16th century",
                "Greek · an- · not",
                "Greek · homalos · even, ordinary",
            ]
            .map(String::from)
            .into();
            (
                "a·nom·a·ly",
                "əˈnäməlē",
                "something that differs from the expected pattern — A warm night in January was an anomaly.",
            )
        }
        _ => return sample(),
    };
    item.syllables = syllables.into();
    item.pronunciation = pronunciation.into();
    item.definitions.push(definition.into());
    item
}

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
