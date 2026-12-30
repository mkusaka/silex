//! Shared synthetic data for desktop and daemon previews.
use super::{Clip, History, Kind};
use crate::link_preview;
pub const SAMPLE: &str = "fn clamp_u64(v: u64, lo: u64, hi: u64) -> u64 {\n    if v < lo { lo } else if v > hi { hi } else { v }\n}";

pub fn samples(now: i64) -> History {
    let mut history = History::default();
    let mut add =
        |age: i64, kind: Kind, text: &str, app: &str, card: Option<link_preview::Card>| {
            let mut entry = Clip::text(text.into(), now - age);
            entry.kind = kind;
            entry.app = app.into();
            if let Some(mut card) = card {
                card.fetched = now;
                entry.link = card.encode();
            }
            history.items.push(entry)
        };
    add(2, Kind::Code, SAMPLE, "Editor", None);
    add(45,Kind::Link,"https://github.com/anomalyco/switchblade/pull/42","Browser", Some(link_preview::Card {
        kind:link_preview::Kind::Pull,
        site:"GitHub".into(),
        title:"feat(clipboard): Liquid Glass rich link previews on macOS & Linux".into(),
        subtitle:"anomalyco/switchblade · PR #42".into(),
        body:"Adds lazy link previews for posts, pull requests, videos and Open Graph links while preserving the existing clipboard format.".into(),
        author:"@kit".into(),
        handle:"anomalyco/switchblade".into(),
        reference:"#42".into(),
        badge:"Merged".into(),
        stats:["+412","−38","9 files"].map(String::from),
        date:"2h ago".into(),
        ..Default::default()
    }));
    add(90,Kind::Link,"https://example.org/demo-post","Browser", Some(link_preview::Card {
        kind:link_preview::Kind::Post,
        site:"X".into(),
        title:"First light from the spectrometer pass over high-latitude aurora bands".into(),
        subtitle:"x.com · @orbital_lab".into(),
        body:"First light from the spectrometer pass over high-latitude aurora bands — 120 Hz telemetry locked with zero dropped frames.".into(),
        author:"Orbital Systems Lab".into(),
        handle:"@orbital_lab".into(),
        stats:["2.4k","318","64"].map(String::from),
        date:"Nov 28, 2026".into(),
        verified:true,
        ..Default::default()
    }));
    add(180,Kind::Link,"https://example.org/demo-video","Browser", Some(link_preview::Card {
        kind:link_preview::Kind::Video,
        site:"YouTube".into(),
        title:"Designing 120 Hz Liquid Glass Shaders in Metal & WebGPU".into(),
        subtitle:"Systems Craft · youtube.com".into(),
        body:"Deep dive into signed-distance rounded rects, multi-pass frosted backdrop blur, and zero-allocation glyph atlases.".into(),
        author:"Systems Craft".into(),
        reference:"18:42".into(),
        stats:["84K views · 4d ago","",""].map(String::from),
        ..Default::default()
    }));
    add(300,Kind::Link,"https://developer.apple.com/documentation/metal/mtlrendercommandencoder","Browser", Some(link_preview::Card {
        kind:link_preview::Kind::Article,
        site:"Apple Developer".into(),
        title:"MTLRenderCommandEncoder".into(),
        subtitle:"Apple Developer · developer.apple.com".into(),
        body:"An interface that encodes a graphics rendering pass into a command buffer, including vertex, fragment, and scissor state.".into(),
        ..Default::default()
    }));
    add(
        480,
        Kind::Code,
        "{\n  \"name\": \"switchblade\",\n  \"target\": \"arm64-apple-darwin\",\n  \"strict\": true\n}",
        "Editor",
        None,
    );
    add(
        2700,
        Kind::Code,
        "git log --oneline --graph --decorate -n 20",
        "Terminal",
        None,
    );
    add(14400, Kind::Color, "#2E3440", "Design", None);
    add(
        172800,
        Kind::Code,
        "SELECT id, slug, updated_at\nFROM builds\nWHERE status = 'passed'\nORDER BY updated_at DESC\nLIMIT 25;",
        "Editor",
        None,
    );
    // The editor sample advertises all three formats. Derive both rich
    // representations from the same static ASCII code as the plain preview.
    let html = SAMPLE
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replacen("fn", "<b>fn</b>", 1);
    history.items[0].html = format!(r#"<pre style="font-family: Menlo">{html}</pre>"#);
    let rtf = SAMPLE
        .replace('{', r"\{")
        .replace('}', r"\}")
        .replace('\n', r"\par ")
        .replacen("fn", r"{\cf1 fn}", 1);
    history.items[0].rtf = [
        r"{\rtf1\ansi\deff0{\fonttbl{\f0 Menlo;}}{\colortbl;\red173\green61\blue164;}\f0\fs22 ",
        &rtf,
        "}",
    ]
    .concat();
    history
}

#[test]
fn synthetic_cards_include_local_metadata_for_each_link_preview() {
    let history = samples(5000);
    let cards = history
        .items
        .iter()
        .filter_map(|clip| link_preview::Card::decode(&clip.link))
        .collect::<Vec<_>>();
    assert_eq!(cards.len(), 4);
    assert!(
        cards
            .iter()
            .all(|c| c.fetched == 5000 && !c.subtitle.is_empty() && !c.body.is_empty())
    );
    assert_eq!(cards[0].badge, "Merged");
    assert!(cards[1].verified);
    assert_eq!(cards[2].reference, "18:42");
}

#[test]
fn editor_rich_formats_preserve_the_three_lines_and_braces() {
    let history = samples(5000);
    let clip = &history.items[0];
    assert_eq!(clip.text, SAMPLE);
    assert_eq!(clip.html.lines().count(), 3);
    assert!(
        clip.html
            .contains("if v &lt; lo { lo } else if v &gt; hi { hi }")
    );
    assert_eq!(clip.rtf.matches(r"\par ").count(), 2);
    assert!(
        clip.rtf
            .contains(r"if v < lo \{ lo \} else if v > hi \{ hi \}")
    );
    assert!(clip.rtf.ends_with(r"\}}"));
}
