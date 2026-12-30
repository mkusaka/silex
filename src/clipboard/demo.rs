//! Shared synthetic data for desktop and daemon previews.
use super::{Clip, History, Kind};
use crate::link_preview;
pub const SAMPLE: &str = "fn clamp_u64(v: u64, lo: u64, hi: u64) -> u64 {\n    if v < lo { lo } else if v > hi { hi } else { v }\n}";

pub fn samples(now: i64) -> History {
    let mut history = History::default();
    let mut add = |age: i64,
                   kind: Kind,
                   text: &str,
                   app: &str,
                   card: Option<(link_preview::Kind, &str, &str)>| {
        let mut entry = Clip::text(text.into(), now - age);
        entry.kind = kind;
        entry.app = app.into();
        if let Some((kind, site, title)) = card {
            entry.link = link_preview::Card {
                kind,
                site: site.into(),
                title: title.into(),
                ..Default::default()
            }
            .encode();
        }
        history.items.push(entry)
    };
    add(2, Kind::Code, SAMPLE, "Editor", None);
    add(
        45,
        Kind::Link,
        "https://github.com/anomalyco/switchblade/pull/42",
        "Browser",
        Some((
            link_preview::Kind::Pull,
            "anomalyco/switchblade  ·  PR #42",
            "feat(clipboard): Liquid Glass rich links",
        )),
    );
    add(
        90,
        Kind::Link,
        "https://example.org/demo-post",
        "Browser",
        Some((
            link_preview::Kind::Post,
            "@orbital_lab  ·  Post",
            "First light from the spectrometer",
        )),
    );
    add(
        180,
        Kind::Link,
        "https://example.org/demo-video",
        "Browser",
        Some((
            link_preview::Kind::Video,
            "Design Systems  ·  Video",
            "Designing 120 Hz Liquid Glass",
        )),
    );
    add(
        300,
        Kind::Link,
        "https://developer.apple.com/documentation/metal/mtlrendercommandencoder",
        "Browser",
        Some((
            link_preview::Kind::Article,
            "Apple Developer  ·  developer.apple.com",
            "MTLRenderCommandEncoder",
        )),
    );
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
    history.items[0].html = "<pre>fn clamp_u64</pre>".into();
    history
}
