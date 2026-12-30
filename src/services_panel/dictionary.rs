//! Offline sample based on Switchblade v0.1.3 dictionary_demo.blood.
mod navigation;
use super::*;
use egui::{Align2, FontId, Rect, Sense, Stroke, vec2};
pub(super) use navigation::Navigation;
pub(super) fn sample() -> Entry {
    Entry{
        source:if cfg!(windows){"Wiktionary · Datamuse"}else{"Oxford American"}.into(),
        word:"ephemeral".into(),
        pronunciation:"əˈfem(ə)rəl".into(),
        syllables:"e·phem·er·al".into(),
        derivatives:["ephemerality  noun","ephemerally  adverb","ephemera  noun"].map(String::from).into(),
        definitions:[
            "lasting for a very short time — fashions are ephemeral: new ones regularly drive out the old",
            "(botany) having a very short life cycle, completing germination to seed within weeks — chickweed is an ephemeral weed, producing several generations in one season",
            "an ephemeral plant or short-lived phenomenon — desert ephemerals avoid the long periods of drought as dormant seeds"
        ].map(String::from).into(),
        synonyms:["transitory","transient","fleeting","passing","short-lived","momentary","brief","evanescent","fugacious","impermanent","fugitive","fly-by-night"].map(String::from).into(),
        antonyms:["long-lived","permanent","enduring","perennial"].map(String::from).into(),
        etymology:["Late 16th century","Greek · ephēmeros · lasting only a day","epi- · upon, for","hēmera · day"].map(String::from).into(),
        ..Default::default()
    }
}

