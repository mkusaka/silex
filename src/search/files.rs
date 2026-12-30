//! Explicit-root file indexing and bounded two-stage retrieval.
use super::{Field, Profile};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::path::Path;

pub(super) fn mask(s: &str) -> u64 {
    s.bytes().fold(0, |m, b| {
        m | match b {
            b'a'..=b'z' => 1 << (b - b'a'),
            b'0'..=b'9' => 1 << (26 + b - b'0'),
            b'_' => 1 << 36,
            b'-' => 1 << 37,
            b'.' => 1 << 38,
            b'/' | b'\\' => 1 << 39,
            b' ' => 1 << 40,
            _ => 0,
        }
    })
}

/// A negative result rules out every contiguous occurrence. Positive
/// results still go through exact matching, including path-only matches.
pub(super) fn pairs(text: &str) -> u64 {
    text.as_bytes().windows(2).fold(0, |bits, w| {
        // Give each position a different odd multiplier. The previous
        // 31*x+y mapped all 100 digit pairs into only 36 buckets.
        let hash = ((usize::from(w[0]) * 11) ^ (usize::from(w[1]) * 5)) & 63;
        bits | (1u64 << hash)
    })
}

#[derive(Debug, Clone)]
pub(super) struct Entry {
    name: Field,
    id: String,
    path: String,
    depth: u32,
}

// Keep the compact scan data together. Most queries never need the
// path string, name or profile lookups for a rejected entry.
#[derive(Debug, Clone, Copy)]
pub(super) struct Filter {
    mask: u64,
    pairs: u64,
}

#[derive(Debug, Clone)]
pub(super) struct Indexed {
    pub filter: Filter,
    pub entry: Entry,
}
#[derive(Default, Debug)]
pub struct FileIndex {
    filters: Vec<Filter>,
    entries: Vec<Entry>,
    positions: HashMap<String, usize>,
}

#[derive(Default, Debug)]
pub struct FileResults<'a> {
    pub paths: Vec<&'a str>,
    pub fuzzy_rows: usize,
}

fn excluded(dir: &str) -> bool {
    dir.to_ascii_lowercase().ends_with(".noindex")
        || matches!(
            dir,
            "Pods"
                | "dist"
                | "objs"
                | "venv"
                | "build"
                | "packs"
                | "Music"
                | "cache"
                | "Cache"
                | "target"
                | "Caches"
                | "vendor"
                | "Movies"
                | "Library"
                | "derived"
                | "Pictures"
                | "GPUCache"
                | "Carthage"
                | "worktrees"
                | "zig-cache"
                | "elm-stuff"
                | "artifacts"
                | "Code Cache"
                | "xcuserdata"
                | "DerivedData"
                | "__pycache__"
                | "Applications"
                | "node_modules"
                | "site-packages"
                | "oss-harnesses"
                | "__pypackages__"
                | "bower_components"
                | "cmake-build-debug"
                | "cmake-build-release"
        )
}

fn bounded<T: Ord>(heap: &mut BinaryHeap<T>, value: T, limit: usize) {
    if heap.len() < limit {
        heap.push(value)
    } else if let Some(mut top) = heap.peek_mut()
        && value < *top
    {
        *top = value
    }
}

impl FileIndex {
    pub fn insert(&mut self, path: &str, depth: u32) {
        let Some(Indexed { entry, filter }) = Indexed::new(path, depth) else {
            return;
        };
        if let Some(&i) = self.positions.get(path) {
            self.filters[i] = filter;
            self.entries[i] = entry
        } else {
            self.positions.insert(path.into(), self.entries.len());
            self.filters.push(filter);
            self.entries.push(entry);
        }
    }

    pub fn remove(&mut self, path: &str) -> bool {
        let Some(i) = self.positions.remove(path) else {
            return false;
        };
        self.filters.swap_remove(i);
        self.entries.swap_remove(i);
        if let Some(moved) = self.entries.get(i) {
            self.positions.insert(moved.id[5..].into(), i);
        }
        true
    }

    /// Scan only the chosen root, skipping symlinks and inaccessible children.
    pub fn scan(root: &Path, max_depth: u32, cap: usize) -> std::io::Result<Self> {
        let mut index = Self::default();
        if root.symlink_metadata()?.is_symlink() {
            return Ok(index);
        }
        let mut dirs = VecDeque::from([(root.to_path_buf(), 0u32)]);
        while let Some((dir, depth)) = dirs.pop_front() {
            if index.entries.len() >= cap {
                break;
            }
            let entries = match dir.read_dir() {
                Ok(entries) => entries,
                Err(err) if depth == 0 => return Err(err),
                Err(_) => continue,
            };
            for item in entries.flatten() {
                if index.entries.len() >= cap {
                    break;
                }
                let Some(name) = item.file_name().into_string().ok() else {
                    continue;
                };
                let Ok(kind) = item.file_type() else { continue };
                if name.starts_with('.') || (!kind.is_dir() && !kind.is_file()) {
                    continue;
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if !item
                        .metadata()
                        .is_ok_and(|m| m.file_attributes() & 0x402 == 0)
                    {
                        continue;
                    }
                }
                let path = item.path();
                let Some(s) = path.to_str() else { continue };
                if kind.is_dir() {
                    if excluded(&name) {
                        continue;
                    }
                    let lower = name.to_ascii_lowercase();
                    if depth < max_depth
                        && ![
                            ".app",
                            ".xcodeproj",
                            ".xcworkspace",
                            ".framework",
                            ".bundle",
                            ".pkg",
                            ".photoslibrary",
                        ]
                        .iter()
                        .any(|suffix| lower.ends_with(suffix))
                    {
                        dirs.push_back((path.clone(), depth + 1));
                    }
                }
                index.insert(s, depth);
            }
        }
        Ok(index)
    }

