# Timers

A root query must begin with `timer`, `countdown` or `pomodoro`. The Timers view and CLI also accept an unprefixed duration. Bare numbers mean minutes. Clock notation accepts minutes and seconds or hours, minutes and seconds. Duration components use fixed-point arithmetic with five decimal places and round once after summation. The accepted interval is one second through 24 hours.

## Commands

```sh
silex timers presets
silex timers start 1h30m Laundry
silex timers start pomodoro
silex timers list
silex timers pause 1
silex timers add 1 60
silex timers resume 1
silex timers reset 1
silex timers remove 1
silex timers clear-done
```

The add operation accepts a signed number of seconds. Commands return JSON. Listing returns an array, while starting or changing a timer returns its own record. Pause freezes the remaining duration. Resume computes a fresh deadline. Reset arms a timer for its full adjusted duration. Completed timers require a reset before they can run again.

## Persistence

The shared profile's `timers.tsv` uses `SWITCHBLADE_TIMERS_V1` and reads the legacy `KNIFE_TIMERS_V1` header. Fields preserve tabs, line breaks and literal backslashes. A file lock serializes state changes and profile writes use the launcher's atomic save routine. Invalid records block writes to preserve existing data.

The state machine reports an expiration once while running. Expirations during downtime reopen as completed without stale alerts. The CLI itself does not run a background notification service. The tests advance an injected clock and exercise persistence across separate command calls.


## Desktop

The timer dashboard shows a large clock for the selected timer, with its
label, local end time or paused state, elapsed progress and two controls.
The list below has its own progress bars. The panel refreshes once a second
while visible. The live panel and CLI share the same profile.

Type a duration and label and press Enter to start the preview. With an
empty field, use the arrow keys to select a timer or one of six presets.
Enter toggles a running or paused timer, restarts a finished one or starts
the selected preset. Space also works with an empty field. Click a timer
to select it or double-click it to toggle or restart it. The +1m button
extends the highlighted timer. Finished timers offer Dismiss and Restart.

Use Command on macOS and Control elsewhere for these shortcuts.

| Key with modifier | Result |
|---|---|
| 1 through 6 | Start the corresponding preset |
| R | Reset selected timer |
| Backspace | Remove selected timer |
| Shift and Backspace | Clear finished timers |
| K | Toggle the action menu |

The action menu also accepts a signed adjustment in seconds for the
selected running or paused timer and lists individual controls for all
timers. Back closes the menu first, clears a draft or error next, then
returns to search. Changed digits in the selected countdown roll together for 320 ms.
Changing the timer, pausing, editing the deadline, skipping a tick, crossing
an hour-width boundary or disabling animation uses the new time directly.

Demo mode starts four synthetic timers in memory. Espresso is complete, Roast is paused, and Pasta and Tea are running. It shares parsing and transitions with the live profile and never opens the timer store. Changes survive navigation within the demo session and disappear on exit.


### Timer captures

Use `--headless-timers empty` for an empty dashboard or `single` for Pasta
with 462 seconds left out of 720. These two capture fixtures use a fixed clock
so repeated frames agree. Normal interactive demo timers continue to tick.

```sh
silex --demo --headless-render timers.png --headless-mode timers --headless-timers single
```

### Paired Linux rendering check

The initial `timers` comparison at tolerance 8 changed 331,771 pixels out
of 1,380,000 (24.04%). Moving the clock, list, quick starts and footer into
the reference layout reduced that to 78,663 pixels (5.70%). RGB mean
absolute error went from 12.7686 to 4.4303. These measurements preceded
the rolling digit and icon refinements. The two demo programs sample the
clock independently and may show slightly different times. The comparison
does not establish exact rendering equality.

A follow-up after rolling digits and icon drawing measured 78,841 changed
pixels (5.71%), RGB mean absolute error 4.4292 and tile mean absolute
error 2.0756. Wall clock labels and countdown seconds remained dynamic.

## Desktop expiry alerts

The live window watches the timer profile and requests a repaint for the
next known deadline. It sends a local, silent notification for each timer
observed running that reaches its deadline. Timers that expired before
startup are excluded. Changing a deadline, pausing or removing a timer
replaces its pending alert. A shell notification service or permission may
be unavailable. The launcher also reports a completion in its footer.
No separate alarm process is installed. Multiple independent launchers
may each alert on the same observed expiry. An external timer edit is
noticed on the next window update, which can be later than a short timer
started entirely outside the launcher.

Tests check state transitions and the constructed Linux, macOS and Windows
notification arguments without starting any desktop notification program.