impl ServicesPanel {
    pub(super) fn dictionary_demo(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let rect = ui.max_rect().expand(8.);
        let scale = (rect.width() / 750.)
            .min(rect.height() / 460.)
            .clamp(0.5, 1.7);
        let point =
            |x: f32, y: f32| rect.min + vec2(rect.width() * x / 750., rect.height() * y / 460.);
        crate::desktop::demo_edit::field(
            ui,
            Rect::from_min_max(point(51., 16.), point(722., 46.)),
            "dictionary-search",
            &mut self.query,
            &mut self.editing,
            19. * scale,
            false,
        );
        let painter = ui.painter();
        let fg = Color32::from_rgb(223, 226, 231);
        let dim = Color32::from_rgb(136, 144, 153);
        let accent = Color32::from_rgb(185, 211, 247);
        let line = Stroke::new(1.2_f32, Color32::from_gray(39));
        let label = |x, y, size: f32, text: &str, color| {
            painter.text(
                point(x, y),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(size * scale),
                color,
            );
        };
        let hit = |x, y, width: f32, key: &str| {
            ui.interact(
                Rect::from_center_size(point(x, y), vec2(width, 32.) * scale),
                ui.id().with(key),
                Sense::click(),
            )
            .clicked()
        };
        for y in [24., 32.] {
            painter.line_segment([point(30., y), point(26., 28.)], Stroke::new(1.4_f32, fg));
        }
        if hit(28., 28., 36., "back") && !self.dictionary_back() {
            let _ = app.set_mode("root");
            return;
        }
        let Some(entry) = self.dictionary.as_ref() else {
            return;
        };
        if !self.editing {
            painter.rect_filled(
                Rect::from_min_max(point(49., 15.), point(145., 41.)),
                5,
                Color32::from_rgb(18, 40, 99),
            );
            label(51., 28., 19., &self.query, fg);
        }
        let term = self.query.trim().to_lowercase();
        if !entry.word.starts_with(&term) {
            let hits = entry
                .synonyms
                .iter()
                .map(|w| ("Synonym", w))
                .chain(entry.antonyms.iter().map(|w| ("Antonym", w)))
                .filter(|(_, w)| w.contains(&term))
                .collect::<Vec<_>>();
            label(19., 78., 20., "Offline dictionary sample", fg);
            if hits.is_empty() {
                label(
                    19.,
                    116.,
                    15.,
                    "No local match. Try ephemeral, brief or permanent.",
                    dim,
                );
            }
            for (index, (relation, word)) in hits.iter().take(9).enumerate() {
                label(
                    19.,
                    116. + index as f32 * 32.,
                    15.,
                    &format!("{word}   ·   {relation} of {}", entry.word),
                    fg,
                );
            }
            return;
        }
        label(19., 78., 26., &entry.word, fg);
        label(162., 81., 13.5, &entry.syllables, dim);
        label(
            249.,
            81.,
            13.5,
            &format!("/{}/", entry.pronunciation),
            accent,
        );
        label(640., 81., 12.5, "adjective · noun", dim);
        painter.line_segment([point(19., 125.), point(731., 125.)], line);
        for (i, (x, w, title)) in [
            (19., 66., "Definitions"),
            (107., 86., "Thesaurus  12"),
            (214., 84., "Etymology"),
        ]
        .into_iter()
        .enumerate()
        {
            if hit(x + w * 0.5, 110., w, title) {
                self.tab = i;
            }
            label(x, 110., 14., title, if self.tab == i { fg } else { dim });
            if self.tab == i {
                painter.line_segment([point(x, 125.), point(x + w, 125.)], Stroke::new(2_f32, fg));
            }
        }
        match self.tab {
            1 => {
                label(19., 154., 14., "Synonyms", accent);
                label(19., 315., 14., "Antonyms", accent);
                let mut follow = None;
                for (i, term) in entry.synonyms.iter().chain(&entry.antonyms).enumerate() {
                    let (x, y) = if i < entry.synonyms.len() {
                        (25. + (i % 3) as f32 * 220., 183. + (i / 3) as f32 * 28.)
                    } else {
                        (25. + (i - entry.synonyms.len()) as f32 * 164., 342.)
                    };
                    let pill = Rect::from_min_size(point(x - 6., y - 12.), vec2(145., 24.) * scale);
                    let response = ui.interact(pill, ui.id().with(("term", i)), Sense::click());
                    if self.navigation.index == i || response.hovered() {
                        painter.rect_filled(pill, 6., Color32::from_gray(46));
                    }
                    if response.clicked() {
                        self.navigation.index = i;
                        follow = Some(term.clone());
                    }
                    label(x, y, 15., term, fg);
                }
                if let Some(word) = follow {
                    self.follow_word(app, word);
                    return;
                }
            }
            2 => {
                for (i, text) in entry.etymology.iter().enumerate() {
                    label(19., 157. + i as f32 * 31., 15., text, fg);
                }
            }
            _ => {
                label(19., 150., 14., "adjective", accent);
                label(19., 284., 14., "noun", accent);
                painter.line_segment([point(19., 262.), point(731., 262.)], line);
                for (i, definition) in entry.definitions.iter().enumerate() {
                    let y = [174., 224., 308.][i];
                    let x = if i == 1 { 57. } else { 43. };
                    label(x - 18., y, 14., if i == 1 { "·" } else { "1" }, dim);
                    let (meaning, example) =
                        definition.split_once(" — ").unwrap_or((definition, ""));
                    label(x, y, 14.2, meaning, fg);
                    label(x, y + 21., 13.8, &format!("“{example}”"), dim);
                }
                label(19., 365., 11.5, "DERIVATIVES", dim);
                label(19., 390., 14., &entry.derivatives.join("   ·   "), fg);
            }
        }
        label(22., 439., 12., &format!("▤   {}", entry.source), dim);
        if hit(666., 439., 128., "dictionary-actions-button") {
            self.navigation.menu = Some(0);
        }
        if hit(562., 439., 60., "dictionary-next-tab") {
            self.tab = (self.tab + 1) % 3;
        }
        let ctrl = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        label(
            435.,
            439.,
            12.,
            &format!("Copy Def   {ctrl}  C      Tab      Actions   {ctrl}  K"),
            fg,
        );
    }
}

#[test]
fn offline_search_replaces_selected_word_without_a_provider() {
    let mut app = Launcher::new(Default::default(), true);
    let mut panel = ServicesPanel {
        query: "ephemeral".into(),
        dictionary: Some(sample()),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    for events in [vec![], vec![egui::Event::Text("brief".into())]] {
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.dictionary_demo(ui, &mut app));
            },
        );
    }
    assert_eq!(panel.query, "brief");
    assert!(panel.editing);
}
