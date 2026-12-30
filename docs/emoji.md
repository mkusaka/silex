# Offline emoji search

Open Emoji and search for a name, alias, symbol or Unicode scalar. Examples include `thumbs up`, `:thumbs_up:`, `lgtm`, `flag japan`, `⌘` and `U+1F525`. Selecting an entry copies the full symbol, including any variation selectors or joiners. The eight-column grid renders native PNG strikes when it finds a supported system emoji font. Labels and copied Unicode remain independent of font coverage.

Search first tries exact names, name prefixes, word boundaries, substrings, keywords and informal synonyms. All terms in multi-word input must match the same entry. A failed single-term search tries subsequences and single edits, including transpositions. A curated bonus and original catalog order break ties. The desktop grid shows saved combos before the built-in catalog on an empty query.

The built-in catalog preserves all 1,979 distinct glyphs and names from the [Switchblade v0.1.3 catalog](https://github.com/anomalyco/switchblade/tree/v0.1.3/src/emoji), including 190 curated emoji, 1,717 additional entries and 72 Unicode symbols. The compact TSV has up to four columns per row, in order of glyph, display name, keywords and slang. It removes duplicate words and keywords already present in the name. It retains common slang on 308 rows. Some informal synonyms, personalized ranking and semantic suggestions remain outside this matcher.

The test suite checks unique catalog entries, stable top-k prefixes, common shortcodes, direct glyph lookup, developer aliases, multi-term exclusions, abbreviations and typos.

## Favorites

Select an individual tile and press **Ctrl+P** (**Command+P** on
macOS), or choose **Pin Favorite** in Actions. Repeating the command
removes the pin. The command works while Actions is open and leaves
saved combos and active drafts alone.

Clearing the search shows **Favorites** in saved order above **All**.
Each section starts on a fresh row. Horizontal steps cross the section
boundary. Vertical steps keep the current column or stop on the last
available tile of a partial row. Filtering preserves the normal search
order. Removing the final favorite restores the original unsectioned grid.

The profile stores one glyph per line in `config/emoji-favorites.tsv`.
Exact duplicates keep their first position. Both hash keycap spellings
survive comments and round trips. An imported skin-tone variant without
an exact catalog tile resolves to its base tile. Unpinning that tile
also removes the variants it represents. The store rejects stale writes
and files larger than one MiB. Demo edits stay in memory.

## Named combos

Choose **Make a Combo…** to start an empty draft and keep the current
search. Alt+Enter or Alt+click starts a draft with the selected tile.
Shift+Enter and Shift+click work too. While drafting, Enter or a click
adds the selected tile and clears the search. With no matches, Enter
adds a valid typed emoji run. A draft holds six emoji and accepts
a multi-emoji tile only when every cluster fits.

Click a draft slot to remove that emoji. With the search empty,
Backspace removes the last emoji and Ctrl+Backspace clears all six
slots. Both leave the draft open. Ctrl+Enter opens the name form.
Escape returns from that form to the draft. Escape in the draft
cancels it and clears the search. Use Command in place of Ctrl on macOS.

Outside a draft, type a run directly in search and use **Save combo**
or press Enter when no tile matches. A saved run offers rename and
confirmed removal in Actions. Open Actions with Ctrl+K, move with
Up and Down, and press Enter to choose. On supported
macOS and Windows hosts, **Paste in 3s** explicitly schedules a paste using
the existing focus and consent checks. Outside a draft, Enter and ordinary clicks copy the selected tile. Demo mode keeps edits local to the current grid and never copies
anything to the OS clipboard.

The starter set contains Always Has Been, This Is Fine, Ship It and Mind
Blown. The saved store is `config/emoji-combos.tsv`. Names are unique
after trimming and case folding, with a limit of 48 UTF-8 bytes. The
parser handles joined sequences, modifier skin tones, regional flag pairs,
tag sequences and keycaps, including a leading hash keycap. Malformed
stores and stale edits block writes. Reopen Emoji after external changes.
A profile supports at most 1,024 combos within a one MiB store.

The search index matches combo names, glyphs, `combo` and the catalog
names of individual glyphs. The Root shortcode search also checks saved
names. The built-in matcher remains available without loading a profile.

```sh
silex --demo --headless-render combo.png --headless-mode emoji --headless-card combo
silex --demo --headless-render new.png --headless-mode emoji --headless-card combo-new
silex --demo --headless-render offer.png --headless-mode emoji --headless-card combo-offer
```

## Attribution

The catalog and scoring logic are adapted from `emoji_data.blood`, `emoji_catalog_extra.blood`, `emoji_vibes.blood` and `emoji.blood`, copyright 2026 Anomaly under the [MIT license](../LICENSE). The following notice covers underlying Unicode and CLDR data. Names and annotations are repacked and filtered as described above.

```text
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 1991-2023 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.

```

## Rendering and navigation

Up and Down step by eight entries. Left and Right step by one. Page keys
advance five rows. The grid decodes only the visible cells and keeps at
most 128 textures or fallback decisions in the active panel. Scroll and
keyboard navigation preserve complete Unicode clusters when composing runs.

No font files ship with Silex. The picker checks conventional system font
locations for Noto Color Emoji, Apple Color Emoji and Segoe UI Emoji.
It resolves simple glyphs and direct OpenType ligatures and uses embedded
PNG bitmap strikes. Unsupported outlines, color layers and shaping rules
fall back to the regular UI font. In particular, some Windows fonts have
no PNG strikes. Linux rendering tests exercise the installed Noto font
when available and cover a joined astronaut, a flag and a skin tone.
