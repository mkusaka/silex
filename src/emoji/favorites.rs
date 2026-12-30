//! Favorite individual symbols. Keep original glyphs on disk even when the
//! catalog only supplies an unmodified tile for a saved variant.
use super::{CATALOG, combos};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    sync::LazyLock,
};

const HEADER: &str = "SWITCHBLADE_EMOJI_FAVORITES_V1";
const FILE: &str = "emoji-favorites.tsv";
const LIMIT: usize = 1 << 20;

fn base(glyph: &str) -> String {
    glyph
        .chars()
        .filter(|&c| !matches!(c as u32, 0xfe0f | 0x1f3fb..=0x1f3ff))
        .collect()
}

static EXACT: LazyLock<HashMap<&'static str, usize>> = LazyLock::new(|| {
    CATALOG
        .iter()
        .enumerate()
        .map(|(i, e)| (e.symbol, i))
        .collect()
});
static BASE: LazyLock<HashMap<String, usize>> = LazyLock::new(|| {
    CATALOG
        .iter()
        .enumerate()
        .rev()
        .map(|(i, e)| (base(e.symbol), i))
        .collect()
});

fn resolve(glyph: &str) -> Option<usize> {
    EXACT
        .get(glyph)
        .copied()
        .or_else(|| BASE.get(&base(glyph)).copied())
}

fn valid(glyph: &str) -> bool {
    if glyph.len() < 2 || glyph.bytes().any(|b| b.is_ascii_control()) {
        return false;
    }
    if EXACT.contains_key(glyph) || glyph.chars().count() == 1 {
        return true;
    }
    if let Some(mut run) = combos::run(glyph) {
        if run != glyph {
            return false;
        }
        combos::pop(&mut run);
        return run.is_empty();
    }
    false
}

#[derive(Clone, Debug, Default)]
pub struct Store {
    source: Option<String>,
    items: Vec<String>,
}

impl Store {
    pub fn decode(raw: &str) -> Result<Self, String> {
        if raw.len() > LIMIT {
            return Err("Favorites file exceeds 1 MiB".into());
        }
        let mut seen = HashSet::new();
        let mut items = Vec::new();
        for line in raw.lines() {
            let glyph = line.split('\t').next().unwrap_or_default().trim();
            if glyph == HEADER || (glyph.starts_with('#') && !matches!(glyph, "#️⃣" | "#⃣")) {
                continue;
            }
            if valid(glyph) && seen.insert(glyph) {
                items.push(glyph.to_owned());
            }
        }
        Ok(Self {
            source: Some(raw.to_owned()),
            items,
        })
    }

    pub fn encode(&self) -> String {
        let mut out = format!("{HEADER}\n");
        for glyph in &self.items {
            out.push_str(glyph);
            out.push('\n');
        }
        out
    }