    pub fn search(
        &self,
        query: &str,
        files_scope: bool,
        catalog_hits: usize,
        limit: usize,
        p: &Profile,
    ) -> FileResults<'_> {
        let (hits, fuzzy_rows) = file_hits(
            self.filters.iter().copied().enumerate(),
            |i| self.entries.get(i),
            query,
            files_scope,
            catalog_hits,
            limit,
            p,
        );
        let paths = hits
            .into_iter()
            .map(|(_, i, _)| &self.entries[i].id[5..])
            .collect();
        FileResults { paths, fuzzy_rows }
    }
}

type FileHit = (Reverse<i64>, usize, u64);

pub(super) fn file_hits<'a>(
    filters: impl Iterator<Item = (usize, Filter)>,
    get: impl Fn(usize) -> Option<&'a Entry>,
    query: &str,
    files_scope: bool,
    catalog_hits: usize,
    limit: usize,
    p: &Profile,
) -> (Vec<FileHit>, usize) {
    let q = query.to_lowercase();
    let terms: Vec<_> = q.split_whitespace().map(|s| (s, mask(s))).collect();
    if terms.is_empty() || limit == 0 {
        return (Vec::new(), 0);
    }
    let single = terms.len() == 1;
    let allow_path =
        !single || terms[0].0.len() >= if files_scope { 3 } else { 4 } || q.contains(['/', '\\']);
    let probe = (single && !allow_path).then(|| super::matcher::Probe::new(terms[0].0));
    let floor = terms.iter().map(|(t, _)| 210 * t.len() as i64).sum::<i64>();
    let all = terms.iter().fold(0, |bits, (_, m)| bits | m);
    let required_pairs = terms.iter().fold(0, |bits, (t, _)| bits | pairs(t));
    let mut hits = BinaryHeap::new();
    let mut candidates = BinaryHeap::new();
    let threshold = if files_scope {
        8
    } else {
        3usize.saturating_sub(catalog_hits)
    };
    let initials = terms
        .iter()
        .filter(|(t, _)| t.len() >= 2)
        .fold(0, |bits, (t, _)| {
            bits | super::matcher::initial(t.as_bytes()[0])
        });
    for (i, filter) in filters {
        if filter.mask & all != all || probe.is_some_and(|p| !p.possible(filter.mask, filter.pairs))
        {
            continue;
        }
        let contiguous = filter.pairs & required_pairs == required_pairs;
        let fuzzy = hits.len() < threshold && filter.mask & initials != 0;
        if !contiguous && !fuzzy {
            continue;
        }
        let Some(e) = get(i) else { continue };
        if p.hidden.contains(&e.id) {
            continue;
        }
        if contiguous && let Some((score, highlight)) = e.score(&terms, false, allow_path, floor) {
            bounded(&mut hits, (Reverse(score), i, highlight), limit);
        }
        if hits.len() < threshold
            && terms.iter().any(|&(t, m)| {
                t.len() >= 2 && e.name.mask & m == m && e.name.anchored(t.as_bytes()[0])
            })
        {
            bounded(&mut candidates, (e.depth, e.name.lower.len(), i), 250);
        }
    }
    let mut fuzzy_rows = 0;
    if hits.len() < threshold {
        for (_, _, i) in candidates.into_sorted_vec() {
            if hits.iter().any(|&(_, j, _)| j == i) {
                continue;
            }
            fuzzy_rows += 1;
            if let Some((score, highlight)) =
                get(i).and_then(|e| e.score(&terms, true, !single, floor))
            {
                bounded(&mut hits, (Reverse(score), i, highlight), limit)
            }
        }
    }
    (hits.into_sorted_vec(), fuzzy_rows)
}
impl Indexed {
    pub(super) fn new(path: &str, depth: u32) -> Option<Self> {
        let name = Field::new(path.rsplit(['/', '\\']).next().unwrap_or_default());
        if name.lower.is_empty() || name.lower.ends_with(".app") {
            return None;
        }
        let id = format!("file:{path}");
        let lower = path.to_lowercase();
        let filter = Filter {
            mask: mask(&lower) | (name.mask & (u64::MAX << 41)),
            pairs: pairs(&lower) | name.pairs,
        };
        Some(Self {
            filter,
            entry: Entry {
                depth,
                id,
                name,
                path: lower,
            },
        })
    }
}
impl Entry {
    fn score(
        &self,
        terms: &[(&str, u64)],
        fuzzy: bool,
        allow_path: bool,
        floor: i64,
    ) -> Option<(i64, u64)> {
        let mut total = 0;
        let mut highlight = 0;
        let mut name_hit = false;
        for &(t, m) in terms {
            let hit = if self.name.mask & m != m {
                None
            } else if fuzzy {
                self.name.full(t, true, false)
            } else {
                self.name
                    .contiguous_above(t, if terms.len() == 1 { floor } else { 0 })
            };
            if let Some(receipt) = hit.filter(|h| terms.len() > 1 || h.score >= floor) {
                total += receipt.score;
                highlight |= receipt.highlight;
                name_hit = true;
            } else if allow_path && self.path.contains(t) {
                total += 210 * t.len() as i64;
            } else {
                return None;
            }
        }
        let prior = if self.depth <= 2 {
            350
        } else {
            -25 * i64::from((self.depth - 2).min(6))
        };
        let penalty = if name_hit || fuzzy { 0 } else { 600 };
        (total >= floor).then_some((
            total + prior - penalty - self.name.lower.len().min(40) as i64,
            highlight,
        ))
    }
}

impl FileIndex {
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| &e.id[5..])
    }
}
