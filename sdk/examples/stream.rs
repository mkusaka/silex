//! Offline replay example. The reserved domain has no live service.
use silex_sdk::{
    Context, Result,
    http::{self, Event},
    instant, toast,
    view::Trigger,
};
use std::cell::Cell;

thread_local! {
    static PENDING: Cell<Option<u64>> = const { Cell::new(None) };
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

fn run(context: &Context) -> Result {
    let id = match context.trigger()? {
        Some(Trigger::Command {
            arg: "buffered", ..
        }) => {
            let superseded = http::get("https://example.invalid/old")?;
            http::cancel(superseded)?;
            http::get_with(
                "https://example.invalid/fixture",
                http::GetOptions {
                    query: &[("topic", "one two"), ("topic", "三")],
                    timeout_ms: 1250,
                },
            )?
        }
        _ => http::get_stream("https://example.invalid/fixture")?,
    };
    COUNT.set(0);
    PENDING.set(Some(id));
    Ok(())
}

fn receive(event: Event<'_>) -> Result {
    match event {
        Event::Chunk { id, bytes } if PENDING.get() == Some(id) => {
            COUNT.set(COUNT.get().saturating_add(bytes.len()));
        }
        Event::Done { id, result } if PENDING.get() == Some(id) => {
            PENDING.set(None);
            match result {
                Ok(response) if (200..300).contains(&response.status) => {
                    let count = if response.streamed {
                        COUNT.get()
                    } else {
                        response.body.len()
                    };
                    toast(&format!("Received {count} bytes"))?
                }
                _ => toast("Request incomplete")?,
            }
        }
        _ => {}
    }
    Ok(())
}

instant!(run, on_http = receive);
