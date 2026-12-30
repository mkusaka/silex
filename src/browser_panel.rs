//! Tab, window, and menu selection with explicit live reads.
mod layouts;
use eframe::egui::{self, Key};
use silex::{
    Launcher,
    browser::{self, Item},
};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

fn layout_chord(ui: &egui::Ui, key: Key) -> bool {
    ui.input(|i| {
        i.events.iter().any(|event| {
            matches!(event,egui::Event::Key {
            key: pressed_key, pressed: true, repeat: false, modifiers, ..
        } if *pressed_key == key
            && modifiers.matches_exact(egui::Modifiers::COMMAND)
            && !(modifiers.ctrl && modifiers.mac_cmd))
        })
    })
}

fn tab_badge(app: &str) -> &str {
    match app {
        "Brave Browser" => "Brave",
        "Brave Browser Beta" => "Brave Beta",
        "Google Chrome" => "Chrome",
        "Google Chrome Canary" => "Canary",
        "Microsoft Edge" => "Edge",
        "Safari Technology Preview" => "Safari TP",
        _ => app,
    }
}

fn tab_host(raw: &str) -> String {
    url::Url::parse(raw)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .and_then(|url| {
            url.host_str()
                .map(|host| host.strip_prefix("www.").unwrap_or(host).to_owned())
        })
        .unwrap_or_default()
}

enum Outcome {
    Rows(Vec<Item>),
    Applied,
}

#[derive(Default)]
pub struct BrowserPanel {
    navigation_filter: Option<String>,
    mode: String,
    demo: bool,
    items: Vec<Item>,
    search: String,
    selected: usize,
    confirm: Option<&'static str>,
    edit: Option<(Item, String, String)>,
    notice: String,
    job: Option<Receiver<Result<Outcome, String>>>,
    loaded: bool,
    focus: bool,
    actions: bool,
    action_index: usize,
    layouts: layouts::Panel,
    window_origin: Option<layouts::Origin>,
    loaded_origin: Option<layouts::Origin>,
}

impl BrowserPanel {
    pub(crate) fn navigation_filter(&mut self, text: String) {
        self.navigation_filter = Some(text);
    }

    #[cfg(all(target_os = "macos", feature = "hotkeys"))]
    pub(crate) fn set_window_origin(&mut self, origin: Option<(u64, u32, String)>) {
        self.window_origin = origin;
    }

