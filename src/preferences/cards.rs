//! Offscreen actions overlays. All fixtures share the normal in-memory demo catalog.
use super::{Launcher, egui};
use egui::{Align2, Color32, FontId, Rect, Stroke, StrokeKind, vec2};

fn card(app: &Launcher) -> Option<&str> {
    if !app.demo || app.mode != "root" {
        return None;
    }
    app.options.get("_card")?.as_str()
}
const SHORT: &str = if cfg!(windows) { "wt" } else { "gt" };

// Both caption and query must resolve to real rows of the selected demo.
// The eight-application synthetic catalog has no browser.
fn alias_target(app: &Launcher, editing: bool) -> (&'static str, &'static str) {
    match (app.demo_terminal_key(), editing) {
        ("app:Windows Terminal.app", true) => ("Windows Terminal", SHORT),
        ("app:Ghostty.app", true) => ("Ghostty", SHORT),
        (_, true) => ("Terminal", SHORT),
        ("app:Windows Terminal.app", false) => ("Microsoft Edge", "edge"),
        (_, false) if app.options.contains_key("_synthetic_catalog") => ("Notes", "notes"),
        (_, false) => ("Safari", "safari"),
    }
}

/// Set up only the alias fixtures. Chord recording leaves the existing query intact.
pub fn prepare_card(app: &mut Launcher) -> Option<String> {
    match card(app)? {
        "alias-deleted" => {
            let _ = app.profile.set_alias("command:clipboard", "cb");
            app.profile.set_alias("command:clipboard", "").ok()?;
            Some("clipboard".into())
        }
        "alias" | "alias-hover" | "alias-new" | "alias-error" => {
            let existing = matches!(card(app), Some("alias" | "alias-hover"));
            let terminal = app.demo_terminal_key().to_owned();
            app.profile.set_alias(&terminal, SHORT).ok()?;
            let (title, query) = alias_target(app, existing);
            if card(app) == Some("alias-error") {
                let reason = app
                    .profile
                    .set_alias(&format!("app:{title}.app"), SHORT)
                    .err()?;
                app.options.insert("_alias_note".into(), reason.into());
            }
            Some(query.into())
        }
        _ => None,
    }
}
/// Accessibility and application-picker captures are inert previews. No OS permissions
/// are requested and the synthetic filename is never resolved.
fn modal(ctx: &egui::Context, name: &str) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("permission-card"),
    ));
    let screen = ctx.content_rect();
    let picker = name == "open-with";
    let size = if picker {
        vec2(404., 276.)
    } else {
        vec2(344., 174.)
    };
    let rect = Rect::from_center_size(screen.center(), size);
    let at = |x, y| rect.min + vec2(x, y);
    let title = ctx.style().visuals.strong_text_color();
    let subtle = ctx.style().visuals.text_color();
    let light = !ctx.style().visuals.dark_mode;
    let base = if light {
        Color32::from_rgb(246, 246, 248)
    } else {
        Color32::from_rgb(33, 34, 38)
    };
    let accent = Color32::from_rgb(102, 155, 239);
    let line = |y, text: &str, font, color| {
        painter.text(
            at(size.x * 0.5, y),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(font),
            color,
        );
    };
    painter.rect_filled(screen, 18., Color32::from_black_alpha(74));
    painter.rect_filled(
        rect.translate(vec2(0., 6.)).expand(3.),
        20.,
        Color32::from_black_alpha(28),
    );
    painter.rect(
        rect,
        18.,
        base,
        Stroke::new(1_f32, title.gamma_multiply(0.12)),
        StrokeKind::Inside,
    );
    if picker {
        line(24., "Open In…", 17., title);
        line(46., "main.blood", 13., subtle);
        painter.rect_filled(
            Rect::from_min_size(at(16., 62.), vec2(372., 32.)),
            7.,
            title.gamma_multiply(0.07),
        );
        painter.circle_stroke(at(32., 77.), 4.5, Stroke::new(1.2_f32, subtle));
        painter.line_segment([at(35., 80.), at(39., 84.)], Stroke::new(1.2_f32, subtle));
        painter.text(
            at(48., 78.),
            Align2::LEFT_CENTER,
            "Filter apps…",
            FontId::proportional(13.),
            subtle,
        );
        for (i, label) in ["Text Editor", "Code", "Notes", "Preview"]
            .into_iter()
            .enumerate()
        {
            let y = 120. + i as f32 * 32.;
            if i == 0 {
                painter.rect_filled(
                    Rect::from_min_size(at(10., y - 16.), vec2(384., 32.)),
                    9.,
                    accent.gamma_multiply(0.24),
                );
                painter.text(
                    at(382., y),
                    Align2::RIGHT_CENTER,
                    "Default",
                    FontId::proportional(12.),
                    subtle,
                );
            }
            painter.rect_filled(
                Rect::from_center_size(at(31., y), vec2(18., 18.)),
                4.,
                [
                    accent,
                    Color32::from_rgb(98, 174, 184),
                    Color32::from_rgb(228, 172, 81),
                    Color32::from_rgb(144, 147, 198),
                ][i],
            );
            painter.text(
                at(49., y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14.),
                title,
            );
        }
        line(
            255.,
            "Cancel   Esc                     Open   ↵",
            12.,
            subtle,
        );
        return;
    }
    let windows = name == "ax-windows";
    let x = size.x * 0.5;
    painter.circle_filled(at(x, 33.), 16., accent.gamma_multiply(0.18));
    painter.circle_filled(at(x, 26.), 2.4, accent);
    for points in [
        [at(x - 9., 30.), at(x + 9., 30.)],
        [at(x, 30.), at(x, 36.)],
        [at(x, 36.), at(x - 5., 43.)],
        [at(x, 36.), at(x + 5., 43.)],
    ] {
        painter.line_segment(points, Stroke::new(2_f32, accent));
    }
    line(
        64.,
        if windows {
            "Allow Accessibility for Windows"
        } else {
            "Allow Accessibility to Paste"
        },
        17.,
        title,
    );
    line(
        90.,
        if windows {
            "Enable Silex in Privacy → Accessibility"
        } else {
            "Copied 😅  ·  Needed to paste into other apps"
        },
        13.,
        subtle,
    );
    for (x, w, label, fill) in [
        (16., 118., "Not Now", title.gamma_multiply(0.07)),
        (142., 186., "Open Settings   ↵", accent.gamma_multiply(0.35)),
    ] {
        let button = Rect::from_min_size(at(x, 122.), vec2(w, 32.));
        painter.rect_filled(button, 8., fill);
        painter.text(
            button.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(14.),
            title,
        );
    }
}

