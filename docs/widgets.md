# Root widgets

Open **Widgets** to enable and reorder seven slots. Click a row or select it
with Up and Down and press Enter to toggle it. Alt+Up and Alt+Down move the
selected slot. The Actions menu offers the same operations and a price
symbol editor. Press Ctrl+K on Linux or Windows, or Command+K on macOS.
Use the arrow keys and Enter inside Actions. Set Price Symbol selects
the existing ticker for replacement. Back dismisses the menu, clears a
ticker draft, then returns to search.

The preview and empty Root search show up to three available cards in
slot order. Inactive timers and players leave space for later cards. The default demo preview starts with one synthetic meeting.
Type a symbol and press Enter to follow it. Saving a ticker such
as `AAPL`, `BRK-B` or `BTC` enables Price. Move it into the first three
available slots to make it visible. A fresh installation keeps the Root
strip hidden until the first edit. Changes save immediately in a live profile.
Demo edits are local to the preview session. The preferences use the Switchblade v1
`config/widgets.tsv` format.

Press Up or Home from the first result to enter the strip. Left and
Right move between cards. Down returns to the first result and End
moves to the last. Enter takes the selected card's primary action. The timer pill pauses, resumes or dismisses the
displayed countdown. With the strip configured, an active countdown can
occupy its slot even when the timer switch is off. It never displaces
three earlier cards. The timer card prefers the first timer due, then the first paused
timer, then the first completed timer. Running and paused timers show
elapsed progress. A finished card shows its duration and a Dismiss button. Stale actions leave the profile
unchanged. Its body opens Timers. Weather shows the latest available
conditions and saved city.
Price displays a matching local `share/price-cache.tsv` quote when present
and opens a cashtag query. The strip does not fetch prices.

Live Schedule and Meetings open the corresponding views. Ctrl+Enter
or Command+Enter on the meeting card opens Schedule. Clipboard opens
history without displaying its contents on Root.

## Now Playing

An enabled Now Playing slot among the first three visible slots can
request a local player snapshot when Root or the widget preview is
visible. The worker checks at most once per 30 seconds unless the
user activates playback. The widget shows the title, artist, elapsed
time and duration where available. Paused playback is labeled. The
card disappears if no active track is reported. Clicking Play or Pause
requests that action and invalidates the snapshot.

Silex keeps media metadata and cover images in memory. The strip displays
a cropped thumbnail from the [media adapter](media.md) when available,
or a music note otherwise. Disabling the slot drops the texture on
the next sync. Browser tab fallback entries have no Play or Pause
controls, so selecting one cannot control an unrelated player. The demo uses a synthetic clock and playback state. Disabled
and out-of-range slots do not start a metadata read. Tests use a frozen
snapshot and verify that a disappearing player cannot redirect Enter
to an unrelated card.

## Weather refresh

Save a city in Weather, enable the Weather widget and select **Refresh on
Root · 15 min** in the forecast view. This opts in for the current process.
The strip checks only when the saved city matches and Weather is one of
the visible Root cards. It uses the same Open-Meteo request as a manual
refresh. Matching Switchblade's weather timing, a reading expires after
900 seconds and an unsuccessful request waits 120 seconds before retry.
A manual refresh remains available in Weather. Changing the search field
clears consent. Silex keeps new readings in memory until **Save offline**
is clicked. The widget preview and demo never request a forecast.

## Resuming OpenCode

When OpenCode is a visible slot, returning directly to Root from a
completed OpenCode chat keeps up to eight exchanges in memory for five
minutes. Root shows the turn count and **Resume**. Click the card body
for a fresh composer or activate **Resume** to restore the conversation.
Resuming verifies that the profile, endpoint and model still match.
Sending another question remains explicit. Unsent drafts, external
sessions and active requests are excluded. The session handle used by
**Open in OpenCode** is released when leaving the chat.

Switchblade can show the latest prompt and background session status.
Silex keeps the prompt off Root and does not poll other sessions.
Opening a different tool, opening a fresh composer or reaching the
timeout clears the parked conversation.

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
