# Translation

List supported source and target codes locally.

```sh
silex translate languages
```

To send text to Google Translate, supply the provider and both language codes explicitly. The command reads standard input until EOF. Choose `auto` as the source for language detection.

```sh
printf '%s' 'Hello, world!' | silex translate google auto ja
```

The JSON result includes `provider`, `source`, `target`, `detected` and `translation`. A missing or unusable detection code yields `null`. Multiple translation segments are joined in order. Silex rejects blank input, NUL bytes, invalid UTF-8 and text longer than 4,800 UTF-8 bytes before contacting the provider. It preserves newlines and does not split or truncate oversized input.

## Privacy and scope

Switchblade v0.1.3 uses OpenCode and offers Google Translate as a fallback. The desktop uses the [configured AI provider](services.md) for **Translate with OpenCode** or **Translate with AI**. A translation prompt includes only the current text and language instructions. Single wrapping code fences and outer double quotes are removed from the reply. **Translate with Google** is a separate explicit action. An AI failure never forwards the text to another provider.

The desktop reads and writes the Switchblade preference format in `share/translator.tsv`. Each record contains `v1`, source code and target code, optionally followed by `opencode-only`, separated by tabs. OpenCode only disables Google and other AI providers in this view. An invalid record also disables saving to preserve the file for recovery. Unrecognized language codes leave the current selection unchanged. The CLI provider is selected explicitly and independently of these desktop preferences. The launcher never captures the clipboard or translates while typing.

For Google, Silex passes the text to curl over standard input. The provider receives the text in an HTTPS GET query, which may appear in provider logs. Avoid confidential text. Shell commands containing literal text can also be retained by shell history. Use input redirection from a file to avoid entering text in a command.

The client uses the fixed `translate.googleapis.com/translate_a/single` endpoint from upstream. This web endpoint may change or become unavailable. The OS curl client must support `--data-urlencode`. Curl configuration files and redirects are disabled. Connection setup is limited to four seconds, the request to eight seconds and the response body to 64 KiB. Failures omit provider diagnostics and source text.

## Input method composition

The desktop keeps marked text separate from search queries and editor drafts.
Translate underlines the current candidate at the caret. Accepting a candidate
replaces the selection once. Cancelling leaves the selection and any previous
translation intact. Hiding the launcher, switching fields or losing window
focus discards the preview. The next Enter after composition uses the normal
editor behavior. No candidate text is submitted to a provider.

## Verification

The tests exercise invalid language codes, malformed UTF-8, oversized input, multi-segment replies and error redaction. On Unix a synthetic subprocess verifies the input pipe, redirect rejection, unsuccessful exit and oversized response handling. No provider request is required by the tests.

Open Translate in the desktop panel. Select a source or leave detection on,
choose the target and enter the text. Only the submission button starts a
request. Returning to the launcher discards the panel state. Cancel or leave the view to interrupt the local worker. Already submitted data may remain with a provider. Demo mode renders the offline reference examples, including the language picker and failure scenario. The fallback illustration opens no browser.

Headless editor tests inject Japanese preedit, commit, cancellation, focus
transfer and blur events. Native candidate placement and keyboard input still
need a check with a platform IME. Select a word, start composing, then cancel
and repeat with a commit. Check that only the second attempt changes the word.
