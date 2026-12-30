use super::Row;

fn tier(row: &Row, query: &str) -> Option<u8> {
    if let Some(text) = query
        .strip_prefix(':')
        .or_else(|| query.strip_prefix("port "))
    {
        let text = text.trim();
        if !(1..=5).contains(&text.len()) || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let target = text.parse::<u16>().ok()?;
        let port = row.port?;
        return if target == 0 {
            None
        } else if target == port {
            Some(0)
        } else {
            port.to_string().starts_with(text).then_some(1)
        };
    }
    let name = row.name.to_lowercase();
    if name == query {
        return Some(0);
    }
    let pid = row.pid.to_string();
    let command = row.example.as_deref().unwrap_or_default().to_lowercase();
    let port = row.port.map(|n| format!(":{n}"));
    let (mut all, mut any, mut listener) = (true, false, false);
    for term in query.split_whitespace() {
        let prefix = name.starts_with(term);
        let matches_port = port.as_deref() == Some(term);
        if !matches_port
            && !name.contains(term)
            && !command.contains(term)
            && !pid.starts_with(term)
        {
            return None;
        }
        all &= prefix;
        any |= prefix;
        listener |= matches_port;
    }
    Some(if all {
        1
    } else if any {
        2
    } else if listener {
        3
    } else {
        4
    })
}

pub(super) fn ranked(rows: &[Row], query: &str) -> Vec<usize> {
    let query = query.strip_prefix("kill ").unwrap_or(query).trim();
    let mut found = rows
        .iter()
        .enumerate()
        .filter_map(|(i, row)| Some((tier(row, query)?, i)))
        .collect::<Vec<_>>();
    found.sort_unstable_by(|&(ta, i), &(tb, j)| {
        let (a, b) = (&rows[i], &rows[j]);
        ta.cmp(&tb)
            .then(b.main_app.cmp(&a.main_app))
            .then_with(|| b.cpu.unwrap_or(-1.).total_cmp(&a.cpu.unwrap_or(-1.)))
            .then(b.bytes.cmp(&a.bytes))
            .then(a.pid.cmp(&b.pid))
    });
    found.into_iter().map(|(_, i)| i).collect()
}

#[test]
fn terms_and_port_prefixes_rank_before_resource_use() {
    use super::*;
    let mut state = Processes::default();
    state.replace(json!({"processes":[
        {"pid":50,"name":"resolver","rss_bytes":500,"fixture_port":8080},
        {"pid":51,"name":"solve","rss_bytes":90,"fixture_port":80},
        {"pid":52,"name":"solver","rss_bytes":80},
        {"pid":53,"name":"solver","rss_bytes":70,"main_app":true}
    ]}));
    for (query, want) in [
        ("KILL Solve", vec![1, 3, 2, 0]),
        ("sol 52", vec![2]),
        ("sol :80", vec![1]),
        ("port 80", vec![1, 0]),
        (":808", vec![0]),
        (":0", vec![]),
        (":8x", vec![]),
    ] {
        state.filter = query.into();
        assert_eq!(state.visible(), want, "{query}");
    }
}
