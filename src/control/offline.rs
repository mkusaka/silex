//! Read-only v0.1.3 control catalog. No device calls, file index or installed apps.
//! Metadata comes from tools/control_metadata.py and the MIT-licensed reference.
pub(super) mod discovery;
mod panes;
use crate::{
    Action, Launcher, Row, productivity,
    search::{Class, Field, Match, rank_key},
};
use serde_json::Value;
use std::{path::Path, sync::OnceLock};

struct Entry {
    key: &'static str,
    title: &'static str,
    detail: &'static str,
    field: Field,
    keywords: Vec<Field>,
}

fn platform() -> char {
    if cfg!(windows) {
        'w'
    } else if cfg!(target_os = "macos") {
        'm'
    } else {
        'l'
    }
}

fn catalog(raw: &'static str) -> Vec<Entry> {
    let platform = platform();
    raw.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            if !fields.next()?.contains(platform) {
                return None;
            }
            let key = fields.next()?;
            // Offline control imports currency and fallbacks only. Labs stays off.
            if key == "cmd:gif" {
                return None;
            }
            let title = fields.next()?;
            let detail = fields.next()?;
            let mut keywords: Vec<_> = fields.next()?.split_whitespace().map(Field::new).collect();
            if key.starts_with("setting:") {
                keywords.push(Field::new(detail))
            }
            Some(Entry {
                key,
                title,
                detail,
                field: Field::new(title),
                keywords,
            })
        })
        .collect()
}

type Ranked = Vec<(u64, Row)>;
fn weight(m: Match) -> Match {
    Match {
        score: m.score * 62 / 100,
        ..m
    }
}
fn score(field: &Field, keywords: &[Field], terms: &[&str]) -> Option<(i64, bool)> {
    let mut total = 0;
    let mut loose = false;
    for term in terms {
        let mut best = field.full(term, false, false);
        for keyword in keywords {
            if let Some(candidate) = keyword.contiguous(term).map(weight)
                && best.is_none_or(|previous| candidate.score > previous.score)
            {
                best = Some(candidate);
            }
        }
        let matched = best?;
        total += matched.score;
        loose = matched.class == Class::LooseFuzzy;
    }
    Some((total, loose))
}

impl Entry {
    fn row(&self) -> Row {
        let setting = self.key.starts_with("setting:");
        Row {
            key: self.key.into(),
            title: self.title.into(),
            detail: if setting {
                format!("Switchblade Settings › {}", self.detail)
            } else {
                self.detail.into()
            },
            kind: if setting { "settings_pane" } else { "command" },
            action: Action::Copy(if setting {
                String::new()
            } else {
                self.title.into()
            }),
        }
    }
}
fn commands() -> &'static [Entry] {
    static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
    ENTRIES.get_or_init(|| catalog(include_str!("offline/commands.tsv")))
}

fn ranked_commands(out: &mut Ranked, terms: &[&str], q: &str, floor: i64) {
    for (i, entry) in commands().iter().enumerate() {
        if let Some((lex, loose)) = score(&entry.field, &entry.keywords, terms)
            && lex >= floor
        {
            let tier = if entry.key == "cmd:schedule" && q == "calendar" {
                5
            } else if loose {
                2
            } else {
                3
            };
            out.push((
                rank_key(tier, 1150 + lex, lex, 0, 50000 - i as u16),
                entry.row(),
            ));
        }
    }
}

fn ranked_snippets(out: &mut Ranked, app: &Launcher, terms: &[&str], q: &str, floor: i64) {
    let Ok(Value::Array(snippets)) =
        productivity::control(&app.home.join("config"), false, "snippets.list", &[])
    else {
        return;
    };
    let mut copies = std::collections::BTreeMap::<u64, u32>::new();
    for (i, s) in snippets.iter().enumerate() {
        let keyword = s["keyword"].as_str().unwrap_or_default();
        let lower = keyword.to_lowercase();
        let title = s["name"].as_str().unwrap_or_default();
        let content = s["content"].as_str().unwrap_or_default();
        let (key, detail) = if lower.is_empty() {
            // Stable v0.1.3 FNV-1a content identifier for keywordless snippets.
            let fingerprint = format!("{}:{title}{content}", title.len())
                .bytes()
                .fold(14695981039346656037u64, |hash, b| {
                    (hash ^ u64::from(b)).wrapping_mul(1099511628211)
                });
            let n = copies.entry(fingerprint).or_default();
            *n += 1;
            let suffix = if *n == 1 {
                String::new()
            } else {
                format!("-{n}")
            };
            (
                format!("snip:#{fingerprint:016x}{suffix}"),
                productivity::preview(content),
            )
        } else {
            (format!("snip:{lower}"), keyword.to_owned())
        };
        let (tier, lex) = if q == lower {
            (6, 2600)
        } else if q.len() >= 2 && lower.starts_with(q) {
            (5, 2200)
        } else if let Some((lex, _)) = score(&Field::new(title), &[], terms)
            && lex >= floor
        {
            (3, lex)
        } else {
            continue;
        };
        let row = Row {
            kind: "snippet",
            title: title.into(),
            detail,
            key,
            action: Action::Copy(content.into()),
        };
        out.push((
            rank_key(tier, 1100 + lex, lex, 0, 30000 - i.min(30000) as u16),
            row,
        ));
    }
}

