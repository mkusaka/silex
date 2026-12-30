# Rust guest services

The [guest SDK](../sdk/README.md) implements schema 2, ABI 1 with no
external crates. The generated Rust template includes this module.
The original `instant!(run)` form ignores updates. Use
`instant!(run, on_http = receive)` for a guest with a callback of type
`fn(http::Event<'_>) -> silex_sdk::Result`.

## Initialization

The desktop captures the panel appearance and reduced motion preference
when a worker starts. The environment uses the ABI platform string and
a light or dark theme. The optional reduced motion flag is emitted only
when enabled. The CLI uses dark and normal motion by default. No system
selection or personal account information is read for these fields.

To test a selected-text command offline, declare `selection = true` under
`[capabilities]` in a trusted guest manifest. Send a UTF-8 fixture explicitly.

```sh
printf '%s' 'two words' | silex plugin run --selection-stdin DIR NAME
```

The host checks the command and capability before consuming standard input.
An empty stream omits `sel`. All other text, including newlines, is preserved.
The encoded initialization frame must fit in 4 MiB. Inline providers,
widgets and the control interface cannot opt in through this flag. The
guest can display the supplied text in its output. Use synthetic samples.
A normal invocation never reads selection text from the OS.

With `interactive!(update, render)` the SDK converts initialization into
one Launch event with the trigger, optional selection and launch time.
Use `interactive!(init, update, render)` to inspect the full environment
via `context.decode()?` in the initializer. The explicit initializer
suppresses the synthetic Launch. The [timer guest](../sdk/examples/timer.rs)
and [choices guest](../sdk/examples/choices.rs) exercise the two forms.

## Interactive views

The [choices example](../sdk/examples/choices.rs) exports a list, grid,
form and detail view through `interactive!(init, update, render)`. Its
[manifest](../sdk/choices/switchblade.toml) declares a view command
with no host permissions.

| Callback | Contract |
| --- | --- |
| `init(&Context) -> Result` | Initialize guest state. Use `context.trigger()?` to distinguish a command, widget or inline invocation |
| `update(view::Event<'_>) -> Result<view::Change>` | Handle input, lifecycle updates, timers and host responses. Return `Redraw` when the view changes |
| `render() -> Result<view::View>` | Return a list, grid, form, detail, inline result, widget card or empty view. Host service calls are disabled during rendering |

The SDK decodes all event and trigger tags in the v0.1.3 codec. A
decoder test shows that a guest can handle a frame when it arrives.
It does not establish that every host produces that frame. For example,
the SDK recognizes scheduled, alarm and notification triggers, while
the Silex manifest loader launches commands, inline providers and widgets.

Use `View::Widget(WidgetCard { .. })` for a root widget. A loading
card shows “Loading…” even if its previous value remains in the frame.
An error takes precedence over a value and its detail. With no value,
the detail stands alone. An empty card title falls back to the widget
title and then the plugin title. Icons must match the local catalog.
Unknown names fall back to the manifest icon or the extension tile.
The desktop draws a subset of catalog symbols and uses a generic tile
for the others. A nonempty command opens that plugin command with
the card argument when the user clicks the card.

A list contains sections of rows with stable IDs. Host filtering matches
the entire trimmed query as a case-insensitive substring of the title,
subtitle or one keyword. Accessory and section labels are display-only.
A nonempty row completion lets Tab replace the query in a list.
With guest filtering, a query event includes the text and its composition
flag. Avoid treating an unfinished composition as a submitted command.

The host routes an action by ID and item ID. A view-level action can
have an empty item ID. Silex displays the `shortcut` string as a hint.
Enter activates the first non-destructive action for the selected row.
An explicit `confirm` prompt or a destructive action requires confirmation
before delivery. A shortcut label does not register a global shortcut.

Use `Grid` to arrange items in two to eight columns. The default is five.
The example's Layout action opens a `Form` with a “Use a grid” checkbox.
Back discards the edit. Apply switches layouts and retains the selected
planet for the current session.

