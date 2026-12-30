//! Shared validation for calculator history migration and desktop loading.
//! The historical conversion amount is independent of current rate caches.
pub const HEADER: &str = "SWITCHBLADE_CALC_HISTORY_V1\n";
pub const LIMIT: usize = 100;
pub const MAX_BYTES: u64 = 128 * 1024;

pub struct Record<'a> {
    pub at: i64,
    pub category: &'a str,
    pub query: &'a str,
    pub title: &'a str,
    pub answer: &'a str,
}

// Only keep short, single-line expressions accepted by a local answer parser.
// Long strings of digits, including phone and card-like groups, are excluded.
pub fn eligible(query: &str) -> bool {
    if query.is_empty()
        || query.len() > 512
        || query.chars().any(char::is_control)
        || query.contains('\\')
        || query.to_ascii_lowercase().contains("0x")
    {
        return false;
    }
    let mut digits = 0;
    for c in query.chars() {
        if c.is_ascii_digit() {
            digits += 1;
            if digits >= 7 {
                return false;
            }
        } else if !matches!(c, ' ' | '-' | '_' | '.' | ',' | '(' | ')') {
            digits = 0;
        }
    }
    true
}

pub fn safe_field(s: &str) -> bool {
    !s.is_empty() && s.len() <= 256 && !s.contains('\\') && !s.chars().any(char::is_control)
}

pub fn decode(raw: &str) -> Option<Vec<Record<'_>>> {
    if raw.len() as u64 > MAX_BYTES {
        return None;
    }
    let mut lines = raw.lines();
    if lines.next() != Some(HEADER.trim_end()) {
        return None;
    }
    let mut items = Vec::new();
    for line in lines {
        let mut fields = line.split('\t');
        let (Some(time), Some(category), Some(query), Some(title), Some(answer), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return None;
        };
        if items.len() >= LIMIT || !eligible(query) || !safe_field(title) || !safe_field(answer) {
            return None;
        }
        // Do not reprice a historical result when rate caches change.
        let valid = match category {
            "Calculator" => {
                title == answer
                    && matches!(crate::answers::row(query),Some(("calculator",_,_,actual)) if actual == answer)
            }
            "Convert" | "Crypto" | "Currency" => answer
                .replace(',', "")
                .parse::<f64>()
                .is_ok_and(f64::is_finite),
            _ => false,
        };
        if !valid {
            return None;
        }
        items.push(Record {
            at: time.parse().ok()?,
            category,
            query,
            title,
            answer,
        });
    }
    Some(items)
}
