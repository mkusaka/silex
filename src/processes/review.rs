use super::*;

pub(super) struct Target {
    pub(super) pid: u64,
    pub(super) name: String,
    pub(super) force: bool,
    #[cfg(target_os = "linux")]
    pub(super) start: Option<u64>,
}
pub(super) struct Review {
    target: Target,
    painted: Option<u64>,
    opened: Instant,
    #[cfg(target_os = "linux")]
    pinned: Option<super::linux::Pinned>,
}

fn protected(row: &Row) -> bool {
    let name = row.name.to_ascii_lowercase();
    row.pid <= 1
        || name.starts_with("opencode") && matches!(row.port, None | Some(4096 | 49374))
        || matches!(
            name.as_str(),
            "silex"
                | "systemd"
                | "dbus-daemon"
                | "dbus-broker"
                | "xorg"
                | "xwayland"
                | "gnome-shell"
                | "gnome-session-b"
                | "plasmashell"
                | "kwin_x11"
                | "kwin_wayland"
                | "sway"
                | "hyprland"
                | "wayfire"
                | "weston"
                | "xfce4-session"
                | "login"
                | "sshd"
                | "ssh-agent"
                | "gpg-agent"
                | "pipewire"
                | "wireplumber"
                | "pulseaudio"
        )
}

impl Processes {
    pub(crate) fn back_within_view(&mut self, app: &mut silex::Launcher) -> bool {
        if self.back() {
            return true;
        }
        if self.from_monitor {
            *self = Self::default();
            let _ = app.set_mode("monitor");
            return true;
        }
        false
    }

    pub(super) fn back(&mut self) -> bool {
        if self.review.take().is_some() {
            return true;
        }
        if self.menu {
            self.set_menu(!self.menu_filter.is_empty());
            return true;
        }
        if !self.from_monitor && !self.filter.is_empty() {
            self.filter.clear();
            self.selected = None;
            return true;
        }
        false
    }

    pub(super) fn request(&mut self, force: bool) {
        self.menu = false;
        self.notice = None;
        if self.pending.is_some() || self.error.is_some() || self.review.is_some() {
            return;
        }
        let Some(pid) = self.selected else {
            return;
        };
        let mut matching = self.rows.iter().filter(|r| r.pid == pid);
        let Some(row) = matching.next() else {
            return;
        };
        if matching.next().is_some()
            || protected(row)
            || !self.visible().iter().any(|&i| self.rows[i].pid == pid)
        {
            self.notice = Some("Protected or ambiguous process.".into());
            return;
        }
        let target = Target {
            pid,
            name: row.name.clone(),
            force,
            #[cfg(target_os = "linux")]
            start: row.start,
        };
        let demo = self.demo == Some(true);
        #[cfg(target_os = "linux")]
        let pinned = if demo {
            None
        } else {
            if self
                .updated
                .is_none_or(|t| t.elapsed() > Duration::from_secs(60))
            {
                self.notice = Some("Refresh before reviewing a process.".into());
                return;
            }
            let Some(handle) = super::linux::Pinned::open(&target) else {
                self.notice = Some("Protected or unverifiable process.".into());
                return;
            };
            Some(handle)
        };
        #[cfg(not(target_os = "linux"))]
        if !demo {
            self.notice = Some("Process control unavailable on this OS.".into());
            return;
        }
        self.review = Some(Review {
            target,
            opened: Instant::now(),
            painted: None,
            #[cfg(target_os = "linux")]
            pinned,
        });
    }

