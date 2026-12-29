//! Each review owns one receiver. Back drops it, so an outstanding scan cannot
//! repopulate a later review. Commit moves the plan into a single worker.
use super::{NativeUi, Receiver, egui, mpsc};
use silex::{
    Action, Row,
    native::uninstall::{Plan, Report, eligible},
};

pub(super) enum Review {
    Preview(String),
    Scanning(Receiver<Result<Plan, String>>),
    Ready(Box<Plan>, bool),
    Working(Receiver<Report>),
    Failed(String),
}
pub(super) enum Event {
    Waiting,
    Back,
    Done(Report),
}

impl NativeUi {
    // A preview cannot produce a Plan or reach the uninstall worker.
    pub(in crate::desktop) fn preview_uninstall(&mut self, card: &str) {
        self.review = Some(Review::Preview(card.into()));
    }

    pub(in crate::desktop) fn uninstall_action(
        &mut self,
        ui: &mut egui::Ui,
        row: &Row,
        demo: bool,
    ) {
        if !demo
            && row.kind == "app"
            && let Action::Open(path) = &row.action
            && eligible(path)
            && ui.button("Uninstall…").clicked()
        {
            self.review_uninstall(row, demo);
        }
    }
    pub(in crate::desktop) fn review_uninstall(&mut self, row: &Row, demo: bool) {
        if self.review.is_some() || self.task.is_some() {
            return;
        }
        let Action::Open(path) = &row.action else {
            return;
        };
        if demo || row.kind != "app" || !eligible(path) {
            self.review = Some(Review::Failed(
                "Only removable macOS applications can be uninstalled here.".into(),
            ));
            return;
        }
        let path = path.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.review = Some(Review::Scanning(rx));
        std::thread::spawn(move || {
            let _ = tx.send(Plan::scan(&path));
        });
    }
}

impl Review {
    pub(super) fn show(&mut self, ctx: &egui::Context, escape: bool) -> Event {
        if escape && !matches!(self, Self::Working(_)) {
            return Event::Back;
        }
        match self {
            Self::Scanning(rx) => match rx.try_recv() {
                Ok(Ok(plan)) => *self = Self::Ready(Box::new(plan), false),
                Ok(Err(e)) => *self = Self::Failed(e),
                Err(mpsc::TryRecvError::Disconnected) => {
                    *self = Self::Failed("Scan interrupted".into())
                }
                _ => {}
            },
            Self::Working(rx) => match rx.try_recv() {
                Ok(report) => return Event::Done(report),
                Err(mpsc::TryRecvError::Disconnected) => {
                    *self = Self::Failed(
                        "Review interrupted. Check the application before retrying.".into(),
                    )
                }
                _ => {}
            },
            _ => {}
        }
        let mut cancel = false;
        let mut commit = false;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Uninstall application");
            if !matches!(self, Self::Working(_)) && ui.button("Cancel").clicked() {
                cancel = true;
                return;
            }
            match self {
                Self::Preview(card) => {
                    ui.strong("Sample App · org.example.sample");
                    ui.label("Preview only. No files will be changed.");
                    if card.contains("running") {
                        ui.label("Silex will request a normal quit. Save open work first.");
                    }
                    ui.add_enabled_ui(false, |ui| {
                        if card.contains("cask") || card.contains("zap") {
                            ui.label("Homebrew will uninstall the cask sample-app.");
                            let mut zap = card.contains("zap");
                            ui.checkbox(&mut zap, "Remove additional files with --zap");
                        }
                        ui.checkbox(&mut true, "Sample App.app · 18 MB");
                        if card.contains("empty") {
                            ui.label("No support files found.");
                        } else {
                            ui.checkbox(&mut true, "Application Support · 800 KB");
                            ui.checkbox(&mut false, "Preferences · 4 KB");
                        }
                    });
                }
                Self::Failed(error) => {
                    ui.label(error.as_str());
                }
                Self::Working(_) | Self::Scanning(_) => {
                    ui.spinner();
                    ui.label(if matches!(self, Self::Working(_)) {
                        "Applying the reviewed selection…"
                    } else {
                        "Checking installation and support files…"
                    });
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Self::Ready(plan, confirm) => {
                    ui.strong(plan.identifier());
                    if plan.shared() {
                        ui.label("Another copy uses this identifier. Shared files are excluded.");
                    }
                    if plan.running() {
                        ui.label("Silex will request a normal quit. Save open work first.");
                    }
                    if let Some(token) = plan.cask()
                        && plan.items()[0].selected
                    {
                        ui.label(format!("Homebrew will uninstall the cask {token}."));
                        ui.label("The cask may permanently remove files.");
                    }
                    if *confirm {
                        ui.label(
                            "Review your selection below. Other selected files will move to Trash.",
                        );
                        if ui.button("Edit selection").clicked() {
                            *confirm = false;
                        } else if ui.button("Confirm uninstall").clicked() {
                            commit = true;
                        }
                    } else {
                        if plan.can_zap() {
                            let mut zap = plan.zap();
                            if ui.checkbox(&mut zap, "Use Homebrew --zap").changed() {
                                plan.set_zap(zap);
                            }
                        }
                        if ui
                            .add_enabled(
                                plan.valid_selection(),
                                egui::Button::new("Review selection"),
                            )
                            .clicked()
                        {
                            *confirm = true;
                        }
                    }
                    let zap = plan.zap();
                    if zap {
                        ui.strong("Zap permanently removes cask data, including unlisted files.");
                    }
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for i in 0..plan.items().len() {
                            let item = &plan.items()[i];
                            if *confirm && !item.selected {
                                continue;
                            }
                            let label = format!("{} · {}", item.kind, item.size_label());
                            let mut selected = item.selected;
                            ui.add_enabled(
                                !*confirm && !zap,
                                egui::Checkbox::new(&mut selected, label),
                            );
                            ui.weak(item.display());
                            if selected != item.selected {
                                plan.select(i, selected);
                            }
                        }
                    });
                }
            }
        });
        if commit {
            let (tx, rx) = mpsc::sync_channel(1);
            if let Self::Ready(plan, true) = std::mem::replace(self, Self::Working(rx)) {
                std::thread::spawn(move || {
                    let _ = tx.send(plan.execute_confirmed());
                });
            }
        }
        if cancel { Event::Back } else { Event::Waiting }
    }
}
