//! Real text input over an initially painted sample. Keep the sample in its
//! original typography until the user types or interacts with the selection.
use eframe::egui::{
    self,
    text::{CCursor, CCursorRange},
};

pub(crate) fn field(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    key: &str,
    text: &mut String,
    editing: &mut bool,
    font_size: f32,
    multiline: bool,
) {
    let id = ui.id().with(key);
    if !*editing {
        ui.memory_mut(|m| m.request_focus(id));
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new(text.chars().count()),
        )));
        state.store(ui.ctx(), id);
        *editing = ui.input(|input| {
            input.events.iter().any(|event| match event {
                egui::Event::Text(_)
                | egui::Event::Paste(_)
                | egui::Event::Cut
                | egui::Event::Ime(_) => true,
                egui::Event::Key {
                    key, pressed: true, ..
                } => matches!(
                    key,
                    egui::Key::Backspace
                        | egui::Key::Delete
                        | egui::Key::ArrowLeft
                        | egui::Key::ArrowRight
                        | egui::Key::Home
                        | egui::Key::End
                ),
                egui::Event::PointerButton {
                    pos, pressed: true, ..
                } => rect.contains(*pos),
                _ => false,
            })
        });
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    if !*editing {
        child.set_opacity(0.);
    }
    let editor = if multiline {
        egui::TextEdit::multiline(text)
            .char_limit(4800)
            .desired_rows(13)
    } else {
        egui::TextEdit::singleline(text).char_limit(128)
    };
    let response = child.add(
        editor
            .id(id)
            .font(egui::FontId::proportional(font_size))
            .frame(false)
            .margin(0)
            .desired_width(rect.width()),
    );
    if multiline {
        crate::hotkeys::paint_preedit(&child, &response);
    }
    if response.changed() {
        *editing = true;
    }
}

#[test]
fn first_edit_replaces_the_preselected_sample() {
    let ctx = egui::Context::default();
    for multiline in [false, true] {
        let mut text = "Sample café".to_owned();
        let mut editing = false;
        for events in [vec![], vec![egui::Event::Text("hello".into())]] {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        field(
                            ui,
                            ui.max_rect(),
                            "test-edit",
                            &mut text,
                            &mut editing,
                            15.,
                            multiline,
                        );
                    });
                },
            );
        }
        assert_eq!(text, "hello");
        assert!(editing);
    }
}
