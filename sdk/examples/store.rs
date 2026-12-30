//! Save a single marker on first approved use. Never overwrite existing data.
use silex_sdk::{Context, Error, FailureKind, Result, instant, store, toast};

fn remember() -> Result<&'static str> {
    match store::get("marker")?.as_deref() {
        Some(b"ready") => Ok("Storage restored"),
        Some(_) => Ok("Existing value preserved"),
        None => {
            let create = store::Mutation {
                key: "marker",
                value: Some(b"ready"),
            };
            store::commit(&[create], Some(0))?;
            Ok("Storage saved")
        }
    }
}

fn run(_: &Context) -> Result {
    match remember() {
        Ok(message) => toast(message),
        Err(Error::Host(FailureKind::Denied)) => toast("Storage unavailable"),
        Err(Error::Host(FailureKind::Conflict)) => toast("Existing store preserved"),
        Err(other) => Err(other),
    }
}

instant!(run);
