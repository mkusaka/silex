//! Private suggestions exist only in the desktop projection. They never enter
//! the launcher index, command receipts, aliases or saved ranking data.
use super::{Action, Panel, Row, egui};
use silex::clipboard::{self, Clip, Kind};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Clips {
    pending: Option<(Instant, String)>,
    running: Option<(String, Receiver<Vec<Clip>>)>,
    matches: Vec<Clip>,
}

fn contains(text: &str, term: &str) -> bool {
    if term.len() >= 5 {
        return text.contains(term);
    }
    text.char_indices().any(|(i, _)| {
        (i == 0 || {
            let b = text.as_bytes()[i - 1];
            !(b.is_ascii_alphanumeric() || b == b'_' || b >= 128)
        }) && text[i..].starts_with(term)
    })
}

fn content(clip: &Clip) -> &str {
    if clip.kind == Kind::Image {
        clip.ocr.as_deref().unwrap_or("")
    } else {
        &clip.text
    }
}

fn card(clip: &Clip) -> Option<silex::link_preview::Card> {
    if clip.kind != Kind::Link {
        return None;
    }
    silex::link_preview::Card::decode(&clip.link)
}

fn select(items: Vec<Clip>, query: &str) -> Vec<Clip> {
    let q = query.trim().to_lowercase();
    if q.len() < 3 {
        return Vec::new();
    }
    let terms: Vec<_> = q.split_whitespace().collect();
    items
        .into_iter()
        .filter(|clip| {
            let mut lower = content(clip).to_lowercase();
            if let Some(saved) = card(clip) {
                lower.push(' ');
                lower.push_str(&saved.search_terms().to_lowercase());
            }
            terms.iter().all(|term| contains(&lower, term))
        })
        .take(2)
        .collect()
}

fn projected(index: usize, clip: &Clip) -> Row {
    let saved = card(clip);
    let age = crate::deck::relative_time(chrono::Utc::now().timestamp(), clip.at);
    let label = if let Some(saved) = &saved
        && !saved.subtitle.is_empty()
    {
        saved.subtitle.clone()
    } else if !clip.app.is_empty() {
        format!("Copied from {}", clip.app)
    } else if clip.kind == Kind::Image {
        "Clip OCR".into()
    } else {
        "Clipboard".into()
    };
    let title = saved
        .as_ref()
        .map_or_else(|| content(clip), |c| c.title.as_str())
        .split_whitespace()
        .flat_map(|word| word.chars().chain([' ']))
        .take(80)
        .collect::<String>();
    Row {
        key: format!("retained:{index}"),
        title: title.trim_end().to_owned(),
        detail: format!("{label} · {age}"),
        kind: "clipboard",
        action: Action::Mode("clipboard".into()),
    }
}

impl Panel {
    fn allow_private_hits(&self) -> bool {
        self.app.mode == "root"
            && !self.app.demo
            && !self.local_results_only
            && !self.query.starts_with("uninstall ")
    }
    fn allow_clip_hits(&self) -> bool {
        self.allow_private_hits()
            && self.query.trim().len() >= 3
            && ["search.clipboard", "clipboard.enabled"]
                .iter()
                .all(|k| self.app.options.get(*k).and_then(|v| v.as_bool()) != Some(false))
    }
    pub(super) fn private_search(&mut self) {
        self.clips.matches.clear();
        self.clips.pending = None;
        if !self.allow_private_hits() {
            return;
        }
        for row in self
            .root_contacts
            .hits(&self.query)
            .into_iter()
            .take(50usize.saturating_sub(self.rows.len()))
        {
            self.rows.push(row);
            self.title_masks.push(0);
        }
        if self.allow_clip_hits() && self.rows.len() < 50 {
            self.clips.pending = Some((Instant::now(), self.query.clone()));
        }
    }
    pub(super) fn poll_clips(&mut self, ctx: &egui::Context) {
        if !self.allow_clip_hits() {
            self.clips.pending = None;
            if !self.clips.matches.is_empty() {
                self.clips.matches.clear();
                self.rows.retain(|r| r.kind != "clipboard");
                self.title_masks.truncate(self.rows.len());
                self.selected = self.selected.min(self.rows.len().saturating_sub(1));
            }
        }
        if let Some((query, rx)) = &self.clips.running {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(items)
                    if self.allow_clip_hits()
                        && *query == self.query
                        && self.clips.pending.is_none() =>
                {
                    self.clips.matches = items;
                    for (i, c) in self
                        .clips
                        .matches
                        .iter()
                        .enumerate()
                        .take(50usize.saturating_sub(self.rows.len()))
                    {
                        self.rows.push(projected(i, c));
                        self.title_masks.push(0);
                    }
                }
                _ => {}
            }
            self.clips.running = None;
        }
        let Some((at, query)) = &self.clips.pending else {
            return;
        };
        if *query != self.query {
            self.clips.pending = None;
            return;
        }
        let delay = Duration::from_millis(100).saturating_sub(at.elapsed());
        if !delay.is_zero() {
            ctx.request_repaint_after(delay);
            return;
        }
        let (_, query) = self.clips.pending.take().unwrap();
        let lookup = query.clone();
        let path = self.app.home.join("share");
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let ctx = ctx.clone();
        if std::thread::Builder::new()
            .spawn(move || {
                let items = clipboard::snapshot(&path)
                    .map(|h| select(h.items, &lookup))
                    .unwrap_or_default();
                let _ = tx.send(items);
                ctx.request_repaint();
            })
            .is_ok()
        {
            self.clips.running = Some((query, rx));
        }
    }
    pub(super) fn open_private_hit(&mut self, ctx: &egui::Context, row: &Row, copy: bool) -> bool {
        let mode = match row.kind {
            "clipboard" => {
                if !self.allow_clip_hits() {
                    return true;
                }
                let Some(clip) = self
                    .clips
                    .matches
                    .iter()
                    .enumerate()
                    .find(|(i, _)| row.key == format!("retained:{i}"))
                    .map(|(_, c)| c)
                else {
                    return true;
                };
                if !self.deck.review_match(&self.app, clip) {
                    self.notice = "Clipboard changed. Search again.".into();
                    self.refresh();
                    return true;
                }
                self.editor.navigation_clipboard();
                "clipboard"
            }
            "contact" => {
                if !self.allow_private_hits() || !self.root_contacts.open(row, &mut self.people) {
                    return true;
                }
                "contacts"
            }
            _ => return false,
        };
        if self.app.set_mode(mode).is_ok() {
            self.query.clear();
            self.refresh();
            if mode == "clipboard" {
                self.deck.transfer_match(ctx, &self.app, copy);
            }
        }
        true
    }
}

