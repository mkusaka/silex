//! Protect the desktop integration boundary. Widgets can preview their normal
//! actions without handing demo content to the OS clipboard or browser.
use super::egui;

pub(super) fn input(demo: bool, input: &mut egui::RawInput) {
    if !demo {
        return;
    }
    let modifiers = input.modifiers;
    input.events.retain_mut(|event| {
        let egui::Event::Paste(text) = event else {
            return true;
        };
        // Winit can encode the Clipboard mode shortcut as a paste event.
        // Preserve its signal without exposing any text to a demo widget.
        if modifiers.command
            && modifiers.shift
            && !modifiers.alt
            && !(modifiers.ctrl && modifiers.mac_cmd)
        {
            *text = String::new();
            true
        } else {
            false
        }
    });
}

pub(super) fn finish(demo: bool, ctx: &egui::Context) -> Option<&'static str> {
    if !demo {
        return None;
    }
    ctx.output_mut(|out| {
        let mut notice = None;
        for command in out.commands.drain(..) {
            notice = Some(match command {
                egui::OutputCommand::CopyText(_) | egui::OutputCommand::CopyImage(_) => {
                    "Demo · clipboard unchanged"
                }
                egui::OutputCommand::OpenUrl(_) => "Demo · external links disabled",
            });
        }
        notice
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_is_ignored_except_for_the_empty_mode_shortcut_signal() {
        let mut input = egui::RawInput {
            events: vec![
                egui::Event::Paste("fixture".into()),
                egui::Event::Text("typed".into()),
            ],
            ..Default::default()
        };
        input.modifiers.command = true;
        let mut live = input.clone();
        self::input(false, &mut live);
        assert_eq!(input.events, live.events);
        let mut shortcut = input.clone();
        shortcut.modifiers.shift = true;
        self::input(true, &mut shortcut);
        assert!(matches!(&shortcut.events[0], egui::Event::Paste(text) if text.is_empty()));
        self::input(true, &mut input);
        assert_eq!(input.events, [egui::Event::Text("typed".into())]);
    }

    #[test]
    fn demo_disposes_external_commands_but_preserves_the_window_and_cursor() {
        for demo in [true, false] {
            let ctx = egui::Context::default();
            let frame = ctx.run(Default::default(), |ctx| {
                ctx.set_cursor_icon(egui::CursorIcon::Text);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.copy_text("fixture".into());
                ctx.copy_image(egui::ColorImage::filled([1, 1], egui::Color32::BLACK));
                ctx.open_url(egui::OpenUrl::same_tab("https://example.invalid/"));
                assert_eq!(finish(demo, ctx).is_some(), demo);
            });
            assert_eq!(
                frame.platform_output.commands.len(),
                if demo { 0 } else { 3 }
            );
            assert_eq!(frame.platform_output.cursor_icon, egui::CursorIcon::Text);
            assert!(
                frame.viewport_output[&egui::ViewportId::ROOT]
                    .commands
                    .iter()
                    .any(|cmd| matches!(cmd, egui::ViewportCommand::Visible(true)))
            );
        }
    }
}
