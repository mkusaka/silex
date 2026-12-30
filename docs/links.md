# Navigation links

A single link passed directly to a desktop build opens a launcher panel.
Use the control interface for a session that is already listening on a
local socket. Quote the URL to keep shell metacharacters in the argument.

```sh
silex 'silex://search?q=2+2'
silex 'silex://mode/dict?q=quartz'
silex 'silex://mode/prefs?tab=appearance'
silex ctl --socket "$SOCKET" open 'silex://mode/emoji?q=smile'
```

The last example assumes an existing desktop socket. A successful
control request returns an `opened` receipt with the mode and session
visibility. The receipt omits the query and search results. A standalone
control call uses a new session, and a headless daemon tracks logical
visibility without showing a window. See [automation](automation.md).

## Routing

Silex accepts `silex://` and the reference `switchblade://` scheme in
explicit input. Live `switchblade://` commands and views must be listed for
the current platform. This includes aliases. The Permissions tab requires
macOS or Windows, and Storage requires macOS. The Silex scheme can reach
additional portable implementations. Demo lookup covers all platforms.
In live profiles, enable GIF Mode in Settings > Labs to expose the GIF
command in search and accept GIF links. Disabling it preserves aliases
and hides the command again. Demo profiles keep the view available.

Scheme, route and mode names are case insensitive.
`search` selects the root. `mode/NAME` selects one of the views below.
A single trailing slash is optional. Each alias inherits the same query
rules as its destination. This follows the v0.1.3 mode parser in
`src/control/control.blood` and the route checks in
`src/control/deep_link.blood` for supported navigation views.

| Name | Other names | Optional parameter |
| --- | --- | --- |
| root | main, home | q |
| clipboard | clip | q, direct desktop only |
| gif | gifs | q |
| audio | sound, volume | q |
| bluetooth | bt | q |
| camera | cam, mirror | |
| speedtest | | |
| emoji, weather | | q |
| processes | proc, procs, kill | q |
| dictionary | dict, define, thesaurus, etymology, etym | q |
| timers | timer, countdown | |
| tabs | tab | q |
| windows | window, win, switcher | q |
| menu_items | menu-items, menuitems, menus, menu | q |
| calc-history | calc_history, calchistory | q |
| schedule | calendar, cal | q |
| contacts | contact, people, addressbook | q |
| monitor | system-monitor, system_monitor, sysmon | |
| translate | translator, translation | q |
| chat | opencode, ask | q |
| storage | disk | q |
| widgets | widget | |
| snippets | snippet, snip | q |
| quicklinks | quicklink, ql | q |
| settings | prefs, preferences | tab |
| studio3d | 3d, app-icon, app_icon, icon | |
| onboarding | welcome, tour | |
| file | files | q |
| app, calculator | | q |

The final two rows are Silex extensions. A parameter is optional and
can only appear once. Use `%20` for spaces. A literal `+` stays a plus,
including in `c++`. Values are percent-decoded once and must be valid
UTF-8. Raw links are limited to 4,096 bytes and decoded values to 1,024
bytes. Raw ASCII whitespace, control characters, fragments, malformed
escapes, duplicate fields and extra path segments are rejected.

Settings accepts `general`, `search`, `appearance`, `hotkeys`, `clipboard`,
`extensions`, `opencode`, `updates` and `labs`. The `permissions` tab is
available on macOS and Windows. Selecting a tab in a live desktop
cancels pending login review and shortcut capture.

## Limits and platform integration

- Root searches supplied by a link use local results. Inline plugin
  providers do not receive the draft until the user edits it. Switching
  views drops the previous inline selection and pending query.
- A query prefills a view without submitting it. For example, `kill`
  selects the process list and cannot signal a process. Dictionary
  aliases select the dictionary view. The URL does not force a subtab.
  View availability and filter behavior depend on the local adapter.
- Audio and Bluetooth links open a filtered device list over the root
  view. Even a device command key is literal filter text. Opening a link
  cannot pair or connect devices, switch endpoints or change volume.
  The initial inventory uses [passive discovery](native.md#device-actions-and-audio-favorites).
- Camera and speed test links show a landing page with **Start** and
  **Cancel**. Neither accepts parameters. Start opens camera controls or
  checks for the bundled speed test tool. Discovery, preview and actual
  measurement each require a further user action. No plugin worker is
  started if the speed test tool is unavailable. Escape cancels the page.
- `command/ID` accepts the 33 built-in navigation actions marked `open`
  in the [reference catalog](../src/control/offline/discovery.tsv).
  Omit the `cmd:` prefix, as in `silex://command/emoji`. These URLs accept
  no parameters. Opening `create_snippet` starts a draft if the editor is
  idle. It never saves it.
- A direct desktop link can also select one of the 31 actions marked
  `stage`. The root panel shows only the visible built-in with the
  matching ID. No search, alias or plugin can replace it. The user must
  activate the row separately. Normal confirmations still apply.
  Control requests reject these links. Plugin, uninstall and immediate execution routes are
  blocked. Clipboard and Paste Deck require a direct desktop link. The reference discovery catalog
  describes upstream policy and grants no Silex execution permissions.
- Debian and RPM install a desktop entry for `silex://`. The AppImage
  includes a relocatable entry. The desktop environment decides whether
  to offer an installed handler. Windows Setup has an optional protocol
  task. Neither platform takes over the reference scheme.
- The managed archive installer registers no shell handler. A bare URL
  starts a desktop process without forwarding it to a running instance.
  The macOS bundle includes an optional [link receiver](packaging.md#macos-link-receiver).
  Explicit CLI navigation and desktop sockets work without enrollment.

## Local background commands

Use `silex --demo run-link 'silex://command/window_left_half'` to print
the resolved command ID without performing an operation. The explicit
`run-link` subcommand accepts exactly the 46 actions marked `run` in the
pinned catalog. It rejects arguments in the URL, hidden commands, other
policies and user-defined aliases. Without `--demo`, supported media,
window and desktop actions affect the current session. Local platform
support still applies. A catalog refresh affects the invoking process.
Confetti needs a desktop window.

The reference can run these commands from a registered URL. Silex requires
a separate local invocation so an external web page cannot trigger desktop
changes. Neither the single-URL entry point nor the control socket opts in.
