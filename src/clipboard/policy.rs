//! Filtering before history insertion. Exclusions take precedence over recording.
const BLOCKED: &[&str] = &[
    "1password",
    "onepassword",
    "keychainaccess",
    "keepass",
    "bitwarden",
    "lastpass",
    "dashlane",
    "enpass",
    "keepersecurity",
    "roboform",
    "stickypassword",
    "sticky_password",
    "passwords",
    "deadbolt",
    "protonpass",
    "nordpass",
    "buttercup",
];

#[derive(Default)]
pub struct Policy {
    pub recording: bool,
    pub ignore_apps: Vec<String>,
    pub patterns: Vec<String>,
}

impl Policy {
    pub(super) fn permits(&self, clip: &super::Clip) -> bool {
        if !self.recording {
            return false;
        }
        for value in [&clip.bundle, &clip.app] {
            let name = value.to_ascii_lowercase();
            let stem = name
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or_default()
                .trim_end_matches(".exe");
            if matches!(stem, "pass" | "keeper")
                || BLOCKED.iter().any(|s| name.contains(s))
                || self
                    .ignore_apps
                    .iter()
                    .any(|s| name.eq_ignore_ascii_case(s) || stem.eq_ignore_ascii_case(s))
            {
                return false;
            }
        }
        [
            &clip.text,
            &clip.rtf,
            &clip.html,
            clip.ocr.as_deref().unwrap_or_default(),
        ]
        .iter()
        .all(|s| self.permits_text(s))
    }

    /// Check the full text of a manual paste without recording it.
    /// Automatic capture must also apply source and concealment exclusions.
    pub fn permits_text(&self, text: &str) -> bool {
        self.recording && !secret(text) && !self.patterns.iter().any(|p| glob(p, text))
    }
}

// Deliberately conservative markers. Avoid logging the rejected text or source.
fn secret(text: &str) -> bool {
    const MARKERS: &[&str] = &[
        "sk-",
        "sk_live_",
        "rk_live_",
        "sbp_",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "glpat-",
        "gsk_",
        "xoxb-",
        "xoxp-",
        "xoxa-",
        "xoxr-",
        "xoxs-",
        "xapp-",
        "AKIA",
        "ASIA",
        "AIza",
        "AGE-SECRET-KEY-1",
        "npm_",
        "pypi-",
        "SG.",
    ];
    (text.contains("-----BEGIN ") && text.contains("PRIVATE KEY"))
        || text
            .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '-' | '.'))
            .any(|word| {
                MARKERS
                    .iter()
                    .any(|p| word.strip_prefix(p).is_some_and(|rest| rest.len() >= 16))
            })
}

fn glob(pattern: &str, text: &str) -> bool {
    let raw = pattern.trim_ascii();
    let ci = raw.strip_prefix("(?i)").or_else(|| raw.strip_prefix("i:"));
    let body = ci.unwrap_or(raw);
    let start = body.starts_with('^');
    let end = body.ends_with('$');
    let body = body.strip_prefix('^').unwrap_or(body);
    let body = body.strip_suffix('$').unwrap_or(body);
    if body.trim_ascii().is_empty() {
        return false;
    }
    let mut pat = Vec::new();
    if !start {
        pat.push('*');
    }
    pat.extend(body.chars());
    if !end {
        pat.push('*');
    }
    let mut pos = 0;
    let mut rest = text.chars().peekable();
    let mut star = None;
    while let Some(&c) = rest.peek() {
        match pat.get(pos) {
            Some('*') => {
                pos += 1;
                star = Some((pos, rest.clone()));
                if pos == pat.len() {
                    return true;
                }
            }
            Some(&p) if p == '?' || p == c || (ci.is_some() && p.eq_ignore_ascii_case(&c)) => {
                pos += 1;
                rest.next();
            }
            _ => {
                let Some((resume, back)) = &mut star else {
                    return false;
                };
                if back.next().is_none() {
                    return false;
                }
                pos = *resume;
                rest = back.clone();
            }
        }
    }
    pat[pos..].iter().all(|&p| p == '*')
}
