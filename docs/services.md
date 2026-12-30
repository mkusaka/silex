# Optional services

## Ask AI and model selection

Open **Set Default AI Command Model** and choose OpenCode or an OpenAI-compatible service. Enter an endpoint and model ID. The default base is the local Ollama-compatible address `http://127.0.0.1:11434/v1`. **Fetch models** requests `GET /models` from that server only when pressed. A model can also be entered without making a request. Saving writes the endpoint and model ID to `config/ai.json` and opens **Ask AI**.

Type your question in the top line. Press Return or **Send** to submit it. Use the model name to change the provider. Open **Actions** with Ctrl+K or Cmd+K. The arrow keys move through the menu. Return activates the selected action while preserving an unsent draft when switching models. Use the same modifier with N for a new thread, M to switch model, Shift+C to copy the answer, or Enter to paste it on macOS and Windows. For paste, focus the destination within three seconds. Escape dismisses actions or cancels the current request. Headings, bullets, inline code and fenced blocks are rendered as selectable text. Copy an answer or an individual code block without executing it. The offline demo simulates a selection chip. Its paste, copy and Open in OpenCode controls never modify the clipboard or launch another program.

With the composer focused, Up and Down scroll the transcript two lines.
Page Up, Page Down and Alt with an arrow scroll 85% of the visible height.
Home and End jump to the two ends. Ctrl with an arrow (Cmd on macOS)
does the same. **Latest** returns to the newest messages from higher up.

The transcript recognizes headings, nested lists, quotes, emphasis and
backtick code. Code chips wrap across lines without adding spaces to the
selected text. A fenced block starts on a line beginning with three
backticks, after optional indentation. The copy button preserves the
indentation of code inside it. The language tag selects highlighting
rules for comments, strings, numbers, keywords and types. For example,
Python keeps floor division visible before a hash comment, SQL accepts
lowercase keywords, and shell flags and JSON keys receive distinct
coloring. Untagged fences use C-style comments.
The renderer never evaluates the code
or resolves external content.

At the root, start with `?` and press Tab or click **Ask AI** in the footer to open a draft. The leading question mark overrides dictionary and quicklink keywords. A lone question mark opens an empty draft. This shortcut waits for an explicit send before contacting the provider.

**Send** submits the message and up to eight recent exchanges from the current view to `POST /chat/completions`. The request contains no tools, file attachments or authorization headers. Clipboard text requires explicit input. Conversation data lives in memory. Leaving chat clears it unless the OpenCode widget is enabled as described below. Switching provider or endpoint or opening a new chat clears the earlier conversation. Returning from the model selector keeps your draft. Limits are 16 KiB per prompt, 64 KiB of message text per request, and 64 KiB per text reply. Server-side history, logging and billing depend on the selected provider. Use a trusted local service or HTTPS gateway. Avoid sensitive information. Server credentials are unsupported.

On a new thread with an empty prompt, use **Actions → Attach Clipboard**
or Ctrl+Shift+C (Cmd+Shift+C on macOS). Paste text into the review screen
and choose **Attach**. The chip shows the character count. Click it to detach.
Only **Send** shares the reviewed text with the displayed provider, once,
in a context block before the question. The combined message must fit within
16 KiB. The normal shortcut copies the latest answer once a reply exists.

Silex checks the complete paste against the enabled clipboard setting, secret
markers and ignored text patterns before showing it and again on send. Manual
paste events do not identify the source app or concealed clipboard types.
Review the text carefully. The demo does not accept attachments. Cancelling
the review, starting a new thread or opening model settings clears pending
text. Retry after a cancelled or failed request requires attaching it again.
Only the question and answer enter local chat history. Answers may quote the
input and the service may retain it.

Remote endpoints require HTTPS. Query strings, fragments and embedded credentials are rejected. Local HTTP is limited to localhost and loopback addresses and bypasses configured proxies. Curl configuration and redirects are disabled. The client accepts successful status codes 200, 201, 202 and 204, limits each JSON body to 1 MiB and suppresses provider diagnostics. **Cancel** terminates an ongoing local transfer and discards pending results. It cannot recall data already received by a server.

