//! Root dictionary answers use only local data or the same offline samples as the panel.
use super::{Entry, dictionary_query, local_dictionary};
use crate::{Action, Launcher, Row};

/// The bare Dictionary keyword also opens Definitions. Only its shorter aliases
/// accept a word on the same line in the reference launcher.
pub fn tab_keyword(query: &str) -> Option<usize> {
    match query.trim().to_ascii_lowercase().as_str() {
        "def" | "dict" | "define" | "dictionary" => Some(0),
        "syn" | "syns" | "synonyms" | "thes" | "thesaurus" => Some(1),
        "etym" | "etymology" | "origin" => Some(2),
        _ => None,
    }
}

pub(crate) fn preview(app: &Launcher, query: &str) -> Option<Row> {
    let raw = query.trim();
    let (tab, term) = dictionary_query(raw);
    if raw == term
        || raw.len() > 96
        || !(2..=64).contains(&term.len())
        || query.contains(['\r', '\n'])
        || crate::devtools::token_like(term)
    {
        return None;
    }
    let hit = if app.demo {
        canonical(term).map(entry)
    } else {
        local_dictionary(&app.home, raw).ok()
    };
    let key = format!("dict:{}", hit.as_ref().map_or(term, |e| e.word.as_str()));
    if app.profile.hidden().contains(&key) || app.profile.hidden().contains(&key.to_lowercase()) {
        return None;
    }
    let enter = if cfg!(windows) { "Enter" } else { "↵" };
    let mut detail = String::new();
    let title = if let Some(e) = hit {
        let count = e.synonyms.len();
        if !e.pronunciation.is_empty() {
            detail = format!("/{}/", e.pronunciation);
            if count > 0 {
                detail.push_str(&format!(" · {count} syn"));
            }
        } else if count > 0 {
            detail = format!("{count} synonyms");
        }
        match tab {
            1 if count == 0 => format!("No synonyms found — press {enter} for definitions"),
            1 => e.synonyms[..count.min(6)].join(", "),
            2 => e
                .etymology
                .get(usize::from(app.demo))
                .or(e.etymology.first())
                .cloned()
                .unwrap_or_else(|| {
                    format!("No etymology recorded — press {enter} for definitions")
                }),
            _ => e
                .definitions
                .first()
                .and_then(|d| d.split(" — ").next())
                .unwrap_or("Open full dictionary entry")
                .to_owned(),
        }
    } else if app.demo {
        format!("No entry found for '{term}' — press {enter} to search")
    } else {
        format!("Press {enter} to look up '{term}'")
    };
    Some(Row {
        key,
        kind: "dictionary",
        action: Action::Copy(title.clone()),
        title,
        detail,
    })
}

pub fn sample() -> Entry {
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

pub fn canonical(raw: &str) -> Option<&'static str> {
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

pub fn entry(word: &str) -> Entry {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_keywords_are_bare_and_case_insensitive() {
        for (tab, words) in [
            (0, "def dict define Dictionary"),
            (1, "syn syns synonyms thes thesaurus"),
            (2, "etym etymology origin"),
        ] {
            for keyword in words.split_whitespace() {
                assert_eq!(
                    tab_keyword(&format!("  {}  ", keyword.to_uppercase())),
                    Some(tab)
                );
            }
        }
        for other in ["", "dic", "def word", "ephemeral"] {
            assert_eq!(tab_keyword(other), None);
        }
        assert_eq!(dictionary_query("dictionary word"), (0, "dictionary word"));
    }

    #[test]
    fn root_previews_share_offline_entries_and_tab_aliases() {
        let demo = Launcher::new(Default::default(), true);
        let entry = preview(&demo, "define ephemeral").unwrap();
        assert_eq!(entry.title, "lasting for a very short time");
        assert_eq!(entry.wire()["copy_text"], entry.title);
        assert_eq!(entry.key, "dict:ephemeral");
        let syn = preview(&demo, "THES serendipitous").unwrap();
        assert_eq!(syn.key, "dict:serendipity");
        assert_eq!(
            syn.title,
            "chance, happy chance, good fortune, luck, providence, fortuity"
        );
        assert!(
            preview(&demo, "origin serendipity")
                .unwrap()
                .title
                .contains("Walpole")
        );
        assert!(
            preview(&demo, "def noentry")
                .unwrap()
                .title
                .contains("No entry")
        );
        for term in [
            "syn",
            "syn x",
            "word pair",
            "def eyJ123.abc",
            "dict ice\nberg",
        ] {
            assert!(preview(&demo, term).is_none());
        }
    }

    #[test]
    fn root_reads_only_local_entries_and_preserves_unresolved_spelling() {
        let path =
            std::env::temp_dir().join(format!("silex-dictionary-{}", getrandom::u64().unwrap()));
        let root = path.join("share/dict");
        std::fs::create_dir_all(&root).unwrap();
        let live = Launcher::new(path.clone(), false);
        let row = preview(&live, "SYN Sea Ice").unwrap();
        assert_eq!(row.key, "dict:Sea Ice");
        assert!(row.title.starts_with("Press ") && row.title.ends_with("to look up 'Sea Ice'"));
        assert_eq!(row.wire()["copy_text"], row.title);
        std::fs::write(root.join("sea_ice.tsv"),"DICT_V1\tOK\tSynthetic\nHEAD\tsea ice\tsea ice\tice\nDEF\t0\t0\t0\tfrozen sea water\texample\nSYN\t0\t0\t0\tfloe\nETYM\tlocal origin\nROOT\troot form\n").unwrap();
        assert_eq!(
            preview(&live, "dict Sea Ice").unwrap().title,
            "frozen sea water"
        );
        assert_eq!(preview(&live, "syn Sea Ice").unwrap().title, "floe");
        assert_eq!(
            preview(&live, "etym Sea Ice").unwrap().title,
            "local origin"
        );
        std::fs::remove_dir_all(path).unwrap();
    }
}
