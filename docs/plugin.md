# Local WebAssembly host

The baseline is the [Switchblade v0.1.3 ABI](https://github.com/anomalyco/switchblade/blob/v0.1.3/docs/PLUGINS.md). The host uses the wasmi interpreter with per-stage fuel, memory limits and a linker restricted to four env imports. The [guest SDK](../sdk/README.md) supplies a Rust smoke command.

- `silex plugin validate DIR` compiles the local binary, checks import and export signatures and the initial memory declaration, and reports a summary. Validation never starts the guest.
- `silex plugin run DIR NAME [ARG]` opens a fresh instance, runs initialization and renders one view. Inline commands additionally receive a query event. JSON contains fuel counters, the view kind and sanitized previews.

The loader accepts a local `switchblade.toml` and a sibling binary. Limits include 1 MiB for the manifest, 16 MiB for the binary, 16–64 MiB of linear memory, one table of at most 65,536 elements, 4 MiB per payload, and a cumulative host transfer budget. Events receive five million interpreter fuel units and the view receives two million. Fuel measurements are engine specific. Host operations during initialization of the module, constructors, ABI negotiation or view generation trap. The host clears exported memory after the command or a subsequent trap. A failing start drops the incomplete instance.

This is an offline preview host. It supplies random bytes and previews plain text copy and toast requests when declared. It never applies OS effects, reads the clipboard, grants file access, sends network traffic or supplies secrets. Other operations receive a denied response. Full widget and list rendering, interactive sessions, permission enrollment, network requests and persistent stores remain outside this implementation. The validator checks the execution subset of the schema. A successful validation does not establish compatibility with every upstream capability.

Focused tests cover the four imports and CBOR view, denied notification permission, memory growth, fuel exhaustion, payload size, incorrect exports and view purity. Use trusted local samples while the interpreter integration is being tested.
