//! Run a small sequence of scheduled turns without sleeping inside the guest.
use silex_sdk::{
    Context, Result, budget, interactive,
    timer::{self, TimerId},
    view::{Change, Detail, Event, View},
};
use std::cell::Cell;

#[derive(Clone, Copy)]
enum Stage {
    Waiting(TimerId),
    Counting(TimerId, u8),
    Yielded,
    Done,
}

thread_local! {
    static STAGE: Cell<Stage> = const { Cell::new(Stage::Done) };
    static START: Cell<u64> = const { Cell::new(0) };
    static ELAPSED: Cell<u64> = const { Cell::new(0) };
    static FUEL: Cell<u64> = const { Cell::new(0) };
}

fn init(_: &Context) -> Result {
    START.set(timer::now()?.mono_ms);
    ELAPSED.set(0);
    FUEL.set(budget::remaining()?);
    STAGE.set(Stage::Waiting(timer::after(250)?));
    Ok(())
}

fn update(event: Event<'_>) -> Result<Change> {
    let next = match (STAGE.get(), event) {
        (Stage::Waiting(expected), Event::Tick { id, .. }) if id == expected => {
            Stage::Counting(timer::every(250)?, 0)
        }
        (Stage::Counting(expected, count), Event::Tick { id, mono_ms, .. }) if id == expected => {
            ELAPSED.set(mono_ms.saturating_sub(START.get()));
            if count == 0 {
                Stage::Counting(id, 1)
            } else {
                timer::cancel(id)?;
                budget::yield_now()?;
                Stage::Yielded
            }
        }
        (Stage::Yielded, Event::Continue) => Stage::Done,
        _ => return Ok(Change::Unchanged),
    };
    FUEL.set(budget::remaining()?);
    STAGE.set(next);
    Ok(Change::Redraw)
}

fn render() -> Result<View> {
    let title = match STAGE.get() {
        Stage::Waiting(_) => "Waiting",
        Stage::Counting(_, 0) => "Counting",
        Stage::Counting(_, _) => "First tick",
        Stage::Yielded => "Resuming",
        Stage::Done => "Finished",
    };
    Ok(View::Detail(Detail {
        title: title.into(),
        markdown: format!("Elapsed time: {} ms", ELAPSED.get()),
        metadata: vec![("Remaining fuel".into(), FUEL.get().to_string())],
        ..Default::default()
    }))
}
interactive!(init, update, render);
