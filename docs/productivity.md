# Snippets and Quicklinks

Use a quoted argument for each field, including the full text of a snippet. Examples use a POSIX shell.

```sh
silex snippets set ';date' 'Meeting date' '{date format="EEE MMM d" offset=+1d}'
silex snippets set ';hi' 'Greeting' 'Hi {argument name="Name"}!'
silex snippets list
silex snippets expand ';hi' 'Name=Sam'
silex snippets remove ';hi'

silex quicklinks set search 'Site search' 'https://example.test/search?q={query}'
silex quicklinks list
silex quicklinks expand search 'a+b / café'
silex quicklinks remove search
```

## Collection views

In the desktop Quicklinks list, an exact keyword comes first, followed by
literal matches in the keyword, name or URL in original order. Snippets
prefer exact keywords, then shorter keyword prefixes, name matches across
all terms, and finally the literal phrase in the content. Clear the filter
to restore source order. Up and Down select rows, Page Up and Page Down
move by ten rows, and Ctrl+Up or Ctrl+Down (Cmd on macOS) jumps to either
end. The Actions menu has its own selection.

Editing a snippet selects the title. New Quicklinks start on the keyword,
and existing links start at the end of the URL. Tab and Shift+Tab cycle
among the fields. Enter or Ctrl+S (Cmd+S on macOS) opens save review.
Use Shift+Enter or Alt+Enter to add a line in snippet content. Confirm the
save with the button. Clipboard drafts stay in the originating view.

### Saving a browser page and choosing an application

From Quicklinks, press Ctrl+S on Windows or Cmd+S on macOS to open
**Save Current Page as Quicklink**. Choose **Load** to request the current
browser page. Review the full URL and save explicitly. Back returns to the
previous filter. Linux users can create a link manually with Ctrl+N.

In the editor, **Open with** lists a snapshot of the launcher application
catalog. The checked application appears below **System Default**. Filter by
name or initials, use the arrow keys, and press Enter to choose. Escape
cancels the picker. Reselecting the checked application preserves its saved
name. Saving checks whether another writer changed that preference.

At activation a browser preference must still resolve to a catalog entry.
A missing or ambiguous entry falls back to the default browser. macOS uses
an application bundle and Linux uses a desktop entry through GIO. Windows
recognizes common installed browsers through their catalog shortcuts and
uses an unambiguous browser executable. It never passes a URL to a shortcut
file. These paths still require verification with installed browsers.

## Command output

Each list row is a JSON array containing keyword, title and raw template. Expand prints the resolved text or URL. For a Quicklink the first value after the keyword is the query. Additional values take the form `Name=value`. The CLI never opens a browser as part of expansion.

## Editing a search result

Select a Quicklink or snippet and press Ctrl+E (Cmd+E on macOS),
or choose Edit Quicklink or Edit Snippet in Actions. The editor
loads the saved template even when the search result shows an
expanded URL. Escape returns to the launcher. Saving or removing
requires confirmation and checks whether the original item changed.
Demo entries remain read-only.

## Entering a Quicklink argument

Type a keyword such as `gh` in the launcher and press Tab, or select a
Quicklink with a `{query}` placeholder and click **Enter Argument**. The
search field now accepts the argument alone. Escape cancels. Tab on an
empty field returns to root. Enter or Tab on a search term opens the
resolved URL, except that a leading `?` followed by Tab stages an AI
draft. Demo mode never opens the browser. A query is encoded once from
the original template each time it changes.

## Trigger storage

The standalone `snippets set` command and standalone importer limit new
triggers to 32 UTF-16 units. Control and MCP additions accept longer
triggers and a leading dash. Control imports accept up to 128 UTF-8 bytes,
so 32 four-byte emoji fit exactly. A leading hash would turn a row into a
comment and is rejected. ASCII spaces and control characters are rejected,
including embedded line breaks. The trigger is stored as text. Saving it
does not register a systemwide text replacement.

Keywords retain their original spelling in storage. Add, update, search
and remove compare Unicode lowercase forms. For example, `DÖcs` and
`döcs` identify the same Quicklink. No accent folding is performed.

## Compatibility decisions

