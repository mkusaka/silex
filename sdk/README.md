# Silex guest SDK

A dependency-free Rust guest SDK for schema 2, ABI 1 instant and interactive commands. The guest shares its manifest and binary format with Switchblade. Native Rust tests cover the wire format. Actual host imports require the WebAssembly target.

```rust
use silex_sdk::{Context, Result, copy, instant, toast};

fn run(_: &Context) -> Result {
    copy("Silex")?;
    toast("Hello from Rust")
}

instant!(run);
```

The `instant!` macro exports the ABI version, init, update and view functions once per module. A command receives its initialization context as raw CBOR. The SDK supports plain text clipboard writes, toast notifications and info-level diagnostics. The copy and toast requests need the corresponding manifest permissions. It emits an unchanged status on update and an empty view. Command errors return a zero initialization handle.

## Interactive views

The [choices example](examples/choices.rs) renders a sectioned list,
handles selection and Enter, opens a detail view and restores the
selected row on Back. Open Layout to switch to a two-column grid
using a checkbox form. The guest uses `interactive!(init, update, render)`
and requests no capabilities. See the [view API](../docs/plugin-sdk.md#interactive-views)
for the callback types and action handling.

### Initialization and updates

Use `context.trigger()?` to inspect just the trigger or
`context.decode()?` for the complete initialization record. The latter
borrows plugin identity, settings, selection, environment and any prior
trap from the input frame. Clone only what later callbacks need.
The decoder accepts up to 4,096 settings in wire order.

The SDK recognizes all ABI 1 event tags, including `Launch`,
`SettingsChanged`, `PasteDone`, `Suspend` and `Resume`. Hosts decide
which updates to send. Use `interactive!(update, render)` to receive one
initial `Launch` with the trigger, optional selection and launch timestamp.
Use `interactive!(init, update, render)` to receive the full context in
`init` without a synthetic launch. A completed paste carries a request
ID and either success or a
typed failure. A request to paste does not imply that a host will
deliver completion. The `is_user_gesture()` helper recognizes command
launches, actions, submissions and manual refreshes. It grants no
permissions.

For a widget trigger, render `View::Widget(WidgetCard { .. })` with a
title, optional value, multiline detail and a command to open on
activation. The guest can also report loading or an error. Declaring
a widget in a manifest does not grant access to the root view.

## Scheduled work

The [timer example](examples/timer.rs) schedules one delay with
`timer::after`, counts two ticks with `timer::every`, cancels the
repeating timer and finishes on `Event::Continue`. It reads
`timer::now()?.mono_ms` for elapsed time. Use the signed `now_ms`
field for wall time.

Each `Event::Tick` carries a `TimerId`, both clocks and the elapsed
milliseconds since the previous tick or registration. Silex accepts
64 simultaneous timers per session and applies a 16 ms minimum delay.
Slow callbacks can miss intervals. Use `budget::remaining()` to check
the current turn's fuel. After calling `budget::yield_now()`, return
from the callback so the host can deliver the continuation. Keep
all host calls out of the render callback.

Call `random::bytes(count)` during initialization or updates to request
up to 4,096 bytes from the host entropy provider. The SDK checks the
reply length. It never substitutes a local generator on failure.

After building the examples, run the host test from the repository root.

```sh
cargo test --locked --lib plugin::sdk_choices::sdk_timer_round_trip -- --ignored --exact
```

## HTTP callbacks

A guest can call `http::get_stream` to queue an HTTPS GET for review. Use
`instant!(run, on_http = receive)` to receive typed response events.
For a buffered GET, use `http::get`. Both modes also support ordered
query pairs and a timeout via `GetOptions`. Call `http::cancel(id)` to
retire a request when a new query replaces it.
The [stream example](examples/stream.rs) counts bytes without retaining
the body. See the [guest protocol notes](../docs/plugin-sdk.md) for
permissions, event order, limits and test commands.

## Local storage

The [store example](examples/store.rs) saves one sample marker.
The `store` module exposes the plugin-scoped key-value store. It requires
a manifest declaration and an explicit grant. See the [guest storage
notes](../docs/plugin-sdk.md#approved-local-storage) for atomic edits,
revision conflicts and prefix scans.

## Clipboard, links and logs

Use `clipboard::read_text(max_bytes)` to read UTF-8 text shared with the
guest. Silex requires the user to provide the input explicitly. The
helper rejects concealed data. `clipboard::copy(text)` and
`clipboard::paste(text)` request plain-text previews. Only a matching
`Event::PasteDone` receipt confirms a paste.

`shell::open(url)` and `shell::close()` request previews for a web link
and panel closure. The host checks approved schemes. Keep diagnostic
messages short and free of private information when using
`log::write(log::Level::Info, message)` or the `log_info` shortcut.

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

Only the guest ABI module calls imports via unsafe blocks. Each transfer borrows an initialized buffer for the duration of a synchronous call and verifies the returned length. The guest assumes the ABI host follows that contract. Invoke either `instant!` or `interactive!` once per module to keep exported symbol names unique.

The smoke guest calls `log_info` after both requests. A one-shot Silex preview keeps diagnostics in memory. A manually launched installed guest can persist a [redacted snapshot](../docs/plugin.md#permission-boundaries). Keep private data out of messages.

## Reference registration

On Linux with a built reference launcher, set `SWITCHBLADE_BIN` to its executable. Run these checks from the repository root with Python 3.11 or newer. They use disposable profiles and do not start a desktop.

```sh
python3 tools/reference_sdk.py "$SWITCHBLADE_BIN" sdk/smoke/plugin.wasm --validate-only
python3 tools/reference_sdk.py "$SWITCHBLADE_BIN" examples/hello/plugin.wasm \
  --template examples/hello --validate-only
```

The second command uses the [generated guest](../docs/extensions.md#create-a-rust-plugin) after its WebAssembly build. The template checker expects the generated `hello` command. It checks manifest validation, installation and command registration. It never executes the guest.

For the SDK smoke guest only, omit `--validate-only` on Linux with Xvfb installed to run the command inside the reference launcher and check its completion marker.