    fn read(home: &Path) -> Result<Option<String>, String> {
        let path = home.join("config").join(FILE);
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Ok(m) if m.is_file() && m.len() <= LIMIT as u64 => fs::read_to_string(path)
                .map(Some)
                .map_err(|_| "Cannot read emoji-favorites.tsv".into()),
            _ => Err("Invalid emoji-favorites.tsv".into()),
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

    fn save(&mut self, home: &Path) -> Result<(), String> {
        let config = home.join("config");
        crate::private_dir(&config).map_err(|_| "Cannot open profile")?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(config.join("emoji-favorites.lock"))
            .map_err(|_| "Cannot open favorites lock")?;
        lock.lock().map_err(|_| "Cannot lock favorites")?;
        if Self::read(home)? != self.source {
            return Err("Favorites changed. Reopen Emoji and retry".into());
        }
        let text = self.encode();
        if text.len() > LIMIT {
            return Err("Favorites file exceeds 1 MiB".into());
        }
        crate::save(&config.join(FILE), &text).map_err(|_| "Cannot save emoji-favorites.tsv")?;
        self.source = Some(text);
        Ok(())
    }

    pub fn contains(&self, glyph: &str) -> bool {
        EXACT.get(glyph).is_some_and(|&target| {
            self.items
                .iter()
                .any(|saved| resolve(saved) == Some(target))
        })
    }

    pub fn toggle(&mut self, home: &Path, demo: bool, glyph: &str) -> Result<bool, String> {
        let &idx = EXACT.get(glyph).ok_or("Choose an individual symbol")?;
        let mut next = self.clone();
        next.items.retain(|g| resolve(g) != Some(idx));
        let pinned = next.items.len() == self.items.len();
        if pinned {
            next.items.push(glyph.into());
        }
        if !demo {
            next.save(home)?;
        }
        *self = next;
        Ok(pinned)
    }

    /// Stable partition by the first matching favorite. Preserve combo rows
    /// and the original order of all other results.
    pub fn promote(&self, hits: &mut [(String, String)]) -> usize {
        if self.items.is_empty() {
            return 0;
        }
        let mut order = HashMap::new();
        for glyph in &self.items {
            if let Some(i) = resolve(glyph) {
                let entry = &CATALOG[i];
                let rank = order.len();
                order.entry((entry.title, entry.symbol)).or_insert(rank);
            }
        }
        let rank = |(title, glyph): &(String, String)| {
            order
                .get(&(title.as_str(), glyph.as_str()))
                .copied()
                .unwrap_or(usize::MAX)
        };
        hits.sort_by_key(rank);
        hits.iter()
            .take_while(|pair| rank(pair) != usize::MAX)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordered_deduplication_keycaps_and_invalid_rows() {
        let store=Store::decode("SWITCHBLADE_EMOJI_FAVORITES_V1\n# mine\n\n🔥\r\nnope\n🔥🔥\n🚀\tignored\n🔥\n → \n⌘\n#️⃣\n#⃣\n# #⃣\n").unwrap();
        assert_eq!(store.items, ["🔥", "🚀", "→", "⌘", "#️⃣", "#⃣"]);
        assert_eq!(Store::decode(&store.encode()).unwrap().items, store.items);
        for e in CATALOG.iter() {
            assert!(valid(e.symbol), "{}", e.title);
        }
        for bad in ["", "a", "#", "🔥\n", "🔥🔥", "a⌘", "☀ ☀"] {
            assert!(!valid(bad));
        }
    }
    #[test]
    fn variants_promote_once_and_unpin_together() {
        let mut s = Store::decode("👍🏽\n👍🏿\n🚀\n👍🏽\n").unwrap();
        assert_eq!(s.items, ["👍🏽", "👍🏿", "🚀"]);
        let mut hits = combos::Store::default().search("", 4096);
        let original = hits.clone();
        assert_eq!(s.promote(&mut hits), 2);
        assert_eq!(hits[0].1, "👍");
        assert_eq!(hits[1].1, "🚀");
        assert_eq!(hits[2], original[0]);
        assert_eq!(hits.len(), original.len());
        assert!(s.contains("👍"));
        assert!(!s.toggle(Path::new(""), true, "👍").unwrap());
        assert_eq!(s.items, ["🚀"]);
        assert!(s.toggle(Path::new(""), true, "🦆🔪").is_err());
    }
    #[test]
    fn demo_is_memory_only_and_writes_reject_stale_edits() {
        let home = std::env::temp_dir().join(format!("silex-favorites-{}", std::process::id()));
        fs::create_dir(&home).unwrap();
        let mut demo = Store::load(&home, true).unwrap();
        assert!(demo.toggle(&home, true, "🚀").unwrap());
        assert!(home.read_dir().unwrap().next().is_none());
        let mut live = Store::load(&home, false).unwrap();
        let mut stale = live.clone();
        assert!(live.toggle(&home, false, "#️⃣").unwrap());
        assert!(live.toggle(&home, false, "🚀").unwrap());
        assert!(stale.toggle(&home, false, "🔥").is_err());
        assert!(!stale.contains("🔥"));
        assert_eq!(Store::load(&home, false).unwrap().items, ["#️⃣", "🚀"]);
        fs::write(home.join("config").join(FILE), [0xff]).unwrap();
        assert!(Store::load(&home, false).is_err());
        assert!(live.toggle(&home, false, "🔥").is_err());
        fs::remove_dir_all(home).unwrap();
    }
}
