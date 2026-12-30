# Local WebAssembly host

The baseline is the [Switchblade v0.1.3 ABI](https://github.com/anomalyco/switchblade/blob/v0.1.3/docs/PLUGINS.md). The host uses the wasmi interpreter with per-stage fuel, memory limits and a linker restricted to four env imports. The [guest SDK](../sdk/README.md) supplies a Rust smoke command.

- `silex plugin validate DIR` compiles the local binary, checks import and export signatures and the initial memory declaration, and reports a summary. Validation never starts the guest.
- `silex plugin run DIR NAME [ARG]` opens a fresh instance, runs initialization and renders one view. Inline commands additionally receive a query event. JSON contains fuel counters, the view kind, sanitized previews, selected metadata and up to 128 item summaries. Declared widget names are also valid triggers.
- `silex ext install DIR` reviews the requested capabilities and asks for approval before publishing the validated module and manifest. Use `--yes` for a reviewed package in a script. The separate `silex plugin install DIR` command validates and installs directly without an interactive prompt. Both refuse replacement and leave the guest unstarted. See [local pack management](extensions.md#install-and-remove-local-packs).
- Discovery searches `config/extensions/<slug>`, then `config/plugins/<slug>`, then `extensions/<slug>` in the selected profile. Both installers target the first location. `ext remove` archives only that installation. A lower-priority copy can become visible again.
- After restarting the launcher, open an installed command by title or use the Extensions panel. Each activation starts a worker for one guest. Select a row, run its action, search, refresh, go back or request more rows. A host-filtered list or grid looks for the entire trimmed query in a title, subtitle or individual keyword, ignoring case. Inline and widget triggers run on activation. A guest confirmation or destructive flag requires confirmation in the panel. Close session to release the worker.

The loader accepts a local `switchblade.toml` and a sibling binary. Limits include 1 MiB for the manifest, 16 MiB for the binary, 16–64 MiB of linear memory, one table of at most 65,536 elements, 4 MiB per guest payload, and a cumulative host transfer budget. Events receive five million interpreter fuel units and the view receives two million. Fuel measurements are engine specific. Host operations during initialization of the module, constructors, ABI negotiation or view generation trap. The host clears exported memory when the session is dropped or a subsequent event traps. A failing start drops the incomplete instance.

## Permission boundaries

Random bytes and declared plain text copy, paste and toast previews work offline. A separate Copy text click transfers a preview to the system clipboard. For a guest declaring clipboard read, **Provide clipboard input** lets you paste plain text into a field and explicitly share it for one session. On macOS and Windows a complete paste preview from a manually opened session also offers **Copy and paste in 3 seconds**. Switch to the destination before the timer ends. Staying in the launcher cancels forwarding. Filtered, truncated and Root requests do not offer forwarding. Silex never reads the clipboard on a guest's behalf or supplies secrets or unrestricted files. An open request may preview a web URL only if that scheme is declared in the manifest. Review the destination and choose **Open URL in browser** to proceed. A guest close request also requires a click. Guest confirmation text and all previews are untrusted. The one-shot CLI grants no persistent access.

The desktop queues up to 16 credential-free HTTPS GET requests for exact domains and single-label wildcards such as `*.example.org` in the manifest's HTTP list. After approval the host pins a public IPv4 address for that transfer. IPv6-only destinations are unavailable. Each URL including query parameters is shown for review. Only **Send once** authorizes the corresponding curl request. Closing a session cancels work. After system DNS resolution, transfers honor the guest timeout in milliseconds, bounded from one millisecond to ten seconds with a ten-second default, a 4 MiB buffered response body limit and no redirects. The host rejects custom headers, guest bodies, secret injection, literal IP addresses and non-default ports. The host accounts for the three-digit transport status and CBOR envelope separately. A body over the cap returns a quota error without delivering a partial result. The guest can also distinguish a denied request from a network failure. A domain declaration does not imply trust. Review all parameters before sending, especially after sharing clipboard text. The CLI stays offline.

### Streamed responses

A guest may request the `stream` sink. The approval prompt identifies
streaming and displays the URL. The worker reports the final HTTP status
as `hhead`, then forwards binary `chunk` events up to 32 KiB each.
A successful `hdone` carries the status and `st: true` without a second
copy of the body. Interim HTTP responses are skipped. Headers are limited
to 64 KiB in aggregate and their values are not exposed to the guest.

The worker reads through a single-slot channel. It can skip intermediate
repaints when the panel is busy, but delivers chunks to the guest in order.
A guest cancellation removes the request before the next frame. Closing
the session stops the child process. Offline tests exercise a child pipe,
interim status, malformed headers, binary chunks and early cancellation.

An installed pack with `capabilities.store = true` can request local storage. Choose **Allow local storage and restart** in the panel to persist approval for this manifest and binary. The grant in `data/plugin-<slug>.grant` covers all ordinary commands in that pack. It matches the exact manifest and module bytes. A different build requires approval. **Revoke storage and restart** denies subsequent access without deleting previously saved data. Each call checks the grant, locks the slug's store and loads its current snapshot. The ABI supports get, atomic batch commits with optional revision checks, ordered scans, prefix clearing and usage. The host uses the upstream hex-encoded CBOR snapshot format under `data/plugin-<slug>.kv`. Invalid files fail closed. Quotas include 4 MiB of keys and values, 65,536 entries, 512 scan results and 128 store calls per event.

The desktop renders section headings, text grids with up to eight columns, empty and loading states, detail metadata, bottom-pinned detail views and multiline text. A requested list detail pane appears beside rows on panels wider than 480 logical pixels. Keyboard focus scrolls text fields into view. Widgets can open another command in the same plugin on a click. [Detail rendering and local symbol tiles](plugin-details.md) use a restricted heading syntax and a built-in icon catalog. Form fields support text, text areas, checkboxes and dropdowns. Editing sends change events to the guest. Submit sends the complete form. Secret fields cannot be edited and disable submission. An open desktop session services up to 64 one-shot and repeating timers. The minimum delay is 16 ms. Late intervals deliver a single tick with elapsed time capped at one second. Cooperative yields schedule a continuation without blocking input. The clock and remaining interpreter fuel are available during impure stages. The desktop displays up to 128 sanitized diagnostics in the current session. Closing a manually launched installed plugin with diagnostics attempts to replace its private snapshot in `share/plugin-<slug>.log`. The host skips the write when another operation holds the lifecycle lock or the session belongs to a removed installation. Automatic Root integrations and standalone preview runs never persist diagnostics.

Run `silex ext logs <slug>` to read the last snapshot. Only timestamps, severity tags and recognized static diagnostics such as `network timeout` and the SDK smoke completion marker are retained. Other messages become `[redacted]`. The reader applies the same filter to existing files, skips malformed records and ignores symbolic links. Demo mode never reads these files. Do not publish diagnostic snapshots.

## Root search and widgets

Open a trusted inline command or widget from Extensions and choose **Enable in Root**. Approval applies only to that command, manifest and binary. Root grants are separate from ordinary store grants and distinguish widgets from inline providers. **Disable in Root** revokes the selected grant. A newly installed build receives no automatic approval. After ordinary removal and reinstallation, an exact match can reuse a retained grant. Use `ext remove SLUG --purge` while the package is installed to remove its grants, store and logs. Old panels cannot renew those grants. Reopen the plugin before changing permissions.

While Root is visible, up to eight approved inline providers may receive each nonempty search after a 120 ms pause. Text is capped at 4,096 bytes. These instances have no clipboard input, network, or persistent store. Review which plugins receive your searches. Results are capped at five per provider and ten total. Ordinary inline providers receive the shared row budget first. Fallback providers use remaining slots only when regular results are empty. Clearing and retyping a search requests fresh results. Click **Complete** to use a suggested completion. Clicking a result or pressing Enter sends its first non-destructive action to the existing isolated guest. A display-only update stays in Root and keeps the selected item when its ID remains visible. Rows without a non-destructive action do nothing. A custom prompt opens the review panel before dispatch. An action result with previews or requests opens the same panel with the original Root restrictions. Editing the search cancels pending review of an older action. Confirmation prompts still apply and clipboard effects remain previews.

An empty query can show up to three approved widgets. Refresh intervals use the declared seconds, with a minimum of one minute. Silex releases each widget instance after rendering, retaining its last view. A click opens the requested command in the plugin. The ordinary Extensions catalog remains available for manual launch and revocation. Demo mode never executes installed providers.

From the first ordinary result, press Up to select the last inline result.
Use Up and Down to navigate, Tab to accept a completion and Enter to run
the same action as a click. Escape returns to ordinary results. If only
fallback results remain, Enter selects the first one. An updated query
clears selection. During an asynchronous refresh the same provider and
row ID must still be visible to receive the pending action.

Static launch rows remain available for manual activation. Root widgets cannot issue HTTP requests. Secret storage and unrestricted HTTP remain unsupported. A successful validation covers the supported execution subset.

Focused tests cover the four imports and CBOR view, denied notification permission, memory growth, fuel exhaustion, payload size, incorrect exports and view purity. Use trusted local samples while the interpreter integration is being tested.

## Guest interoperability check

A release build of the SDK example compiled to 15,652 bytes with Ohm on Linux. Silex validated the module and returned both previews, a none view, 5,584 initialization fuel units and 3 view units. Switchblade v0.1.3 validated the same directory without warnings, installed the binary in a disposable profile and listed the command as `ext:rust-smoke/hello`. The original local daemon could not bind its control socket. The updated guest additionally attempts an info log after both effects. The Reference SDK workflow builds the pinned upstream launcher and uses `tools/reference_sdk.py` with a disposable profile and Xvfb. The normal headless daemon uses a synthetic extension catalog, so the workflow starts a live launcher on the isolated display. It requires both an exact control response and the guest completion marker. The local `--validate-only` path confirms validation, installation and registration without claiming execution.

## Reference plugin checks

The default wasmi feature set rejected all four Blood-compiled sample modules. Enabling SIMD allowed them to compile without modifying the guest sources. The Paste UUID command initially failed because a queued paste expects a request ID. Returning an ABI request receipt for the preview fixed the launch.

Build the four sample directories using the pinned upstream toolchain and wasm-ld. Set `SILEX_PLUGIN_FIXTURES` to the absolute path of the resulting Switchblade plugins directory. Run the following from Silex.

```sh
cargo test --locked --no-default-features --lib plugin::tests::upstream_samples -- --ignored
```

| Unmodified guest | Trigger | Expected observation |
| --- | --- | --- |
| coin-flip | flip | Heads or Tails copy preview followed by a toast |
| uuid | generate | List containing eight UUID v4 titles |
| uuid | inline with query uuid | One inline result |
| uuid | paste | Paste request preview and toast |
| hackernews | top | List with offline error |
| hackernews | top-story | Widget with offline error |
| github | prs | List with offline error |

The last three checks exercise guest error handling with network and secrets denied. An additional offline check launches the unmodified Hacker News guest, verifies the exact queued HTTPS URL, and delivers a synthetic successful response to render a story. The guest requests the expected discussion link and a panel close, both captured as previews. A subsequent search replaces the previous pending request. The test denies the replacement and verifies the guest error view. The Root widget grant test also verifies its five-minute refresh interval and offline activation target. No live stories or pull requests are fetched.

The same reference test installs the UUID guest in a disposable profile. It verifies selection, copy, regeneration and two different inline queries in retained instances. With storage approved, a fresh instance restores the copied count. Revoking permission hides the count on the next launch. An independent Root grant check runs the genuine UUID inline command in the isolated session, tests its copy preview and rejects further queries after revocation.

The [Reference SDK workflow](../.github/workflows/reference-sdk.yml) builds the Rust smoke guest and the pinned Switchblade host, installs the guest in a disposable profile and runs it on Xvfb. [The Linux run](https://github.com/mkusaka/silex/actions/runs/52577157412) reached the guest completion log after both copy and notification requests. This checks the guest ABI independently from Silex’s interpreter.

### Session keyboard navigation

In a list, Up and Down move one item and Page Up and Page Down move
six items. Tab replaces the query with the selected row's completion
when available. A changed completion filters locally or sends the guest
a query, depending on the view's filter mode.

In a grid, Left and Right move between cards, including while the query
editor has focus. Up and Down stay in the current column. If the last
row lacks that column, Down leaves the selection unchanged. Page keys
do not move the grid selection. Hidden items are excluded from navigation,
completion and action dispatch.

In a form, Tab and Down move to the next editable field. Shift+Tab and Up
move back. Both directions wrap. Left and Right cycle dropdown options.
Return submits the form. Shift+Return adds a newline in a text area.
While the guest handles a change, further edits to a field coalesce.
The panel sends outstanding changes before a queued submission and
cancels that submission if the form contents change.

In a detail view, Up and Down scroll by 18 points. Shift+Up, Shift+Down,
Page Up and Page Down scroll by eight such lines.

Return in a list or grid takes the first non-destructive
action with an ID on the selected item, falling back to the view actions.
A detail view uses the same view-level rule. A custom prompt still needs
confirmation. A guest-filtered list or grid sends committed edits automatically.
While the guest is busy, unsent edits coalesce into one query. Inline commands
retain an explicit Search button and submit on Return.
The panel ignores primary-action key repeats and leaves text composition
and unrelated focused controls alone.

**Couldn't load plugin** identifies a startup failure. **Plugin stopped**
identifies a recorded trap or an interrupted running session. Only fixed
messages cross the worker channel, keeping engine diagnostics and local
paths out of the error panel.

In a running foreground command, Ctrl+R (Cmd+R on macOS) sends a user
refresh event to the active instance.

When a failed foreground command offers **Retry command**, a fresh Return
or Ctrl+R (Cmd+R on macOS) restarts that command without restoring clipboard
input. A held key or the input that brought up the error cannot retry it.

Ctrl+K (Cmd+K on macOS) opens the action menu. It lists the selected
item's actions first, followed by actions for the whole view. Guest shortcut
labels are display hints and do not register key bindings. Action icons
use the local symbol catalog. Missing or unknown icons use a trash can
for destructive actions and a right arrow otherwise. Custom confirmation
prompts retain line breaks. Linux and Windows
use local modifier names. Windows hides hints with the reserved ⌃ modifier.
Type to
filter titles. Escape clears the filter, then dismisses the menu.
Reload Plugin starts a fresh instance. Reset Plugin Data is available
only for an approved storage grant and requires confirmation. It uses
the same lock, revision counter and empty-prefix clear as a guest
request. The storage permission itself remains in effect.
