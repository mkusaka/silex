//! Direction takes priority over discovery order. Loose matches only appear
//! when every direction has exhausted the exact matches.
use super::{Device, Kind, Snapshot, egui};

pub(super) fn filtered<'a>(data: &'a Snapshot, query: &str) -> Vec<&'a Device> {
    let query = query.to_lowercase();
    let terms: Vec<_> = query.split_whitespace().collect();
    let mut exact = Vec::new();
    let mut loose = Vec::new();
    for (kind, words) in [
        (Kind::Output, "output speaker"),
        (Kind::Input, "input mic microphone"),
    ] {
        for device in data.devices.iter().filter(|d| d.kind == kind) {
            if terms.is_empty() {
                exact.push(device);
                continue;
            }
            let hay = format!(
                "{} {words} {}",
                device.label.to_lowercase(),
                device.transport_keyword()
            );
            if terms.iter().all(|term| hay.contains(term)) {
                exact.push(device);
            } else if exact.is_empty()
                && terms.iter().all(|term| {
                    let mut bytes = hay.bytes();
                    term.bytes().all(|byte| bytes.any(|next| next == byte))
                })
            {
                loose.push(device);
            }
        }
    }
    if exact.is_empty() { loose } else { exact }
}

// The default check occupies 16 points with 12 points clear on each side.
// Reserve the ordinal before truncating the name, even on non-default rows.
fn label_width(row_width: f32, ordinal_width: Option<f32>) -> f32 {
    let reserved = ordinal_width.map_or(0., |width| width + 4. + 4.);
    (row_width - 39. - 40. - reserved).max(0.)
}

pub(super) fn paint_label(
    ui: &egui::Ui,
    response: &egui::Response,
    data: &Snapshot,
    device: &Device,
    selected: bool,
) {
    use egui::{FontId, WidgetInfo, WidgetType, vec2};
    let (name, ordinal) = data.audio_row_label(device);
    response.widget_info(|| {
        let direction = if device.kind == Kind::Output {
            "Output"
        } else {
            "Input"
        };
        let suffix = ordinal.map_or_else(String::new, |n| format!(" {n}"));
        let status = if device.active { ", default" } else { "" };
        WidgetInfo::selected(
            WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            format!("{direction}, {name}{suffix}{status}"),
        )
    });
    let origin = response.rect.left_center() + vec2(39., 0.);
    let mut clip = response.rect;
    clip.max.x -= 40.;
    let p = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
    let ink = ui.visuals().text_color();
    let font = FontId::proportional(14.);
    let number = ordinal
        .map(|n| p.layout_no_wrap(n.to_string(), font.clone(), ui.visuals().weak_text_color()));
    let available = label_width(response.rect.width(), number.as_ref().map(|g| g.size().x));
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), font, ink);
    job.wrap.max_width = available;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let title = p.layout_job(job);
    let title_width = (title.size().x + 2.).min(available);
    let mut title_clip = clip;
    title_clip.max.x = origin.x + title_width;
    p.with_clip_rect(title_clip.intersect(ui.clip_rect()))
        .galley(origin - vec2(0., title.size().y * 0.5), title, ink);
    if let Some(galley) = number {
        p.galley(
            origin + vec2(title_width + 4., -galley.size().y * 0.5),
            galley,
            ui.visuals().weak_text_color(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_names_are_numbered_only_within_their_direction() {
        let mut data = Snapshot::demo("audio");
        let pairs = |data: &Snapshot| {
            filtered(data, "studio")
                .into_iter()
                .map(|device| {
                    let (name, ordinal) = data.audio_row_label(device);
                    (name.to_owned(), ordinal)
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            pairs(&data),
            [
                ("Studio Display Speakers".into(), Some(1)),
                ("Studio Display Speakers".into(), Some(2)),
                ("Mac Studio Speakers".into(), None),
                ("Studio Display Microphone".into(), Some(1)),
                ("Studio Display Microphone".into(), Some(2)),
            ]
        );
        let second = filtered(&data, "speaker 2")[0];
        assert_eq!(data.audio_row_label(second).1, Some(2));
        data.devices[6].label = "studio display microphone".into();
        data.devices[4].label = "Studio Display Microphone".into();
        data.devices[3].label = "Studio Display Microphone".into();
        assert_eq!(data.audio_row_label(&data.devices[6]).1, None);
        assert_eq!(data.audio_row_label(&data.devices[3]).1, None);
        assert_eq!(data.audio_row_label(&data.devices[5]).1, Some(2));
    }

    #[test]
    fn compact_rows_reserve_the_number_and_check_before_eliding() {
        assert_eq!(label_width(726., None), 647.);
        assert_eq!(label_width(726., Some(8.)), 631.);
        assert_eq!(label_width(160., Some(16.)), 57.);
        assert_eq!(label_width(90., Some(16.)), 0.);
    }

    #[test]
    fn direction_transport_and_abbreviations() {
        let data = Snapshot::demo("audio");
        for (term, count) in [
            ("  ", 7),
            ("studio", 5),
            ("mic", 3),
            ("output", 4),
            ("apds", 1),
            ("zzz", 0),
            ("usb", 5),
            (" USB   MIC ", 3),
            ("bluetooth output", 1),
            ("built-in", 1),
            ("speaker studio", 3),
        ] {
            assert_eq!(filtered(&data, term).len(), count, "{term}");
        }
        let rows = filtered(&data, "studio");
        assert_eq!(rows[0].kind, Kind::Output);
        assert_eq!(rows[4].kind, Kind::Input);
        assert_eq!(filtered(&data, "apds")[0].label, "AirPods Pro");
    }

    #[test]
    fn exact_hits_suppress_loose_rows_across_directions() {
        let mut data = Snapshot::demo("audio");
        data.devices[4].label = "APDS 東京".into();
        assert_eq!(filtered(&data, "apds").len(), 1);
        assert_eq!(filtered(&data, "apds")[0].kind, Kind::Input);
        assert_eq!(filtered(&data, "東京 mic").len(), 1);
    }
}