Each form accepts up to 64 fields with unique IDs. Build a `Field` with
`Input::Text`, `TextArea`, `Checkbox` or `Dropdown`. Dropdowns hold up to
64 (value, label) pairs with distinct values. Handle `Event::FieldChange`
for a single edit and `Event::Submit` for the ordered set of entries.
Each `FieldEntry` pairs a field ID with a `FieldValue` of type `Text`,
`Choice` or `Check`. Text and choice values borrow the event buffer.
Copy any value needed by the next render. The SDK omits secret fields.

The SDK rejects missing, ambiguous or control-character IDs. A list, grid or
inline view may contain up to 128 rows and each action collection may
contain up to 64 entries. A detail view supports Markdown, label/value
metadata, bottom pinning, Back and view-level actions. The encoder
bounds output at 4 MiB and preserves UTF-8 byte lengths.

## Request and approval

The [stream example](../sdk/examples/stream.rs) queues a streaming
HTTPS GET by default. The `buffered` command argument first queues and
cancels an obsolete request, then requests a buffered response with two
query values for the same name. Its reserved domain is a fixture.
No live service is required to test it.
The corresponding manifest capabilities are

```toml
[capabilities]
http = ["example.invalid"]
notify = true
```

`http::get_stream` asks the host to review the URL. The returned `u64`
identifies a pending request. The host checks the manifest, enforces
the [network restrictions](plugin.md#permission-boundaries) and requires
approval before fetching. An immediate refusal returns an SDK error.
A later refusal arrives as a terminal event. Keep private data out of
URLs, notifications and diagnostics.

Use `http::get` to receive the full response body in the final event.
`get_with` and `get_stream_with` accept `http::GetOptions` with ordered
query pairs and an optional timeout override. Pass unescaped names and
values. The host appends them to the URL before review and bounds the
timeout to 1–10,000 ms. The guest allows at most 32 pairs and 4,096
bytes of encoded request data. The host also checks the expanded URL
against its 2,048-byte limit. Use `http::cancel(id)` to remove pending
work and clear the guest's tracking state. Cancelling a finished or
unknown request in a session with HTTP review enabled has no effect.

## Event handling

Match the request ID before updating state. A callback borrows its data
for a single invocation. Store only what the next invocation needs.

| Wire tag | Rust event | Handling |
| --- | --- | --- |
| `hhead` | `Event::Head` | Read the status and optional headers. A status can indicate an HTTP error. |
| `chunk` | `Event::Chunk` | Consume binary data in order. A UTF-8 character can cross a chunk boundary. |
| `hdone` | `Event::Done` | Match `Ok(Response)` or `Err(Failure)`. Clear the pending ID and discard incomplete output on failure. |

A successful streamed response reports `streamed = true`. The body was
delivered in earlier chunks. The decoder also handles a buffered response
with a body and no preceding chunks. An error may occur before any
headers or after some bytes have arrived. The example counts bytes
only for 2xx completions.

`http::decode` accepts definite-length CBOR and borrows text and binary
slices from the input. It returns `Ok(None)` for other event tags.
The guest limits chunks to 32 KiB, buffered bodies to 4 MiB and header
lists to 256 entries. It rejects duplicate keys, truncated fields,
oversized frames and an ambiguous terminal event with both success and
failure fields. Return `Ok(())` after handling a host-reported failure.
Returning a guest error aborts the update.

## Approved local storage

Declare `store = true` under `[capabilities]`. The host still requires
approval for the installed plugin. The package scope and grant lifetime
are described in [permission boundaries](plugin.md#permission-boundaries).
Use the store for ordinary application data. Keep credentials out of it.

| Rust operation | Result |
| --- | --- |
| `store::get(key)` | An optional byte vector, preserving the distinction between absent and empty |
| `store::get_text(key)` | An optional string with replacement characters for invalid UTF-8 |
| `store::set(key, bytes)`, `set_text(key, text)`, `delete(key)` | The revision after one edit |
| `store::commit(ops, expect_rev)` | The revision after an atomic batch |
| `store::scan(prefix, after, limit)` | Matching keys and values in order, strictly after the supplied cursor |
| `store::clear_prefix(prefix)` | The revision after clearing matching entries. An empty prefix clears the entire store |
| `store::usage()` | Used bytes and byte limit for the current plugin |

Use the last successful write's revision to guard related changes.
This example stores a present empty value and removes a separate key
in a single commit.

```rust
use silex_sdk::{Result, store::{self, Mutation}};

fn update(previous: u64) -> Result<u64> {
    store::commit(&[
        Mutation { key: "draft/current", value: Some(b"") },
        Mutation { key: "draft/previous", value: None },
    ], Some(previous))
}
```

On `Error::Host(FailureKind::Conflict)`, reload the relevant entries
before deciding whether to submit another batch. Passing `None` for
the expected revision skips that check. Silex caps one scan at 512
entries. To continue, pass the last returned key as the next cursor.
The guest enforces the host's 1,024-byte mutation key limit and 4 MiB
transfer limit before submitting a batch.

The [store example](../sdk/examples/store.rs) reads one synthetic
marker. An empty store can be initialized again after reset. The guest
commits an empty batch to obtain a revision, checks that the store is
still empty and conditions its write on that revision. A concurrent
update prevents the write. Later launches read the marker without
rewriting it. A denied guest reports
that storage is unavailable. The [manifest](../sdk/store/switchblade.toml)
requests storage and notifications.

## Suspending a desktop session

When a resident plugin panel observes a hide request, it clears its
clipboard draft, form view and pending confirmation. The worker serializes
Suspend after the current turn. A suspended guest rejects normal input.
Showing the panel again requests one Resume and a fresh view. Pending
timers remain attached to the same guest. No hidden frame forwards new
effects to the user. The host clears the guest's clipboard snapshot on
Suspend. Guests remain responsible for any copies in their own memory.

When the panel releases its worker, the worker discards queued input.
A running guest receives Suspend before retirement. A suspended or stopped
guest does not receive a second cleanup turn. The host enforces the normal
update budget and existing storage permissions. Retirement discards pending
requests and timers, clears linear memory and rejects subsequent events.
Opening a different command creates a fresh instance.

## Timers and cooperative work

The [timer example](../sdk/examples/timer.rs) starts with a 250 ms
one-shot timer. Only a Tick with the requested ID starts the repeating
timer. After two matching ticks it cancels that timer, yields and waits
for Continue before showing the final result. Elapsed time is measured
from the host monotonic clock. Silex uses a process-wide monotonic origin
shared across guest sessions. Initialization and each update sample the
wall and monotonic clocks once. Clock reads and timer scheduling in the
same turn use that snapshot. The guest samples the remaining fuel at
each transition. It never blocks the event loop to wait for a deadline.

The [host test](../src/plugin/sdk_choices.rs) drives the compiled module
through those transitions by advancing deadlines. It checks that cancelling
the repeating timer leaves only the continuation, and that no wakeup is
pending once the continuation finishes. The test does not measure
the accuracy of a system clock or wakeups after the device sleeps.

## Host randomness

`silex_sdk::random::bytes(count)` requests exactly `count` bytes from
the host using ABI operation 61. Silex uses the operating system through
`getrandom`. There is no guest-side fallback. A zero-byte request
returns an empty vector without consulting the entropy provider.
The limit is `random::MAX_BYTES` (4,096 bytes) per request. The SDK
rejects larger requests before crossing the ABI. The host returns
`InvalidInput` for the same oversized call from a raw guest. Incorrect
reply lengths and non-binary values fail the transfer. The SDK tests
use synthetic buffers and check lengths without printing their contents.

## Remaining differences from v0.1.3

The comparison uses the pinned plugin types, host-call and view codecs,
guest adapter and dispatch code. The Rust SDK recognizes the reference
event tags and all seven view kinds. The following differences matter
when porting a guest.

| Area | Silex behavior |
| --- | --- |
| Initialization | Launches support commands, inline providers and widgets. The SDK decodes schedule, alarm and notification triggers but the launcher does not start plugins for them. Explicit CLI selections are available. Automatic OS selection and a per-plugin settings feed are absent. |
| Updates | The decoder understands composition, poll refresh and settings changes. The host sends plain query events and manual refreshes. Root widget refreshes create a new instance. Unknown event tags are ignored by the SDK. |
| Views | Lists and grids support 128 items, 64 actions per collection and text-only empty states. Grids support two through eight columns. Action shortcut labels are hints. Local symbol rendering covers a subset of the icon catalog. |
| HTTP | The desktop supports reviewed HTTPS GET requests. Arbitrary methods, request bodies, custom headers and host-injected secrets are unavailable. Response headers are not forwarded. Root providers and the CLI stay offline. |
| Clipboard and shell | The SDK supports plain text. The host accepts explicitly shared text and previews copy, paste, web links and panel closure for review. HTML, concealed clipboard items, automatic expiration and custom URL schemes are unavailable. |
| Secrets | No secret storage service is exposed. The SDK omits secret form controls. The host disables submission of forms containing a secret field. |

See the [host permission boundaries](plugin.md#permission-boundaries)
for per-session grants and transport limits.

## Verification

Use the local Ohm toolchain from the repository root. The guest tests
use synthetic CBOR frames, including binary chunks and quota failures.

```sh
cargo test --locked --manifest-path sdk/Cargo.toml --lib
cargo build --locked --manifest-path sdk/Cargo.toml --target wasm32-unknown-unknown --release --examples
```

The five examples build as separate modules. Each exports its own ABI
functions. Building them makes no HTTP requests.

After building the examples in the default SDK target directory, run
the host tests from the repository root.

```sh
cargo test --locked --lib plugin::sdk_choices::sdk_choices_round_trip -- --ignored --exact
cargo test --locked --lib plugin::sdk_choices::sdk_timer_round_trip -- --ignored --exact
cargo test --locked --lib plugin::sdk_store::sdk_store_round_trip -- --ignored --exact
cargo test --locked --lib plugin::tests::sdk_stream_round_trip -- --ignored --exact
```

### Local verification scope

| Check | Observed result | Scope |
| --- | --- | --- |
| SDK unit tests | 31 passed | Synthetic ABI frames, rejected inputs, view status and encoding, launch dispatch, HTTP, clipboard, links, logs and random byte limits |
| SDK Clippy | Passed with warnings denied | All SDK targets |
| Release build | Five modules built | Smoke, stream, store, choices and timer for `wasm32-unknown-unknown` |
| Switchblade v0.1.3 validator | Both accepted | Fresh timer and choices modules, covering implicit and explicit initialization |
| Standalone Silex tests | 35 passed, none skipped | 34 plugin host tests plus one extracted widget label test |

The standalone run compiled the plugin host and its submodules with
Ohm and mold. It reused cached Silex library helpers and exercised the
current installation and removal code in isolated temporary homes.
It covered selection, Back, cancelling a form edit, switching to a grid,
timer cancellation and continuation, storage denial, grant, revocation,
reset and restoration. The four compiled SDK guests were choices, timer,
store and stream. The HTTP test cancelled a superseded request, checked
the expanded URL and replayed binary responses in both modes.
The upstream fixture test used coin-flip, UUID, Hacker News and GitHub
without contacting live services.

The host returned a typed error for a request over 4,096 random bytes
and then accepted a zero-byte request in the same session. The test
did not sample entropy. That snapshot also covered Suspend, Resume,
stale paste receipts, environment
defaults, the reduced motion flag, one-use trap history, widget icon
fallbacks and loading or error text replacing stale widget data. The
standalone results do not measure desktop rendering, native clipboard
delivery or the full application build.

## Paste receipts

The desktop requires a user to choose delayed paste on a complete
plain-text preview. Only a positive response from the native adapter
produces a successful PasteDone event. Cancelling, replacing or rejecting
the request reports denial while the session is active. Copying manually
never reports a successful paste. The panel waits for the receipt before
issuing another guest command. Receipt IDs are single-use and scoped to
the guest and its current view. Closing the session drops the receiver.

The tests drive synthetic receipt channels, inspect the encoded events
and reject stale replies. Native application support depends on the
[clipboard adapter](clipboard.md).

### Failure context on a foreground retry

When a foreground guest traps inside `plugin_init`, `plugin_update` or
`plugin_view`, the next launch from the same panel can inspect
`context.decode()?.last_trap`. The host sends the failing stage (`init`, `update` or
`view`), fuel consumed by that call and Unix time in milliseconds. A retry
must match the installation directory, lifecycle generation and build
fingerprint. This single-use record lives in memory. The guest never receives
the path, arguments of the previous invocation, raw errors or clipboard data.
A different foreground launch discards the record. Isolated root panels and
the CLI have no shared failure history. Host validation errors and normal
guest return codes do not count as WebAssembly traps.
