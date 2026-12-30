# Rust guest HTTP events

The [guest SDK](../sdk/README.md) implements schema 2, ABI 1 with no
external crates. The generated Rust template includes this module.
The original `instant!(run)` form ignores updates. Use
`instant!(run, on_http = receive)` for a guest with a callback of type
`fn(http::Event<'_>) -> silex_sdk::Result`.

## Request and approval

The [stream example](../sdk/examples/stream.rs) queues one HTTPS GET
and displays the byte count after a successful response. Its reserved
example domain is a fixture. No live service is required to test it.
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
headers or after some bytes have arrived. The example treats only
streamed 2xx completions as successful.

`http::decode` accepts definite-length CBOR and borrows text and binary
slices from the input. It returns `Ok(None)` for other event tags.
The guest limits chunks to 32 KiB, buffered bodies to 4 MiB and header
lists to 256 entries. It rejects duplicate keys, truncated fields,
oversized frames and an ambiguous terminal event with both success and
failure fields. Return `Ok(())` after handling a host-reported failure.
Returning a guest error aborts the update.

## Verification

Use the local Ohm toolchain from the repository root. The guest tests
use synthetic CBOR frames, including binary chunks and quota failures.

```sh
cargo test --locked --manifest-path sdk/Cargo.toml --lib
cargo build --locked --manifest-path sdk/Cargo.toml --target wasm32-unknown-unknown --release --examples
```

The two examples build as separate modules. Each exports its own ABI
functions. Building them makes no HTTP requests.
