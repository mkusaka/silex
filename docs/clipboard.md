# Clipboard history

The reference is Switchblade v0.1.3, especially [the TSV codec](https://github.com/anomalyco/switchblade/blob/v0.1.3/src/clipboard/clipboard_store.blood) and [Paste Together](https://github.com/anomalyco/switchblade/blob/v0.1.3/src/clipboard/paste_together.blood). The codec preserves image references, cached OCR, optional RTF and HTML, and opaque LP1 metadata. Silex never resolves an image path from imported history. Invalid rows are skipped for reading and block a rewrite. A write uses an exclusive lock, a synchronized sibling file and a rename. On Unix new directories request mode 0700 and files 0600. Windows inherits the containing directory ACL.

Recording defaults to off. The local CLI accepts an explicit addition via standard input. Avoid putting private text in command arguments or shell history. The API lets the host reject concealed copies and supply app exclusions and anchored wildcard patterns. The credential marker filter is a heuristic and differs from upstream. The host must supply reliable provenance. Native recording and paste-back are separate desktop actions. The history codec never runs OCR.

- Pipe synthetic text into `silex clipboard add [app]`.
- `silex clipboard list [query]` prints zero-based snapshot indices and escaped content. Use `from:`, `type:`, `today` or `yesterday`. The CLI uses UTC. Library callers can supply a fixed offset.
- `silex clipboard pin INDEX` toggles a pin. `delete INDEX` removes one entry. `clear` retains pinned entries.
- `silex clipboard deck markdown 1 0` or `silex clipboard deck lines 1 0` returns the selected text in argument order. Missing entries or images reject the whole request. Indices can change between commands. Recheck them after any mutation.

The CLI applies 90 days, 2,000 items and 512 MiB of estimated storage to unpinned entries. Disk history additionally has a 128 MiB serialized file limit. Listing filters expired records in memory. Mutations persist the pruning. Read-only access does not purge expired data from disk.

Ten focused tests passed using the local Ohm compiler and mold. They cover an upstream escaped-row fixture, Unicode, malformed dimensions, deduplication, query operators, source exclusions, pinning, retention, Markdown ordering and private write/read/delete. They also enumerate 10,000 short escaped strings, all eight-bit pin masks across eight caps and the combinations of three capture gates. These are source-derived tests. Live OS parity remains unverified.

## Desktop controls

Choose Clipboard, filter rows and select a clip to pin, unpin, copy or delete. A second activation confirms deletion. The write lock compares the stored entry against the displayed one before an edit, so a stale index cannot delete a different row. Refresh loads a fresh snapshot and clears the queue.

Use Add to deck on text clips, then switch to Paste Deck to preview, rotate or clear the queue. Lines and Markdown modes use the same formatter as the CLI. Copy combined text copies the complete result. A preview only displays the first 8,192 Unicode scalar values. Images are shown as dimensions and cannot enter a text deck. Demo mode uses four synthetic clips and disables clipboard writes.

### Save one paste

Activate **Save next paste**, then use the system paste shortcut while Silex has focus. The first text paste on the prompt goes through the same size, marker, deduplication and retention checks as `clipboard add`. A successful save refreshes the snapshot and clears the deck. Cancel, loss of window focus, leaving Clipboard or a rejected paste ends the request. Ordinary pastes in search only change the filter. Demo mode disables capture.

Save next paste receives plain text without a source app or concealment flag. App exclusion rules cannot identify its origin. History is a local plaintext file, so avoid pasting sensitive material. This action uses no synthetic keystrokes and does not poll. Tests inject synthetic egui events and verify the persisted snapshot in a temporary profile. They do not exercise a native clipboard service.

### Session recording on macOS and Windows

Open **Record new copies from one app**, enter a bundle identifier on macOS or a process name without the extension on Windows, and select **Start recording**. Wait for the ready message. Leave Clipboard open while copying text, then select **Stop recording** and **Refresh**. Leaving this mode ends recording. The setting is never saved. Demo mode and other platforms have no automatic reader.

The first sample establishes a sequence number without fetching text. Subsequent samples run roughly every two seconds, so fast changes can be missed. A stopped session discards outstanding results. The service skips known concealment and history-exclusion markers before requesting text. The normal insertion filters still apply. Windows checks the clipboard owner. macOS checks the foreground app and any available pasteboard source marker. Foreground attribution is approximate, especially if you switch apps before sampling. **Sensitive text can still enter history.** Use this feature only with nonsensitive copies. Refresh the list to see new entries.

### Paste in 3s

This explicit action stops recording, copies the selection and allows three seconds to focus the destination. Cancel during the countdown to leave only the copy. The native request requires focus outside Silex and matching clipboard text. macOS uses the destination's enabled Command-V menu item for standard editable fields and may require Accessibility and Automation permissions. Windows sends WM_PASTE to a focused standard Edit or RichEdit control. Custom controls, password fields, changed content and stale requests may prevent paste. In that case use the system paste shortcut. No key simulation is used. Keep the intended field focused until the request completes.

Tests use synthetic sequence changes, rejected sources, missing privacy flags, revocation and timing boundaries. Native permissions, app-specific behavior and clipboard interoperability still require a test machine for each supported OS.
