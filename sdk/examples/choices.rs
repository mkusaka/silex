//! Select a row and press Enter to open details. Back restores selection.
use silex_sdk::{
    Context, Result, interactive,
    view::{Action, Change, Detail, Event, Item, List, Section, View},
};
use std::cell::Cell;

const PLANETS: [(&str, &str); 2] = [("mercury", "Mercury"), ("venus", "Venus")];
thread_local! {
    static SELECTED: Cell<usize> = const { Cell::new(0) };
    static DETAIL: Cell<bool> = const { Cell::new(false) };
}

fn init(_: &Context) -> Result {
    SELECTED.set(0);
    DETAIL.set(false);
    Ok(())
}

fn update(event: Event<'_>) -> Result<Change> {
    match event {
        Event::Select(item_id)
        | Event::Action {
            id: "inspect",
            item_id,
        } => {
            let Some(index) = PLANETS.iter().position(|&(id, _)| id == item_id) else {
                return Ok(Change::Unchanged);
            };
            SELECTED.set(index);
            DETAIL.set(matches!(event, Event::Action { .. }));
        }
        Event::Back => DETAIL.set(false),
        _ => return Ok(Change::Unchanged),
    }
    Ok(Change::Redraw)
}

fn render() -> Result<View> {
    let (id, title) = PLANETS[SELECTED.get()];
    if DETAIL.get() {
        return Ok(View::Detail(Detail {
            title: title.into(),
            markdown: format!("**{title}** is a rocky planet."),
            metadata: vec![("Orbit".into(), (SELECTED.get() + 1).to_string())],
            can_go_back: true,
            ..Default::default()
        }));
    }
    let items = PLANETS
        .iter()
        .map(|&(id, title)| Item {
            id: id.into(),
            title: title.into(),
            actions: vec![Action {
                id: "inspect".into(),
                title: "Show details".into(),
                shortcut: "Enter".into(),
                ..Default::default()
            }],
            ..Default::default()
        })
        .collect();
    Ok(View::List(List {
        placeholder: "Search planets".into(),
        selected: Some(id.into()),
        host_filter: true,
        sections: vec![Section {
            title: "Inner planets".into(),
            items,
        }],
        ..Default::default()
    }))
}

interactive!(init, update, render);
