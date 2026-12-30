# Root widgets

Open **Widgets** to enable and reorder seven slots. Click a row or select it
with Up and Down and press Enter or Space to toggle it. Alt+Up and Alt+Down move the
selected slot. The Actions menu offers the same operations and a price
symbol editor. Press Ctrl+K on Linux or Windows, or Command+K on macOS.
Use the arrow keys and Enter inside Actions. Set Price Symbol selects
the existing ticker for replacement. Back dismisses the menu, clears a
ticker draft, then returns to search. Space toggles a slot only in an
empty editor. Pasted text stays in the editor. A valid draft replaces
the seven rows with a single Follow action and identifies the coin or
stock quote provider from local metadata. Invalid drafts have no
actions. Opening Actions suspends editing until the menu closes.

The preview and empty Root search show up to three available cards in
slot order. Inactive timers and players leave space for later cards. The default demo preview starts with one synthetic meeting.
Type a symbol and press Enter to follow it. From a Root cashtag such as
`$NVDA`, open Actions, filter for **Follow** and choose **Follow Price on
Root**. Live quote cards also have a **Follow on Root** button. Following
changes the saved ticker without fetching a price or moving the slot.
On an unconfigured Root, following a cashtag enables only Price. Existing
widget configurations keep their order and other switches. Saving a ticker such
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
Price opens a cashtag query and uses the local quote cache. A matching
`share/price-cache.tsv` quote is the fallback.

## Refreshing a price

On a focused Root price card, open Actions to change the symbol or
refresh it. Changing the symbol opens Widgets with the ticker selected.
Demo refresh leaves the card in place and reports that prices are fixed.

In Widgets, focus the enabled Price row while it is visible in the preview.
Open Actions and choose the provider-labeled Refresh command. Ctrl+R
(Command+R on macOS) on a focused Price card in Root or Widgets highlights
the same command. Press Enter to make the request. This is a one-time
opt-in. A stock request sends the saved symbol to Yahoo Finance.
The crypto action requests USD rates from Coinbase with CoinGecko as a
fallback for the supported set of coins. The result uses the same local
`cache/stock.json` or `cache/crypto.json` as the cashtag panel. A started
request may finish after leaving Widgets or changing the symbol.

Typing, following a ticker, opening Root and running the demo never
trigger a provider request. Refresh is unavailable in the demo, while
editing a symbol, for unsupported symbols, for hidden slots and during
another widget refresh. A late result for the previous symbol cannot
replace the current widget's label.

## Latest Clip

The card opens history and starts with its contents hidden. In a live
profile with Latest Clip visible, select the newest history entry. Choose
**Root preview…**, check the exact proposed text, then choose **Show on
Root for 1 minute**. The preview never follows subsequent copies. Images
show dimensions. Links, code, colors and text outside the short phrase
filter display generic labels. Review even a short phrase for private
information before sharing it.

The preview is kept in memory. Use **Remove from Root** in Clipboard to
end it early. Hiding Latest Clip or disabling history also clears it.
A change to the first history entry clears it when the panel observes
the change. Edits outside the app can take until the next history reload
or the one-minute timeout. The widget never polls the system clipboard.

## Next Meeting

By default, Schedule and Meetings open the corresponding views. With
Next Meeting visible, open Schedule in a live profile, then choose
**Actions → Share next on Root · 30m**. The first ongoing timed event or
one starting within 30 minutes in this filtered view takes precedence
over an all-day event in the Birthdays category. Only this one event's
title, times and optional meeting link are retained in memory. The action
does not read the calendar again. Return or the Join button opens a
recognized meeting link. Ctrl+Enter or Command+Enter opens Schedule.

The shared card expires at the event end or after 30 minutes, whichever
comes first. Use **Actions → Remove event from Root** to clear it sooner.
Hiding the slot also clears it. Changes in the source calendar do not
update this snapshot. Demo events cannot be shared.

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
silex --demo --headless-render follow.png --headless-mode widgets --headless-query BTC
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

### Layout and selection review

The pinned `widgets/widgets.blood` splits the 726-point strip into up to
three cards with eight-point gaps. When Schedule has an action and leads
a pair, it receives 446 points. Three-card edges align to half points.
Action pills measure 104 points, or 88 on cards narrower than 280 points.
At smaller window widths Silex caps the reserved area at half a card.
The customizer preview does not accept pointer input. The switch tracks
the row slot and snaps when reordering changes its occupant, as in
`views/view_widget_strip.blood`. The customizer keeps its 42-point rows.

The Space behavior follows `input/input_keys.blood` and the ticker draft
follows `widgets/price_widget.blood`. Geometry and synthetic input tests
cover these changes. The earlier dashboard measurements predate them.
