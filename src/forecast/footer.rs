use super::{Color32, Forecast, egui};
use egui::{Align2, FontId, Key, Rect, Sense, vec2};

impl Forecast {
    pub fn dismiss_menu(&mut self) -> bool {
        std::mem::take(&mut self.actions)
    }

    pub(super) fn header(&mut self, ui: &mut egui::Ui) {
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::hover());
        let p = ui.painter().clone();
        let ink = Color32::from_gray(230);
        let quiet = Color32::from_gray(158);
        let back = Rect::from_center_size(bar.left_center() + vec2(19., 0.), vec2(36., 40.));
        for dy in [-4., 4.] {
            p.line_segment(
                [back.center() + vec2(3., dy), back.center() - vec2(1., 0.)],
                egui::Stroke::new(1.4_f32, ink),
            );
        }
        if ui
            .interact(back, ui.id().with("weather-back"), Sense::click())
            .clicked()
        {
            self.back = true;
        }
        let pill = Rect::from_center_size(bar.right_center() - vec2(40., 0.), vec2(68., 28.));
        p.rect_filled(pill, 6., Color32::from_white_alpha(27));
        for (i, (imperial, name)) in [(true, "°F"), (false, "°C")].into_iter().enumerate() {
            let hit = Rect::from_center_size(
                pill.left_center() + vec2(17. + i as f32 * 34., 0.),
                vec2(34., 28.),
            );
            let response = ui.interact(hit, ui.id().with(("weather-unit", i)), Sense::click());
            if response.clicked() {
                self.imperial = imperial;
                self.saved = false;
            }
            let bright = imperial == self.imperial;
            if bright || response.hovered() {
                p.rect_filled(
                    hit.shrink(2.),
                    4.,
                    Color32::from_white_alpha(if bright { 42 } else { 16 }),
                );
            }
            p.text(
                hit.center(),
                Align2::CENTER_CENTER,
                name,
                FontId::proportional(13.),
                if bright { ink } else { quiet },
            );
        }
        let input = Rect::from_min_max(
            bar.left_center() + vec2(40., -13.),
            pill.left_center() - vec2(12., -14.),
        );
        let search = ui.put(
            input,
            egui::TextEdit::singleline(&mut self.city)
                .char_limit(128)
                .frame(false)
                .desired_width(input.width())
                .hint_text(egui::RichText::new("Search for a city…").color(quiet))
                .font(FontId::proportional(19.5)),
        );
        if !self.actions {
            search.request_focus();
        }
        if search.changed() {
            self.widget_refresh = false;
            self.editing = true;
            self.selected = None;
            self.data = None;
            self.saved = false;
            self.error = None;
            self.hour = 0;
        }
    }

    pub(super) fn forecast_actions(&mut self, ui: &mut egui::Ui) {
        let area = ui.ctx().content_rect();
        let at = area.left_bottom() + vec2(19., -22.);
        let p = ui.painter();
        let ink = Color32::from_gray(162);
        super::icon(p, at + vec2(7., 0.), &serde_json::json!(2), false, 0.8, ink);
        p.text(
            at + vec2(21., 0.),
            Align2::LEFT_CENTER,
            "Weather",
            FontId::proportional(13.),
            ink,
        );
        let hint = Rect::from_center_size(area.right_bottom() - vec2(68., 22.), vec2(112., 30.));
        let modifier = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let mut footer = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(hint)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        footer.visuals_mut().override_text_color = Some(ink);
        let clicked =
            crate::desktop::results::shortcut(&mut footer, "Actions", &[modifier, "K"]).clicked();
        if clicked || ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::K)) {
            self.actions = !self.actions;
        }
        if self.actions {
            let response = egui::Area::new("forecast-actions".into())
                .order(egui::Order::Foreground)
                .anchor(Align2::RIGHT_BOTTOM, vec2(-11., -42.))
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(208.);
                        if ui
                            .button(if self.week {
                                "Five-day forecast"
                            } else {
                                "Seven-day forecast"
                            })
                            .clicked()
                        {
                            self.week = !self.week;
                            self.actions = false;
                        }
                        if ui
                            .button(if self.imperial {
                                "Switch to Celsius"
                            } else {
                                "Switch to Fahrenheit"
                            })
                            .clicked()
                        {
                            self.imperial = !self.imperial;
                            self.saved = false;
                            self.actions = false;
                        }
                        if ui.button("Show current conditions").clicked() {
                            self.hour = 0;
                            self.actions = false;
                        }
                    });
                });
            if response.response.clicked_elsewhere()
                && !ui.input(|i| {
                    i.pointer
                        .interact_pos()
                        .is_some_and(|pos| hint.contains(pos))
                })
            {
                self.actions = false;
            }
        }
    }
}