Sending moves the prompt into the transcript and clears the composer for
the next draft. A follow-up gets enough space to start near the top of
the viewport even when its answer is short. Scrolling up pauses automatic
following. Cancellation or failure restores the prompt when the composer
is still empty. A new draft always wins.

## OpenCode

The OpenCode selection reads `opencode.url` and `opencode.ai_model` from the control settings. Save updates both keys together. Switching to an OpenAI-compatible service clears the OpenCode overrides. If only the model is set, the panel proposes `http://127.0.0.1:4096`. Empty OpenCode model IDs request the server default. The launcher never discovers local credentials. To change the model without sending a request, use the following CLI commands.

```sh
silex ctl ai-model get
silex ctl ai-model set 'provider/model#variant'
silex ctl ai-model reset
```

Fetch models reads `/api/model` and includes available chat variants. Send subscribes to `/api/event` before creating an isolated quick session through `/api/session`. The request carries an explicit deny-all rule for tools. It omits machine paths. The session receives the prompt and a bounded transcript of local exchanges. Matching text events are assembled in ordinal order. The final value of each part replaces previously accumulated deltas. Other session IDs, reasoning and tool output are ignored.

Closing an in-flight view stops the local client. After a failure, the worker requests interruption and deletion of its newly created session. One-shot requests and remote providers request deletion immediately after completion. For a loopback OpenCode server that confirms the generated session ID, the desktop holds the most recent completed session for an optional handoff. Replacing the answer, resetting the thread, leaving the chat or switching providers releases an unclaimed session for asynchronous deletion. The server may retain data even if cleanup is requested. No existing session is resumed or altered. The panel presents the completed answer after the stream ends.

