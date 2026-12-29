# Root widgets

Open **Widgets** to enable and reorder seven slots. Click a row or select it
with Up and Down and press Enter to toggle it. Alt+Up and Alt+Down move the
selected slot. The Actions menu offers the same operations and a price
symbol editor. Press Ctrl+K on Linux or Windows, or Command+K on macOS.
Back dismisses the menu, clears a ticker draft, then returns to search.

The preview and empty Root search show up to three enabled slots in
order. The default demo preview starts with one synthetic meeting.
Type a symbol and press Enter to follow it. Saving a ticker such
as `AAPL`, `BRK-B` or `BTC` enables Price. Move it into the first three
enabled slots to make it visible. A fresh installation keeps the Root
strip hidden until the first edit. Changes save immediately in a live profile.
Demo edits are local to the preview session. The preferences use the Switchblade v1
`config/widgets.tsv` format.

Press Up from the first result to enter the strip. Left and Right move
between cards, Down returns to results and Enter takes the selected
card's primary action. The timer pill pauses, resumes or dismisses the
selected countdown. Its body opens Timers. The media control sends an
explicit play/pause command. Weather reads the last local forecast.
Price displays a matching local `share/price-cache.tsv` quote when present
and opens a cashtag query. The strip does not fetch prices or forecasts.

Live Schedule and Meetings open the corresponding views. Clipboard opens
history without displaying its contents on Root. OpenCode opens the chat
composer. The live strip does not inspect calendar events, clipboard
contents, chat turns or player metadata to populate the cards. These
tiles remain available as launchers when no source is active.

## Isolated checks

```sh
silex --demo --headless-render strip.png --widgets weather,price:BTC,timer --headless-strip
silex --demo --headless-render preview.png --headless-mode widgets --widgets schedule,weather
```

`--widgets` overrides the order for a demo and `--headless-strip` selects
the first card. The fixture recognizes schedule, weather, clipboard,
opencode, timer, now_playing and price, along with upstream aliases such
as calendar, clip, chat, countdown and music. Demo controls stay in
memory. Tests cover TSV ordering, fallback defaults, quote validation,
selection bounds, navigation, timer controls and demo isolation.

## Dashboard comparison

At tolerance 8, a pair of Linux 1500×920 demo frames for Widgets differed
in 110,264 pixels (7.99%) after the switch and preview layout change.
The prior frame differed in 297,506 pixels (21.56%). Mean absolute RGB
error fell from 12.1083 to 6.3459 and tile mean absolute error fell
from 10.6018 to 2.1711. This measures the customizer in its default state.
The keyboard tests separately check toggle, reorder and follow behavior.
