use super::*;

#[derive(Clone, Copy)]
enum Action {
    Refresh,
    Pid,
    Name,
    Curl,
    Sort(Sort),
    Reverse,
    Quit(bool),
}

impl Processes {
    pub(super) fn copy(&mut self, ctx: &egui::Context, text: String) {
        if self.demo == Some(true) {
            self.notice = Some(format!("Demo · {text}"));
        } else {
            ctx.copy_text(text);
            self.notice = Some("Copied.".into());
        }
    }
    pub(super) fn actions(&mut self, ctx: &egui::Context, anchor: egui::Rect, enter: bool) {
        let mut items = vec![("Refresh     Ctrl R", Action::Refresh)];
        let selected = self.rows.iter().find(|r| Some(r.pid) == self.selected);
        if let Some(row) = selected {
            items.push(("Copy PID     Ctrl Shift C", Action::Pid));
            items.push(("Copy process name", Action::Name));
            if row.port.is_some() {
                items.push(("Copy cURL", Action::Curl));
            }
            if (cfg!(target_os = "linux") || self.demo == Some(true))
                && self.pending.is_none()
                && self.error.is_none()
            {
                items.push(("Quit…     Enter", Action::Quit(false)));
                items.push(("Force quit…     Ctrl Enter", Action::Quit(true)));
            }
        }
        if self.filter.trim().is_empty() {
            if self.has_cpu() {
                items.push(("Sort by CPU", Action::Sort(Sort::Cpu)));
            }
            items.push(("Sort by Memory", Action::Sort(Sort::Memory)));
            items.push(("Sort by PID", Action::Sort(Sort::Pid)));
            items.push(("Reverse order", Action::Reverse));
        }
        self.menu_row = self.menu_row.min(items.len() - 1);
        ctx.input(|i| {
            if i.key_pressed(egui::Key::ArrowUp) {
                self.menu_row = self.menu_row.saturating_sub(1);
            }
            if i.key_pressed(egui::Key::ArrowDown) {
                self.menu_row = (self.menu_row + 1).min(items.len() - 1);
            }
        });
        let mut action = enter.then_some(items[self.menu_row].1);
        let menu = egui::Area::new("process-menu".into())
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-10., -35.))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    for (index, (label, item)) in items.into_iter().enumerate() {
                        if ui
                            .selectable_label(self.menu_row == index, label)
                            .clicked_by(egui::PointerButton::Primary)
                        {
                            action = Some(item);
                        }
                    }
                });
            });
        if action.is_some()
            || menu.response.clicked_elsewhere()
                && !anchor.contains(ctx.pointer_latest_pos().unwrap_or_default())
        {
            self.menu = false;
        }
        match action {
            Some(Action::Refresh) => self.refresh(ctx),
            Some(Action::Quit(force)) => self.request(force),
            Some(Action::Pid) => {
                if let Some(pid) = self.selected {
                    self.copy(ctx, pid.to_string())
                }
            }
            Some(Action::Name) => {
                if let Some(row) = selected {
                    self.copy(ctx, row.name.clone())
                }
            }
            Some(Action::Curl) => {
                if let Some(port) = selected.and_then(|r| r.port) {
                    self.copy(ctx, format!("curl -s http://localhost:{port}"))
                }
            }
            Some(Action::Sort(mode)) => {
                self.sort = mode;
                self.ascending = mode == Sort::Pid;
                self.selected = None;
            }
            Some(Action::Reverse) => {
                self.ascending = !self.ascending;
                self.selected = None;
            }
            None => {}
        }
    }
}
