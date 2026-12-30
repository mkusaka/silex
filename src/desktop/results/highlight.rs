//! A ranking bit identifies one UTF-8 byte. Only a scalar's first byte
//! determines its ink, including when that scalar crosses byte 64.
use eframe::egui::{Color32, FontId, Stroke, TextFormat, text::LayoutJob};

fn colors(light: bool, selected: bool) -> (Color32, Color32) {
    // v0.1.3 Ink.Text and Ink.Title in the Rest and Selected states.
    match (light, selected) {
        (false, false) => (
            Color32::from_rgb(223, 227, 232),
            Color32::from_rgb(229, 232, 236),
        ),
        (false, true) => (
            Color32::from_rgb(238, 242, 248),
            Color32::from_rgb(244, 247, 251),
        ),
        (true, false) => (Color32::from_rgb(27, 32, 37), Color32::from_rgb(21, 25, 30)),
        (true, true) => (Color32::from_rgb(17, 21, 27), Color32::from_rgb(11, 15, 20)),
    }
}

pub(super) fn title(
    text: &str,
    mask: u64,
    width: f32,
    light: bool,
    selected: bool,
    contrast: Option<Color32>,
) -> LayoutJob {
    let (base, highlight) = colors(light, selected);
    let mut job = LayoutJob::default();
    job.wrap.max_width = width.clamp(0., 340.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let mut span = |start, end, lit| {
        let color = contrast.unwrap_or(if lit { highlight } else { base });
        let mut format = TextFormat::simple(FontId::proportional(14.), color);
        if lit && contrast.is_some() {
            format.underline = Stroke::new(1_f32, color);
        }
        job.append(&text[start..end], 0., format);
    };
    let mut start = 0;
    let mut lit = mask & 1 != 0;
    for (offset, _) in text.char_indices().skip(1) {
        let next = offset < 64 && mask & (1_u64 << offset) != 0;
        if next != lit {
            span(start, offset, lit);
            start = offset;
            lit = next;
        }
        if offset >= 64 {
            break;
        }
    }
    if !text.is_empty() {
        span(start, text.len(), lit);
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(text: &str, mask: u64) -> Vec<(String, bool)> {
        let job = title(text, mask, 450., false, false, None);
        assert_eq!(job.text, text);
        assert_eq!(job.wrap.max_width, 340.);
        job.sections
            .iter()
            .map(|part| {
                (
                    job.text[part.byte_range.clone()].to_owned(),
                    part.format.color == colors(false, false).1,
                )
            })
            .collect()
    }

    #[test]
    fn highlights_whole_utf8_scalars_from_leading_bytes() {
        assert_eq!(
            spans("Clipboard", 15),
            [("Clip".into(), true), ("board".into(), false)]
        );
        assert_eq!(
            spans("Firefox", 17),
            [
                ("F".into(), true),
                ("ire".into(), false),
                ("f".into(), true),
                ("ox".into(), false)
            ]
        );
        assert_eq!(
            spans("A東京B", (1 << 2) | (1 << 4)),
            [
                ("A東".into(), false),
                ("京".into(), true),
                ("B".into(), false)
            ]
        );
        let head = "a".repeat(63);
        assert_eq!(
            spans(&format!("{head}😀tail"), 1 << 63),
            [(head, false), ("😀".into(), true), ("tail".into(), false)]
        );
        assert!(spans("", u64::MAX).is_empty());
    }

    #[test]
    fn high_contrast_underlines_only_lit_runs_without_recoloring() {
        let job = title("Safari", 7, 88., true, true, Some(Color32::BLACK));
        assert_eq!(job.wrap.max_width, 88.);
        assert_eq!(job.sections.len(), 2);
        assert!(
            job.sections
                .iter()
                .all(|s| s.format.color == Color32::BLACK)
        );
        assert_eq!(job.sections[0].format.underline.width, 1.);
        assert_eq!(job.sections[1].format.underline.width, 0.);
    }
}
