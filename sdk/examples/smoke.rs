use silex_sdk::{Context, Result, copy, instant, toast};

fn run(ctx: &Context) -> Result {
    if ctx.bytes().is_empty() {
        return Err(silex_sdk::Error::Transfer);
    }
    copy("Silex")?;
    toast("Hello from Rust")?;
    // Some preview hosts deny logging. The reference host records this after both effects.
    let _ = silex_sdk::log_info("Silex SDK smoke completed");
    Ok(())
}
instant!(run);
