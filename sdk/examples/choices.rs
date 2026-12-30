//! Navigate planets, inspect details and change layout without any host permissions.
use silex_sdk::{
    Context, Result, interactive,
    view::{
        Action, Change, Detail, Event, Field, FieldEntry, FieldValue, Form, Grid, Input, Item,
        List, Section, View,
    },
};
use std::cell::Cell;

const PLANETS: [(&str, &str); 2] = [("mercury", "Mercury"), ("venus", "Venus")];

#[derive(Clone, Copy)]
enum Page {
    Browse,
    Detail,
    Layout(bool),
}

thread_local! {
    static SELECTED: Cell<usize> = const { Cell::new(0) };
    static PAGE: Cell<Page> = const { Cell::new(Page::Browse) };
    static GRID: Cell<bool> = const { Cell::new(false) };
}

fn init(_: &Context) -> Result {
    SELECTED.set(0);
    PAGE.set(Page::Browse);
    GRID.set(false);
    Ok(())
}

fn update(event: Event<'_>) -> Result<Change> {
    match (PAGE.get(), event) {
        (Page::Browse, Event::Select(item_id)) => {
            let Some(index) = PLANETS.iter().position(|&(id, _)| id == item_id) else {
                return Ok(Change::Unchanged);
            };
            SELECTED.set(index);
        }
        (
            Page::Browse,
            Event::Action {
                id: "inspect",
                item_id,
            },
        ) => {
            let Some(index) = PLANETS.iter().position(|&(id, _)| id == item_id) else {
                return Ok(Change::Unchanged);
            };
            SELECTED.set(index);
            PAGE.set(Page::Detail);
        }
        (Page::Browse, Event::Action { id: "layout", .. }) => PAGE.set(Page::Layout(GRID.get())),
        (
            Page::Layout(_),
            Event::FieldChange(FieldEntry {
                id: "grid",
                value: FieldValue::Check(value),
            }),
        ) => PAGE.set(Page::Layout(value)),
        (Page::Layout(_), Event::Submit(fields)) => {
            let [
                FieldEntry {
                    id: "grid",
                    value: FieldValue::Check(value),
                },
            ] = fields.as_slice()
            else {
                return Ok(Change::Unchanged);
            };
            GRID.set(*value);
            PAGE.set(Page::Browse);
        }
        (_, Event::Back) => PAGE.set(Page::Browse),
        _ => return Ok(Change::Unchanged),
    }
    Ok(Change::Redraw)
}

fn render() -> Result<View> {
    let (id, title) = PLANETS[SELECTED.get()];
    match PAGE.get() {
        Page::Layout(value) => {
            return Ok(View::Form(Form {
                title: "Layout".into(),
                fields: vec![Field {
                    id: "grid".into(),
                    label: "Use a grid".into(),
                    input: Input::Checkbox(value),
                    error: String::new(),
                }],
                submit_label: "Apply".into(),
                can_go_back: true,
                ..Default::default()
            }));
        }
        Page::Detail => {
            return Ok(View::Detail(Detail {
                title: title.into(),
                markdown: format!("**{title}** is a rocky planet."),
                metadata: vec![("Orbit".into(), (SELECTED.get() + 1).to_string())],
                can_go_back: true,
                ..Default::default()
            }));
        }
        Page::Browse => {}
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
    let actions = vec![Action {
        id: "layout".into(),
        title: "Layout".into(),
        ..Default::default()
    }];
    if GRID.get() {
        return Ok(View::Grid(Grid {
            columns: Some(2),
            selected: Some(id.into()),
            host_filter: true,
            items,
            actions,
            ..Default::default()
        }));
    }
    Ok(View::List(List {
        placeholder: "Search planets".into(),
        selected: Some(id.into()),
        host_filter: true,
        sections: vec![Section {
            title: "Inner planets".into(),
            items,
        }],
        actions,
        ..Default::default()
    }))
}

interactive!(init, update, render);
