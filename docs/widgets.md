# Root widgets

Open **Widgets** to enable and reorder seven slots. The preview and empty
Root search show up to three enabled slots in order. Saving a ticker such
as `AAPL`, `BRK-B` or `BTC` enables Price. Move it into the first three
enabled slots to make it visible. A fresh installation keeps the Root
strip hidden until Save. The preferences use the Switchblade v1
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
