# Snippets and Quicklinks

Choose Snippets or Quicklinks from the launcher. Search terms match across
the title, keyword and template. Use Up and Down to select a result. The
preview shows expanded dates and times, token names and the character
count for snippets. A Quicklink shows its URL template, source, trigger
and destination. Previews never read the selection or system clipboard.

| Input | Result |
|---|---|
| Enter | Open a Quicklink or use a snippet. Templates requiring values open the editor first. |
| Double click or Ctrl+E | Edit the selection. |
| Ctrl+N | Start a new entry. |
| Ctrl+R | Refresh saved entries. |
| Right click or Ctrl+K | Show available actions. Up and Down move within the menu and Enter runs the selected action. |
| Escape or Back | Dismiss the current layer, clear a search, then return to the launcher. |

Use Command in place of Ctrl on macOS. With the search field empty, the
Copy shortcut copies the selected expansion. A snippet's primary action
uses the delayed paste control where supported, and copies on other
platforms. Paste is unavailable if clipboard support is disabled. Switch to the destination during the
three-second countdown. Quicklinks open through the system handler.

Save and Remove require confirmation. Saved keywords stay fixed. To
change a keyword, create the replacement first. Named arguments use one
`name=value` pair per line. The editor checks for duplicate keywords and
rechecks the saved entry before editing or activation. Independent changes
between this check and a subsequent CLI operation remain possible.
Refresh before retrying a conflict. The editor shares the CLI file format,
lock and validation.

Entries imported without keywords are visible but cannot be edited in
place. Demo mode uses built-in Quicklinks and synthetic snippets. It
allows form previews but disables saves, launches and clipboard writes.
A headless demo consumes its initial filter once so clearing a search
survives repaint.

## Visual comparison

Run `python3 tools/live_visual.py --reference "$SILEX_REFERENCE" --binary "$SILEX_BINARY" --scene snippets --scene quicklinks --tolerance 8 --report-only`.
On Linux, the first split-view implementation reduced the fraction of
changed pixels from 34.34% to 3.55% for Snippets and from 33.38% to 4.59%
for Quicklinks against the pinned v0.1.3 demo. Subsequent edits refined the
Return key, bug icon, and keyword badge. Text rasterization, icon geometry
and spacing still differ. Date expansion depends on the current day.
