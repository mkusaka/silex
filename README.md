# Silex

A native Rust launcher targeting [Switchblade v0.1.3](https://github.com/anomalyco/switchblade/tree/v0.1.3) compatibility. In development.

Reference commit: `879c5aacf2e1ba1237c913aee35e36ca29a96b40`.

Use [Ohm](https://github.com/astral-experiments/ohm-rust) locally and upstream Cargo in CI. Linux builds use mold. Never use personal clipboard data or live profiles in tests.

## Run

Use the Cargo executable shipped with Ohm for local commands. Install mold on Linux.
The default build opens an egui panel using wgpu. The headless build omits the desktop dependencies.

```sh
cargo run --locked -- --demo
cargo run --locked --no-default-features -- --demo ctl search '72 F to C'
cargo run --locked --no-default-features -- ctl status
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
```

Type to search, navigate with the arrow keys and press Enter to activate.
Ctrl+K or Command+K shows actions. Escape clears a query, returns to the
root or closes the panel. Demo mode uses a synthetic catalog and suppresses
external launches and profile writes. Copy actions still copy to the system clipboard.

## Profile and automation

Set `SILEX_HOME` to a disposable directory for migration tests. The fallback
is `SWITCHBLADE_HOME` when explicitly set, then the user's .silex directory.
Never point a development instance at the only copy of a production profile.

* Add one absolute directory per line in `config/roots.txt` to index files.
* Use `clipboard add Notes` with text on stdin, then `clipboard list`.
* Use `timers start 5m` and `timers list` to track a countdown.
* Use `ext validate DIR` and `ext install DIR` for a local command pack.
* Use `plugin validate DIR` and `plugin run DIR NAME` for a sandboxed guest.
* Use `mcp` for line-delimited JSON-RPC search and status.
* On Unix, pass `--demo --headless-daemon --socket PATH` in a private directory.
  Use `ctl --socket PATH search Safari` and `ctl --socket PATH quit`.
  The local socket transport currently connects Silex clients to Silex only.

## Verification

See [phase criteria](docs/plan.md), [reference inventory](docs/reference.json),
[search](docs/search.md), [offline answers](docs/answers.md),
[clipboard](docs/clipboard.md), [extensions](docs/extensions.md) and
[measurements](docs/performance.md). The port is incomplete. Desktop integration,
data migration and distribution still require platform testing.
