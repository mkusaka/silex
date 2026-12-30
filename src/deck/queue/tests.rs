use super::*;
use std::sync::mpsc;
#[test]
fn swipe_requires_a_strict_threshold() {
    assert_eq!(swipe(68.), None);
    assert_eq!(swipe(-68.), None);
    assert_eq!(swipe(68.1), Some(Command::Paste(0)));
    assert_eq!(swipe(-68.1), Some(Command::Drop));
}

#[test]
fn canceled_and_retried_pastes_only_consume_confirmed_cards_once() {
    let app = Launcher::new(Default::default(), true);
    let ctx = egui::Context::default();
    let mut deck = Deck::default();
    deck.open_queue(&app);
    assert_eq!(deck.queue, [0, 1, 5, 7]);
    let (tx, rx) = mpsc::channel();
    deck.stack.pending = Some((Delivery::One(1), rx));
    assert!(deck.awaiting_delivery());
    assert!(deck.back());
    deck.paste_at(&ctx, &app, 0);
    drop(tx);
    assert!(!deck.awaiting_delivery());
    assert_eq!(deck.queue, [0, 1, 5, 7]);
    let (tx, rx) = mpsc::channel();
    deck.stack.pending = Some((Delivery::One(1), rx));
    tx.send(()).unwrap();
    assert!(!deck.awaiting_delivery());
    assert!(!deck.awaiting_delivery());
    assert_eq!(deck.queue, [0, 5, 7]);
    deck.open_together(true);
    let (tx, rx) = mpsc::channel();
    deck.stack.pending = Some((Delivery::All, rx));
    drop(tx);
    assert!(!deck.awaiting_delivery());
    assert_eq!(deck.queue, [0, 5, 7]);
    assert!(deck.stack.together);
    let (tx, rx) = mpsc::channel();
    deck.stack.pending = Some((Delivery::All, rx));
    tx.send(()).unwrap();
    assert!(!deck.awaiting_delivery());
    assert!(deck.queue.is_empty());
    assert!(!deck.stack.together);
}

#[test]
fn navigation_waits_for_receipts_without_replaying_or_losing_a_card() {
    let app = Launcher::new(Default::default(), true);
    let mut deck = Deck::default();
    deck.open_queue(&app);
    let (tx, rx) = mpsc::channel();
    deck.stack.pending = Some((Delivery::One(1), rx));
    deck.open_queue(&app);
    assert!(!deck.finish_navigation(&app));
    deck.navigation_query(&app, "new filter".into());
    assert_eq!(deck.queue, [0, 1, 5, 7]);
    tx.send(()).unwrap();
    assert!(deck.finish_navigation(&app));
    assert_eq!(deck.query, "new filter");
    assert_eq!(deck.queue, [0, 5, 7]);
    assert!(!deck.preview);

    let (tx, rx) = mpsc::channel();
    deck.stack.pending = Some((Delivery::One(0), rx));
    deck.open_queue(&app);
    drop(tx);
    assert!(deck.finish_navigation(&app));
    assert!(deck.stack.direct && deck.preview);
    assert_eq!(deck.queue, [0, 5, 7]);

    let (tx, rx) = mpsc::channel();
    deck.stack.pending = Some((Delivery::All, rx));
    deck.open_queue(&app);
    tx.send(()).unwrap();
    assert!(deck.finish_navigation(&app));
    assert!(deck.queue.is_empty());
    assert_eq!(deck.stack.total, 0);
}

#[test]
fn deferred_filters_do_not_cross_profiles() {
    let mut app = Launcher::new(Default::default(), true);
    let mut deck = Deck::default();
    deck.open_queue(&app);
    let (_tx, rx) = mpsc::channel();
    deck.stack.pending = Some((Delivery::One(0), rx));
    deck.navigation_query(&app, "profile-specific filter".into());
    app.home = "another-demo-profile".into();
    assert!(deck.finish_navigation(&app));
    assert!(deck.query.is_empty() && deck.queue.is_empty());
}

#[test]
fn filtered_queue_uses_visible_order_and_direct_queue_uses_recency() {
    let app = Launcher::new(Default::default(), true);
    let mut deck = Deck::default();
    deck.load(&app);
    deck.edit(&app, 3, false);
    deck.query = "from:browser".into();
    deck.filter();
    deck.open_stack(false);
    assert_eq!(deck.candidates(), [3, 1, 2, 4]);
    assert!(deck.queue.is_empty());
    deck.open_stack(true);
    assert_eq!(deck.candidates(), [0, 1, 2, 3, 4]);
}