fn ranked_links(
    out: &mut Ranked,
    app: &Launcher,
    terms: &[&str],
    q: &str,
    floor: i64,
    original: &str,
) {
    let (word, arg) = original
        .split_once([' ', '\t'])
        .map_or((original, ""), |(k, a)| (k, a.trim()));
    for (i, row) in app.preference_rows().iter().enumerate() {
        let exact = q == row.detail.to_lowercase();
        let Action::Open(template) = &row.action else {
            continue;
        };
        let prefixed = crate::productivity::same_keyword(word, &row.detail)
            && !arg.is_empty()
            && template.contains("{query}");
        let (tier, lex) = if prefixed || exact && !template.contains("{query}") {
            (7, 5000)
        } else if exact {
            (5, 2500)
        } else if let Some((lex, _)) = score(&Field::new(&row.title), &[], terms)
            && lex >= floor
        {
            (3, lex)
        } else {
            continue;
        };
        if let Some(hit) = super::results::link(row, if prefixed { arg } else { "" }, exact) {
            out.push((
                rank_key(tier, 1050 + lex, lex, 0, 40000 - i.min(40000) as u16),
                hit,
            ));
        }
    }
}

fn context(home: &Path) -> Launcher {
    let config = home.join("config");
    let options = crate::settings::registry::overrides(&config).unwrap_or_default();
    let mut rows = Vec::new();
    if let Ok(Value::Array(links)) = productivity::control(&config, false, "quicklinks.list", &[]) {
        for link in links {
            let keyword = link["keyword"].as_str().unwrap_or_default();
            rows.push(Row {
                kind: "quicklink",
                title: link["name"].as_str().unwrap_or_default().into(),
                detail: keyword.into(),
                key: format!("quicklink:{keyword}"),
                action: Action::Open(link["url"].as_str().unwrap_or_default().into()),
            });
        }
    }
    Launcher {
        home: home.into(),
        demo: false,
        options,
        profile: Default::default(),
        rows,
        index: Default::default(),
        awaiting_catalog: false,
        catalog_roots: Default::default(),
        mode: "root".into(),
    }
}

fn process_query(q: &str) -> bool {
    q.strip_prefix("port")
        .and_then(|rest| rest.strip_prefix([' ', '\t']))
        .map(str::trim_start)
        .is_some_and(|port| {
            port.bytes().all(|c| c.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|n| n > 0)
        })
}

pub(super) fn search(home: &Path, args: &[String]) -> Result<Value, String> {
    let (words, limit) = super::query(args, 12)?;
    let limit = if limit == 0 { 10 } else { limit.min(50) };
    let original = words.trim();
    if original.is_empty() {
        return Ok(Value::Array(vec![]));
    }
    let app = context(home);
    let q = original.to_lowercase();
    // The reference passes empty process and emoji inventories to offline search.
    // An explicitly configured quicklink keyword still takes precedence.
    let shortcode = crate::emoji::is_shortcode(&q);
    if (shortcode && !q.contains('+') || process_query(&q))
        && !app
            .preference_rows()
            .iter()
            .any(|r| crate::productivity::same_keyword(&r.detail, &q))
    {
        return Ok(Value::Array(vec![]));
    }
    let terms = q.split_whitespace().collect::<Vec<_>>();
    let floor = 210 * terms.iter().map(|t| t.len() as i64).sum::<i64>();
    let mut ranked = Vec::new();
    ranked_commands(&mut ranked, &terms, &q, floor);
    ranked_links(&mut ranked, &app, &terms, &q, floor, original);
    ranked_snippets(&mut ranked, &app, &terms, &q, floor);
    panes::rank(&mut ranked, &terms, &q, floor);
    if ranked.is_empty() && terms.len() == 1 && q.len() >= 4 && !q.contains(['.', '/', '\\']) {
        for entry in commands() {
            if let Some(m) = entry.field.typo(&q) {
                ranked.push((rank_key(2, 1150 + m.score, m.score, 0, 0), entry.row()));
            }
        }
    }
    ranked.sort_by_key(|s| std::cmp::Reverse(s.0));
    let mut rows: Vec<_> = if matches!(q.as_str(), "password" | "pw" | "genpass") {
        vec![crate::devtools::offline_password()?]
    } else if shortcode || q == "uuid v4" {
        vec![]
    } else {
        app.search(original, limit)
    }
    .into_iter()
    .filter(|r| {
        // A dictionary trigger is an inline answer. Only bare-word suggestions
        // are rebuilt alongside the other fallbacks below.
        r.kind != "quicklink"
            && (r.kind != "dictionary" || original.contains(' '))
            && !matches!(r.action, Action::Ask(_))
    })
    .collect();
    let inline = !rows.is_empty();
    rows.extend(ranked.into_iter().map(|(_, r)| r));
    if !inline && q.len() >= 2 && rows.len() < limit {
        for fallback in app.fallback_rows(original, limit) {
            if !rows.iter().any(|r| r.key == fallback.key) {
                rows.push(fallback);
            }
        }
    }
    Ok(Value::Array(
        rows.iter().take(limit).map(Row::wire).collect(),
    ))
}
