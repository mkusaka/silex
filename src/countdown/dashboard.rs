use super::*;
use egui::{Align2, FontId, Key, Modifiers, Rect, Sense, Stroke, vec2};

type Command = Vec<String>;
fn preset(row: &Value) -> Command {
    vec![
        "start".into(),
        format!(
            "{}s {}",
            row["total_s"],
            row["label"].as_str().unwrap_or("Timer")
        ),
    ]
}
fn target(row: &Value, verb: &str) -> Command {
    vec![verb.into(), row["id"].to_string()]
}
fn toggle(row: &Value) -> Command {
    target(
        row,
        match row["state"].as_str() {
            Some("running") => "pause",
            Some("paused") => "resume",
            _ => "reset",
        },
    )
}
fn add(row: &Value, secs: i32) -> Command {
    let mut cmd = target(row, "add");
    cmd.push(secs.to_string());
    cmd
}
fn remaining(row: &Value) -> &str {
    if row["state"] == "done" {
        "Done"
    } else {
        row["clock"].as_str().unwrap_or_default()
    }
}
fn span(row: &Value) -> String {
    timers::duration(row["total_s"].as_i64().unwrap_or_default())
}
fn info(row: &Value, hero: bool) -> String {
    let time = row["ends_s"]
        .as_i64()
        .and_then(|s| chrono::DateTime::from_timestamp(s, 0));
    if let Some(t) = time {
        let t = t
            .with_timezone(&chrono::Local)
            .format("%-I:%M %p")
            .to_string();
        if hero {
            format!("Ends {t} · {}", span(row))
        } else {
            format!("Ends {t}")
        }
    } else {
        format!(
            "{} · {}",
            if row["state"] == "done" {
                "Finished"
            } else {
                "Paused"
            },
            span(row)
        )
    }
}

