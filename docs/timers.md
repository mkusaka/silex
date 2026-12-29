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

The timer dashboard offers six presets, free-form duration entry, pause, resume, reset, removal and clearing completed timers. Set the signed seconds control and select Adjust on a running or paused timer to change its duration. The panel refreshes once a second while visible. The live panel and CLI share the same profile.

Demo mode starts four synthetic timers in memory. Espresso is complete, Roast is paused, and Pasta and Tea are running. It shares parsing and transitions with the live profile and never opens the timer store. Changes survive navigation within the demo session and disappear on exit.


### Timer captures

Use `--headless-timers empty` for an empty dashboard or `single` for Pasta
with 462 seconds left out of 720. These two capture fixtures use a fixed clock
so repeated frames agree. Normal interactive demo timers continue to tick.

```sh
silex --demo --headless-render timers.png --headless-mode timers --headless-timers single
```
