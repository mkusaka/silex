//! Save a single marker on first approved use. Never overwrite existing data.
use silex_sdk::{Context, Error, FailureKind, Result, instant, store, toast};

fn remember() -> Result<&'static str> {
    match store::get("marker")?.as_deref() {
        Some(b"ready") => Ok("Storage restored"),
        Some(_) => Ok("Existing value preserved"),
        None => {
            if store::usage()?.0 != 0 {
                return Ok("Existing store preserved");
            }
            // A reset clears keys but leaves the revision counter intact.
            // An empty batch returns a fresh revision without touching keys.
            let revision = store::commit(&[], None)?;
            if store::usage()?.0 != 0 {
                return Ok("Existing store preserved");
            }
            let create = store::Mutation {
                key: "marker",
                value: Some(b"ready"),
            };
            store::commit(&[create], Some(revision))?;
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