impl Countdown {
    pub fn back(&mut self) -> bool {
        if self.menu {
            self.menu = false;
            true
        } else if !self.text.is_empty() || !self.notice.is_empty() {
            self.text.clear();
            self.notice.clear();
            self.toast = None;
            true
        } else {
            false
        }
    }
    fn hero_index(&self) -> usize {
        if self.selected < self.rows.len() {
            self.selected
        } else {
            self.last_timer.min(self.rows.len().saturating_sub(1))
        }
    }
    fn primary(&self) -> Option<Command> {
        if timers::parse(&self.text, true).is_some() {
            return Some(vec!["start".into(), self.text.clone()]);
        }
        if let Some(row) = self.rows.get(self.selected) {
            return Some(toggle(row));
        }
        self.presets
            .get(self.selected.saturating_sub(self.rows.len()))
            .map(preset)
    }
    fn actions(&mut self, ui: &mut egui::Ui) -> Option<Command> {
        let mut items = Vec::new();
        for row in &self.rows {
            let label = row["label"].as_str().unwrap_or("Timer");
            if row["state"] != "done" {
                let verb = if row["state"] == "paused" {
                    "Resume"
                } else {
                    "Pause"
                };
                items.push((format!("{verb} {label}"), toggle(row)));
                items.push((format!("Add 1 Minute to {label}"), add(row, 60)));
            }
            for (text, verb) in [("Reset", "reset"), ("Remove", "remove")] {
                items.push((format!("{text} {label}"), target(row, verb)));
            }
        }
        if self.rows.iter().any(|r| r["state"] == "done") {
            items.push(("Clear Finished Timers".into(), vec!["clear-done".into()]));
        }
        items.push(("Refresh".into(), vec!["refresh".into()]));
        // Track the exact command. An expiration can remove actions while the
        // menu is open. Never redirect a pending Enter to another timer.
        let previous = self
            .menu_key
            .as_ref()
            .and_then(|cmd| items.iter().position(|(_, action)| action == cmd));
        let mut index = previous.unwrap_or(0);
        let key = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let up = key(Key::ArrowUp);
        let down = key(Key::ArrowDown);
        if up {
            index = index.saturating_sub(1);
        }
        if down {
            index = (index + 1).min(items.len() - 1);
        }
        let mut chosen =
            (key(Key::Enter) && previous.is_some() && !up && !down).then(|| items[index].1.clone());
        self.menu_key = Some(items[index].1.clone());
        let response = egui::Area::new("timer-menu".into())
            .order(egui::Order::Foreground)
            .movable(false)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-12., -36.))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(250.);
                    if let Some(row) = self.rows.get(self.selected)
                        && row["state"] != "done"
                    {
                        ui.horizontal(|ui| {
                            let adjust = ui.add(
                                egui::DragValue::new(&mut self.delta)
                                    .range(-86400..=86400)
                                    .suffix(" s"),
                            );
                            if adjust.has_focus() || adjust.lost_focus() {
                                chosen = None;
                            }
                            if ui.button("Adjust").clicked_by(egui::PointerButton::Primary) {
                                chosen = Some(add(row, self.delta));
                            }
                        });
                        ui.separator();
                    }
                    egui::ScrollArea::vertical()
                        .max_height(208.)
                        .show(ui, |ui| {
                            for (i, (name, command)) in items.into_iter().enumerate() {
                                let hit = ui.selectable_label(i == index, name);
                                if i == index && (up || down || previous.is_none()) {
                                    hit.scroll_to_me(None);
                                }
                                if hit.clicked_by(egui::PointerButton::Primary) {
                                    chosen = Some(command);
                                }
                            }
                        });
                });
            })
            .response;
        if chosen.is_some() || response.clicked_elsewhere() {
            self.menu = false;
            self.menu_key = None;
        }
        if chosen.as_ref().is_some_and(|cmd| cmd == &["refresh"]) {
            self.last = None;
            return None;
        }
        chosen
    }
    pub(super) fn dashboard(&mut self, ui: &mut egui::Ui, app: &mut Launcher) -> Option<Command> {
        let frame = ui.max_rect().expand(8.);
        let s = (frame.width() / 750.)
            .min(frame.height() / 460.)
            .clamp(0.5, 1.8);
        let pt =
            |x: f32, y: f32| frame.min + vec2(x * frame.width() / 750., y * frame.height() / 460.);
        let rect = |x, y, w: f32, h: f32| Rect::from_min_max(pt(x, y), pt(x + w, y + h));
        let p = ui.painter().clone();
        let dark = ui.visuals().dark_mode;
        let (ink, dim, sel, pill, blue, green) = if dark {
            (
                Color32::from_gray(242),
                Color32::from_rgb(165, 171, 181),
                Color32::from_gray(37),
                Color32::from_gray(55),
                Color32::from_rgb(131, 173, 250),
                Color32::from_rgb(151, 225, 182),
            )
        } else {
            (
                Color32::from_gray(22),
                Color32::from_gray(86),
                Color32::from_gray(227),
                Color32::from_gray(211),
                Color32::from_rgb(32, 84, 177),
                Color32::from_rgb(14, 122, 75),
            )
        };
        let text = |x, y, align, size: f32, t: &str, c| {
            p.text(pt(x, y), align, t, FontId::proportional(size * s), c)
        };

        for y in [24., 32.] {
            p.line_segment([pt(30., y), pt(26., 28.)], Stroke::new(1.5 * s, dim));
        }
        if ui
            .interact(
                rect(10., 10., 34., 36.),
                ui.id().with("timer-back"),
                Sense::click(),
            )
            .on_hover_text("Back")
            .clicked()
        {
            if !self.back() {
                let _ = app.set_mode("root");
            }
            return None;
        }
        let key = |mods, k| ui.input_mut(|i| i.consume_key(mods, k));
        let mut action = None;
        let count = self.rows.len();
        let limit = (count + self.presets.len()).saturating_sub(1);
        self.selected = self.selected.min(limit);
        if key(Modifiers::COMMAND, Key::K) {
            self.menu_key = None;
            self.menu = !self.menu;
        }
        if !self.menu {
            if key(Modifiers::NONE, Key::ArrowUp) {
                self.selected = self.selected.checked_sub(1).unwrap_or(limit);
            }
            if key(Modifiers::NONE, Key::ArrowDown) {
                self.selected = (self.selected + 1) % (limit + 1);
            }
            if key(Modifiers::NONE, Key::Enter)
                || (self.text.is_empty() && key(Modifiers::NONE, Key::Space))
            {
                action = self.primary();
            }
            if key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Backspace) {
                action = Some(vec!["clear-done".into()]);
            } else if let Some(row) = self.rows.get(self.hero_index()) {
                if key(Modifiers::COMMAND, Key::Equals) && row["state"] != "done" {
                    action = Some(add(row, 60));
                }
                if key(Modifiers::COMMAND, Key::R) {
                    action = Some(target(row, "reset"));
                }
                if self.text.is_empty() && key(Modifiers::COMMAND, Key::Backspace) {
                    action = Some(target(row, "remove"));
                }
            }
            for (i, k) in [
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
            ]
            .into_iter()
            .enumerate()
            {
                if key(Modifiers::COMMAND, k) {
                    action = self.presets.get(i).map(preset);
                }
            }
        }
        let input = ui.put(
            rect(48., 11., 682., 34.),
            egui::TextEdit::singleline(&mut self.text)
                .interactive(!self.menu)
                .font(FontId::proportional(19. * s))
                .frame(false)
                .hint_text(egui::RichText::new("Start a timer, e.g. 12m pasta").color(dim)),
        );
        if !self.menu {
            input.request_focus();
        }
        if input.changed() {
            self.notice.clear();
            self.toast = None;
        }
        let button = |x, y, w, h, label: &str, selected: bool| {
            let r = rect(x, y, w, h);
            let hit = ui.interact(r, ui.id().with(("timer", label)), Sense::click());
            p.rect_filled(
                r,
                14.,
                if hit.hovered() || selected {
                    if dark {
                        Color32::from_gray(74)
                    } else {
                        Color32::from_gray(180)
                    }
                } else {
                    pill
                },
            );
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(12. * s),
                if selected || hit.hovered() { ink } else { dim },
            );
            hit.clicked()
        };
        let preview = timers::parse(&self.text, true);
        let hero = self.hero_index();
        self.last_timer = hero;
        let bar = |x, y, w: f32, row: &Value, c: Color32| {
            p.rect_filled(rect(x, y, w, 2.5), 2., pill);
            p.rect_filled(rect(x, y, w * progress(row), 2.5), 2., c);
        };
        let tint = |r: &Value| {
            if r["state"] == "done" {
                green
            } else if r["state"] == "paused" {
                dim
            } else {
                blue
            }
        };
        if preview.is_some() || count == 0 {
            self.wheel = Default::default();
        }
        if let Some((seconds, label)) = preview {
            let area = rect(12., 68., 726., 44.);
            let hit = ui.interact(
                area,
                ui.id().with(("timer-start", &self.text)),
                Sense::click(),
            );
            p.rect_filled(area, 9., if hit.hovered() { pill } else { sel });
            p.circle_filled(pt(28., 90.), 7. * s, blue);
            for (x, y) in [(4., 0.), (0., 4.)] {
                p.line_segment(
                    [pt(28. - x, 90. - y), pt(28. + x, 90. + y)],
                    Stroke::new(1.5 * s, sel),
                );
            }
            let details = p.with_clip_rect(rect(45., 69., 558., 42.));
            let label_box = details.text(
                pt(45., 90.),
                Align2::LEFT_CENTER,
                if label.is_empty() { "New Timer" } else { label },
                FontId::proportional(15. * s),
                ink,
            );
            if label_box.right() + 50. * s <= details.clip_rect().right()
                && let Some(end) = chrono::DateTime::from_timestamp(self.now() + seconds, 0)
            {
                let clock = end.with_timezone(&chrono::Local).format("%-I:%M %p");
                details.text(
                    label_box.right_center() + vec2(12. * s, 0.),
                    Align2::LEFT_CENTER,
                    format!("Ends {clock} · {}", timers::duration(seconds)),
                    FontId::proportional(13. * s),
                    dim,
                );
            }
            p.text(
                pt(701., 90.),
                Align2::RIGHT_CENTER,
                timers::clock(seconds),
                FontId::monospace(15. * s),
                blue,
            );
            p.rect_filled(rect(713., 81., 18., 18.), 4., pill);
            let arrow = Stroke::new(1.2 * s, ink);
            for (a, b) in [
                ((726., 86.), (726., 91.)),
                ((726., 91.), (718., 91.)),
                ((718., 91.), (721., 88.)),
                ((718., 91.), (721., 94.)),
            ] {
                p.line_segment([pt(a.0, a.1), pt(b.0, b.1)], arrow);
            }
            if hit.on_hover_text("Start Timer").clicked() && !self.menu {
                action = self.primary();
            }
        } else if let Some(row) = self.rows.get(hero) {
            let done = row["state"] == "done";
            let width = if done {
                self.wheel = Default::default();
                text(20., 91., Align2::LEFT_CENTER, 44., "Done", green).width()
            } else {
                self.wheel
                    .paint(ui, row, pt(20., 91.), s, ink, !self.fixture.is_empty())
            };
            let left = (width / s + 39.).min(290.);
            p.with_clip_rect(rect(left, 62., 520. - left, 56.)).text(
                pt(left, 80.),
                Align2::LEFT_CENTER,
                row["label"].as_str().unwrap_or_default(),
                FontId::proportional(17. * s),
                ink,
            );
            text(left, 105., Align2::LEFT_CENTER, 13., &info(row, true), dim);
            if done {
                if button(555., 78., 86., 28., "Dismiss", false) {
                    action = Some(target(row, "remove"));
                }
                if button(649., 78., 82., 28., "Restart", false) {
                    action = Some(target(row, "reset"));
                }
            } else {
                let pause = row["state"] == "running";
                if button(
                    599.,
                    78.,
                    78.,
                    28.,
                    if pause { "Ⅱ  Pause" } else { "Resume" },
                    false,
                ) {
                    action = Some(toggle(row));
                }
                if button(685., 78., 46., 28., "+1m", false) {
                    action = Some(add(row, 60));
                }
            }
            bar(19., 128., 712., row, tint(row));
        }
        if count == 0 && preview.is_none() {
            p.circle_stroke(pt(375., 162.), 17. * s, Stroke::new(2. * s, dim));
            p.line_segment([pt(375., 162.), pt(382., 153.)], Stroke::new(1.8 * s, dim));
            text(
                375.,
                205.,
                Align2::CENTER_CENTER,
                16.,
                "No active timers",
                ink,
            );
            text(
                375.,
                229.,
                Align2::CENTER_CENTER,
                13.,
                "Type “5m” or “25m focus” to start one",
                dim,
            );
        } else if count > 0 {
            p.line_segment([pt(19., 366.), pt(731., 366.)], Stroke::new(s, sel));
            text(19., 388., Align2::LEFT_CENTER, 12., "Quick start", dim);
            text(
                731.,
                388.,
                Align2::RIGHT_CENTER,
                12.,
                if cfg!(target_os = "macos") {
                    "Cmd+1–6"
                } else {
                    "Ctrl+1–6"
                },
                dim,
            );
        }
        for (i, r) in self.presets.iter().enumerate() {
            let (x, y, w, h) = if count == 0 {
                (98. + 94. * i as f32, 258., 84., 32.)
            } else {
                (96. + 58. * i as f32, 376., 50., 24.)
            };
            if button(x, y, w, h, &span(r), self.selected == count + i) {
                action = Some(preset(r));
            }
        }
        let clip = rect(12., 144., 726., 212.);
        let first = self.first.min(count.saturating_sub(5));
        let dy = ui.input(|i| {
            if i.pointer.hover_pos().is_some_and(|pos| clip.contains(pos)) {
                i.raw_scroll_delta.y
            } else {
                0.
            }
        });
        self.first = if dy > 0. {
            first.saturating_sub(1)
        } else if dy < 0. {
            (first + 1).min(count.saturating_sub(5))
        } else if self.reveal != Some(self.selected) && self.selected < count {
            first.clamp(self.selected.saturating_sub(4), self.selected)
        } else {
            first
        };
        self.reveal = Some(self.selected);
        for (i, row) in self.rows.iter().enumerate().skip(self.first).take(5) {
            let y = 164. + 40. * (i - self.first) as f32;
            let r = rect(12., y - 20., 726., 40.);
            let response = ui.interact(r, ui.id().with(("timer-row", i)), Sense::click());
            if response.clicked() && !self.menu {
                if self.selected == i && row["state"] != "done" {
                    action = Some(toggle(row));
                }
                self.selected = i;
                self.last_timer = i;
            }
            if self.selected == i || response.hovered() {
                p.rect_filled(r, 9., sel);
            }
            let color = tint(row);
            if row["state"] == "running" {
                p.circle_filled(pt(26., y), 3.5 * s, color);
            } else if row["state"] == "done" {
                let pen = Stroke::new(1.2 * s, green);
                p.circle_stroke(pt(26., y), 5. * s, pen);
                p.line_segment([pt(23.5, y), pt(25.5, y + 2.)], pen);
                p.line_segment([pt(25.5, y + 2.), pt(29., y - 2.)], pen);
            } else {
                p.circle_stroke(pt(26., y), 4. * s, Stroke::new(1.5 * s, color));
            }
            let label = row["label"].as_str().unwrap_or_default();
            let label_rect = p.with_clip_rect(rect(45., y - 16., 340., 32.)).text(
                pt(45., y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14. * s),
                ink,
            );
            let x = (label_rect.width() / s + 60.).min(395.);
            text(
                x,
                y,
                Align2::LEFT_CENTER,
                12.,
                &info(row, false),
                if row["state"] == "done" { green } else { dim },
            );
            bar(613., y - 1., 28., row, color);
            text(
                731.,
                y,
                Align2::RIGHT_CENTER,
                14.,
                remaining(row),
                if row["state"] == "done" { green } else { ink },
            );
        }
        let done = self.rows.iter().filter(|r| r["state"] == "done").count();
        let summary = match (done, count - done) {
            (0, 0) => "Timers".into(),
            (0, n) => format!("{n} timer{}", if n == 1 { "" } else { "s" }),
            (n, 0) => format!("{n} done"),
            (n, m) => format!("{n} done · {m} active"),
        };
        let stroke = Stroke::new(1.25 * s, dim);
        p.circle_stroke(pt(26., 439.), 4.5 * s, stroke);
        p.line_segment([pt(24., 433.), pt(28., 433.)], stroke);
        p.line_segment([pt(26., 436.), pt(26., 439.)], stroke);
        p.with_clip_rect(rect(35., 414., 250., 36.)).text(
            pt(38., 438.),
            Align2::LEFT_CENTER,
            if self.notice.is_empty() {
                self.toast.as_ref().map(|(s, _)| s).unwrap_or(&summary)
            } else {
                &self.notice
            },
            FontId::proportional(12. * s),
            dim,
        );
        let cmd = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let mut right = 731.0_f32;
        let mut footer = |label: &str, keys: &[&str]| {
            let end = right;
            for k in keys.iter().rev() {
                let w = k.len() as f32 * 6.5 + 10.;
                right -= w;
                p.rect_filled(rect(right, 428., w, 20.), 4., sel);
                if *k == "⌫" {
                    let c = right + w / 2.;
                    let pts = [
                        pt(c - 6., 438.),
                        pt(c - 3., 434.),
                        pt(c + 6., 434.),
                        pt(c + 6., 442.),
                        pt(c - 3., 442.),
                        pt(c - 6., 438.),
                    ];
                    for pair in pts.windows(2) {
                        p.line_segment([pair[0], pair[1]], stroke);
                    }
                    for d in [-2., 2.] {
                        p.line_segment([pt(c - 1., 438. - d), pt(c + 3., 438. + d)], stroke);
                    }
                } else {
                    text(right + w / 2., 438., Align2::CENTER_CENTER, 11., k, dim);
                }
                right -= 4.;
            }
            let w = text(right - 2., 438., Align2::RIGHT_CENTER, 12., label, dim).width() / s;
            right -= w + 2.;
            let hit = ui.interact(
                rect(right, 423., end - right, 30.),
                ui.id().with(("footer", label)),
                Sense::click(),
            );
            right -= 18.;
            hit.clicked()
        };
        let was_open = self.menu;
        if count > 0 {
            if footer("Actions", &[cmd, "K"]) {
                self.menu_key = None;
                self.menu = !self.menu;
            }
        } else if preview.is_none() && footer("Presets", &[cmd, "1–6"]) {
            self.selected = 0;
        }
        if preview.is_some() || self.selected >= count {
            let label = if preview.is_some() {
                "Start Timer"
            } else {
                "Start Preset"
            };
            if footer(label, &["Enter"]) {
                action = self.primary();
            }
        } else if let Some(row) = self.rows.get(self.selected) {
            let editing = !self.text.is_empty();
            if !editing && footer("Delete", &[cmd, "⌫"]) {
                action = Some(target(row, "remove"));
            }
            if row["state"] == "done" {
                if footer("Restart", &["Enter"]) {
                    action = Some(target(row, "reset"));
                }
            } else {
                if footer("Reset", &[cmd, "R"]) {
                    action = Some(target(row, "reset"));
                }
                let label = if row["state"] == "paused" {
                    "Resume"
                } else {
                    "Pause"
                };
                if !editing && footer(label, &["Space"]) {
                    action = Some(toggle(row));
                }
            }
        }
        if self.menu && was_open {
            return self.actions(ui);
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn press(
        panel: &mut Countdown,
        app: &mut Launcher,
        ctx: &egui::Context,
        key: Key,
        modifiers: Modifiers,
    ) {
        let events = [true, false]
            .map(|pressed| egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            })
            .to_vec();
        let input = egui::RawInput {
            events,
            modifiers,
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(750., 460.))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, app));
        });
    }
    #[test]
    fn footer_shows_only_shortcuts_for_the_current_draft_and_selection() {
        let ctx = egui::Context::default();
        let mut app = Launcher::new(Default::default(), true);
        let mut panel = Countdown::default();
        let labels = |panel: &mut Countdown, app: &mut Launcher| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(750., 460.))),
                ..Default::default()
            };
            let frame = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, app));
            });
            frame
                .shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::Shape::Text(text) if text.pos.y > 417. => {
                        Some(text.galley.text().to_owned())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let initial = labels(&mut panel, &mut app);
        assert!(initial.contains(&"Delete".into()) && initial.contains(&"Pause".into()));
        panel.text = "draft".into();
        let invalid = labels(&mut panel, &mut app);
        assert!(invalid.contains(&"Reset".into()) && invalid.contains(&"Actions".into()));
        assert!(!invalid.contains(&"Delete".into()) && !invalid.contains(&"Pause".into()));
        panel.selected = 0;
        let done = labels(&mut panel, &mut app);
        assert!(done.contains(&"Restart".into()) && !done.contains(&"Reset".into()));
        press(&mut panel, &mut app, &ctx, Key::Enter, Modifiers::NONE);
        assert!(panel.text.is_empty());
        assert_eq!(panel.rows[0]["state"], "running");
        app.options.insert("_timers".into(), "empty".into());
        let empty = labels(&mut panel, &mut app);
        assert!(empty.contains(&"Presets".into()) && empty.contains(&"Start Preset".into()));
        panel.text = "12m Pasta".into();
        let start = labels(&mut panel, &mut app);
        assert!(start.contains(&"Start Timer".into()) && !start.contains(&"Actions".into()));
    }

    fn click(panel: &mut Countdown, app: &mut Launcher, ctx: &egui::Context, y: f32) {
        let pos = egui::pos2(235., y);
        for pressed in [true, false] {
            let input = egui::RawInput {
                events: vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(750., 460.))),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, app));
            });
        }
    }

    #[test]
    fn clicking_the_draft_body_starts_exactly_the_displayed_countdown() {
        let mut app = Launcher::new(Default::default(), true);
        app.options.insert("_timers".into(), "empty".into());
        let mut panel = Countdown::default();
        let ctx = egui::Context::default();
        panel.prepare(&app);
        panel.text = "1h 2m 59s Toast".into();
        let frame = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(750., 460.))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
            },
        );
        let labels = frame
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(labels.iter().any(|s| s == "Toast"));
        assert!(labels.iter().any(|s| s == "1:02:59"));
        assert!(
            labels
                .iter()
                .any(|s| s.starts_with("Ends ") && s.ends_with("1h 2m 59s"))
        );
        assert!(!labels.iter().any(|s| s == "No active timers"));
        click(&mut panel, &mut app, &ctx, 90.);
        assert_eq!(panel.rows.len(), 1);
        assert_eq!(panel.rows[0]["total_s"], 3779);
        assert_eq!(panel.rows[0]["label"], "Toast");
        assert!(panel.text.is_empty());
    }

    #[test]
    fn clicking_the_selected_row_toggles_only_unfinished_timers() {
        let mut app = Launcher::new(Default::default(), true);
        let mut panel = Countdown::default();
        let ctx = egui::Context::default();
        press(&mut panel, &mut app, &ctx, Key::F1, Modifiers::NONE);
        click(&mut panel, &mut app, &ctx, 204.);
        assert_eq!(panel.selected, 1);
        assert_eq!(panel.rows[1]["state"], "paused");
        click(&mut panel, &mut app, &ctx, 204.);
        assert_eq!(panel.rows[1]["state"], "running");
        click(&mut panel, &mut app, &ctx, 164.);
        click(&mut panel, &mut app, &ctx, 164.);
        assert_eq!(panel.rows[0]["state"], "done");
    }

    #[test]
    fn arrows_wrap_and_add_minute_targets_the_displayed_timer_from_presets() {
        let mut panel = Countdown::default();
        let mut app = Launcher::new(Default::default(), true);
        app.options.insert("_timers".into(), "single".into());
        let ctx = egui::Context::default();
        press(&mut panel, &mut app, &ctx, Key::ArrowUp, Modifiers::NONE);
        assert_eq!(panel.selected, panel.rows.len() + panel.presets.len() - 1);
        assert_eq!(panel.hero_index(), 0);
        let before = panel.rows[0]["total_s"].as_i64().unwrap();
        press(&mut panel, &mut app, &ctx, Key::ArrowDown, Modifiers::NONE);
        assert_eq!(panel.selected, 0);
        press(&mut panel, &mut app, &ctx, Key::ArrowUp, Modifiers::NONE);
        press(&mut panel, &mut app, &ctx, Key::Equals, Modifiers::COMMAND);
        assert_eq!(panel.rows[0]["total_s"], before + 60);
    }
    #[test]
    fn keyboard_controls_target_the_selected_timer_or_preset() {
        let mut panel = Countdown::default();
        let mut app = Launcher::new(Default::default(), true);
        app.options.insert("_timers".into(), "empty".into());
        let ctx = egui::Context::default();
        press(&mut panel, &mut app, &ctx, Key::Num4, Modifiers::COMMAND);
        assert_eq!(panel.rows[0]["label"], "Pomodoro");
        press(&mut panel, &mut app, &ctx, Key::Space, Modifiers::NONE);
        assert_eq!(panel.rows[0]["state"], "paused");
        panel.text = "12m Pasta".to_string();
        press(&mut panel, &mut app, &ctx, Key::Enter, Modifiers::NONE);
        assert_eq!(panel.selected, 1);
        assert_eq!(panel.rows[1]["label"], "Pasta");
        assert_eq!(panel.rows[1]["left_s"], 720);
        press(&mut panel, &mut app, &ctx, Key::ArrowUp, Modifiers::NONE);
        assert_eq!(panel.selected, 0);
        press(&mut panel, &mut app, &ctx, Key::Enter, Modifiers::NONE);
        assert_eq!(panel.rows[0]["state"], "running");
        press(&mut panel, &mut app, &ctx, Key::K, Modifiers::COMMAND);
        assert!(panel.back());
        assert!(!panel.back());
        press(
            &mut panel,
            &mut app,
            &ctx,
            Key::Backspace,
            Modifiers::COMMAND,
        );
        assert_eq!(panel.rows.len(), 1);
        assert_eq!(panel.rows[0]["label"], "Pasta");
    }
    #[test]
    fn timer_card_controls_and_stable_selection() {
        let app = Launcher::new(Default::default(), true);
        let mut panel = Countdown {
            selected: 2,
            ..Default::default()
        };
        panel.seed().unwrap();
        panel.refresh(&app);
        assert_eq!(toggle(&panel.rows[0])[0], "reset");
        assert_eq!(toggle(&panel.rows[1])[0], "resume");
        assert_eq!(span(&panel.rows[1]), "1h 30m");
        assert_eq!(span(&panel.rows[2]), "12m");
        panel.apply(&app, &["clear-done".into()]);
        assert_eq!(panel.selected, 1);
        assert_eq!(panel.rows[1]["label"], "Pasta");
        let cmd = add(&panel.rows[1], 60);
        panel.apply(&app, &cmd);
        assert_eq!(span(&panel.rows[1]), "13m");
        panel.text = "5m Tea".into();
        assert!(panel.back());
        assert!(panel.text.is_empty());
        assert!(!panel.back());
    }
}
#[test]
fn action_menu_navigation_never_moves_timer_selection() {
    let mut app = Launcher::new(Default::default(), true);
    app.options.insert("_timers".into(), "single".into());
    let ctx = egui::Context::default();
    let mut panel = Countdown::default();
    let mut press = |key, modifiers| {
        let events = [true, false]
            .map(|pressed| egui::Event::Key {
                key,
                pressed,
                physical_key: None,
                repeat: false,
                modifiers,
            })
            .into();
        let _ = ctx.run(
            egui::RawInput {
                events,
                modifiers,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
            },
        );
    };
    press(Key::K, Modifiers::COMMAND);
    press(Key::ArrowDown, Modifiers::NONE);
    press(Key::Enter, Modifiers::NONE);
    assert_eq!(panel.selected, 0);
    assert_eq!(panel.rows[0]["left_s"], 522);
    assert!(!panel.menu);
}