    fn launch(
        &mut self,
        ctx: &egui::Context,
        work: impl FnOnce() -> Result<Outcome, String> + Send + 'static,
    ) {
        if self.job.is_some() || self.demo {
            return;
        }
        self.confirm = None;
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.job = Some(rx);
        self.notice.clear();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }
    fn refresh(&mut self, ctx: &egui::Context) {
        self.items.clear();
        self.loaded = false;
        self.edit = None;
        self.selected = 0;
        let mode = self.mode.clone();
        self.loaded_origin = self.window_origin.clone();
        if self.demo {
            self.items = browser::snapshot(&mode, true).unwrap_or_default();
            self.loaded = true;
        } else {
            self.launch(ctx, move || {
                browser::snapshot(&mode, false).map(Outcome::Rows)
            });
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(job) = self.job.as_ref() else { return };
        let result = match job.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(80));
                return;
            }
            Err(TryRecvError::Disconnected) => Err("Desktop request interrupted".into()),
        };
        self.job = None;
        match result {
            Ok(Outcome::Rows(rows)) => {
                self.items = rows;
                self.loaded = true;
                self.focus = true;
            }
            Ok(Outcome::Applied) => {
                self.notice = "Action requested. Refresh to reload the list.".into();
                self.items.clear();
                self.loaded = false;
            }
            Err(message) => self.notice = message,
        }
    }
    fn begin_edit(&mut self, app: &Launcher, row: Item) {
        self.confirm = None;
        match browser::suggestion(app, &row) {
            Ok((kw, name)) => self.edit = Some((row, kw, name)),
            Err(e) => self.notice = e,
        }
    }
    fn form(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let Some((row, kw, name)) = self.edit.as_mut() else {
            return;
        };
        let mut cancel = false;
        egui::ScrollArea::vertical().show(ui,|ui|{
            ui.heading("New Quicklink");
            ui.weak(&row.app);
            ui.add(egui::Label::new(&row.url).wrap().selectable(true));
            ui.add_space(8.);
            ui.label("Keyword");
            ui.add(egui::TextEdit::singleline(kw).char_limit(128));
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY).char_limit(512));
            ui.weak("Saving stores this full address in your profile. Check its query and fragment first.");
            ui.horizontal(|ui|{
                if ui.add_enabled(!app.demo && !kw.trim().is_empty() && !name.trim().is_empty(),egui::Button::new("Save Quicklink")).clicked(){
                    match browser::save_page(app,row,kw,name){
                        Ok(_)=>{self.notice="Quicklink saved".into();cancel=true;}
                        Err(e)=>self.notice=e,
                    }
                }
                if ui.button("Cancel").clicked(){self.notice="Review cancelled".into();cancel=true;}
            });
        });
        if cancel {
            self.edit = None;
            self.focus = true;
        }
    }
    fn act(&mut self, ctx: &egui::Context, row: Item, op: &'static str) {
        if self.demo || self.job.is_some() {
            return;
        }
        if !row.enabled() {
            self.confirm = None;
            self.notice = "The selected item is disabled".into();
            return;
        }
        if matches!(op, "close" | "invoke") && self.confirm != Some(op) {
            self.confirm = Some(op);
            return;
        }
        self.launch(ctx, move || {
            browser::activate(&row, false, op).map(|_| Outcome::Applied)
        });
    }
    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let navigation = self.navigation_filter.take();
        if self.mode != app.mode || self.demo != app.demo {
            *self = Self {
                mode: app.mode.clone(),
                window_origin: if app.mode != "windows" {
                    None
                } else if app.demo {
                    Some((1, 2001, "com.apple.Terminal".into()))
                } else {
                    self.window_origin.take()
                },
                demo: app.demo,
                focus: true,
                ..Default::default()
            };
            if self.demo {
                self.refresh(ui.ctx())
            }
        }
        self.poll(ui.ctx());
        // Consume the capture fixture even if an explicit link takes priority.
        // Stage the filter before a layout or tab editor can return early.
        let fixture = if self.demo {
            app.options.remove("_browser_query")
        } else {
            None
        };
        if let Some(filter) = navigation {
            self.search = filter;
            self.selected = 0;
            self.confirm = None;
            self.actions = false;
            self.action_index = 0;
            self.layouts.cancel_review();
            self.focus = true;
        } else if let Some(serde_json::Value::String(q)) = fixture {
            self.search = q;
            self.selected = 0;
        }
        if self.mode == "windows" && (self.demo || cfg!(target_os = "macos")) {
            if !self.layouts.visible
                && self.job.is_none()
                && self.confirm.is_none()
                && !self.actions
                && layout_chord(ui, Key::S)
            {
                self.layouts.open_save(ui, app);
            }
            if self.layouts.visible {
                // The layout panel must not inherit the switcher's focused row.
                ui.push_id("window-layouts", |ui| {
                    self.layouts.show(ui, app, self.window_origin.as_ref());
                });
                self.focus = !self.layouts.visible;
                return;
            }
        }
        if self.mode != "save-tab" && self.loaded && self.edit.is_none() {
            self.browse(ui, app);
            return;
        }
        if self.mode != "save-tab" && ui.button("Back").clicked() {
            if !self.back() {
                let _ = app.set_mode("root");
            }
            return;
        }
        let heading = match self.mode.as_str() {
            "windows" => "Switch Window",
            "menus" => "Search Menu Items",
            "save-tab" => "Save Current Page as Quicklink",
            _ => "Browser Tabs",
        };
        ui.horizontal_wrapped(|ui| {
            ui.heading(heading);
            if self.mode == "windows"
                && (self.demo || cfg!(target_os = "macos"))
                && self.job.is_none()
                && ui.button("Load Window Layouts").clicked()
            {
                self.layouts.open(ui, app);
            }
            if self.job.is_some() {
                ui.spinner();
            } else if ui
                .button(if self.loaded { "Refresh" } else { "Load" })
                .clicked()
            {
                self.refresh(ui.ctx())
            }
            if self.demo {
                ui.weak("Demo · local actions disabled");
            }
        });
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        if !self.loaded {
            if self.job.is_none() {
                ui.label(match self.mode.as_str(){
                "windows"=>"Load window titles and application names from the desktop.",
                "menus"=>"Load menu commands for the foreground application. Silex may need accessibility permission.",
                "save-tab"=>"Read the active page title and address from your browser to review before saving.",
                _=>"Load open browser tab titles and available addresses. No browser history is read."
            });
            }
            return;
        }
        if self.mode == "save-tab"
            && self.edit.is_none()
            && self.notice.is_empty()
            && let Some(row) = self.items.first().cloned()
        {
            self.begin_edit(app, row);
        }
        if self.edit.is_some() {
            self.form(ui, app);
            return;
        }
        if self.items.is_empty() {
            ui.weak("No items found. Check permissions or refresh.");
            return;
        }
        if let Some(item) = self.items.first().cloned()
            && ui.button("Review").clicked()
        {
            self.begin_edit(app, item);
        }
    }
    pub fn back(&mut self) -> bool {
        if self.layouts.visible {
            self.layouts.back();
        } else if self.actions {
            self.actions = false;
        } else if self.confirm.take().is_some() || self.edit.take().is_some() {
            self.notice.clear();
        } else if !self.search.is_empty() {
            self.search.clear();
            self.selected = 0;
        } else {
            return false;
        }
        self.focus = true;
        true
    }

    fn browse(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, vec2};
        let ctx = ui.ctx().clone();
        let frame = ui.max_rect().expand(8.);
        let scale = (frame.width() / 750.)
            .min(frame.height() / 460.)
            .clamp(0.5, 1.8);
        let point =
            |x: f32, y: f32| frame.min + vec2(x * frame.width() / 750., y * frame.height() / 460.);
        let rect = |x, y, w: f32, h: f32| Rect::from_min_max(point(x, y), point(x + w, y + h));
        let font = |s: f32| FontId::proportional(s * scale);
        let dark = ui.visuals().dark_mode;
        let ink = if dark {
            Color32::from_gray(222)
        } else {
            Color32::from_gray(25)
        };
        let dim = if dark {
            Color32::from_rgb(152, 157, 166)
        } else {
            Color32::from_gray(88)
        };
        let p = ui.painter().clone();
        let tabs = self.mode == "tabs";
        let menus = self.mode == "menus";
        let noun = if tabs {
            "Tabs"
        } else if menus {
            "Menu"
        } else {
            "Windows"
        };
        let owner = if menus {
            self.items.first().map_or("", |item| item.app.as_str())
        } else {
            ""
        };
        let hint = if menus {
            format!("Search {owner} menu items…")
        } else if tabs {
            "Search open browser tabs…".into()
        } else {
            "Search open windows…".into()
        };
        let label = if menus {
            format!("{owner} Menu")
        } else {
            noun.to_string()
        };
        p.line(
            vec![point(30., 24.), point(26., 28.), point(30., 32.)],
            Stroke::new(1.5 * scale, ink),
        );
        if ui
            .interact(
                rect(8., 6., 36., 40.),
                ui.id().with("browser.back"),
                Sense::click(),
            )
            .clicked()
        {
            if !self.back() {
                let _ = app.set_mode("root");
            }
            return;
        }
        let menu_open = self.actions;
        let copy_url = tabs
            && self.search.is_empty()
            && self.confirm.is_none()
            && !self.actions
            && ui.input_mut(|i| {
                let n = i.events.len();
                i.events.retain(|event| !matches!(event, egui::Event::Copy));
                n != i.events.len()
            });
        let input = ui.put(
            rect(48., 15., 640., 30.),
            egui::TextEdit::singleline(&mut self.search)
                .interactive(!self.actions)
                .frame(false)
                .font(font(19.5))
                .hint_text(egui::RichText::new(hint).color(dim)),
        );
        if self.focus && self.confirm.is_none() && !self.actions {
            input.request_focus();
            self.focus = false;
        }
        if input.changed() {
            self.selected = 0;
            self.confirm = None;
            self.actions = false;
        }
        let ranked = browser::rank(&self.items, &self.search);
        if !menus {
            p.text(
                point(731., 28.),
                Align2::RIGHT_CENTER,
                ranked.len(),
                font(12.),
                dim,
            );
        }
        let (up, down, enter, actions, refresh, close, mini, copy, save) = ui.input(|i| {
            let chord = |key| i.modifiers.command && i.key_pressed(key);
            (
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Enter),
                chord(Key::K),
                chord(Key::R),
                chord(Key::W),
                chord(Key::M),
                copy_url || chord(Key::C),
                chord(Key::S),
            )
        });
        if (up || down) && !self.actions {
            self.selected = if up {
                self.selected.saturating_sub(1)
            } else {
                self.selected + 1
            };
            self.confirm = None;
            self.actions = false;
        }
        self.selected = self.selected.min(ranked.len().saturating_sub(1));
        let selected = ranked.get(self.selected).and_then(|i| self.items.get(*i));
        let can_close = selected.is_some_and(Item::can_close);
        let has_url = tabs && selected.is_some_and(|item| !item.url.is_empty());
        let primary = if menus { "invoke" } else { "focus" };
        let mut op = None;
        if enter
            && (input.has_focus() || input.lost_focus())
            && !self.actions
            && self.confirm.is_none()
        {
            op = Some(primary);
        }
        let chord = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let globe = |p: &egui::Painter, center: egui::Pos2, ink: Color32| {
            let stroke = Stroke::new(1.15 * scale, ink);
            p.circle_stroke(center, 4.8 * scale, stroke);
            p.line_segment(
                [
                    center - vec2(4.5 * scale, 0.),
                    center + vec2(4.5 * scale, 0.),
                ],
                stroke,
            );
            p.add(egui::epaint::EllipseShape::stroke(
                center,
                vec2(2.2, 4.8) * scale,
                Stroke::new(0.75 * scale, ink),
            ));
        };
        let action = |ui: &mut egui::Ui, x, width, title: &str, keys: &[&str]| {
            let mut button = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect(x, 423., width, 30.))
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            button.visuals_mut().override_text_color =
                Some(if matches!(title, "Switch" | "Press") {
                    ink
                } else {
                    dim
                });
            crate::desktop::results::shortcut(&mut button, title, keys).clicked()
        };
        if tabs {
            globe(&p, point(26., 438.), dim);
            p.text(point(39., 438.), Align2::LEFT_CENTER, label, font(13.), dim);
        } else {
            p.text(
                point(20., 438.),
                Align2::LEFT_CENTER,
                format!("◉  {label}"),
                font(12.),
                dim,
            );
        }
        if self.job.is_some() {
            p.text(
                point(225., 438.),
                Align2::CENTER_CENTER,
                "Working…",
                font(12.),
                dim,
            );
        } else if !self.notice.is_empty() {
            let r = rect(125., 422., 160., 32.);
            p.with_clip_rect(r).text(
                r.left_center(),
                Align2::LEFT_CENTER,
                &self.notice,
                font(12.),
                dim,
            );
            ui.interact(r, ui.id().with("browser.notice"), Sense::hover())
                .on_hover_text(&self.notice);
        }
        if self.confirm.is_none() {
            if action(ui, 621., 113., "Actions", &[chord, "K"]) || actions {
                self.actions = !self.actions;
                self.action_index = 0;
                self.focus = !self.actions;
            }
            if menus {
                if action(ui, 539., 76., "Press", &["Enter"]) {
                    op = Some(primary);
                }
            } else {
                if action(ui, 297., 76., "Switch", &["Enter"]) {
                    op = Some(primary);
                }
                if can_close && (action(ui, 378., 104., "Close", &[chord, "W"]) || close) {
                    op = Some("close");
                }
                if tabs {
                    if has_url
                        && (action(ui, 483., 132., "Copy URL", &[chord, "C"])
                            || (copy && (self.search.is_empty() || !input.has_focus())))
                    {
                        op = Some("copy");
                    }
                    if has_url && save {
                        op = Some("save");
                    }
                } else if !self.actions
                    && (self.demo || cfg!(target_os = "macos"))
                    && selected.is_some_and(Item::enabled)
                    && layout_chord(ui, Key::J)
                {
                    op = Some("pair");
                } else if action(ui, 483., 132., "Minimize", &[chord, "M"]) || mini {
                    op = Some("minimize");
                }
            }
        } else {
            op = None;
        }
        if refresh && self.job.is_none() {
            self.actions = false;
            self.confirm = None;
            self.refresh(&ctx);
            return;
        }
        if ranked.is_empty() {
            let (title, help) = if !tabs {
                ("No matches", "")
            } else if self.job.is_some() {
                ("Reading open tabs…", "Checking your active browser windows")
            } else if !self.search.is_empty() {
                (
                    "No matching tabs",
                    "Try another title, host, or browser name",
                )
            } else if cfg!(target_os = "macos") {
                (
                    "No open tabs",
                    "Open a tab in Safari, Brave, or Chrome to see it here",
                )
            } else {
                (
                    "No open tabs",
                    "Open a tab in Edge, Chrome, Firefox, or Brave to see it here",
                )
            };
            p.text(
                point(375., 190.),
                Align2::CENTER_CENTER,
                title,
                font(14.),
                dim,
            );
            if !help.is_empty() {
                p.text(
                    point(375., 213.),
                    Align2::CENTER_CENTER,
                    help,
                    font(12.),
                    dim,
                );
            }
        }
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(rect(12., 56., 726., 360.)),
            |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        for (i, &idx) in ranked.iter().enumerate() {
                            let item = &self.items[idx];
                            let (r, res) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 36. * scale),
                                Sense::click(),
                            );
                            if res.clicked() {
                                self.selected = i;
                                self.confirm = None;
                                self.actions = false;
                                op = None;
                                if res.double_clicked() && !menus {
                                    op = Some(primary);
                                }
                            }
                            let active = i == self.selected;
                            if active && (up || down || input.changed()) {
                                res.scroll_to_me(None);
                            }
                            if !ui.is_rect_visible(r) {
                                continue;
                            }
                            let p = ui.painter();
                            if active || res.hovered() {
                                p.rect_filled(
                                    r,
                                    8.,
                                    if dark {
                                        Color32::from_gray(37)
                                    } else {
                                        Color32::from_gray(218)
                                    },
                                );
                            }
                            let origin = r.left_center();
                            let icon = origin + vec2(18. * scale, 0.);
                            let white = Color32::from_gray(228);
                            p.circle(
                                icon,
                                10.5 * scale,
                                if item.active {
                                    Color32::from_rgb(19, 39, 90)
                                } else {
                                    Color32::from_white_alpha(40)
                                },
                                Stroke::new(
                                    scale,
                                    if item.active {
                                        Color32::from_rgb(55, 95, 175)
                                    } else {
                                        Color32::from_white_alpha(39)
                                    },
                                ),
                            );
                            let line = Stroke::new(1.1 * scale, white);
                            if item.checked() {
                                p.line(
                                    vec![
                                        icon + vec2(-4., 0.) * scale,
                                        icon + vec2(-1., 3.) * scale,
                                        icon + vec2(4., -3.) * scale,
                                    ],
                                    line,
                                );
                            } else if tabs {
                                globe(p, icon, white);
                            } else {
                                p.rect_stroke(
                                    Rect::from_center_size(
                                        icon,
                                        if menus { vec2(8., 8.) } else { vec2(11., 9.) } * scale,
                                    ),
                                    2.,
                                    line,
                                    egui::StrokeKind::Middle,
                                );
                                p.line_segment(
                                    [icon - vec2(4., 1.) * scale, icon + vec2(4., -1.) * scale],
                                    line,
                                );
                            }
                            let mut right = r.right_center() - vec2(7. * scale, 0.);
                            let badge = if tabs {
                                tab_badge(&item.app)
                            } else if item.minimized() {
                                "Minimized"
                            } else {
                                ""
                            };
                            if !badge.is_empty() {
                                let w = (p.layout_no_wrap(badge.into(), font(11.), dim).size().x
                                    / scale
                                    + if tabs { 16. } else { 18. })
                                .ceil()
                                .min(128.);
                                let chip = Rect::from_center_size(
                                    right - vec2(w * scale / 2., 0.),
                                    vec2(w, 18.) * scale,
                                );
                                p.rect_filled(
                                    chip,
                                    9.,
                                    ink.gamma_multiply(if tabs && active { 0.18 } else { 0.10 }),
                                );
                                if tabs {
                                    p.rect_stroke(
                                        chip,
                                        9.,
                                        Stroke::new(0.5 * scale, ink.gamma_multiply(0.12)),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                p.with_clip_rect(chip.intersect(ui.clip_rect())).text(
                                    chip.center(),
                                    Align2::CENTER_CENTER,
                                    badge,
                                    font(11.),
                                    dim,
                                );
                                right = chip.left_center() - vec2(6. * scale, 0.);
                            }
                            if item.active {
                                p.circle_filled(
                                    right - vec2(3. * scale, 0.),
                                    3. * scale,
                                    Color32::from_rgb(166, 233, 197),
                                );
                                right.x -= 10. * scale;
                            }
                            if let Some(shortcut) = item.shortcut() {
                                for k in shortcut
                                    .rsplit([' ', '+'])
                                    .filter(|k| !k.is_empty())
                                    .take(5)
                                {
                                    let w = (k.chars().count() as f32 * 6. + 8.).clamp(18., 60.);
                                    let chip = Rect::from_center_size(
                                        right - vec2(w * scale / 2., 0.),
                                        vec2(w, 18.) * scale,
                                    );
                                    p.rect_filled(chip, 4., ink.gamma_multiply(0.12));
                                    p.with_clip_rect(chip.intersect(ui.clip_rect())).text(
                                        chip.center(),
                                        Align2::CENTER_CENTER,
                                        k,
                                        font(11.),
                                        ink,
                                    );
                                    right = chip.left_center() - vec2(3. * scale, 0.);
                                }
                            }
                            let host;
                            let title = if menus {
                                item.title.rsplit(" › ").next().unwrap_or_default()
                            } else if tabs && item.title.is_empty() {
                                host = tab_host(&item.url);
                                host.as_str()
                            } else if item.title.is_empty() {
                                &item.url
                            } else {
                                &item.title
                            };
                            let detail = if menus {
                                &item.title
                            } else if !tabs {
                                &item.app
                            } else {
                                item.url
                                    .strip_prefix("https://")
                                    .or_else(|| item.url.strip_prefix("http://"))
                                    .unwrap_or(&item.url)
                            };
                            let ink = if !item.enabled() {
                                dim.gamma_multiply(0.5)
                            } else {
                                ink
                            };
                            // Two points more than the 6pt gap already left at the pill.
                            let gap = if tabs {
                                if item.active { 6. } else { 2. }
                            } else {
                                5.
                            };
                            let text = p.with_clip_rect(
                                Rect::from_min_max(
                                    r.min,
                                    egui::pos2((right.x - gap * scale).max(r.min.x), r.max.y),
                                )
                                .intersect(ui.clip_rect()),
                            );
                            text.text(
                                origin
                                    + vec2(39., if tabs && detail.is_empty() { 0. } else { -6.5 })
                                        * scale,
                                Align2::LEFT_CENTER,
                                title,
                                font(13.85),
                                ink,
                            );
                            if !detail.is_empty() {
                                text.text(
                                    origin + vec2(39., 8.) * scale,
                                    Align2::LEFT_CENTER,
                                    detail,
                                    font(12.25),
                                    dim,
                                );
                            }
                            if !item.url.is_empty() {
                                res.on_hover_text(&item.url);
                            }
                        }
                    });
            },
        );
        if self.actions {
            let mut choices = Vec::new();
            if selected.is_some_and(Item::enabled) {
                choices.push((
                    primary,
                    if menus {
                        "Press…"
                    } else if tabs {
                        "Switch to Tab"
                    } else {
                        "Switch"
                    },
                ));
            }
            if can_close {
                choices.push(("close", if tabs { "Close Tab…" } else { "Close…" }));
            }
            if has_url {
                choices.extend([("copy", "Copy Tab URL"), ("save", "Save as Quicklink")]);
            }
            if !tabs && !menus && selected.is_some_and(Item::enabled) {
                choices.push(("minimize", "Minimize"));
            }
            if !tabs && !menus && (self.demo || cfg!(target_os = "macos")) {
                if selected.is_some_and(Item::enabled) {
                    choices.push(("pair", "Pair with Current"));
                }
                choices.push(("save-layout", "Save Window Layout…"));
                choices.push(("layouts", "Window Layouts…"));
            }
            choices.push(("refresh", if tabs { "Refresh Tabs" } else { "Refresh" }));
            let len = choices.len();
            self.action_index %= len;
            if menu_open {
                if up {
                    self.action_index = (self.action_index + len - 1) % len;
                }
                if down {
                    self.action_index = (self.action_index + 1) % len;
                }
                if enter {
                    op = Some(choices[self.action_index].0);
                }
            }
            let menu = egui::Area::new("browser_actions".into())
                .anchor(Align2::RIGHT_BOTTOM, vec2(-10., -37.))
                .order(egui::Order::Foreground)
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(190.);
                        for (index, (verb, title)) in choices.into_iter().enumerate() {
                            if ui
                                .selectable_label(index == self.action_index, title)
                                .clicked()
                            {
                                op = Some(verb);
                            }
                        }
                    });
                });
            if menu.response.clicked_elsewhere()
                && !rect(621., 424., 112., 28.)
                    .contains(ctx.pointer_latest_pos().unwrap_or_default())
            {
                self.actions = false;
                self.focus = true;
            }
        }
        if let Some(confirm) = self.confirm {
            egui::Area::new("confirm_browser_action".into())
                .anchor(Align2::RIGHT_BOTTOM, vec2(-15., -12.))
                .order(egui::Order::Foreground)
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(if confirm == "close" {
                                "Close selected item?"
                            } else {
                                "Invoke selected menu item?"
                            });
                            if ui.button("Confirm").clicked() {
                                op = Some(confirm);
                            }
                            if ui.button("Cancel").clicked() {
                                self.confirm = None;
                                self.focus = true;
                            }
                        });
                    });
                });
        }
        if let Some(op) = op {
            self.actions = false;
            self.focus = true;
            if op == "pair" && self.job.is_none() {
                let request = self
                    .window_origin
                    .as_ref()
                    .filter(|origin| Some(*origin) == self.loaded_origin.as_ref())
                    .and_then(|origin| {
                        let pair =
                            browser::window_pair(&self.items, selected?, origin.1, &origin.2)?;
                        Some((origin.clone(), pair))
                    });
                self.layouts.open_pair(ui, app, request);
            } else if op == "save-layout" && self.job.is_none() {
                self.layouts.open_save(ui, app);
            } else if op == "layouts" && self.job.is_none() {
                self.layouts.open(ui, app);
            } else if op == "refresh" && self.job.is_none() {
                self.refresh(&ctx);
            } else if let Some(&index) = ranked.get(self.selected) {
                let row = self.items[index].clone();
                if op == "save" {
                    self.begin_edit(app, row);
                } else if op == "copy" {
                    if !self.demo && !row.url.is_empty() {
                        ctx.copy_text(row.url);
                    }
                } else {
                    self.act(&ctx, row, op);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(panel: &mut BrowserPanel, app: &mut Launcher) {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, app));
        });
    }
    #[test]
    fn tab_labels_keep_the_browser_identity_and_hide_paths_in_fallback_titles() {
        for (name, label) in [
            ("Brave Browser", "Brave"),
            ("Brave Browser Beta", "Brave Beta"),
            ("Google Chrome", "Chrome"),
            ("Google Chrome Canary", "Canary"),
            ("Microsoft Edge", "Edge"),
            ("Safari Technology Preview", "Safari TP"),
            ("Other Browser", "Other Browser"),
        ] {
            assert_eq!(tab_badge(name), label);
        }
        assert_eq!(
            tab_host("https://www.example.org:1234/docs?q=example"),
            "example.org"
        );
        assert_eq!(tab_host(""), "");
        assert_eq!(tab_host("file:///example"), "");
    }

    #[test]
    fn navigation_replaces_filters_and_cancels_actions_without_opening_items() {
        let mut app = Launcher::new(Default::default(), true);
        let mut panel = BrowserPanel::default();
        for mode in ["tabs", "menus", "windows"] {
            app.mode = mode.into();
            app.options
                .insert("_browser_query".into(), "fixture".into());
            panel.navigation_filter("incoming".into());
            frame(&mut panel, &mut app);
            frame(&mut panel, &mut app);
            assert_eq!(panel.search, "incoming");
            panel.actions = true;
            panel.confirm = Some("close");
            panel.navigation_filter("different".into());
            frame(&mut panel, &mut app);
            assert_eq!(panel.search, "different");
            assert!(panel.job.is_none() && panel.confirm.is_none() && !panel.actions);
            assert_eq!(panel.selected, 0);
        }
        panel.layouts.visible = true;
        panel.navigation_filter("Terminal".into());
        frame(&mut panel, &mut app);
        assert_eq!(panel.search, "Terminal");
        assert!(panel.job.is_none());
    }

    #[test]
    fn all_demo_modes_are_offline_and_live_waits_for_load() {
        let mut app = Launcher::new(Default::default(), true);
        let mut panel = BrowserPanel::default();
        for mode in ["tabs", "windows", "menus", "save-tab"] {
            app.mode = mode.into();
            frame(&mut panel, &mut app);
            assert!(panel.loaded && !panel.items.is_empty() && panel.job.is_none());
        }
        assert_eq!(panel.edit.as_ref().unwrap().1, "switchblade");
        app.demo = false;
        frame(&mut panel, &mut app);
        assert!(
            !panel.loaded && panel.job.is_none() && panel.items.is_empty() && panel.edit.is_none()
        );
    }
    #[test]
    fn filters_and_back_never_dispatch_demo_operations() {
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "menus".into();
        app.options.insert("_browser_query".into(), "Export".into());
        let mut panel = BrowserPanel::default();
        frame(&mut panel, &mut app);
        assert_eq!(browser::rank(&panel.items, &panel.search).len(), 2);
        panel.actions = true;
        assert!(panel.back() && !panel.actions);
        assert_eq!(panel.search, "Export");
        assert!(panel.back() && panel.search.is_empty());
        assert!(!panel.back());
        let item = panel.items[0].clone();
        panel.act(&egui::Context::default(), item, "invoke");
        assert!(panel.job.is_none() && panel.confirm.is_none());
        app.mode = "tabs".into();
        frame(&mut panel, &mut app);
        panel.begin_edit(&app, panel.items[0].clone());
        assert!(panel.edit.is_some() && panel.back());
        assert!(panel.edit.is_none() && panel.job.is_none());
    }
    #[test]
    fn focused_empty_filter_routes_copy_event_to_the_selected_tab() {
        let ctx = egui::Context::default();
        let mut app = Launcher::new(Default::default(), false);
        app.mode = "tabs".into();
        let mut panel = BrowserPanel {
            mode: "tabs".into(),
            items: browser::snapshot("tabs", true).unwrap(),
            loaded: true,
            focus: true,
            ..Default::default()
        };
        let url = panel.items[0].url.clone();
        for copying in [false, true] {
            let raw = egui::RawInput {
                events: if copying {
                    vec![egui::Event::Copy]
                } else {
                    vec![]
                },
                ..Default::default()
            };
            let output = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
            });
            assert_eq!(
                output
                    .platform_output
                    .commands
                    .iter()
                    .any(|op| matches!(op,egui::OutputCommand::CopyText(text) if text==&url)),
                copying
            );
            assert!(panel.job.is_none());
        }
    }
    #[test]
    fn tab_actions_navigate_independently_and_save_requires_a_separate_form() {
        let ctx = egui::Context::default();
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "tabs".into();
        let mut panel = BrowserPanel::default();
        frame(&mut panel, &mut app);
        let mut press = |panel: &mut BrowserPanel, key, modifiers| {
            let raw = egui::RawInput {
                modifiers,
                events: [true, false]
                    .into_iter()
                    .map(|pressed| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    })
                    .collect(),
                ..Default::default()
            };
            let out = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
            });
            assert!(out.platform_output.commands.is_empty() && panel.job.is_none());
        };
        press(&mut panel, Key::K, egui::Modifiers::COMMAND);
        press(&mut panel, Key::ArrowUp, egui::Modifiers::NONE);
        assert_eq!(panel.action_index, 4);
        press(&mut panel, Key::ArrowUp, egui::Modifiers::NONE);
        assert!(panel.actions && panel.selected == 0);
        press(&mut panel, Key::Enter, egui::Modifiers::NONE);
        assert!(panel.edit.is_some() && !panel.actions);
        assert!(panel.back());
        press(&mut panel, Key::S, egui::Modifiers::COMMAND);
        assert!(panel.edit.is_some());
    }

    #[test]
    fn invoke_and_close_require_a_second_action() {
        let ctx = egui::Context::default();
        let mut panel = BrowserPanel::default();
        let row = browser::snapshot("menus", true).unwrap().pop().unwrap();
        panel.act(&ctx, row, "invoke");
        assert_eq!(panel.confirm, Some("invoke"));
        assert!(panel.job.is_none());
        let row = browser::snapshot("tabs", true).unwrap().pop().unwrap();
        panel.act(&ctx, row, "close");
        assert_eq!(panel.confirm, Some("close"));
        assert!(panel.job.is_none());
    }
}
