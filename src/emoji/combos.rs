//! Named runs of one through six emoji. Cluster rules follow Switchblade v0.1.3.
use std::{fs, path::Path};
const HEADER: &str = "SWITCHBLADE_EMOJI_COMBOS_V1";
const FILE: &str = "emoji-combos.tsv";
const LIMIT: usize = 1 << 20;

fn base(c: char) -> bool {
    matches!(c as u32,
        0xa9|0xae|0x203c|0x2049|0x2122|0x2139|0x2194..=0x2199|0x21a9|0x21aa|
        0x231a|0x231b|0x2328|0x23cf|0x23e9..=0x23f3|0x23f8..=0x23fa|0x24c2|
        0x25aa|0x25ab|0x25b6|0x25c0|0x25fb..=0x25fe|0x2600..=0x27bf|0x2934|
        0x2935|0x2b05..=0x2b07|0x2b1b|0x2b1c|0x2b50|0x2b55|0x3030|0x303d|0x3297|
        0x3299|0x1f004|0x1f0cf|0x1f170|0x1f171|0x1f17e|0x1f17f|0x1f18e|
        0x1f191..=0x1f19a|0x1f201|0x1f202|0x1f21a|0x1f22f|0x1f232..=0x1f23a|
        0x1f250|0x1f251|0x1f300..=0x1f3fa|0x1f400..=0x1faff)
}
fn regional(c: char) -> bool {
    (0x1f1e6..=0x1f1ff).contains(&(c as u32))
}
pub fn clusters(input: &str) -> Option<Vec<&str>> {
    if input.len() > 1024 {
        return None;
    }
    let mut out = Vec::new();
    let mut chars = input.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c.is_ascii_whitespace() {
            continue;
        }
        if out.len() == 6 {
            return None;
        }
        if regional(c) {
            chars.next_if(|(_, c)| regional(*c))?;
        } else if c.is_ascii_digit() || matches!(c, '#' | '*') {
            chars.next_if(|(_, c)| *c as u32 == 0xfe0f);
            chars.next_if(|(_, c)| *c as u32 == 0x20e3)?;
        } else if base(c) {
            loop {
                while chars.next_if(|(_,c)|matches!(*c as u32,0xfe0e|0xfe0f|0x20e3|0x1f3fb..=0x1f3ff|0xe0020..=0xe007f)).is_some(){}
                if chars.next_if(|(_, c)| *c as u32 == 0x200d).is_none() {
                    break;
                }
                chars.next_if(|(_, c)| base(*c))?;
            }
        } else {
            return None;
        }
        out.push(&input[i..chars.peek().map_or(input.len(), |p| p.0)]);
    }
    (!out.is_empty()).then_some(out)
}
pub fn run(input: &str) -> Option<String> {
    Some(clusters(input)?.concat())
}
pub fn pop(input: &mut String) {
    if let Some(mut items) = clusters(input) {
        items.pop();
        *input = items.concat();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Store {
    pub items: Vec<(String, String)>,
    source: Option<String>,
}
impl Default for Store {
    fn default() -> Self {
        Self {
            items: [
                ("🌍👨‍🚀🔫👨‍🚀", "Always Has Been"),
                ("🐶☕🔥", "This Is Fine"),
                ("🚢🐿️", "Ship It"),
                ("🤯💥", "Mind Blown"),
            ]
            .into_iter()
            .map(|(g, n)| (g.into(), n.into()))
            .collect(),
            source: None,
        }
    }
}
impl Store {
    pub fn name(&self, glyphs: &str) -> Option<&str> {
        self.items
            .iter()
            .find(|v| v.0 == glyphs)
            .map(|v| v.1.as_str())
    }
    pub fn put(&mut self, glyphs: &str, draft: &str) -> Result<(), String> {
        let glyphs = run(glyphs).ok_or("Use one to six emoji")?;
        let name = draft.trim();
        if name.is_empty() || name.len() > 48 || name.chars().any(char::is_control) {
            return Err("Enter a name up to 48 UTF-8 bytes".into());
        }
        let folded = name.to_lowercase();
        if self
            .items
            .iter()
            .any(|(g, n)| g != &glyphs && n.to_lowercase() == folded)
        {
            return Err("Another combo already uses this name".into());
        }
        if let Some(item) = self.items.iter_mut().find(|item| item.0 == glyphs) {
            item.1 = name.into();
        } else if self.items.len() < 1024 {
            self.items.push((glyphs, name.into()));
        } else {
            return Err("Too many combos".into());
        }
        Ok(())
    }
    pub fn remove(&mut self, glyphs: &str) {
        self.items.retain(|v| v.0 != glyphs);
    }
    pub fn encode(&self) -> String {
        let mut out = format!("{HEADER}\n");
        for (glyphs, name) in &self.items {
            out.push_str(&format!("{glyphs}\t{}\n", name.replace('\\', "\\\\")));
        }
        out
    }
    pub fn decode(raw: &str) -> Result<Self, String> {
        if raw.len() > LIMIT || raw.lines().next() != Some(HEADER) {
            return Err("Unsupported combo file".into());
        }
        let mut store = Self {
            items: vec![],
            source: Some(raw.into()),
        };
        for line in raw.lines().skip(1) {
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with('#')
                    && !trimmed.starts_with("#️⃣")
                    && !trimmed.starts_with("#⃣")
            {
                continue;
            }
            let (glyphs, name) = line.split_once('\t').ok_or("Invalid combo row")?;
            store.put(glyphs, &name.replace("\\\\", "\\"))?;
        }
        Ok(store)
    }
    fn read(home: &Path) -> Result<Option<String>, String> {
        let path = home.join("config").join(FILE);
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Ok(meta) if meta.is_file() && meta.len() <= LIMIT as u64 => fs::read_to_string(path)
                .map(Some)
                .map_err(|_| "Cannot read combos".into()),
            _ => Err("Invalid combo file".into()),
        }
    }
    pub fn load(home: &Path, demo: bool) -> Result<Self, String> {
        if demo {
            return Ok(Self::default());
        }
        Self::read(home)?
            .as_deref()
            .map(Self::decode)
            .transpose()
            .map(Option::unwrap_or_default)
    }
    pub fn save(&mut self, home: &Path, demo: bool) -> Result<(), String> {
        if demo {
            return Ok(());
        }
        let config = home.join("config");
        crate::private_dir(&config).map_err(|_| "Cannot open profile")?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(config.join("combos.lock"))
            .map_err(|_| "Cannot open combo lock")?;
        lock.lock().map_err(|_| "Cannot lock combos")?;
        if Self::read(home)? != self.source {
            return Err("Combos changed. Reopen Emoji and retry".into());
        }
        let text = self.encode();
        if text.len() > LIMIT {
            return Err("Combo file too large".into());
        }
        crate::save(&config.join(FILE), &text).map_err(|_| "Cannot save combos")?;
        self.source = Some(text);
        Ok(())
    }
    pub fn search(&self, q: &str, limit: usize) -> Vec<(String, String)> {
        let term = q.trim().trim_matches(':').replace('_', " ").to_lowercase();
        let mut rows = Vec::new();
        let mut appended = Vec::new();
        for (g, name) in &self.items {
            if term.is_empty() || term == *g || name.to_lowercase().starts_with(&term) {
                rows.push((name.clone(), g.clone()));
            } else {
                let mut words = format!("combo {}", name.to_lowercase());
                for glyph in clusters(g).unwrap_or_default() {
                    if let Some(entry) = super::CATALOG.iter().find(|e| e.symbol == glyph) {
                        words.push(' ');
                        words.push_str(&entry.lower);
                    }
                }
                if term.split_whitespace().all(|word| words.contains(word)) {
                    appended.push((name.clone(), g.clone()));
                }
            }
        }
        rows.extend(super::search(q, limit));
        rows.extend(appended);
        rows.truncate(limit);
        rows
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clusters_are_complete_and_have_limits() {
        let mut s = run(" 🇯🇵 👨‍🚀 1️⃣ #️⃣ 👍🏾 🦆 ").unwrap();
        assert_eq!(clusters(&s).unwrap().len(), 6);
        pop(&mut s);
        pop(&mut s);
        assert_eq!(s, "🇯🇵👨‍🚀1️⃣#️⃣");
        for invalid in [
            "",
            "123",
            "hello",
            "🇺",
            "🚀‍",
            "1️",
            "🚀あ",
            "🐶🐶🐶🐶🐶🐶🐶",
        ] {
            assert!(run(invalid).is_none());
        }
    }
    #[test]
    fn save_rename_and_search_by_members() {
        let mut s = Store::default();
        s.put("#️⃣👍", "Tagged").unwrap();
        s.put("🤯💥", "Boom").unwrap();
        assert!(s.put("🦆🔪", " boOM ").is_err());
        assert!(s.put("🦆🔪", &"名".repeat(17)).is_err());
        assert_eq!(s.search("boom", 1)[0].1, "🤯💥");
        assert_eq!(s.search(":ship_it:", 1)[0].1, "🚢🐿️");
        assert_eq!(Store::decode(&s.encode()).unwrap().items, s.items);
        s.remove("#️⃣👍");
        assert_eq!(s.items.len(), 4);
    }
    #[test]
    fn saves_reject_external_edits_and_malformed_sources() {
        let home = std::env::temp_dir().join(format!("silex-combos-{}", std::process::id()));
        fs::create_dir(&home).unwrap();
        let mut s = Store::load(&home, false).unwrap();
        let mut stale = s.clone();
        s.put("🦆🔪", "Duck Hunt").unwrap();
        s.save(&home, true).unwrap();
        assert!(home.read_dir().unwrap().next().is_none());
        s.save(&home, false).unwrap();
        assert!(stale.save(&home, false).is_err());
        assert_eq!(Store::load(&home, false).unwrap().items, s.items);
        fs::write(home.join("config").join(FILE), "broken").unwrap();
        assert!(Store::load(&home, false).is_err());
        assert!(s.save(&home, false).is_err());
        fs::remove_dir_all(home).unwrap();
    }
}

#[test]
fn draft_slots_preserve_joined_and_modified_sequences() {
    assert_eq!(clusters("🇯🇵 👩🏽‍🚀👍🏿 #️⃣"), Some(vec!["🇯🇵", "👩🏽‍🚀", "👍🏿", "#️⃣"]));
    assert_eq!(clusters("👍👍👍👍👍👍🇯🇵"), None);
}
