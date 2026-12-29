use super::{Color32, Panel, RichText, egui};

struct Lesson {
    title: &'static str,
    detail: &'static str,
    example: &'static str,
    result: &'static str,
}
const LESSONS: &[Lesson] = &[
    Lesson {
        title: "Calculate as you type",
        detail: "Enter a calculation, then press Enter to copy the answer. Calculator History keeps arithmetic you choose to copy.",
        example: "20% off 150",
        result: "120",
    },
    Lesson {
        title: "Convert measurements",
        detail: "Enter a value and a target unit. The top row shows the converted value and its unit.",
        example: "72 F to C",
        result: "22.2222 °C",
    },
    Lesson {
        title: "Look up an emoji",
        detail: "Surround a shortcode with colons to search just the emoji collection.",
        example: ":rocket:",
        result: "🚀",
    },
    Lesson {
        title: "Make the launcher yours",
        detail: "Open Preferences to change shortcuts, hide commands or manage learned rankings. Ctrl+K or Command+K opens the action menu.",
        example: "Preferences",
        result: "Preferences",
    },
];
impl Panel {
    pub(super) fn tour(&mut self, ui: &mut egui::Ui) {
        let lesson = &LESSONS[self.lesson];
        let mint = Color32::from_rgb(137, 226, 203);
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(26.);
            ui.horizontal(|ui| {
                ui.label(RichText::new("SILEX").strong().color(mint));
                ui.weak(format!(
                    "Welcome tour   {} / {}",
                    self.lesson + 1,
                    LESSONS.len()
                ));
            });
            ui.add_space(10.);
            ui.heading(RichText::new(lesson.title).size(26.));
            ui.add_space(6.);
            ui.label(RichText::new(lesson.detail).size(16.));
            ui.add_space(20.);
            egui::Frame::new()
                .fill(Color32::from_rgb(33, 41, 52))
                .corner_radius(12.)
                .inner_margin(18.)
                .show(ui, |ui| {
                    ui.set_min_width((ui.available_width() - 4.).max(0.));
                    ui.monospace(lesson.example);
                    ui.add_space(6.);
                    ui.label(RichText::new(lesson.result).color(mint).size(20.));
                });
            ui.add_space(20.);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(self.lesson > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    self.lesson -= 1;
                }
                if ui.button("Try in search").clicked() {
                    let _ = self.app.set_mode("root");
                    self.query = lesson.example.into();
                    self.refresh();
                }
                let last = self.lesson + 1 == LESSONS.len();
                if ui.button(if last { "Finish" } else { "Next" }).clicked() {
                    if last {
                        self.lesson = 0;
                        let _ = self.app.set_mode("root");
                        self.refresh();
                    } else {
                        self.lesson += 1;
                    }
                }
            });
            if self.app.demo {
                ui.weak("Demo uses sample data. No settings are saved.");
            }
        });
    }
}
#[test]
fn tour_examples_match_live_demo_search() {
    let app = silex::Launcher::new(Default::default(), true);
    for lesson in LESSONS {
        let row = app.search(lesson.example, 1).pop().unwrap();
        assert!(
            row.title == lesson.result || row.detail == lesson.result,
            "{}",
            lesson.example
        );
    }
}