The optional [OpenCode widget](widgets.md#resuming-opencode) can resume completed local chat history for five minutes without exposing prompt text on Root.

### Open in OpenCode

After a local answer, press Ctrl+J or Cmd+J, or choose **Open in OpenCode** from **Actions**. Confirm **Keep session and open** to let the server retain the session. Escape cancels the confirmation. Silex sends only its generated session ID to the desktop handler via `opencode://session/<id>`. On Linux it checks for a registered handler first and can fall back to `opencode --session <id>` in an installed terminal. The app and server must share the same local session store. A successful launch request does not verify the destination window opened.

Linux checks the default handler through `xdg-mime` and then `gio mime`.
For a terminal handoff it looks for the CLI on absolute `PATH` entries,
then in `~/.opencode/bin`, `~/.local/bin`, `/usr/local/bin` and `/usr/bin`.
`TERMINAL` can select one executable by name or absolute path. The launcher
passes arguments directly, skips unavailable terminals and removes AppImage
launch variables from the child. It never evaluates a terminal command line.

Silex leaves the deny-all tool rule in place and keeps unsent text in the editor. It clears the displayed transcript after launch. This differs from Switchblade, which also relaxes permissions and may move the session to a workspace. The loopback fixture verifies that a cancelled launch retains the answer until the handle is released, then observes deletion. A separate fake terminal and CLI exercise argument boundaries without starting an installed provider.

A loopback rehearsal found that curl's include mode buffered the response headers while the server waited for a prompt. Routing headers explicitly to standard output made stream readiness observable before the first event. The regression fixture deliberately delays its first event until the prompt arrives.

## Dictionary & Thesaurus

Type a dictionary keyword alone and press Tab to open that section. The footer shows the target tab. From the root search field, use `define`, `def`, `dict`, `syn`, `syns`, `synonyms`, `thes`, `thesaurus`, `etym`, `etymology` or `origin` followed by a word or phrase. The preview reads only local entries, or built-in examples in the demo. A missing local entry prompts Enter. Enter opens the requested tab with the original spelling. The Root preview offers **Open Dictionary** and **Copy Answer** in its Actions menu. The control search row exposes the answer as copy text.

The offline demo contains ephemeral, serendipity, perspicacious, pansy,
switchblade, blood and anomaly. It also recognizes serendipitous,
perspicacity, pansies and anomalies. An unknown word offers three
suggestions. Click a suggestion or select it with Up and Down and press
Enter. Example sentences are local samples.

Enter a word, or a phrase with `def`, `syn` or `etym` to select a tab. Local lookup reads a Switchblade DICT_V1 file from `share/dict` under the profile, for example `sea_ice.tsv` for “sea ice”. The parser handles headwords, pronunciations, definitions, examples, synonyms, antonyms, origins and roots. Files can be supplied manually. There is no background refresh.

Choose one or more sources from Dictionary API, Datamuse and English Wiktionary. **Look up online** sends the word to the selected providers using curl and displays the contributing sources. Local entries can include syllables, derivatives and usage notes. Datamuse results include related words, which need not be synonyms. Partial results can still be displayed if a provider fails. The view keeps up to 16 distinct recent entries in memory. Editing during a lookup cancels the active request and discards late replies. Typing restores an exact cached match or clears the previous entry. A prefix of at least two characters suggests up to five longer cached words, newest first. Return accepts a cached match or looks up the typed word locally. Selecting a related word also checks the local dictionary. If the local file is missing, **Look up online** remains an explicit choice. Editing the query and switching tabs do not issue requests.

Tab and Shift+Tab cycle the three views. Ctrl+1, Ctrl+2 and Ctrl+3 jump to a tab. Each tab change starts at the top and retains the selected related word. The Thesaurus arrow keys wrap through related words and antonyms. Return follows the selection. The Back button appears only after a drill-down. Ctrl+[ or Back restores the previous entry, tab and selection from an in-memory stack of up to 16 drill-downs. Page Up and Page Down scroll live entries.

Ctrl+K opens **Actions**. Typing filters action names without replacing the search word. Escape dismisses the menu and reopening clears the filter. Use the arrows and Return to look up the selection or copy the selected word, definition, headword or etymology. Outside query editing, Ctrl+C copies the primary definition, selected related word or origin according to the current tab. Empty sections have no copy action. Ctrl+Shift+Y copies the origin. Ctrl+O opens the headword (or the typed word on a miss) on Wiktionary, disclosing that word to the browser and site. On macOS use Command instead of Ctrl and Command+O opens Dictionary.app. Demo actions do not open an external app, contact a provider or copy an answer.

## GIF

The four-column grid supports arrow keys, Page Up, Page Down, Home and End. Enter or clicking a tile copies the file. Right-click or Ctrl+K opens the actions. Use Ctrl+R to reload, Ctrl+Shift+C to copy the path, and Ctrl+Enter to show the containing folder. Use Cmd on macOS. Escape closes the active control before exiting. Paste an absolute media file path or supported HTTPS link and press Enter to review the trim and caption. Quote paths containing spaces when adding a range or caption. Typing or previewing the query does not start a download.

**Save new GIF** and the CLI accept public HTTPS media links without query parameters, embedded credentials or nonstandard ports. Public X and Twitter status links send the author and post ID to api.fxtwitter.com. The optional `/video/N` suffix selects the Nth video or GIF. Only video.twimg.com may supply the resolved media. The downloader uses curl with redirects disabled and a 64 MiB cap. Repository-style indexes store the direct media URL or a normalized X link without query parameters. Use a local file for other sites. Download and share only media you have permission to use.

The GIF command writes one new library file and prints its final path. The optional size override applies only to that invocation.

```sh
silex gif sample.gif
silex gif sample.mp4 0:02-0:08 'Release day' --max-kb 1024
```

Place local GIFs in `config/gifs` or add a tab-separated `library` entry in `config/gif.tsv` with an absolute path or a path starting with `~/`. Silex lists both the top level and its `gifs` subdirectory. An optional `gifs.tsv` at the top level supplies file names, tags and source links. The header is `file`, `tags`, `source` separated by tabs. Search requires all words, preferring a name prefix, then a name substring, then tags or filenames. Copy a selected GIF as a file, its path or its HTTPS source link without opening it. File copy uses the desktop clipboard. On Linux install wl-copy or xclip.

Visible tiles in the live library show the first frame when FFmpeg is available. The reader copies only the first GIF image and its control blocks to the decoder. Each gallery runs one thumbnail worker at a time with a four-second deadline and caches at most 48 results in memory. Failed or unreadable thumbnails retain the play glyph. Reload or leave the view to discard cached frames. The demo never reads a library file or runs the decoder.

**Preview** sends an explicitly selected local file through FFmpeg on standard input. Only the GIF demuxer and pipe protocol are used. Limits are 16 MiB, 4,096 pixels per dimension and a ten-second decode deadline. The preview repeats up to 64 frames at 256 × 144 and 8 fps. Source files are unchanged. **Create GIF** takes an absolute local GIF, MP4, MOV, M4V, WebM or MKV path up to 64 MiB. **Trim or caption** starts with an existing library item. Enter a range such as `0:02-0:08` or `3-`, a caption up to 120 UTF-8 bytes and a new library name. The clip is capped at 30 seconds. The caption is read from a private temporary text file with text expansion disabled. FFmpeg receives a fixed local demuxer and no network protocols. The exporter attempts lower frame rates and widths to fit `max_kb` from `gif.tsv` (64 to 16,384 KiB, default 2,048). GIFs within the size limit with no range or caption are copied unchanged. Imports choose an unused name with a numeric suffix when needed. In libraries with a gifs subdirectory or nonempty gifs.tsv, new items go in the subdirectory. Silex appends their relative names and lowercase captions to gifs.tsv, leaving the source field blank for local files. A tag write failure does not discard the GIF. Arbitrary site extraction remains unsupported. The demo offers empty, long, converting and failed snapshots using synthetic data. No demo operation starts a download or encoder.

### Paste a GIF file

On macOS and Windows, select a local tile and choose **Actions → Paste GIF in 3s**. Silex copies one file and starts the countdown after the clipboard service confirms the copy. Focus the intended destination within three seconds. Escape or **Cancel GIF paste** cancels a pending transfer and leaves the copy. Enter and a normal tile click continue to copy only.

The action requires an enabled clipboard and a regular GIF of at most 16 MiB. The native helper compares the clipboard sequence and single file URL or file-drop path before requesting Paste in a supported editable field. A replaced clipboard, disabled permission, mode change or missing file prevents the pending request. GIF mode never records copies. Some fields cannot accept a file even if they accept text. Use **Copy GIF** and the system shortcut if necessary. Linux supports manual file copy only.

## Tests

Run the `services` test filter with the default desktop features. Synthetic data exercises model parsing, remote media resolution, link normalization, validation and persistence, request boundaries, dictionary formats and providers, GIF indexing and ordering, demo isolation and cancellation. Tests do not require access to any live provider, browser, clipboard or personal GIFs.

The integration suite in `tests/services.rs` uses a loopback HTTP listener and a real curl process. It checks model listing, body schemas, session isolation, interruption, cleanup, cancellation during a stalled response, model reset and demo write refusal.

With FFmpeg and drawtext installed, the ignored `services::clip::tests::synthetic_clip` test creates a blue fixture, trims and captions it, and verifies library discovery and animated preview.

## GIF comparison with Switchblade v0.1.3

The Linux headless run used a disposable profile, the pinned demo, and the same 1500 × 920 capture size for each implementation. No library, network, clipboard or video encoder participated. The first grid pass produced these normalized mean absolute pixel differences.

| Scenario | Difference |
| --- | ---: |
| Default grid | 0.01577 |
| Empty library | 0.00649 |
| Long labels | 0.01828 |
| Converting | 0.01514 |
| Failed conversion | 0.00996 |

The comparison identified a five-point grid offset and an unsupported Return glyph. The follow-up moves the grid down and draws keycaps using the same shapes as the chat footer. These figures describe the earlier pass. Font metrics, highlights and platform chrome can still differ. Demo conversion is a painted state. It does not exercise a live provider.

For the interaction checks, the demo starts at the first of twelve items. Down and Right select the sixth, End selects the twelfth, and Home returns to the first. Filtering by `keyboard` selects the third fixture. Separate tests cover duplicate local names, invalid ranges, X media selection among photos, failed resolution and temporary file cleanup. The opt-in encoder test uses a generated fixture. No live social post is needed.