pub fn draw_card(ctx: &egui::Context, app: &Launcher) {
    let Some(name) = card(app) else { return };
    let height = match name {
        "ax" | "ax-windows" | "open-with" => return modal(ctx, name),
        "alias" | "alias-hover" | "alias-new" => 112.,
        "alias-error" => 134.,
        "hotkey" | "hotkey-error" | "hotkey-hyper" => 132.,
        _ => return,
    };
    let alias = name.starts_with("alias");
    let editing = matches!(name, "alias" | "alias-hover");
    let width = if editing && cfg!(windows) { 368. } else { 288. };
    let corner = ctx.content_rect().right_bottom() - vec2(10., 10.);
    let pop = Rect::from_min_max(corner - vec2(width, height), corner);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("record-card"),
    ));
    let origin = pop.min;
    let at = |x, y| origin + vec2(x, y);
    let quiet = Color32::from_rgb(159, 162, 168);
    let bright = Color32::from_gray(235);
    let warn = Color32::from_rgb(248, 171, 106);
    let edge = Color32::from_gray(62);
    painter.rect(
        pop,
        11.,
        Color32::from_rgb(31, 31, 34),
        Stroke::new(0.75_f32, edge),
        StrokeKind::Inside,
    );
    let label = |point, align, text: &str, size, color| {
        painter.text(point, align, text, FontId::proportional(size), color);
    };
    let left = Align2::LEFT_CENTER;
    let center = Align2::CENTER_CENTER;
    let right = Align2::RIGHT_CENTER;
    let caption = if alias {
        alias_target(app, editing).0
    } else {
        "Switch Window"
    };
    let icon = Rect::from_center_size(at(21., 17.), vec2(14., 13.));
    painter.rect_stroke(icon, 3., Stroke::new(1_f32, quiet), StrokeKind::Inside);
    painter.hline(icon.x_range(), icon.top() + 3., Stroke::new(1_f32, quiet));
    label(at(36., 17.), left, caption, 13., bright);
    let footer = height - 17.;
    painter.hline(
        pop.x_range(),
        origin.y + height - 34.,
        Stroke::new(0.5_f32, edge),
    );
    let cap = |x, y, span, text: &str, hover| {
        let rect = Rect::from_center_size(at(x, y), vec2(span, 18.));
        painter.rect_filled(rect, 4., Color32::from_gray(if hover { 83 } else { 49 }));
        label(
            rect.center(),
            center,
            text,
            11.,
            if hover { bright } else { quiet },
        );
    };
    if alias {
        label(
            at(width - 14., 17.),
            right,
            if editing { "Edit Alias" } else { "Set Alias" },
            11.,
            quiet,
        );
        let field = Rect::from_min_max(at(14., 34.), at(width - 14., 64.));
        painter.rect(
            field,
            7.,
            Color32::from_gray(38),
            Stroke::new(1_f32, Color32::from_rgb(104, 154, 228)),
            StrokeKind::Inside,
        );
        let empty = name == "alias-new";
        if editing {
            painter.rect_filled(
                Rect::from_min_size(at(21., 39.), vec2(16., 20.)),
                3.,
                Color32::from_rgb(49, 78, 115),
            );
            label(at(14., footer), left, "Remove", 12., quiet);
            cap(84., footer, 34., "⌘⌫", false);
        } else {
            let x = if empty { 20. } else { 38. };
            painter.vline(
                origin.x + x,
                origin.y + 41. ..=origin.y + 57.,
                Stroke::new(1.5_f32, bright),
            );
        }
        label(
            at(22., 49.),
            left,
            if empty { "Alias, e.g. sf" } else { SHORT },
            14.,
            if empty { quiet } else { bright },
        );
        if let Some(reason) = app.options.get("_alias_note").and_then(|v| v.as_str()) {
            label(at(14., 80.), left, reason, 12., warn);
        }
        let hover = name == "alias-hover";
        label(
            at(width - 39., footer),
            right,
            "Save",
            12.,
            if hover { bright } else { quiet },
        );
        cap(width - 24., footer, 20., "↵", hover);
    } else if name == "hotkey-hyper" {
        cap(width / 2. - 11., 66., 20., "✦", false);
        cap(width / 2. + 11., 66., 20., "←", false);
        label(at(14., footer), left, "Delete", 12., quiet);
        cap(70., footer, 20., "⌫", false);
    } else {
        let error = name == "hotkey-error";
        label(
            at(width / 2., if error { 53. } else { 66. }),
            center,
            "Press a shortcut",
            13.,
            quiet,
        );
        if error {
            label(
                at(width / 2., 79.),
                center,
                "⌘Q is reserved — try adding ⇧ or ⌥",
                12.,
                warn,
            );
        }
    }
    let cancel = if alias { width - 99. } else { width - 29. };
    label(at(cancel - 20., footer), right, "Cancel", 12., quiet);
    cap(cancel, footer, 30., "Esc", false);
}