* Snippets use the four Switchblade TSV fields. The decoder recognizes escaped tabs, newlines, carriage returns and backslashes and preserves literal tabs in the body. Updates leave unrelated records, comments, legacy headers and CRLF intact. Duplicate snippet keywords cannot be edited ambiguously.
* Quicklinks merge the ten built-ins with per-profile additions, overrides and `-keyword` removals. An edit retains existing symbol and browser metadata. URLs use HTTP or HTTPS. Substitution percent-encodes UTF-8 bytes using the RFC 3986 unreserved set. Replacements are never parsed again.
* Date, time and weekday placeholders accept signed offsets in minutes, hours, days, weeks, months and years. Uppercase M means calendar months and lowercase m means minutes. Month-end offsets clamp to the last valid date. Formatting uses the English Gregorian pattern subset from the reference.
* User-supplied clipboard and selection fields may be passed explicitly during expansion. The module never reads a live clipboard. Unset values expand to empty strings. The cursor token is removed without moving the caret. Required named arguments must be provided to the expand command.

## Import compatibility checks

The [import comparison](../tools/import_differential.py) runs 294 checks
against Switchblade v0.1.3. It creates separate disposable homes for each
executable and uses synthetic exports.

| Coverage | Checks |
| --- | ---: |
| Format detection, parser limits and dry-run diagnostics | 80 |
| Preview, apply, both collection lists and repeat preview for 31 exports | 155 |
| Preview and apply rejection for 17 unsupported or malformed files | 34 |
| Editing imported records through the CLI and MCP | 13 |
| Unicode keyword matching and removal | 12 |

The 80 format probes compare the complete JSON reply and exit status,
then verify that neither collection was created and the export stayed
unchanged. They include binary plist rejection, BOM-prefixed YAML and
XML, explicit format overrides, repeated flags and conflicting CSV
headers. Paired cases exercise the 1 MiB text limit, 8 MiB file limit,
16 levels of JSON nesting, 64 table columns and 2,000 entries.

For a control import, the first recognized header for each field wins.
Extra cells after a header are ignored. A headerless two-column export
requires exactly two cells per record. The standalone preview still
rejects duplicate headers. See [migration](migration.md) for the command
forms and write behavior.

## Named argument forms

For a Quicklink with both `{query}` and named fields, Tab starts with
the search term. Enter or Tab binds that term and opens the remaining
fields. A named-only link opens the form immediately.

Selecting a template at root or in Snippets and Quicklinks opens a form
when it contains named arguments. Tab and Shift+Tab cycle through up to
three distinct named fields followed by the search query if still needed.
Repeated names share a value. Additional names stay literal. Escape discards
the draft. An empty required input receives focus on submission. The form
previews the expansion and rechecks the saved source before use.

At root, Enter copies a snippet or opens the resolved link. **Copy URL**
resolves without opening. Inside the collection, the original Copy, Open
or Paste action is preserved. A changed or deleted template cannot be
submitted.

Writes are serialized under a profile lock and replace the destination atomically. The tests cover named fields, date offsets, UTF-8 escaping, TSV preservation, built-in removals and command round trips.

## Saved edits

Desktop snippets can have no keyword, including multiple manually selected
snippets. The editor compares their saved title and template to identify
the selection. It rejects indistinguishable duplicates. A named item can
be renamed if its new keyword is available. Snippets keep their row and
symbol. Renaming a Quicklink appends it and preserves its browser and icon.

The editor rechecks the original row after acquiring the collection lock.
It refuses an edit when the original has changed, checks the collection
again before replacement and avoids following symlink destinations. The
copy and open buttons resolve only the unchanged, saved template.
Non-cooperating writers can still change a file between the final check and
the atomic replacement.

For `ctl quicklinks add`, supply a nonempty value after each `--name`,
`--app` and `--symbol` option. Repeating an option keeps its last value.
MCP updates with `orig_keyword` keep omitted metadata. Explicit empty
strings reset the name to the keyword, the icon to `globe` and the
application to the default handler.

## Editor captures

```sh
silex --demo --headless-render editor.png --headless-mode snippets --headless-card edit-snippet
silex --demo --headless-render picker.png --headless-mode quicklinks --headless-card quicklink-apps-hover
```

The Snippets view accepts `snippets-empty`, `create-snippet`, `edit-snippet`
and `save-snippet`. The last two use a follow-up template and synthetic
clipboard text. No clipboard read occurs.

The Quicklinks view accepts `new-quicklink`, `edit-quicklink`,
`quicklink-apps` and `quicklink-apps-hover`. The example browser picker
uses a fixed list. It neither discovers installed applications nor registers
a handler. All editor captures disable saving, copying and opening.
