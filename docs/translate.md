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

Switchblade v0.1.3 uses OpenCode and offers Google Translate as a fallback. Silex implements the Google path as an explicit CLI or desktop operation. There is no fallback, local model, automatic clipboard capture, saved translation history or translation on typing.

Silex passes the text to curl over standard input. The provider receives the text in an HTTPS GET query, which may appear in provider logs. Avoid confidential text. Shell commands containing literal text can also be retained by shell history. Use input redirection from a file to avoid entering text in a command.

The client uses the fixed `translate.googleapis.com/translate_a/single` endpoint from upstream. This web endpoint may change or become unavailable. The OS curl client must support `--data-urlencode`. Curl configuration files and redirects are disabled. Connection setup is limited to four seconds, the request to eight seconds and the response body to 64 KiB. Failures omit provider diagnostics and source text.

## Verification

The tests exercise invalid language codes, malformed UTF-8, oversized input, multi-segment replies and error redaction. On Unix a synthetic subprocess verifies the input pipe, redirect rejection, unsuccessful exit and oversized response handling. No provider request is required by the tests.

Open Translate in the desktop panel. Select a source or leave detection on,
choose the target and enter the text. Only the submission button starts a
request. Returning to the launcher discards the panel state. A submitted
request may still finish in the background. Demo mode uses synthetic output.