#[test]
fn card_fixtures_are_distinct_and_demo_only() {
    let mut seen = std::collections::BTreeSet::new();
    for card in [
        "ax",
        "ax-windows",
        "open-with",
        "alias",
        "alias-hover",
        "alias-error",
        "alias-new",
        "alias-deleted",
        "hotkey",
        "hotkey-hyper",
        "hotkey-error",
    ] {
        let mut app = Launcher::new(Default::default(), true);
        app.options.insert("_card".into(), card.into());
        app.demo = false;
        assert!(prepare_card(&mut app).is_none());
        assert!(app.profile.aliases().is_empty());
        app.demo = true;
        let query = prepare_card(&mut app);
        if card == "alias-deleted" {
            assert!(!app.profile.aliases().contains_key("command:clipboard"));
            assert_eq!(query.as_deref(), Some("clipboard"));
        } else if card.starts_with("alias") {
            assert_eq!(
                app.search(&query.unwrap(), 1)[0].title,
                if matches!(card, "alias" | "alias-hover") {
                    "Terminal"
                } else {
                    "Safari"
                }
            );
        }
        let ctx = egui::Context::default();
        let out = ctx.run(Default::default(), |ctx| draw_card(ctx, &app));
        assert!(seen.insert(format!("{:?}", out.shapes)), "duplicate {card}");
    }
}

#[test]
fn alias_previews_keep_the_selected_demo_targets_and_show_real_conflicts() {
    for synthetic in [true, false] {
        let mut app = Launcher::demo_catalog(Default::default(), synthetic);
        for name in ["alias", "alias-hover", "alias-new", "alias-error"] {
            app.options.insert("_card".into(), name.into());
            let query = prepare_card(&mut app).unwrap();
            let row = app.search(&query, 1).remove(0);
            assert_eq!(row.kind, "app");
            if matches!(name, "alias" | "alias-hover") {
                assert_eq!(row.key, app.demo_terminal_key());
            } else {
                assert_eq!(row.key, app.profile.pins()[0]);
                assert!(!app.profile.aliases().contains_key(&row.key));
            }
        }
        assert_eq!(app.options["_alias_note"], "Alias already in use");
    }
}
