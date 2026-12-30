//! Explicit human-readable diagnostic. Never print action targets or profile paths.
use super::Class;
use crate::Launcher;
use std::fmt::Write;

fn label(class: Class) -> &'static str {
    match class {
        Class::Exact => "Exact",
        Class::PrefixWord => "PrefWord",
        Class::Prefix => "Prefix",
        Class::Acronym => "Acronym",
        Class::WholeWord => "WholeWord",
        Class::WordPrefix => "WordPref",
        Class::Swap => "TypoSwap",
        Class::Substring => "Substr",
        Class::TightFuzzy => "TightFzy",
        Class::LooseFuzzy => "LooseFzy",
        Class::PathOnly => "PathOnly",
        Class::Typo => "TypoOSA1",
    }
}

impl Launcher {
    /// Print query rank components before applying the application length penalty. Inline answers and
    /// fallback rows have no catalog key and are identified separately.
    pub fn explain(&self, query: &str) -> String {
        let now = crate::now();
        let q = query.trim().to_lowercase();
        let start = std::time::Instant::now();
        let results = self.search(query, 12);
        let micros = start.elapsed().as_micros();
        let ranked = self
            .index
            .ranked(query, &self.profile, now, 12, (None, &[]), |i, key| {
                (i, key)
            });
        let count = |kind: &str| self.rows.iter().filter(|r| r.kind == kind).count();
        let mut text = format!(
            "silex --explain {query:?}  ({} apps, {} files, {micros} us)\n",
            count("app"),
            count("file")
        );
        for (n, row) in results.iter().take(10).enumerate() {
            let kind = match row.kind {
                "app" => "Application",
                "file" => "File",
                "command" => "Command",
                "quicklink" => "Quicklink",
                other => other,
            };
            let title = row.title.replace(char::is_control, " ");
            let _ = write!(text, "  #{} {title:26} {kind:12} ", n + 1);
            let Some(&(i, key)) = ranked
                .iter()
                .find(|&&(i, _)| self.rows[i].key == row.key && self.rows[i].title == row.title)
            else {
                text.push_str("unranked\n");
                continue;
            };
            let item = &self.index.0[i];
            let tier = key >> 60;
            let lex = ((key >> 28) & 65535) as i64;
            let health = ((key >> 16) & 4095) as i64;
            let terms: Vec<_> = q.split_whitespace().collect();
            let alias = self
                .profile
                .aliases
                .get(&item.id)
                .is_some_and(|a| a.starts_with(&q));
            let typo = tier == 2 && lex == 1000;
            let (frc, aff, _) = if typo {
                (0, 0, false)
            } else {
                self.profile.boosts(&item.id, &q, now)
            };
            let matched = if typo {
                item.title.typo(&q)
            } else {
                item.score(&terms, alias, q.contains(['.', '/', '\\']))
            };
            let (class, hl) = matched.map_or(("None", 0), |m| (label(m.class), m.highlight));
            // Switchblade's receipt sums the evidence before subtracting the
            // length penalty. Empty and file hits use a different packed score.
            let (prior, post) = if q.is_empty() || item.file.is_some() {
                (0, ((key >> 44) & 65535) as i64 - 32768)
            } else {
                (item.prior(), item.prior() + health + frc + lex + aff)
            };
            let _ = writeln!(
                text,
                "S{tier} {class:10} post={post} (pri={prior} hlt={health} frc={frc} lex={lex} aff={aff}) hl={hl}"
            );
        }
        text
    }
}

#[test]
fn explanation_reports_only_display_data() {
    let mut app = Launcher::new(Default::default(), true);
    app.seed_benchmark_files(["private-catalog/unique-fixture.txt".to_owned()]);
    let result = app.explain("Notes");
    assert!(result.contains("Notes") && result.contains("Exact") && result.contains("lex="));
    assert!(!app.explain("unique-fixture").contains("private-catalog"));
    assert!(app.explain("1+1").contains("unranked"));
}

#[test]
fn app_receipts_keep_health_but_omit_length_penalties() {
    use crate::Action;
    let mut app = Launcher::new(Default::default(), true);
    for name in ["Asterwood Studio", "Asterwood"] {
        app.add("app", name, name, Action::Open(name.into()), "");
        app.index.0.last_mut().unwrap().icon = true;
    }
    let exact = app.explain("Asterwood");
    assert!(exact.contains("#1 Asterwood "));
    assert!(exact.contains("post=5010 (pri=1200 hlt=270 frc=0 lex=3540 aff=0) hl=511"));
    let typo = app.explain("Asterwoood");
    assert!(typo.contains("#1 Asterwood "));
    assert_eq!(
        typo.matches("post=2470 (pri=1200 hlt=270 frc=0 lex=1000 aff=0) hl=511")
            .count(),
        2
    );
    app.index.0.last_mut().unwrap().icon = false;
    assert!(app.explain("Asterwoood").contains("#1 Asterwood Studio"));
}
