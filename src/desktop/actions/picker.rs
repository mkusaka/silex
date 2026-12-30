use super::{Panel, egui};
use silex::native::open_with::Choices;
use std::sync::mpsc::{self, Receiver, TryRecvError};

enum Step {
    Loading(Receiver<Result<Choices, String>>),
    List(Choices),
    Opening(Receiver<Result<String, String>>),
    Error(String),
}

pub(crate) struct Picker {
    file: String,
    query: String,
    selected: usize,
    step: Step,
}

fn job<T: Send + 'static>(
    ctx: &egui::Context,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Receiver<Result<T, String>> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(work());
        ctx.request_repaint();
    });
    rx
}

fn navigate(selected: usize, count: usize, up: bool, down: bool) -> usize {
    if count == 0 {
        return 0;
    }
    let index = selected.min(count - 1);
    match (up, down) {
        (true, false) => (index + count - 1) % count,
        (false, true) => (index + 1) % count,
        _ => index,
    }
}

impl Picker {
    pub(super) fn new(ctx: &egui::Context, file: String, demo: bool) -> Self {
        let target = file.clone();
        let step = if demo {
            match Choices::discover(target, true) {
                Ok(list) => Step::List(list),
                Err(e) => Step::Error(e),
            }
        } else {
            Step::Loading(job(ctx, move || Choices::discover(target, false)))
        };
        Self {
            file,
            query: String::new(),
            selected: 0,
            step,
        }
    }
    fn tick(
        &mut self,
        ctx: &egui::Context,
        up: bool,
        down: bool,
        enter: bool,
        esc: bool,
    ) -> Option<String> {
        let mut exit = esc && !matches!(self.step, Step::Opening(_));
        let mut fresh = false;
        match &self.step {
            Step::Loading(rx) => match rx.try_recv() {
                Ok(Ok(choices)) => {
                    self.step = Step::List(choices);
                    fresh = true;
                }
                Ok(Err(error)) => self.step = Step::Error(error),
                Err(TryRecvError::Disconnected) => {
                    self.step = Step::Error("Handler lookup interrupted".into())
                }
                Err(TryRecvError::Empty) => {}
            },
            Step::Opening(rx) => match rx.try_recv() {
                Ok(Ok(text)) => return Some(text),
                Ok(Err(error)) => self.step = Step::Error(error),
                Err(TryRecvError::Disconnected) => {
                    self.step = Step::Error("Open request interrupted".into())
                }
                Err(TryRecvError::Empty) => {}
            },
            _ => {}
        }
        let confirm=enter && ctx.input(|i| i.events.iter().any(|event|matches!(event,
            egui::Event::Key{key:egui::Key::Enter, pressed:true,repeat:false,modifiers,..} if modifiers.is_none()
        )));
        let mut picked = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !matches!(self.step, Step::Opening(_)),
                        egui::Button::new("‹ Back"),
                    )
                    .clicked()
                {
                    exit = true
                }
                ui.heading("Open In…");
                let name = self
                    .file
                    .rsplit(['/', '\\'])
                    .find(|s| !s.is_empty())
                    .unwrap_or(&self.file);
                ui.add(egui::Label::new(name).truncate())
                    .on_hover_text(&self.file);
            });
            ui.separator();
            let Step::List(choices) = &self.step else {
                match &self.step {
                    Step::Loading(_) => {
                        ui.spinner();
                        ui.label("Finding applications…");
                    }
                    Step::Opening(_) => {
                        ui.spinner();
                        ui.label("Opening…");
                    }
                    Step::Error(error) => {
                        ui.label(error);
                    }
                    Step::List(_) => unreachable!(),
                }
                return;
            };
            let input = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Filter applications…")
                    .desired_width(f32::INFINITY),
            );
            input.request_focus();
            if input.changed() {
                self.selected = 0
            }
            let indices = choices.filter(&self.query);
            self.selected = navigate(self.selected, indices.len(), up, down);
            if indices.is_empty() {
                ui.weak("No matching applications");
            }
            ui.weak("Open once · default application stays unchanged");
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (i, &index) in indices.iter().enumerate() {
                    let Some(app) = choices.handler(index) else {
                        continue;
                    };
                    let text = if app.default {
                        format!("{}   ·   Default", app.name)
                    } else {
                        app.name.clone()
                    };
                    let response = ui
                        .add_sized(
                            [ui.available_width(), 32.],
                            egui::Button::selectable(i == self.selected, text).truncate(),
                        )
                        .on_hover_text(app.location());
                    if response.hovered() && ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                        self.selected = i
                    }
                    if i == self.selected && (up || down) {
                        response.scroll_to_me(None)
                    }
                    if response.clicked() {
                        picked = Some(index)
                    }
                }
            });
            if confirm && !fresh && !input.changed() {
                picked = indices.get(self.selected).copied();
            }
        });
        if exit {
            return Some(String::new());
        }
        if let Some(index) = picked
            && let Step::List(choices) =
                std::mem::replace(&mut self.step, Step::Error(String::new()))
        {
            self.step = Step::Opening(job(ctx, move || choices.open(index)));
            ctx.request_repaint();
        }
        None
    }
}

impl Panel {
    pub(crate) fn open_with_tick(
        &mut self,
        ctx: &egui::Context,
        up: bool,
        down: bool,
        enter: bool,
        esc: bool,
    ) -> bool {
        let Some(picker) = self.open_with.as_mut() else {
            return false;
        };
        if let Some(notice) = picker.tick(ctx, up, down, enter, esc) {
            self.open_with = None;
            self.notice = notice;
            ctx.request_repaint();
        }
        true
    }
}

#[test]
fn wrapping_and_cancel_do_not_start_an_open_request() {
    assert_eq!(navigate(0, 0, false, true), 0);
    assert_eq!(navigate(0, 4, true, false), 3);
    assert_eq!(navigate(5, 4, false, true), 0);
    let ctx = egui::Context::default();
    let mut picker = Picker::new(&ctx, "demo/preview".into(), true);
    let _ = ctx.run(Default::default(), |ctx| {
        assert!(picker.tick(ctx, true, false, false, false).is_none());
    });
    assert_eq!(picker.selected, 2);
    let _ = ctx.run(Default::default(), |ctx| {
        assert_eq!(
            picker.tick(ctx, false, false, true, true),
            Some(String::new())
        );
    });
    assert!(matches!(picker.step, Step::List(_)));
}

#[test]
fn only_fresh_enter_confirms_the_selected_demo_handler() {
    let ctx = egui::Context::default();
    let mut picker = Picker::new(&ctx, "demo/preview".into(), true);
    let event = |pressed| egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Default::default(),
        }],
        ..Default::default()
    };
    // The opening key is still held during the first picker frame.
    let _ = ctx.run(event(true), |_| {});
    for repeated in [true, false] {
        let _ = ctx.run(event(true), |ctx| {
            picker.tick(ctx, false, false, true, false);
        });
        assert_eq!(matches!(picker.step, Step::Opening(_)), !repeated);
        let _ = ctx.run(event(false), |_| {});
    }
}
