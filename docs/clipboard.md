# Clipboard history

The reference is Switchblade v0.1.3, especially [the TSV codec](https://github.com/anomalyco/switchblade/blob/v0.1.3/src/clipboard/clipboard_store.blood) and [Paste Together](https://github.com/anomalyco/switchblade/blob/v0.1.3/src/clipboard/paste_together.blood). The codec preserves image references, cached OCR, optional RTF and HTML, and LP1 metadata. The desktop can display, search and copy cached link text. Silex never resolves an image path from imported history. Invalid rows are skipped for reading and block a rewrite. A write uses an exclusive lock, a synchronized sibling file and a rename. On Unix new directories request mode 0700 and files 0600. Windows inherits the containing directory ACL.

Recording defaults to off. The local CLI accepts an explicit addition via standard input. Avoid putting private text in command arguments or shell history. The API lets the host reject concealed copies and supply app exclusions and anchored wildcard patterns. The credential marker filter is a heuristic and differs from upstream. The host must supply reliable provenance. Native recording and paste-back are separate desktop actions. The history codec never runs OCR.

- Pipe synthetic text into `silex clipboard add [app]`.
- `silex clipboard list [query]` prints zero-based snapshot indices and escaped content. Use `from:`, `type:`, `today` or `yesterday`. The CLI uses UTC. Library callers can supply a fixed offset.
- `silex clipboard pin INDEX` toggles a pin. `delete INDEX` removes one entry. `clear` retains pinned entries.
- `silex clipboard deck markdown 1 0` or `silex clipboard deck lines 1 0` returns the selected text in argument order. Missing entries or images reject the whole request. Indices can change between commands. Recheck them after any mutation.

Clipboard history defaults to 90 days, 2,000 items and 512 MiB of estimated storage for unpinned entries. The CLI and desktop use the same saved limits. The history index, including text and markup, has a separate 128 MiB serialized file limit. Managed PNG payloads live outside it. Listing filters expired records in memory. Mutations persist the pruning. Read-only access does not purge expired data from disk.

Changing or resetting a saved retention, item or storage limit also prunes the on-disk history immediately under the clipboard lock. Increasing a limit later cannot restore removed items. Pinned rows are exempt. If the history is busy or unreadable, the settings remain saved and the result includes a warning. The next successful history mutation enforces the saved limits.

Focused tests run with the local Ohm compiler and mold. They cover an upstream escaped-row fixture, Unicode, malformed dimensions, deduplication, query operators, source exclusions, pinning, retention, Markdown ordering and private write/read/delete. They also enumerate 10,000 short escaped strings, all eight-bit pin masks across eight caps and the combinations of three capture gates. These are source-derived tests. Live OS parity remains unverified.

## Desktop controls

Choose Clipboard, filter rows and select a clip to pin, unpin, copy or delete. A second activation confirms deletion. The write lock compares the stored entry against the displayed one before an edit, so a stale index cannot delete a different row. Refresh loads a fresh snapshot and reconciles queued cards.

Choose Actions → Add to Paste Stack or press Alt-Return on a text clip or managed PNG. With cards queued, the footer offers Paste Next, Deck and Stack. Stack toggles the selected clip. Filtering away the selection keeps Paste Next and Deck available. Open Deck to preview, rotate or clear the queue. Lines and Markdown modes use the same formatter as the CLI. Copy combined text copies the complete result. A preview only displays the first 8,192 Unicode scalar values. Images show dimensions and any cached OCR text. Use Paste Together only with text cards. Demo mode uses nine synthetic clips and disables clipboard writes.

The All, Pinned, Links, Code and Images filters combine with the query. Select a row or move with the up and down arrows. The preview supports syntax highlighting, color swatches, inline PNGs, link titles and plain text. Code clips share the chat lexer. The preview infers JSON, SQL and shell syntax from the opening text and otherwise uses general programming rules. Highlighting preserves the selected source and never runs it. The color card uses the launcher’s color parser to show hex, RGB, HSL and OKLCH values. The underlying URL stays visible for links. No lookup starts on selection. Hover a row to check its source app. The details area shows the clip type, size and age.

Search accepts `type:txt`, `type:links`, `type:url`, `type:colour`,
`type:images`, `type:img` and `type:photo` alongside the canonical types.
In the desktop app, `today` and `yesterday` use local calendar dates,
including the UTC offset at the time of each nearby copy. Quoting an
entire operator searches for it as literal text. Unknown types and conflicting
dates have separate hints when a search returns no rows.

Inline images receive thumbnails in the history list and preview pane.
The decoder handles one request at a time. It checks the recorded size,
limits the longest thumbnail side to 480 pixels and keeps at most 16
thumbnail results in memory. Deletion, refresh and leaving Clipboard
discard that cache. The OCR badge identifies available image text.
A trailing number shows a card's position in Paste Deck, including
pinned clips.

Choose **Clear Unpinned…** in Actions to review the number of affected
clips across all filters. Confirming checks the entire snapshot under
the write lock. A concurrent change requires refreshing and reviewing
again. Pinned cards stay queued in their original queue order.

### Keyboard controls

The clipboard list accepts navigation while the search field has focus.
Command means Ctrl outside macOS. Open Actions with Command-K. Use Escape
to leave the current action, review or filter before returning to the launcher.

| Keys | Effect |
| --- | --- |
| Return | Uses the configured clipboard action, either paste or copy |
| Tab / Shift-Tab | Cycles the five category filters forward or backward |
| Home / End or Command-Up / Command-Down | Jumps to the first or last result |
| Page Up / Page Down or Alt-Up / Alt-Down | Moves one visible page |
| Command-Backspace in an empty search | Opens the selected clip’s delete confirmation |
| Command-Shift-C | Copies image OCR or link preview body, falling back to the link title |
| Command-1 through Command-9 | Selects and requests paste of the corresponding visible clip |
| Command-P | Toggles a pin |
| Command-Y | Opens available formats or image details |
| Command-S / Command-J | Starts a snippet or AI draft without submitting it |
| Command-Shift-M / Command-O | Copies a Markdown link or opens a web URL |
| Alt-Return / Shift-Return | Toggles deck membership or requests the next queued paste |

Command-K opens a separate search for the selected clip’s actions. Type
several terms in any order. Title matches rank above keyword matches such
as `unformatted`, `template` and `explain`. Page keys and arrows move within
the menu. Return on an empty result set closes the menu without acting.
Modified Return only runs a matching visible shortcut. Escape clears the
action search first, then closes the menu and restores history search focus.
Demo mode ignores clipboard pastes into the action filter.

**Paste as Plain Text** (Alt-Shift-Return) sends only the text of a
non-image clip and skips formatting review. If a filter hides every
history item, Command-K still offers the active queue. Search for
`merge bullet` or `join newline` to select a combined paste format. **Clear Paste Stack** empties
the session queue and leaves all history entries in place.

### Paste Deck

The stack displays up to seven layers. Click an exposed edge to rotate
that card to the front. Releasing within the drag threshold returns the
top card to its starting point. A confirmed paste or drop animates the
card out over 160 milliseconds. The animation only observes the queue.
It cannot paste or discard another entry. Use `--reduced-motion` to
snap directly to the new state.

Command-D opens the deck from Clipboard and returns to the list from
either deck screen. Command-K searches the current set of deck or
combined-preview actions. Escape clears this search before closing the
menu. The list stops at either edge. Clearing a queue with a shortcut
requires the exact modifier combination. With an
empty deck, Return queues up to five matching clips in visible
order, including pinned entries first. Opening Paste Deck directly from
Root uses the most recent entries instead. Demo mode starts an unfiltered
deck with four synthetic cards.

| Keys or gesture | Effect |
| --- | --- |
| Return, Right or drag right past 68 points | Request paste of the top card |
| Left, Backspace, Delete or drag left past 68 points | Drop the top card from the queue only |
| Alt-Return, Space or Down | Move the top card to the bottom |
| Click a row | Rotate the queue to put that card first |
| Command-click or Command-1 through Command-9 | Request paste of that card without rotating |
| Command-Backspace or Command-Delete | Clear the queue without deleting history |
| Command-Return with multiple cards | Preview Paste Together in queue order |

In Paste Together, Tab switches formats. Left selects lines and Right
selects Markdown. Return or Command-Return requests paste of the complete
result. Extra Shift or Alt modifiers leave the preview open. Escape
returns to the deck. Copying combined text always leaves the queue intact.

Native paste uses the same delayed request as the buttons. The queue
waits for the native adapter to report success before removing the
requested card or clearing a combined selection. Cancellation and failed
requests preserve order for retry. A successful request does not verify
the destination application's final contents. Demo mode simulates
success without changing the system clipboard.

#### Queue lifetime

Switchblade v0.1.3 assigns fresh clip IDs while reading clipboard history.
Its TSV stores the clips and leaves the queue in the running process.
Silex likewise keeps the order across view changes and refreshes. Closing
Clipboard releases its snapshot, decoded pixels, search text and tasks.
Only session-keyed fingerprints of queued entries remain in memory.
On return, Silex matches the original content and image flag against the
new history snapshot. Reordering, pinning and recopying a clip preserve
its position. Missing entries drop out without redirecting a paste.
Changing profiles, disabling Clipboard and restarting discard the queue.
No queue file is created.

#### Image cards

Inline PNG cards can be queued alongside text. The top card shows the
decoded image. **Copy image** keeps the queue intact. On macOS and Windows,
requesting paste writes a validated, re-encoded PNG or bitmap and starts
the three-second countdown once the native clipboard reports a sequence
number. Changed sequences, a missing image format, canceled requests and
invalid images retain the card. An unsupported host offers manual copying.
A successful native request cannot guarantee that a destination accepts
images. Paste Together blocks the entire operation until image cards are
removed or pasted individually. Silex never follows a path in imported
history. Legacy file references remain unavailable for paste.

### Text transformations

Open Actions on a text clip to trim each line or change ASCII letter
case. Multiline text also offers a single-line version. Valid JSON
objects and arrays up to 32,768 bytes offer two-space formatting.
Formatting preserves strings, escape sequences, numbers, key order and
duplicate keys. Link clips offer **Clean URL** when an HTTP or HTTPS
query contains a recognized tracking key. The cleaner decodes keys
once for comparison and preserves other parameters and the fragment.
Cleaning does not establish that a link is safe or free of identifiers.

Actions use the three-second paste request on supported hosts and offer
an explicitly labeled copy command elsewhere. The history entry and
queued copies keep their original text. No transform makes a network
request. Demo actions leave the OS clipboard untouched.

### Save one paste

Activate **Save next paste**, then use the system paste shortcut while Silex has focus. The first text paste on the prompt goes through the same size, marker, deduplication and retention checks as `clipboard add`. A successful save refreshes the snapshot and reconciles the deck. Cancel, loss of window focus, leaving Clipboard or a rejected paste ends the request. Ordinary pastes in search only change the filter. Demo mode disables capture.

Save next paste receives plain text without a source app or concealment flag. App exclusion rules cannot identify its origin. History is a local plaintext file, so avoid pasting sensitive material. This action uses no synthetic keystrokes and does not poll. Tests inject synthetic egui events and verify the persisted snapshot in a temporary profile. They do not exercise a native clipboard service.

### Session recording on macOS, Windows and X11

Open **Record new copies from one app**, enter a bundle identifier on macOS, a process name without the extension on Windows or the selection owner’s window class on X11, and select **Start recording**. Wait for the ready message. Leave Clipboard open while copying text, then select **Stop recording** and **Refresh**. Leaving this mode ends recording. The setting is never saved. Demo mode and other platforms have no automatic reader.

On Linux, recording requires an X11 session. Wayland sessions are excluded even when XWayland is running. The reader checks the second string of the owner’s WM_CLASS property, ignoring ASCII case. A class is self-reported and cannot authenticate an application. A clipboard manager can replace the original owner. The reader skips unknown owners, common password manager classes, private formats and selections without a usable TIMESTAMP. It checks the owner and timestamp again after transfer. Only direct transfers of UTF-8 text and optional HTML, RTF or PNG are supported. Incremental transfers are skipped. Paste manually on Linux.

The first sample establishes a sequence number without fetching text. Subsequent samples run roughly every two seconds, so fast changes can be missed. A stopped session discards outstanding results. The service skips known concealment and history-exclusion markers before requesting text. The normal insertion filters still apply. Windows checks the clipboard owner. macOS checks the foreground app and any available pasteboard source marker. Foreground attribution is approximate, especially if you switch apps before sampling. **Sensitive text can still enter history.** Use this feature only with nonsensitive copies. Refresh the list to see new entries.

### Paste in 3s

This explicit action stops recording, copies the selection and allows three seconds to focus the destination. Cancel during the countdown to leave only the copy. The native request requires focus outside Silex and matching clipboard text. macOS uses the destination's enabled Command-V menu item for standard editable fields and may require Accessibility and Automation permissions. Windows sends WM_PASTE to a focused standard Edit or RichEdit control. Custom controls, password fields, changed content and stale requests may prevent paste. In that case use the system paste shortcut. No key simulation is used. Keep the intended field focused until the request completes.

Tests use synthetic sequence changes, rejected sources, missing privacy flags, revocation and timing boundaries. Native permissions, app-specific behavior and clipboard interoperability still require a test machine for each supported OS.

The GIF gallery also offers [Paste GIF in 3s](services.md#paste-a-gif-file). It checks the exact file path and native clipboard sequence for a single file. Leaving GIF mode cancels a pending request. Neither GIF mode nor Ask AI starts clipboard recording.

### Link cards

Selecting or searching a link is offline. The panel decodes cached LP1 fields
or derives site, title and type from the URL. It recognizes repository,
pull request, issue, commit, post, video, package and article links. Search
also considers the displayed metadata and common synonyms such as PR and
pull request. **Copy Markdown** escapes brackets in the title and parentheses
in the destination. Imported thumbnails and avatar paths are never opened.

For a supported **public** link, choose **Preview online…** and check the exact
request shown in the preview. Only the subsequent **Fetch from** button
authorizes a lookup. A repository or video URL can be private even when its
host is public. Confirm only identifiers you know are public. The demo has
no fetch controls. Set `clipboard.link_previews` to false to turn off the
online option. Disabling Clipboard also disables online previews.

| Public identifier | Provider |
| --- | --- |
| GitHub repository, PR, issue or commit | api.github.com |
| X post | api.fxtwitter.com, a third-party service |
| YouTube video | www.youtube.com via oEmbed |
| Hacker News item | hacker-news.firebaseio.com |
| npm package | registry.npmjs.org |
| Rust crate | crates.io |

Each request uses a fixed provider host, a validated identifier, HTTPS,
a pinned public IPv4 address and no redirects or credentials. The URL
goes to curl on standard input. Requests exclude credentials in URLs,
non-default ports, workspace hosts, arbitrary query strings, fragments
and unrecognized paths. Only the required YouTube and Hacker News query
fields are allowed. DNS resolution uses the OS resolver. After resolution
the transfer has a six-second limit and accepts up to 1 MiB of JSON.
Systems requiring a proxy or IPv6 may only get local metadata.

Results stay in the current view and never modify stored history. Up to
64 results are retained, for at most seven days on success and one hour on
failure. **Forget preview**, deleting the row, refreshing history or leaving
Clipboard discards associated results. A request already sent can finish,
but a discarded result cannot attach to another row. Generic Open Graph
requests, authenticated lookups and remote media downloads remain unavailable.
Tests use synthetic payloads for each provider and exercise denial rules,
LP1 bounds, Markdown escaping and stale-result handling without network access.

### Formatted text and images

Recording still starts with text alone. On macOS, Windows and X11 enable
**Include RTF and HTML** or **Include PNG images** before starting the
single-app recording session. Stopping resets both permissions. The
service checks the owner, privacy markers and clipboard sequence before
delivering an item. macOS reads a published PNG flavor, while Windows
converts a published bitmap to PNG. Some applications offer only other
image formats. HTML and RTF are retained alongside plain text when each
format is nonblank and within 256 KiB. Unsupported encodings can be lost.

With Clipboard History enabled on macOS and Windows, normal Copy and
Paste on a rich text clip open a choice between formatted and plain text.
Escape cancels before writing. This review keeps hidden markup from
leaving the launcher without an explicit choice. A plain clip goes directly
to the requested action. **Formats…** shows markup as inert text and
can copy the source. On macOS and Windows
**Copy with formatting** and **Paste formatted in 3s** restore the available
native formats alongside the plain text. A delayed formatted paste also
checks the clipboard sequence reported by the write. Paste Together remains plain text. Rich formats can include hidden information and
references to resources that other applications may fetch. Use trusted
sources. Silex does not load those references.

All desktop platforms can save an explicitly chosen local PNG with
**Save PNG…**. The action accepts a regular file at an absolute path.
Images must be static, at most 4 MiB before and after conversion, at most
8 megapixels and at most 8,192 pixels per side. Decoding and re-encoding
discard ancillary metadata. The history file stores a `PNG2:` marker and a SHA-256
digest. A private `clipboard-images` directory next to the history
contains the PNGs. Each payload is written and flushed before publishing
the index. Images count toward storage limits at their binary size plus
their reference and OCR. A single asset is read only for a requested
preview, transfer, verification or removal. Silex verifies its size,
dimensions and digest before use. Imported paths are never followed.
Search ignores the marker and CLI listings show dimensions.

Older `PNG1:` base64 snapshots stay readable. A successful history
mutation migrates eligible inline images, preserving pins and OCR.
Read-only access does not migrate the data. Back up the index and image
directory together. Older versions cannot display compact references.
A failed index replacement rolls back new assets. After publication,
deletion and retention cleanup remove previously referenced, matching
assets. An interruption between file operations or a failed unlink can
leave an unreferenced image. Silex never sweeps unrelated files.

Click the image preview card or press Command-Y (Ctrl-Y on Windows and
Linux) to open the in-app image viewer. Choose **Fit** or **100%** and
scroll to inspect the details. Click the picture to switch scales. Press
the shortcut again or use Escape to return to the same clip. Space also
closes the preview when no other control owns focus. The viewer uses
verified pixels in memory and never sends a clipboard file to an external
preview application.
For local OCR, install Tesseract and the required language data. Set the
language, for example `eng` or `jpn+eng`, and choose **Read text locally**.
Copy the result or choose **Save OCR to history** to make it searchable.
The save checks policy and the exact snapshot again. Closing the preview
cancels pending recognition. No image or OCR text is sent to a provider.
The image itself can contain private data that text filters cannot detect.

The local test suite exercised opt-in format gates with synthetic events,
PNG and OCR round trips, stale-row rejection, cancellation and policy
checks. The FFmpeg and Tesseract integration test recognized a generated
two-word image after a PNG round trip. Native format interoperability on
macOS and Windows still needs verification with actual applications.

## Reusing a clip

Choose **Save as snippet…** on a text item. The selected title comes
from the first nonblank line and the suggested keyword avoids existing
names. Saving or cancelling returns to the same clipboard view. Hiding
the launcher or leaving Clipboard discards an unfinished snippet.

**Ask AI…** starts a fresh conversation with an empty question. Review the
clip, choose **Attach**, then type a question. Only **Send** shares it with
the provider. For images only existing OCR text is available. The clip
must pass the [attachment policy](services.md#ask-ai-and-model-selection)
and the complete message must fit within 16 KiB. Silex rejects oversized
clips without truncating them. The demo shows a synthetic character count.

The following capture cases use the same synthetic code sample as the
first demo clipboard row.

```sh
silex --demo --headless-render snippet.png --headless-mode clipboard --headless-card save-snippet
silex --demo --headless-render prompt.png --headless-mode clipboard --headless-card ask-clip
```

The delayed paste mechanism also accepts an explicit AI answer action.
A pending request is tied to its original view. Switching between AI and
Clipboard cancels it. The AI view cannot inherit or enable clipboard
monitoring. Disabling Clipboard in preferences blocks both paste paths.

Run `node tools/mock_paste.cjs` to check the embedded macOS file action using synthetic pasteboard and focus objects. It checks a single successful request and rejects changed paths, changed sequence, multiple files, concealed data and secure fields. The test never invokes the system clipboard.


## Latest Clip on Root

The [Latest Clip widget](widgets.md#latest-clip) shows a generic label
unless you select the newest history entry and explicitly confirm its
Root preview. The confirmation shows exactly what others can see.
Dismiss the prompt with Cancel or Back. The confirmed summary expires
after one minute and can be removed earlier with **Remove from Root**.
It is separate from Paste Deck and does not save a new history entry.

### Search from the launcher

In a live profile, both Clipboard History and Show Clipboard Items in Search
must be enabled. The launcher waits 100 ms after an edit and searches a
retention-filtered snapshot on a worker. This reads saved history only.
It never polls the system clipboard. Queries need three trimmed UTF-8 bytes.
Every term must match. Terms shorter than five bytes require a word boundary.
An image contributes only its saved OCR text.

At most two clipboard suggestions enter the current page. Activate one to paste on macOS or Windows, or copy on Linux.
The launcher opens Clipboard and checks that the complete item still matches.
Ctrl+C or Cmd+C copies the item when no search text is selected.
Formatted transfers use the same review as the full Clipboard view. Late replies for another query are ignored.
The launcher also offers up to three previously loaded native contact cards.
Neither suggestion source is included in CLI or MCP search. Incoming URL
queries keep these sources off until the search field is edited.

Clipboard and contact matches share the catalog rank order. Late clipboard
results retain the currently selected item. A match that would push that
item off the page is skipped. Saved link titles and subtitles are read locally. No preview request is issued.
