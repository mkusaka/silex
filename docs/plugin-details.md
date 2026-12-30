# Rendering guest detail and symbol tiles

The v0.1.3 [view codec](https://github.com/anomalyco/switchblade/blob/v0.1.3/libs/plugin/codec_view.blood)
sends Markdown text in a detail document or a list item's detail field.
The [reference renderer](https://github.com/anomalyco/switchblade/blob/v0.1.3/src/plugins/view_plugin.blood)
recognizes three heading prefixes. Silex renders lines beginning with
`# `, `## ` or `### ` in strong ink, preserving blank lines and wrapping
the remaining text. Richer Markdown syntax, URLs, HTML and image references
remain plain selectable text. The renderer cannot fetch resources,
open files or invoke guest actions from that text. The existing guest
text decoder limits each string to 2,048 characters and strips unsafe
controls while preserving tabs and line breaks in details.

A document has a scrollable body and a side column for metadata on
wide panels. Narrow panels place the metadata below the document.
Arrow keys move by one 18-point line. Shift with an arrow or Page Up
and Page Down move by eight lines. The guest can request bottom
alignment for new content. List details retain the title and subtitle
beside the selection when the panel is wider than 480 logical points.

## Icons

The guest list and grid fields `ic` and `tn` identify a built-in symbol
and a tint. The decoder accepts names from the extension icon catalog
and normalizes the reference color aliases. It discards unknown names.
No filename, network request, or plugin-supplied image loader is
involved. The host draws local vector tiles for the reference UUID,
Hacker News and GitHub guest symbols, plus a few common symbols.
Other symbols share an extension tile. The drawings approximate native
symbols. An absent or unrecognized item symbol or tint inherits the command
or widget setting, then the manifest setting. The same local symbol
catalog and tint aliases apply at each level. System glyphs still differ.

## Verification

The codec test covers a known symbol, color aliases, invalid types,
file-like strings and URLs. Desktop tests inspect styled text,
keyboard steps and rendering at two widths without a display.