    pub(super) fn confirm_panel(&mut self, ui: &mut egui::Ui) {
        let Some(review) = &mut self.review else {
            return;
        };
        let demo = self.demo == Some(true);
        let target = &review.target;
        let title = if target.force { "Force quit" } else { "Quit" };
        let frame = ui.ctx().cumulative_frame_nr();
        let heading = ui.heading(format!("{title} {}?", target.name));
        ui.monospace(format!("PID {}", target.pid));
        ui.label(if demo {
            "Demo only. Refresh restores the process."
        } else if target.force {
            "SIGKILL stops this process immediately. Unsaved work may be lost."
        } else {
            "SIGTERM asks this process to exit. Unsaved work may be lost."
        });
        ui.add_space(12.);
        let cancel = ui.button("Cancel  ·  Esc").clicked();
        let button = ui.button(format!("Confirm {title}  ·  Ctrl Shift Enter"));
        let visible = ui
            .clip_rect()
            .contains_rect(heading.rect.union(button.rect))
            && ui.input(|i| i.focused);
        let ready = visible && review.painted.is_some_and(|n| frame > n);
        if visible {
            review.painted.get_or_insert(frame);
        } else {
            review.painted = None;
        }
        if cancel || review.opened.elapsed() > Duration::from_secs(30) {
            self.review = None;
            return;
        }
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        let key=ui.input(|i|i.events.iter().any(|e|matches!(e,egui::Event::Key{key:egui::Key::Enter,pressed:true,repeat:false,modifiers,..} if modifiers.command && modifiers.shift && !modifiers.alt)));
        if !ready || !(key || button.clicked_by(egui::PointerButton::Primary)) {
            return;
        }
        let Some(review) = self.review.take() else {
            return;
        };
        let pid = review.target.pid;
        if self.selected != Some(pid) {
            return;
        }
        if demo {
            let visible = self.visible();
            let cursor = visible
                .iter()
                .position(|&i| self.rows[i].pid == pid)
                .unwrap_or_default();
            self.rows.retain(|row| row.pid != pid);
            let left = self.visible();
            self.selected = left
                .get(cursor.min(left.len().saturating_sub(1)))
                .map(|&i| self.rows[i].pid);
            self.notice = Some(format!("Demo · removed PID {pid}"));
        }
        #[cfg(target_os = "linux")]
        if !demo {
            let Some(pinned) = review.pinned else {
                return;
            };
            if pinned.send(&review.target).is_some() {
                self.refresh(ui.ctx());
                let signal = if review.target.force {
                    "SIGKILL"
                } else {
                    "SIGTERM"
                };
                self.notice = Some(format!("Sent {signal} to PID {pid}"));
            } else {
                self.error = Some("Delivery failed. Refresh and try again.".into());
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Key, Modifiers};

    fn step(ctx: &egui::Context, state: &mut Processes, key: Key, modifiers: Modifiers) {
        let mut app = silex::Launcher::new(Default::default(), true);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(750., 460.),
            )),
            events: [true, false]
                .map(|pressed| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                })
                .into(),
            modifiers,
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| state.show(ui, &mut app));
        });
        assert!(output.platform_output.commands.is_empty());
    }

    #[test]
    fn confirmation_requires_separate_input_after_paint_and_preserves_position() {
        let ctx = egui::Context::default();
        let mut state = Processes::default();
        let cmd = Modifiers::COMMAND;
        let plain = Modifiers::NONE;
        let confirm = cmd | Modifiers::SHIFT;
        step(&ctx, &mut state, Key::ArrowDown, plain);
        assert_eq!(state.selected, Some(5104));
        step(&ctx, &mut state, Key::Enter, cmd);
        assert!(state.review.as_ref().unwrap().target.force);
        step(&ctx, &mut state, Key::Enter, confirm);
        step(&ctx, &mut state, Key::Enter, cmd);
        assert_eq!(state.rows.len(), 6);
        assert!(state.back());
        assert!(state.review.is_none());
        step(&ctx, &mut state, Key::Enter, plain);
        assert!(!state.review.as_ref().unwrap().target.force);
        step(&ctx, &mut state, Key::Enter, plain);
        step(&ctx, &mut state, Key::Enter, confirm);
        assert!(state.review.is_none());
        assert_eq!(state.rows.len(), 5);
        assert_eq!(state.selected, Some(2910));
        assert!(state.pending.is_none());
        step(&ctx, &mut state, Key::R, cmd);
        assert_eq!(state.rows.len(), 6);
    }
    #[test]
    fn menu_navigation_freezes_selection_and_demo_copy_has_no_output() {
        let ctx = egui::Context::default();
        let mut state = Processes::default();
        step(&ctx, &mut state, Key::K, Modifiers::COMMAND);
        step(&ctx, &mut state, Key::ArrowDown, Modifiers::NONE);
        assert_eq!(state.menu_row, 1);
        for _ in 0..3 {
            step(&ctx, &mut state, Key::ArrowDown, Modifiers::NONE);
        }
        assert_eq!(state.selected, Some(4821));
        step(&ctx, &mut state, Key::Enter, Modifiers::NONE);
        assert!(!state.menu && state.review.is_none());
        assert!(state.notice.unwrap().ends_with("4821"));
    }
    #[test]
    fn protected_duplicate_expired_and_stale_samples_never_act() {
        let mut state = Processes {
            demo: Some(true),
            ..Default::default()
        };
        state.replace(demo());
        state.selected = Some(4821);
        for name in ["OpenCode", "systemd", "silex", "gnome-shell"] {
            state.rows[0].name = name.into();
            state.rows[0].port = None;
            state.request(true);
            assert!(state.review.is_none());
        }
        state.replace(demo());
        state.rows[1].pid = 4821;
        state.request(false);
        assert!(state.review.is_none());
        state.replace(demo());
        state.error = Some("stale".into());
        state.request(true);
        assert!(state.review.is_none());
        state.error = None;
        state.request(true);
        state.review.as_mut().unwrap().opened -= Duration::from_secs(31);
        step(
            &egui::Context::default(),
            &mut state,
            Key::Enter,
            Modifiers::COMMAND | Modifiers::SHIFT,
        );
        assert!(state.review.is_none());
        assert_eq!(state.rows.len(), 6);
    }
}
