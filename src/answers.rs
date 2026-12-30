//! Offline answers for the launcher.
#[path = "answers/calc.rs"]
mod calc;
#[path = "answers/color.rs"]
mod color;
#[path = "answers/convert.rs"]
mod convert;
#[path = "answers/time.rs"]
mod time;
pub(crate) use calc::number;
pub(crate) fn inspect(q: &str) -> Option<Vec<(String, String)>> {
    color::inspect(q).or_else(|| time::inspect(q))
}
pub(crate) use convert::{fiat, money, physical, row_for};
type Row = (&'static str, String, String, String);

/// Evaluate a query. A non-answer is a normal search, never an error row.
pub fn answer(query: &str) -> Option<String> {
    row(query).map(|(_, title, _, _)| title)
}

/// Return the control protocol's kind, title, subtitle and clipboard text.
pub fn row(query: &str) -> Option<Row> {
    if query.len() > 4096 {
        return None;
    }
    let q = query.trim();
    if q.is_empty() {
        return None;
    }
    if let Some(c) = color::row(q) {
        return Some(c);
    }
    if let Some(title) = calc::calculate(q) {
        return Some(("calculator", title.clone(), String::new(), title));
    }
    if let Some(c) = convert::row(q) {
        return Some(c);
    }
    time::row(q)
}

#[cfg(test)]
#[test]
fn captured_reference_rows() {
    let mut differences = Vec::new();
    for line in include_str!("answers/rows.tsv").lines() {
        let mut fields = line.split('\t');
        let q = fields.next().unwrap();
        let expected = fields.collect::<Vec<_>>();
        let actual = row(q).map(|(k, t, s, c)| [k.to_owned(), t, s, c]);
        if matches!(&actual,Some(values) if expected==*values) {
            continue;
        }
        differences.push((q, expected, actual))
    }
    assert!(differences.is_empty(), "{differences:?}")
}
