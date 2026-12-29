# Silex guest SDK

A dependency-free Rust guest for schema 2, ABI 1 instant commands. The guest shares its manifest and binary format with Switchblade. Native Rust tests cover the wire format. Actual host imports require the WebAssembly target.

```rust
use silex_sdk::{Context, Result, copy, instant, toast};

fn run(_: &Context) -> Result {
    copy("Silex")?;
    toast("Hello from Rust")
}

instant!(run);
```

The macro exports the ABI version, init, update and view functions once per module. A command receives its initialization context as raw CBOR. The SDK currently supports plain text clipboard writes and toast notifications. It emits an unchanged status on update and an empty view. Command errors return a zero initialization handle.

## Smoke check

From the repository root, use the local Ohm distribution with its WASM standard library installed. CI uses Cargo. With a nondefault target directory, adjust the copy source accordingly.

```sh
cargo test --locked --manifest-path sdk/Cargo.toml --lib
cargo build --locked --manifest-path sdk/Cargo.toml --target wasm32-unknown-unknown --example smoke --release
cp sdk/target/wasm32-unknown-unknown/release/examples/smoke.wasm sdk/smoke/plugin.wasm
cargo run --locked --no-default-features -- plugin validate sdk/smoke
cargo run --locked --no-default-features -- plugin run sdk/smoke hello
```

The host should report a `none` view and two previews containing `Silex` and `Hello from Rust`. Silex previews these actions in JSON. A full Switchblade host may apply them to the real clipboard and notification center once the permissions are approved.

## Safety boundary

Only the guest ABI module calls imports via unsafe blocks. Each transfer borrows an initialized buffer for the duration of a synchronous call and verifies the returned length. The guest assumes the ABI host follows that contract. Use a single invocation of `instant!` to keep exported symbol names unique.

The smoke guest also calls `log_info` after both requests. Silex keeps bounded diagnostics in memory for the current session. On Linux with Xvfb and a built reference launcher, run `python3 tools/reference_sdk.py PATH_TO_SWITCHBLADE PATH_TO_SMOKE_WASM` to verify completion via the upstream plugin log in a disposable profile. Use `--validate-only` to check registration without launching a desktop.
