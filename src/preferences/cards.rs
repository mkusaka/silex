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
            app.profile.set_alias("app:Terminal.app", SHORT).ok()?;
            if card(app) == Some("alias-error") {
                let reason = app.profile.set_alias("app:Safari.app", SHORT).err()?;
                app.options.insert("_alias_note".into(), reason.into());
            }
            Some(if existing { SHORT } else { "safari" }.into())
        }
        _ => None,
    }
}
pub fn draw_card(ctx: &egui::Context, app: &Launcher) {
    let Some(name) = card(app) else { return };
    let height = match name {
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
    let caption = if editing {
        "Terminal"
    } else if alias {
        "Safari"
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
