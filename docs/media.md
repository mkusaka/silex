# Media controls and Now Playing

The root menu has six explicit media actions. Constructing the menu or a
command plan never opens a player. The widget also supports distinct Play
and Pause requests. A request to play must never accidentally pause the
player, or vice versa.

| Action key | Linux | macOS | Windows |
| --- | --- | --- | --- |
| play-pause | playerctl play-pause | playpause | TryTogglePlayPauseAsync, then shell 14 if unavailable or rejected |
| next-track | playerctl next | nextTrack | TrySkipNextAsync, then shell 11 |
| previous-track | playerctl previous | previousTrack | TrySkipPreviousAsync, then shell 12 |
| toggle-mute | wpctl set-mute | toggle output mute | shell 8 |
| volume-up | wpctl set-volume +10% | add 10 points | shell 10 |
| volume-down | wpctl set-volume −10% | subtract 10 points | shell 9 |
| play, pause | playerctl play, pause | play, pause | TryPlayAsync, TryPauseAsync |

The dispatcher accepts complete keys and runs fixed commands without a
shell expression built from track data. It uses a five-second helper budget.
The desktop and player can still ignore delivered requests.

## Metadata and timing

The [Now Playing widget](widgets.md) and **Copy Now Playing** use the same
provider and selection rules. Copy requests a fresh active track and returns
`Title — Artist`, or just the title when no artist is available. Both paused
and playing tracks qualify. A stopped player or empty title produces no copy.

The widget keeps one in-memory snapshot and schedules at most one background
read while visible. Successful reads and failures both delay the next
automatic attempt for 30 seconds. Invalidating after a transport action
discards any in-flight result that predates that action. A frozen fixture
never starts a provider. The demo uses the reference 1:42 position in a
4:03 track.

The display derives elapsed seconds from the sampled position and clock.
It holds a paused position, clamps to a known duration, and omits progress
when the duration is unknown. The one-second UI tick does not require
one-second OS polling. Each read is limited to 64 KiB and five seconds.
This module writes no listening history, downloads no artwork and opens
no artwork path. The reference NOW record parser retains its artwork field
as opaque text for fixture compatibility.

## Host adapters

Linux uses `playerctl --all-players metadata` for MPRIS players. Playing
outranks paused, a title breaks ties within a state and the bus name provides
a stable final order. A control request samples players again, then passes
the validated instance name as a separate argument. If the lookup fails,
playerctl selects the player. Volume uses WirePlumber's `wpctl` on the default
output with a 100% upper limit for increases.

macOS uses system JavaScript for Automation. Background metadata reads
first check that Music or Spotify is running and that Automation access
is already granted. A failed permission check leaves metadata unavailable.
An explicitly chosen transport action may prompt for permission. Music wins
ties between equally active players. Music reports duration in seconds and
Spotify reports milliseconds. System volume uses AppleScript and clamps
values to 0–100.

Windows PowerShell reads the current Windows media session and its timeline.
Playback uses session methods first. Toggle and track navigation can fall
back to WM_APPCOMMAND if no session is available or the session explicitly
rejects the request. The dispatcher never retries an operation after a
timeout or an unconfirmed send. Explicit Play and Pause require an active
session. The Windows shell controls volume step size.

## Verification and limits

Tests cover malformed and complete NOW rows, time arithmetic, duplicate
refreshes, invalidation during refresh, stale sessions, copy formatting,
player ordering, exact command plans and single delivery through a mock
runner. A separate local JavaScript mock checked denied access, absent
applications, duration units and selection with both players running.

No tests here control real playback. Actual desktop permissions, the
macOS scripting bridge and Windows session behavior require native checks.
The provider does not yet cover the reference's Linux busctl fallback,
macOS MediaRemote or browser tabs, or artwork rendering.
