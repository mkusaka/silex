use super::*;
use std::{fmt::Write, fs};
const FILE: &str = "window-layouts.tsv";
const HEADER: &str = "SWITCHBLADE_WIN_LAYOUTS_V1";
const MALFORMED: &str = "Invalid window layout profile. Original preserved.";

pub(super) fn label(app: &str, bundle: &str) -> String {
    if !app.trim().is_empty() {
        app.trim()
    } else {
        bundle
            .rsplit('.')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(bundle)
    }
    .to_owned()
}
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}
fn field(raw: &str) -> Result<String> {
    let mut result = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        result.push(if c != '\\' {
            c
        } else {
            match chars.next() {
                Some('\\') => '\\',
                Some('t') => '\t',
                Some('n') => '\n',
                Some('r') => '\r',
                _ => return Err(MALFORMED.into()),
            }
        });
    }
    if result.len() > 512 {
        return Err(MALFORMED.into());
    }
    Ok(result.trim().into())
}
fn name(raw: &str) -> Result<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 48 || raw.chars().any(char::is_control) {
        return Err("Use a name of 1–48 UTF-8 bytes on one line.".into());
    }
    Ok(raw.into())
}
pub(super) fn encode(layouts: &[Layout]) -> String {
    let mut raw = format!("{HEADER}\n");
    for l in layouts {
        writeln!(raw, "L\t{}\t{}", escape(&l.name), l.displays).unwrap();
        for slot in &l.slots {
            let r = slot.relative;
            writeln!(
                raw,
                "S\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                escape(&slot.bundle),
                escape(&slot.app),
                slot.ordinal,
                slot.display,
                r.x,
                r.y,
                r.w,
                r.h
            )
            .unwrap();
        }
    }
    raw
}
pub(super) fn decode(raw: &str) -> Result<Vec<Layout>> {
    if raw.is_empty() {
        return Ok(vec![]);
    }
    let mut lines = raw.lines();
    if lines.next() != Some(HEADER) {
        return Err(MALFORMED.into());
    }
    let mut result = Vec::<Layout>::new();
    let number = |s: &str| s.parse::<usize>().map_err(|_| MALFORMED);
    for line in lines {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        match line.split('\t').collect::<Vec<_>>().as_slice() {
            ["L", raw, count] => {
                let name = name(&field(raw)?)?;
                let displays = number(count)?;
                if !(1..=16).contains(&displays)
                    || result.len() >= 16
                    || result
                        .iter()
                        .any(|l| l.name.to_lowercase() == name.to_lowercase())
                {
                    return Err(MALFORMED.into());
                }
                result.push(Layout {
                    name,
                    displays,
                    slots: vec![],
                });
            }
            ["S", bundle, app, ord, di, x, y, w, h] => {
                let saved = result.last_mut().ok_or(MALFORMED)?;
                let bundle = field(bundle)?;
                let app = label(&field(app)?, &bundle);
                let ordinal = number(ord)?;
                let display = number(di)?;
                let values = [number(x)?, number(y)?, number(w)?, number(h)?];
                if bundle.is_empty()
                    || ordinal >= 64
                    || display >= saved.displays
                    || saved.slots.len() >= 8
                    || values.iter().any(|v| *v > SCALE as usize)
                    || saved.slots.iter().any(|s| {
                        s.bundle.to_lowercase() == bundle.to_lowercase() && s.ordinal == ordinal
                    })
                {
                    return Err(MALFORMED.into());
                }
                let relative = Rect::checked(values.map(|n| n as i64))?;
                saved.slots.push(Slot {
                    bundle,
                    app,
                    ordinal,
                    display,
                    relative,
                });
            }
            _ => return Err(MALFORMED.into()),
        }
    }
    if result.iter().any(|l| l.slots.is_empty()) {
        return Err(MALFORMED.into());
    }
    Ok(result)
}
pub(super) fn read(config: &Path) -> Result<(String, Vec<Layout>)> {
    let path = config.join(FILE);
    let raw = match path.symlink_metadata() {
        Ok(m) if m.is_file() && m.len() <= 256 * 1024 => {
            fs::read_to_string(path).map_err(|_| MALFORMED)?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        _ => return Err(MALFORMED.into()),
    };
    let layouts = decode(&raw)?;
    Ok((raw, layouts))
}
impl Layouts {
    pub fn names(&self) -> Vec<String> {
        self.saved.iter().map(|l| l.name.clone()).collect()
    }
    fn captured_apps(&self) -> Vec<String> {
        let mut names = Vec::new();
        for slot in self.snapshot.capture() {
            if !names.contains(&slot.app) {
                names.push(slot.app);
            }
        }
        names
    }

    /// Show only labels that will be stored in the layout, never window titles.
    pub fn capture_summary(&self) -> String {
        let names = self.captured_apps();
        let mut summary = names[..names.len().min(4)].join(", ");
        if names.len() > 4 {
            let _ = write!(summary, " +{}", names.len() - 4);
        }
        if !summary.is_empty() {
            summary.push_str(" · ");
        }
        let count = self.snapshot.screens.len();
        let _ = write!(
            summary,
            "{count} display{}",
            if count == 1 { "" } else { "s" }
        );
        summary
    }
    pub fn suggest(&self) -> String {
        let names = self.captured_apps();
        let base = match names.as_slice() {
            [] => "Layout".into(),
            [a] => a.clone(),
            [a, b] => format!("{a} + {b}"),
            [a, b, rest @ ..] => format!("{a} + {b} + {}", rest.len()),
        };
        for i in 1..=17 {
            let suffix = if i == 1 {
                String::new()
            } else {
                format!(" {i}")
            };
            // Match the reference's fixed three-byte reservation for
            // numbered variants, including the one-digit suffixes.
            let end = base.floor_char_boundary(if i == 1 { 48 } else { 45 });
            let name = format!("{}{}", &base[..end], suffix).trim().to_owned();
            if !self
                .saved
                .iter()
                .any(|l| l.name.to_lowercase() == name.to_lowercase())
            {
                return name;
            }
        }
        "Layout".into()
    }
    pub fn save(&mut self, draft: &str) -> Result<()> {
        let name = name(draft)?;
        if self.saved.len() >= 16 {
            return Err("Remove a layout before saving another.".into());
        }
        if self
            .saved
            .iter()
            .any(|l| l.name.to_lowercase() == name.to_lowercase())
        {
            return Err("That layout name is already taken.".into());
        }
        let slots = self.snapshot.capture();
        if slots.is_empty() {
            return Err("No eligible windows.".into());
        }
        let mut next = self.saved.clone();
        next.push(Layout {
            name,
            displays: self.snapshot.screens.len(),
            slots,
        });
        self.commit(next)
    }
    pub fn remove(&mut self, index: usize) -> Result<()> {
        if index >= self.saved.len() {
            return Err(STALE.into());
        }
        let mut next = self.saved.clone();
        next.remove(index);
        self.commit(next)
    }
    fn commit(&mut self, next: Vec<Layout>) -> Result<()> {
        let raw = encode(&next);
        if decode(&raw)? != next || raw.len() > 256 * 1024 {
            return Err(MALFORMED.into());
        }
        if let Some(config) = &self.config {
            crate::private_dir(config).map_err(|_| "Cannot open settings.")?;
            let lock = fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(config.join("window-layouts.lock"))
                .map_err(|_| "Cannot open layout lock.")?;
            lock.try_lock().map_err(|_| "Layouts are busy.")?;
            if read(config)?.0 != self.source {
                return Err("Layouts changed elsewhere. Refresh and retry.".into());
            }
            crate::save(&config.join(FILE), &raw).map_err(|_| "Could not save window layouts.")?;
        }
        self.version = Default::default();
        self.source = raw;
        self.saved = next;
        Ok(())
    }
}
