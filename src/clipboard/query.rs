use super::Clip;

#[derive(Default)]
pub(super) struct Query {
    terms: Vec<String>,
    sources: Vec<String>,
    kinds: Vec<String>,
    days: Vec<i64>,
}

impl Query {
    pub(super) fn parse(s: &str) -> Self {
        let mut q = Self::default();
        let mut chars = s.chars().peekable();
        while let Some(&first) = chars.peek() {
            let literal = matches!(first, '"' | '\\');
            let mut quote = false;
            let mut word = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '"' => quote = !quote,
                    '\\' => word.push(chars.next().unwrap_or('\\')),
                    _ if !quote && c.is_ascii_whitespace() => break,
                    _ => word.push(c),
                }
            }
            let word = word.to_lowercase();
            if word.is_empty() {
                continue;
            }
            if !literal {
                match word.as_str() {
                    "today" => {
                        q.days.push(0);
                        continue;
                    }
                    "yesterday" => {
                        q.days.push(1);
                        continue;
                    }
                    _ => {}
                }
                if let Some(src) = word.strip_prefix("from:").filter(|s| !s.is_empty()) {
                    q.sources.push(src.to_owned());
                    continue;
                }
                if let Some(kind) = word.strip_prefix("type:").filter(|s| !s.is_empty()) {
                    let kind = match kind {
                        "txt" => "text",
                        "links" | "url" => "link",
                        "colour" => "color",
                        "images" | "img" | "photo" => "image",
                        value => value,
                    };
                    q.kinds.push(kind.to_owned());
                    continue;
                }
            }
            q.terms.push(word);
        }
        q
    }
    pub(super) fn matches(
        &self,
        c: &Clip,
        now: i64,
        offset: i64,
        extra: &impl Fn(&Clip) -> Option<String>,
        offset_at: &impl Fn(i64) -> i64,
    ) -> bool {
        if !self.days.is_empty() {
            let current = now.saturating_add(offset).div_euclid(86400);
            let copied = c.at.saturating_add(offset_at(c.at)).div_euclid(86400);
            if self.days.iter().any(|&d| current - copied != d) {
                return false;
            }
        }
        if self.kinds.iter().any(|k| c.kind.name() != k) {
            return false;
        }
        if !self.sources.is_empty() {
            let app = c.app.to_lowercase();
            let bundle = c.bundle.to_lowercase();
            if self
                .sources
                .iter()
                .any(|s| !app.contains(s) && !bundle.contains(s))
            {
                return false;
            }
        }
        if self.terms.is_empty() {
            return true;
        }
        let mut hay = if c.png().is_some() {
            String::new()
        } else {
            c.text.to_lowercase()
        };
        if let Some(ocr) = &c.ocr {
            hay.push(' ');
            hay.push_str(&ocr.to_lowercase());
        }
        if !c.link.is_empty() {
            hay.push(' ');
            hay.push_str(&c.link.to_lowercase());
        }
        if self.terms.iter().all(|s| hay.contains(s)) {
            return true;
        }
        let Some(more) = extra(c) else { return false };
        let more = more.to_lowercase();
        self.terms
            .iter()
            .all(|s| hay.contains(s) || more.contains(s))
    }
}

/// Explain a failed search with the same tokenization as the matcher.
pub fn empty_search_hint(query: &str) -> (&'static str, &'static str) {
    let parsed = Query::parse(query);
    let unknown = parsed
        .kinds
        .iter()
        .any(|kind| !matches!(kind.as_str(), "text" | "link" | "code" | "color" | "image"));
    let conflicting = parsed.days.contains(&0) && parsed.days.contains(&1);
    match (unknown, conflicting) {
        (true, true) => (
            "Invalid search filters",
            "Choose text, link, code, color or image and a single day.",
        ),
        (true, false) => (
            "Unknown type filter",
            "Use type:text, type:link, type:code, type:color or type:image.",
        ),
        (false, true) => (
            "Conflicting date filters",
            "Choose either today or yesterday.",
        ),
        (false, false) => (
            "No matching clips",
            "Try from:App, today, type:link or a different word.",
        ),
    }
}

#[test]
fn hints_do_not_treat_quoted_or_escaped_terms_as_filters() {
    for query in [
        r#""type:book" today \yesterday"#,
        "type:img yesterday yesterday",
        "type:colour from:Editor",
    ] {
        assert_eq!(empty_search_hint(query).0, "No matching clips");
    }
    assert_eq!(empty_search_hint("type:book").0, "Unknown type filter");
    assert_eq!(
        empty_search_hint("yesterday today").0,
        "Conflicting date filters"
    );
    assert_eq!(
        empty_search_hint("type:book today yesterday").0,
        "Invalid search filters"
    );
}