#[test]
fn history_hits_respect_boundaries_limit_and_ocr() {
    let clips = || {
        ["scat", "cat toy", "cat dog", "_cat", "cat"]
            .into_iter()
            .map(|s| Clip::text(s.into(), 10))
            .collect()
    };
    assert!(select(clips(), "ca").is_empty());
    assert_eq!(
        select(clips(), "CAT")
            .iter()
            .map(content)
            .collect::<Vec<_>>(),
        ["cat toy", "cat dog"]
    );
    assert_eq!(select(clips(), "dog cat")[0].text, "cat dog");
    assert!(contains("overlapping", "erlap"));
    assert!(!contains("猫cat", "cat"));
    let image = Clip {
        kind: Kind::Image,
        text: "private data".into(),
        ocr: Some("blue sky".into()),
        ..Default::default()
    };
    assert!(select(vec![image.clone()], "private").is_empty());
    let hits = select(vec![image], "blue");
    let row = projected(0, &hits[0]);
    assert_eq!(row.title, "blue sky");
    assert_eq!(row.key, "retained:0");
}

#[test]
fn live_suggestions_ignore_stale_replies_and_never_enter_the_control_catalog() {
    let ctx = egui::Context::default();
    let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
    panel.app.demo = false;
    panel.query = "retained".into();
    let reply = |panel: &mut Panel, query: &str| {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        tx.send(vec![Clip::text("retained fixture".into(), 1)])
            .unwrap();
        panel.clips.running = Some((query.into(), rx));
        panel.poll_clips(&ctx);
    };
    reply(&mut panel, "old");
    assert!(panel.clips.matches.is_empty());
    panel.local_results_only = true;
    reply(&mut panel, "retained");
    assert!(panel.clips.matches.is_empty());
    panel.local_results_only = false;
    reply(&mut panel, "retained");
    assert_eq!(panel.clips.matches.len(), 1);
    let row = panel.rows.last().unwrap();
    assert_eq!(row.title, "retained fixture");
    assert!(!panel.app.can_favorite(row));
    assert!(panel.app.preference_rows().iter().all(|r| r.key != row.key));
    for key in ["search.clipboard", "clipboard.enabled"] {
        panel.app.options.insert(key.into(), false.into());
        reply(&mut panel, "retained");
        assert!(panel.clips.matches.is_empty());
        assert!(panel.rows.iter().all(|row| row.kind != "clipboard"));
        panel.app.options.remove(key);
    }
}

#[test]
fn saved_link_titles_are_searchable_without_a_provider_request() {
    let mut link = Clip::text("https://example.org/article".into(), 1);
    link.link = silex::link_preview::Card {
        title: "Field notes".into(),
        subtitle: "Example Journal".into(),
        ..Default::default()
    }
    .encode();
    let hits = select(vec![link], "notes");
    let row = projected(0, &hits[0]);
    assert_eq!(row.title, "Field notes");
    assert!(row.detail.starts_with("Example Journal · "));
}

#[test]
fn copy_revalidates_the_retained_item_and_uses_the_complete_text() {
    let home = std::env::temp_dir().join(format!("silex-retained-{}", std::process::id()));
    std::fs::create_dir(&home).unwrap();
    let dir = home.join("share");
    let text = "A short introduction. ".repeat(8);
    clipboard::add_text(&dir, text.clone()).unwrap();
    let clip = clipboard::snapshot(&dir).unwrap().items.remove(0);
    let row = projected(0, &clip);
    assert_ne!(row.title, clip.text);
    let ctx = egui::Context::default();
    for stale in [false, true] {
        let mut panel = Panel::new(silex::Launcher::new(home.clone(), true));
        panel.app.demo = false;
        panel.query = "intro".into();
        panel.clips.matches = vec![clip.clone()];
        panel.rows = vec![row.clone()];
        panel.selected = 0;
        if stale {
            std::fs::remove_file(dir.join("clipboard.tsv")).unwrap();
        }
        let input = egui::RawInput {
            events: vec![egui::Event::Copy],
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            panel.copy_retained_shortcut(ctx);
        });
        let copied: Vec<_> = out
            .platform_output
            .commands
            .iter()
            .filter_map(|item| match item {
                egui::OutputCommand::CopyText(value) => Some(value.as_str()),
                _ => None,
            })
            .collect();
        if stale {
            assert!(copied.is_empty());
            assert_eq!(panel.app.mode, "root");
        } else {
            assert_eq!(copied, [clip.text.as_str()]);
            assert_eq!(panel.app.mode, "clipboard");
        }
    }
    std::fs::remove_dir_all(home).unwrap();
}
