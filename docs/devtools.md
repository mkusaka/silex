# Inline inspection

The root search box can format JSON, explain five-field cron expressions,
show address ranges, generate UUIDs, percent-encode or decode text, encode
Base64 and clean tracking parameters from query URLs. All calculations run
locally. The inspector does not request the entered URL.

Use Tab on an answer to show its copy value and metadata. Escape dismisses
the inspector before clearing the query. Cron previews use UTC and skip the
current minute. The scan stops after the eighth following calendar year. Sparse
schedules can yield fewer than five runs. The summary and each raw field
can be copied separately. At least one field must begin with a wildcard.
Lists, ranges and wildcard steps are supported. A wildcard in either day
field requires both day masks to match. Otherwise either match is enough. Named months and temporal extensions are outside this parser.

Inspecting input and launching a fallback are separate actions. When no
answer or catalog item matches, the selected Quicklink opens in a browser
only after activation. The query is included in that URL. Avoid entering
private data into a search provider.

## Inline selection transforms

Use a prefix followed by the text. Title, camel, snake, kebab and slug
split identifiers or change case. The monospace, bold, italic, bold italic,
script, bold script, fraktur, double struck, small caps, fullwidth and strike
prefixes style ASCII while retaining other Unicode scalars. Pretty JSON
uses a single-line label and copies the indented value. URL decoding keeps
malformed escapes literal. IPv4 ranges separate thousands in host counts.

The Linux differential suite compares ordered result arrays for 628
isolated queries against v0.1.3. Fixtures include invalid arithmetic,
malformed escapes, styles, dictionary fallback, Unicode and command keywords.
Generated answers are checked for the expected shape and matching copy
value. Random fields are then masked before comparing the remaining data.
[Offline automation](automation.md) describes the plain CLI password command
and how to avoid logging its output.
These synthetic examples do not cover every locale or installed catalog.
The harness reports changed field names without printing returned values.

The root inspector expands up to 64 JSON object members or array elements.
It keeps duplicate URL parameters in order and treats a plus as a space in
the query only. IPv4 fields include the netmask, wildcard and endpoints,
including /31 and /32. Explicit `unb64` input shows byte length, up to 64
hex bytes and the text if valid UTF-8. Up and Down select a field. Home,
End and the page keys move farther. Enter copies the selected value. The
root result selection is unchanged. Escape or Tab closes the inspector.

The offline JWT preview shows the claimed expiry in UTC. It makes no
authenticity checks. The result label omits identity and raw claims.
Tab expands up to 12 header fields, then claims up to a combined 32
fields, followed by the signature when present. Enter on the result
copies the JSON payload. Web fallback actions are suppressed even for
incomplete inputs starting with `eyJ` and containing a dot. Use synthetic
examples only in automation, since query strings and copy values can
appear in command arguments, control output and clipboard history.

ISO timestamps accept a space or T separator, optional seconds, up to
nine fractional digits after seconds, and a UTC or numeric offset.
Missing offsets use UTC. Sub-millisecond digits are truncated. Inspect
a date or timestamp to copy local time, UTC, relative time, epoch seconds
or milliseconds. Negative epochs use floor division for whole seconds.

Inspect a color to copy HEX, RGB, HSL and OKLCH. A contrast pair also
reports the pair ratio. Contrast against the dark and light backgrounds
always starts with the original foreground, including its alpha.

### Inspector keyboard controls

With result fields visible, use Command on macOS or Ctrl elsewhere.
Combine it with 1–9 to select and copy a field, C to copy the current
field or Shift+C to copy all fields. For JSON, decoded Base64 and URL
conversions the last shortcut uses the full conversion result when available.
