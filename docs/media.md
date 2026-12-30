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
The desktop and player can still ignore delivered requests. Root actions
and widget controls use a worker so a slow helper does not block the UI.
The demo displays the transport label or adjusts the local fixture. A
busy worker refuses an additional command. Transport completion invalidates
the cached track. A new metadata request waits for the next visible widget
refresh, so a disabled widget cannot start background work.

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
This module writes no listening history. The reference NOW record parser
retains its artwork field as opaque text for fixture compatibility.

## Host adapters

Linux uses `playerctl --all-players metadata` for MPRIS players. Playing
outranks paused, a title breaks ties within a state and the bus name provides
a stable final order. A control request samples players again, then passes
the validated instance name as a separate argument. If playerctl discovery
fails, the fallback uses `busctl --user` to inspect up to 16 acquired MPRIS
names within the lookup budget. It requests typed JSON properties, never
auto-starts a D-Bus service and sends only one method call for the selected
action. If neither lookup locates a target, playerctl selects the player.
A widget action instead checks the bus shown by the card. If another
player has begun playing since the last display refresh, the button still
operates on the original paused or playing player. A disappeared or stopped
session rejects the operation. The fallback queries only the displayed
bus and never retries a transport command after delivery.
Volume uses WirePlumber's `wpctl` on the default
output with a 100% upper limit for increases.

macOS uses system JavaScript for Automation. Background metadata reads
first check that Music or Spotify is running and that Automation access
is already granted. A failed permission check leaves metadata unavailable.
An explicitly chosen transport action may prompt for permission. Music wins
ties between equally active players. A root transport action prefers
playing over paused and paused over stopped, skipping inaccessible players.
A widget action only considers the displayed Music or Spotify instance.
Fast-forwarding and rewinding count as active playback.
Music reports duration in seconds and
Spotify reports milliseconds. System volume uses AppleScript and clamps
values to 0–100.

When neither player reports an active track, the macOS reader checks the
front tab of already authorized Brave, Chrome and Safari, in that order.
Only HTTPS YouTube watch pages, YouTube Music, Spotify Web and SoundCloud
qualify. The tab URL stays inside the helper. The title is a read-only
hint. A matching page may be paused or silent. Silex does not inject page
scripts, simulate media keys or use private MediaRemote APIs.

Windows PowerShell reads the current Windows media session and its timeline.
Playback uses session methods first. Toggle and track navigation can fall
back to WM_APPCOMMAND if no session is available or the session explicitly
rejects the request. The dispatcher never retries an operation after a
timeout or an unconfirmed send. Explicit Play and Pause require an active
session. For a widget command, the current session must still have the
displayed application ID. That check identifies the app, not an individual
tab or track. A widget request never falls back to a shell key.
The Windows shell controls volume step size.

## Artwork

Desktop builds keep a single thumbnail in the live snapshot. The Rust
decoder accepts static PNGs up to 4 MiB, 4096 pixels per dimension and
four million source pixels. It skips text and color profile chunks and
returns only RGBA pixels with a longest side of at most 128 pixels.

- Linux accepts inline PNG data and regular PNG files within the user's
  XDG cache. A local file must have a canonical path with no symlink
  traversal. Remote authorities and HTTP URLs are ignored.
- Music on macOS can provide embedded artwork after the same Automation
  check. ImageIO generates the thumbnail. Silex ignores remote Spotify URLs.
- The Windows session can expose a local thumbnail stream. PowerShell
  bounds the input, uses Windows Presentation Foundation to resize the
  image and returns a small PNG alongside the metadata.

Artwork is optional. Silex never requests remote artwork or writes an
artwork cache. If unsupported, the widget can use its media icon.

## Verification and limits

Tests cover malformed and complete NOW rows, time arithmetic, duplicate
refreshes, invalidation during refresh, stale sessions, copy formatting,
player ordering, exact command plans and single delivery through a mock
runner. Desktop tests also cover PNG dimensions, alpha, malformed data,
cache boundaries and symlink refusal. Run `node src/media/mock_snapshot.cjs`
to check denied access, absent applications, duration units, browser
host filtering, selection with both players running, a displayed player
that has stopped and a delivery error without a retry.

No tests here control real playback. Actual desktop permissions, the
macOS scripting bridge and Windows session behavior require native checks.
The OS-specific image converters have not run on physical hosts. Linux
busctl checks used synthetic JSON replies. The local sandbox denied
socket creation for an isolated D-Bus session.
