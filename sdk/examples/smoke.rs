use silex_sdk::{Context, Result, copy, instant, toast};

fn run(ctx: &Context) -> Result {
    if ctx.bytes().is_empty() {
        return Err(silex_sdk::Error::Transfer);
    }
    copy("Silex")?;
    toast("Hello from Rust")
}
instant!(run);
