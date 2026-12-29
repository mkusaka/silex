# Media controls

The menu has six explicit actions. Listing actions or constructing a dispatch plan never opens a player or reads playback state. Only activation should call `media::run`. The dispatcher matches a complete key, passes fixed arguments, ignores child output and stops waiting after five seconds before attempting to terminate the helper. Success means the helper reported delivery. A player can still ignore the request.

| Action key | Linux | macOS | Windows app command |
| --- | --- | --- | --- |
| play-pause | playerctl play-pause | playpause | 14 |
| next-track | playerctl next | nextTrack | 11 |
| previous-track | playerctl previous | previousTrack | 12 |
| toggle-mute | wpctl set-mute | toggle output mute | 8 |
| volume-up | wpctl set-volume +10% | add 10 points | 10 |
| volume-down | wpctl set-volume −10% | subtract 10 points | 9 |

Linux playback requires `playerctl` and an MPRIS player. The tool selects the player. Volume uses WirePlumber's `wpctl` on the default output with an upper limit of 100% for increases. Install these tools on the desktop session's executable path.

macOS uses the system script interpreter. Playback prefers a running Music or Spotify instance that is playing, with Music first on ties. Automation permission can be required. Playback does not target browsers. System volume is clamped to 0–100 and some digital outputs have no software volume control.

Windows uses Windows PowerShell without a profile, then sends a WM_APPCOMMAND message to the shell window. The OS controls the volume step. This requires a running shell and permission to load the fixed user32 declarations.

The unit tests inspect all 18 dispatch plans and reject unknown keys without launching helpers. They do not exercise physical audio devices, system permissions or live players.
