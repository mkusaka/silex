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
    /// Print the actual packed rank fields of indexed rows. Inline answers and
    /// fallback rows have no catalog key and are identified separately.
    pub fn explain(&self, query: &str) -> String {
        let now = crate::now();
        let q = query.trim().to_lowercase();
        let start = std::time::Instant::now();
        let results = self.search(query, 12);
        let micros = start.elapsed().as_micros();
        let ranked = self
            .index
            .ranked(query, &self.profile, now, 12, None, |i, key| (i, key));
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
            let post = ((key >> 44) & 65535) as i64 - 32768;
            let lex = (key >> 28) & 65535;
            let health = (key >> 16) & 4095;
            let (frc, aff, _) = self.profile.boosts(&item.id, &q, now);
            let mut class = "None";
            let mut hl = 0;
            for term in q.split_whitespace() {
                if let Some(m) = item
                    .title
                    .full(term, false, item.app())
                    .or_else(|| item.title.swap(term))
                    .or_else(|| item.title.typo(term))
                {
                    class = label(m.class);
                    hl |= m.highlight;
                }
            }
            let _ = writeln!(
                text,
                "S{tier} {class:10} post={post} (hlt={health} frc={frc} lex={lex} aff={aff}) hl={hl}"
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
