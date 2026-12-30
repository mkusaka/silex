//! Compile-only guest example. The reserved domain has no live service.
use silex_sdk::{
    Context, Result,
    http::{self, Event},
    instant, toast,
};
use std::cell::Cell;

thread_local! {
    static PENDING: Cell<Option<u64>> = const { Cell::new(None) };
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

fn run(_: &Context) -> Result {
    let id = http::get_stream("https://example.invalid/fixture")?;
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
                Ok(response) if response.streamed && (200..300).contains(&response.status) => {
                    toast(&format!("Received {} bytes", COUNT.get()))?
                }
                _ => toast("Request incomplete")?,
            }
        }
        _ => {}
    }
    Ok(())
}

instant!(run, on_http = receive);