#[test]
fn preview_and_deck_keys_do_not_escape_to_the_system_clipboard() {
    let app = Launcher::new(Default::default(), true);
    let ctx = egui::Context::default();
    let mut deck = Deck::default();
    deck.load(&app);
    let press = |deck: &mut Deck, key, modifiers| {
        let input = egui::RawInput {
            modifiers,
            events: vec![egui::Event::Key {
                key,
                modifiers,
                pressed: true,
                repeat: false,
                physical_key: None,
            }],
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| deck.show(ui, &app));
        });
        assert!(output.platform_output.commands.is_empty());
    };
    let cmd = Modifiers::COMMAND;
    let plain = Modifiers::NONE;
    press(&mut deck, Key::D, cmd);
    assert_eq!(deck.queue, [0, 1, 5, 7]);
    for (key, mods) in [
        (Key::Delete, cmd | Modifiers::SHIFT),
        (Key::Backspace, cmd | Modifiers::ALT),
        (Key::ArrowLeft, Modifiers::SHIFT),
        (Key::ArrowRight, Modifiers::ALT),
        (Key::Enter, Modifiers::SHIFT),
        (Key::Enter, Modifiers::SHIFT | Modifiers::ALT),
        (Key::Num2, cmd | Modifiers::SHIFT),
    ] {
        press(&mut deck, key, mods);
        assert_eq!(deck.queue, [0, 1, 5, 7]);
    }
    press(&mut deck, Key::K, cmd);
    press(&mut deck, Key::ArrowDown, plain);
    assert_eq!(deck.queue, [0, 1, 5, 7]);
    press(&mut deck, Key::Enter, plain);
    assert_eq!(deck.queue, [1, 5, 7, 0]);
    press(&mut deck, Key::Num3, cmd);
    assert_eq!(deck.queue, [1, 5, 0]);
    press(&mut deck, Key::ArrowLeft, plain);
    assert_eq!(deck.queue, [5, 0]);
    press(&mut deck, Key::Enter, cmd);
    assert!(deck.stack.together);
    for mods in [Modifiers::SHIFT, Modifiers::ALT, cmd | Modifiers::SHIFT] {
        press(&mut deck, Key::Enter, mods);
        assert!(deck.stack.together);
        assert_eq!(deck.queue, [5, 0]);
    }
    press(&mut deck, Key::Tab, plain);
    assert!(deck.markdown);
    press(&mut deck, Key::ArrowLeft, plain);
    assert!(!deck.markdown);
    assert!(deck.back() && deck.preview && !deck.stack.together);
    press(&mut deck, Key::Enter, cmd);
    press(&mut deck, Key::Enter, plain);
    assert!(deck.queue.is_empty());
    press(&mut deck, Key::Enter, plain);
    assert_eq!(deck.queue.len(), 5);
    press(&mut deck, Key::Backspace, cmd);
    assert!(deck.queue.is_empty());
    press(&mut deck, Key::D, cmd);
    assert!(!deck.preview);
    assert_eq!(deck.history.items.len(), 9);
}

#[test]
fn image_cards_preview_preserve_queue_on_cancel_and_never_expose_png_as_text() {
    use crate::deck::{actions::Action, media};
    let app = Launcher::new(Default::default(), true);
    let ctx = egui::Context::default();
    let mut deck = Deck::default();
    deck.load(&app);
    let png = media::encode([2, 1], &[255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
    let clip = media::image_clip(&png).unwrap();
    deck.history.items.insert(0, clip);
    deck.selected = Some(0);
    deck.run(&ctx, &app, Action::Toggle);
    deck.toggle(1);
    deck.open_stack(false);
    assert_eq!(deck.queue, [0, 1]);
    let draw = |deck: &mut Deck| {
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| deck.show(ui, &app));
        });
        assert!(output.platform_output.commands.is_empty());
    };
    draw(&mut deck);
    let Some((0, Ok(image))) = &deck.stack.image else {
        panic!("expected decoded top card")
    };
    assert_eq!(image.pixels.size, [2, 1]);
    deck.open_together(false);
    draw(&mut deck);
    assert!(matches!(&deck.prepared, Some(Err(error)) if error.contains("image")));
    deck.execute_stack(&ctx, &app, Command::Send);
    assert_eq!(deck.queue, [0, 1]);
    assert!(deck.back());
    let (tx, rx) = mpsc::channel();
    deck.stack.pending = Some((Delivery::One(0), rx));
    drop(tx);
    draw(&mut deck);
    assert_eq!(deck.queue, [0, 1]);
    let output = ctx.run(Default::default(), |ctx| {
        deck.execute_stack(ctx, &app, Command::CopyImage);
        assert_eq!(deck.queue, [0, 1]);
        deck.paste_at(ctx, &app, 0);
    });
    assert!(output.platform_output.commands.is_empty());
    assert_eq!(deck.queue, [1]);
    deck.history.items[0].text = "inert.png".into();
    deck.toggle(0);
    assert_eq!(deck.queue, [1]);
    deck.history.items[0].text = "PNG1:broken".into();
    deck.toggle(0);
    deck.paste_at(&ctx, &app, 1);
    assert_eq!(deck.queue, [1, 0]);
    assert!(deck.notice.contains("PNG"));
}

#[test]
fn queue_actions_search_filters_the_current_menu_and_never_leaks_into_history() {
    let app = Launcher::new(Default::default(), true);
    let ctx = egui::Context::default();
    let mut deck = Deck::default();
    deck.open_queue(&app);
    let draw = |deck: &mut Deck, event| {
        let output = ctx.run(
            egui::RawInput {
                events: vec![event],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| deck.show(ui, &app));
            },
        );
        assert!(output.platform_output.commands.is_empty());
    };
    let press = |key, modifiers| egui::Event::Key {
        key,
        modifiers,
        pressed: true,
        repeat: false,
        physical_key: None,
    };
    draw(&mut deck, press(Key::K, Modifiers::COMMAND));
    draw(&mut deck, egui::Event::Text("no-matching-command".into()));
    assert_eq!(
        deck.stack.menu.as_ref().unwrap().query,
        "no-matching-command"
    );
    draw(&mut deck, press(Key::Enter, Modifiers::ALT));
    assert_eq!(deck.queue, [0, 1, 5, 7]);
    assert!(deck.back());
    assert!(deck.stack.menu.as_ref().unwrap().query.is_empty());
    draw(&mut deck, egui::Event::Text("bottom sink".into()));
    draw(&mut deck, press(Key::Enter, Modifiers::NONE));
    assert_eq!(deck.queue, [1, 5, 7, 0]);
    assert!(deck.stack.menu.is_none() && deck.query.is_empty());
}
