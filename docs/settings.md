# Local settings

## Desktop

Open **Preferences** from the launcher. Use Tab and Shift+Tab to cycle through the sections. Type to filter across sections, then use the arrow keys and Enter to open a row. Back or Escape returns to the overview. Platform-specific options appear only on the corresponding systems. Select a value, choose **Save** to apply the validated option, or use **Restore default** to remove an override. In a list, add items individually and use the arrows to reorder them.

When the footer shows **Change**, use Left and Right to cycle presets
without leaving the filter. The choices wrap in either direction. Shift
and modified arrows keep their text editing behavior. Window gaps cycle
through 0, 4, 8, 12, 16 and 24 points. The glass row on macOS and Windows cycles built-in
presets followed by readable saved slots. The command-line config enum
continues to accept built-in names only.

Arrows save ordinary presets immediately. The reference also applies
clipboard limits immediately, which can permanently prune history.
Silex shows the proposed retention, item cap or byte cap until Enter
confirms it. Escape, changing rows or editing the filter cancels the
proposal. Demo presets affect memory only.

In **Search → Applications** or **Search → Commands**, type a name or alias, then use the arrow keys or click a row. Save an alias with Enter or **Save alias**. The item editor also lets you clear the alias, pin the item first, unpin it, change its visibility, or reset its learned usage. Hidden items remain visible here so you can restore them. If the Preferences command itself is hidden, run `silex settings unhide command:settings` while the launcher is closed.

**Hotkeys → Shortcut** registers the requested shortcut immediately when the desktop has an active shortcut manager. It keeps the old shortcut until both registration and saving succeed. Without an active manager, Save persists the choice for the next launch. Restore default clears both the typed override and the older text binding, so subsequent launches follow system availability. Ranking clears all learned preferences after confirmation. Item edits update the live session immediately. Demo edits affect only memory, and the Shortcut tab is disabled in demo mode.

**Search → Aliases** sorts saved aliases by name. Use Up or Down to select
a row, Enter to edit it and Backspace to remove it. Escape cancels an edit.
Unavailable applications show only their filename. Their aliases can still
be renamed or removed without opening the application.

The desktop tests drive egui with synthetic pointer and text events using an isolated profile. They cover filtering, alias editing, pinning, visibility, confirmation before clearing usage, saving a shortcut and avoiding writes during a demo.

## Launching a settings view

Use `--settings-tab` with `general`, `search`, `appearance`, `hotkeys`,
`clipboard`, `extensions`, `opencode`, `permissions`, `updates` or `labs`.
The permissions section is hidden on Linux. Use `--settings-page` with
`--demo` for one of the 30 synthetic subviews listed in
[startup.rs](../src/startup.rs). Neither flag changes the initial view of
future launches. The demo password page displays fixed masking characters.
Hotkey conflict, Hyperkey permissions and personal AI examples demonstrate
states without registering system shortcuts, requesting permissions or
contacting a provider.

```sh
silex --demo --settings-tab clipboard
silex --demo --headless-render currency.png --settings-page currency
silex --demo --headless-render ignored.png --settings-page ignored-patterns
```

For an existing installation see [profile migration](profile-migration.md).

## Login

On macOS and Windows, select **Preferences → General → Login** to record a startup
preference in the profile or open the relevant system panel. These are
separate actions. The `launch_at_login` value records a preference only.
The operating system determines whether Silex runs at login.

- On macOS, **Open Login Items** opens System Settings. Use the installed
  Silex.app when adding or removing a login item.
- On Windows, **Open Startup Apps** opens the Windows settings page.
  The portable ZIP does not register an entry, so Silex may be absent.
- Linux delegates startup to the desktop environment. The Login tab gives
  guidance only.

Demo mode disables both actions. The launcher never installs a script or
changes startup registration on its own.

## Moving favorites

Press Ctrl+P or Command+P to toggle a catalog favorite from root or the
Actions menu. New favorites go after existing ones. Calculations, live
results and dictionary queries do not create saved favorites.

With the root search field empty, select a pinned result. Press Ctrl+Shift+Up
or Ctrl+Shift+Down to move it one place. Use Command on macOS. The pinned
result stays selected, and movement stops at the first and last pin. The
same moves appear above **Unpin Favorite** in the Actions menu when available.
Dragging a pin and using these shortcuts update the same order.

## Command line

Use `silex settings show` to inspect the configured hotkey, ordered pins, aliases and hidden keys as JSON. This read creates no directories or files. The output can contain local paths. It omits usage history and clipboard data.

Use the exact stable key from a search result. Quoting is necessary for keys containing spaces.

```sh
silex settings show
silex settings alias command:clipboard cb
silex settings pin command:clipboard
silex settings pin command:emoji 1
silex settings hide command:emoji
silex settings unhide command:emoji
silex settings unpin command:emoji
silex settings unalias command:clipboard
```

Aliases are trimmed, lowercased, unique and limited to 16 UTF-8 bytes. Pins use zero-based positions and default to the front. Hiding suppresses the result while preserving its pin and alias. These settings use `config/overrides.tsv`. Unrelated settings rows are preserved.

## Global shortcut

```sh
silex settings hotkey
silex settings hotkey Ctrl+Shift+K
silex settings hotkey default
```

The desktop, shortcut editor and `settings hotkey` command use an active
typed `summon_hotkey` override first. If one exists, saving a shortcut or
restoring the default updates that override and preserves the old shortcut
file. Without an override they use `config/hotkey.txt`. The one-off
`--hotkey` option takes precedence over saved settings. The editor and CLI
report the requested chord. An active OS registration can differ if the
requested chord is taken.

| Platform | Automatic choice | Fallback |
| --- | --- | --- |
| Windows | Alt+Space | Ctrl+Space |
| macOS | Command+Space when Spotlight does not own it | Option+Space |
| Linux | Ctrl+Alt+Space | Bind `silex --show` in the compositor |

macOS reads only symbolic hotkey 64 for Spotlight. If the preference is
missing or unreadable, Silex assumes Spotlight owns Command+Space.
Startup never changes system preferences. A custom shortcut is tried
before automatic alternatives. An explicit Alt+Space or Option+Space
choice never escalates to Command+Space or Ctrl+Space. A one-off
`--hotkey Cmd+Space` explicitly requests that registration even if
Spotlight appears active. In the absence of a saved choice Welcome
shows the actual registered chord on macOS and Windows.

The **Switch Summon Hotkey** command changes the current binding
immediately on macOS (Command+Space and Option+Space) and Windows
(Ctrl+Space and Alt+Space). It needs an active shortcut listener.
Silex reserves the next key before saving the preference, then redirects
the listener and releases the previous key. An occupied shortcut, an
item binding conflict or a failed save keeps the existing key active.
The command never rewrites Spotlight settings. Linux uses the custom
shortcut editor instead. Demo mode never registers or saves a shortcut.

Use **Hotkeys → Shortcut → Record** to capture a summon key, or
**Hotkeys → Item shortcuts → Record** for an item. Press Escape to
cancel recording without leaving the page. Enter stops recording,
or confirms a pending transfer when Replace is displayed. Bare Backspace
removes a saved item binding. In the summon recorder it stages the default
and leaves the saved shortcut unchanged until Save. The recorder handles
translated copy, cut and paste shortcuts before drawing the filter and
never uses the pasted text as a binding or filter value. The summon editor includes
Alt+Space and Ctrl+Space presets, plus Super+Space outside Windows.
Recording and choosing presets change a draft. Silex leaves Spotlight
preferences untouched.
Choose **Save shortcut** or **Assign shortcut** to persist it. An active
shortcut listener reconciles item bindings on save. Transferring a chord
changes the target without registering the same key twice. A failed OS
registration leaves the saved item visible in Settings with an error and
no active binding. Without a listener the next launch retries registration.

While either shortcut recorder is listening, Silex temporarily releases
item bindings so a chord that is already assigned can reach the recorder.
The summon shortcut stays registered. After input, the listener waits
for key release before restoring the current assignments. Canceling,
leaving Settings, hiding the panel or losing focus ends recording. If
another app claims a key during recording, Silex reports the conflict and
keeps the assignment for a future retry.

The Hotkeys tab lists saved item shortcuts. Click an available item or
press Enter to start recording. The recorder shows held modifiers as
you type. Space activates the selected settings row when the filter
is empty and separates search terms once you start typing.

Click the × on a saved
binding, or select its row and press Ctrl+Backspace (Cmd+Backspace
on macOS) to remove it. The filter stays in place. A concurrent change
to the saved bindings cancels removal. The listener drops pending events
from the previous assignment and releases removed shortcuts immediately.
A failed release stays inactive and is retried on the next edit or exit.
Each item press rechecks its saved target before activation. External edits
are not watched and need a restart to register new keys.

The main settings search and
the item shortcut filter match all entered terms across the displayed title,
shortcut, item type and saved alias. Unavailable applications show their
filename without parent directories. Other missing targets hide the internal
identifier.

The recorder and `ctl config set summon_hotkey` accept a primary modifier
with a letter, digit, US punctuation, Space, Return, Backspace, Delete,
an arrow, Home, End, Page Up or Page Down. F1 through F20 can be used
alone or with Shift. A modified shortcut may also include Shift.
Reserved single-Command combinations are refused. The standalone text
field and `settings hotkey` retain older syntax such as modified Tab,
Escape and F21 through F24.

Saved portable modifiers use `ctrl+opt+cmd+shift` order. `hyper` expands
to Control, Option and Command, independently of Shift. Windows maps
physical Ctrl to portable Command and Win to portable Control. The
[profile migration guide](profile-migration.md) explains how imported
hardware codes are resolved without registering them.

## Per-item global shortcuts

Choose **Hotkeys → Item shortcuts**. Select a visible application or a
command that opens a launcher view. Type a chord such as `Ctrl+Shift+V`
or click **Record** and press the chord with the editor focused.
Only **Assign shortcut** saves it. If another item owns the chord, review
the owner, then choose **Replace** to transfer it. Use **Remove shortcut**
to clear an assignment, including one for a missing application.

On macOS, enter a search on Root to populate named audio and Bluetooth
commands. The desktop discovers them off the UI thread and reuses the
snapshot for five seconds. Current device rows can also receive an item
shortcut. Audio bindings require a stable endpoint fingerprint. A Bluetooth
binding specifies the intended state, so repeating Connect cannot disconnect
a headset. Disconnect requires confirmation. Each invocation obtains a
fresh snapshot and fails closed if the device cannot be identified. Avoid
sharing the shortcut file because device keys can contain names and addresses.

Assignments live in `config/item-hotkeys.json` and store the item key and
chord only. Edits use the settings lock and reject stale snapshots.
A maximum of 128 assignments can be saved. The matcher normalizes modifier
order, rejects duplicate modifiers, reserves the summon chord and rejects
common system shortcuts. Scripts, media controls, external URLs and
destructive commands cannot be assigned from this editor.

At launch and after a successful edit, the desktop requests available
assignments from the global shortcut manager. Reassignment keeps the
existing OS registration and changes the target. Events queued before
the edit cannot activate the new owner. A busy system binding, an unavailable summon listener
or the `SILEX_NO_HOTKEY` environment variable can prevent registration.
Before dispatch, Silex checks the saved chord and resolves its current
catalog entry again. A hidden or removed target cannot run. Holding a key
produces one action until release. Demo edits stay in memory.

Tests simulate recorder and assignment events, transfer and removal,
stale edits, visibility changes and held keys. They never register a
shortcut with a host OS. Platform registration and focus behavior still
need interactive checks.

## Reset learned ranking

Each command below has a wider scope than the previous one. The final command erases all learned history in `share/usage.tsv`. The overrides remain intact.

```sh
silex settings reset usage command:clipboard cb
silex settings reset usage command:clipboard
silex settings reset usage
```

The first command removes a single query affinity while preserving overall launch frequency. The second clears all learning for one key. Edits use the shared profile serializer, including its row limits and legacy conversion. Settings CLI writers take a file lock and replace each updated file atomically. Stop persistent launcher sessions before editing so older in-memory state cannot overwrite an external edit. Restart to load changes.


## Summon and input behavior

Press the global shortcut to show and focus the launcher. Press it again while
focused to hide it. Escape dismisses the panel after closing any secondary
view or clearing the current search. On macOS and Windows the launcher
requests focus once more after 80 ms if the first attempt fails and the
foreground window still belongs to Silex or the captured application.
An unknown foreground owner suppresses retry. On Linux the compositor
handles the initial focus request without a second attempt. Switching to a third
application cancels that retry, as does a delayed check arriving after
two seconds. The first 180 ms after a show allow the native focus
transition to settle. Losing focus normally hides the panel. A foreground
child window or Windows IME candidate window defers dismissal until a
later focus check. An active native confirmation, script or window transfer keeps the
panel available. Losing focus during a temporary guard triggers another
check when it ends. Regaining focus or a new summon discards that loss.

Onboarding and camera views stay open across focus changes. Storage also
stays open while a scan or cleanup review is active. If focus moves to a
privacy sheet, the launcher waits for focus to return even when the scan
finishes first. The next ordinary focus loss dismisses an idle storage
view. The keyboard listener only runs in live sessions with a registered
shortcut.

A fresh root search starts empty. A recently hidden working view such as the
clipboard or translator resumes for up to 60 seconds. Read-only views such as
weather or settings resume for 15 seconds. The tour remains resumable for one
day. A fresh root summon clears pending confirmations. An already confirmed
operation can still finish.

On explicit summon the launcher remembers the previous foreground application
on macOS or window and process identity on Windows and X11. Escape and a
shortcut dismissal attempt to restore that target if Silex still has focus.
Opening a result or clicking into another app skips restoration. Native OS
focus policy can deny a request.

The X11 backend uses x11rb to read the active window and its owner.
Before sending an activation request it checks that the previous window
still belongs to its original process and that Silex is foreground.
Unmapping before this check let the window manager choose a different
window first. The check now runs on a worker before unmapping. After
80 ms the UI can dismiss even if the worker is waiting. A later summon
cancels stale requests. On Wayland or without a window manager publishing
the active window, Silex leaves focus restoration to the compositor.

The isolated Xvfb regression uses a private unmapped window as a simulated
window-manager root. It verifies both the activation message and rejection
of a reused window ID. The test does not change desktop root properties.

```sh
xvfb-run -a env SILEX_TEST_XVFB=1 cargo test --locked --bin silex x11_focus_round_trip -- --ignored
```

The text editor handles native input method events. While composing,
the raw input hook filters navigation, cancellation and confirmation keys
before egui moves widget focus. The IME preedit and commit events remain
available to the editor. The first Escape during composition cancels
the candidate without closing the launcher or defocusing the editor.
An ordinary Escape works again after composition ends. Tests exercise preedit, commit, cancellation, visibility and resume
timing with synthetic input. Real keyboard layouts, Japanese input methods
and OS focus transfers still need interactive checks on each target.

## Typed registry

The 43 records in [defaults.json](../src/settings/defaults.json) come from
the isolated Linux v0.1.3 configuration listing. [The MIT license](../LICENSE)
applies. Use `silex ctl config list --json` for the value, default,
platform and allowed choices. Examples for an isolated profile follow.

```sh
silex ctl config set window_gaps 8
silex ctl config set accent copper
silex ctl config get accent --json
silex ctl config set search.fallbacks ql:gh,ql:g
silex ctl config reset accent
silex ctl config reset --all
```

Each edit validates types and ranges before replacing the override file.
Resetting all settings retains launch-at-login, unrelated overrides and the
legacy shortcut store. The password-presence field is read-only. The profile
does not contain an OpenCode password. The compatibility hotkey alias remains
available alongside the typed summon preference.

The differential script compares initial listing, typed edits, reads after
restart, one-key reset and reset-all. The command layer can round-trip
preferences for unavailable OS features. Saving an unsupported preference
does not perform its native effect. For example, login registration and
system key remapping are separate integration work. Reload the launcher to
pick up changes made from a separate process.

The native clipboard monitor requires consent for the current view even
when the profile allows recording. Explicitly disabling history prevents
new copies. Custom ignore lists add to the built-in sensitive-source filters.
The retention settings apply on read and during locked updates.

## Display accessibility

On macOS the live desktop reads **Increase contrast** and **Reduce
transparency** from NSWorkspace. Either preference uses an opaque
background, stronger row labels and a two-point outline on the current
launcher or settings row. Switchblade adjusts two native glass layers.
Silex uses one opaque fill for the equivalent legibility adjustment.
Changing the system setting takes effect on redraw. The saved preset,
tint and opacity stay unchanged. Demo captures skip the system read.

The desktop enables eframe's AccessKit bridge. When an accessibility
client requests the tree, launcher and settings rows expose their displayed
title, selection state and click action. Result labels use the visible
first line, without attaching internal keys or action targets. Other
controls use egui's built-in semantics. CLI-only builds omit the bridge.

Result and settings actions are bound to the item and its list position.
A late accessibility click cannot activate a replacement after a filter
or ordering change. The focused app also gets a polite status announcement
when its catalog entry changes to running or stops running. An open
action menu, inspector or focused widget suspends these announcements.
The catalog supplies the state, so a change may wait for a refresh.

Synthetic tests cover duplicate labels, stale actions, filtered settings
and running-state announcements. Physical screen reader checks with
VoiceOver, Narrator and Orca remain outstanding. Custom painted views
still need individual coverage, including transient footer messages.

## Saved glass slots

Glass Settings supports six local slots. Select a number, set the tint
and opacity, then choose **Save to slot**. **Load slot** restores the
preview. **Save** remains the separate action for the default background.
Slot controls are disabled in demos. Saving a named background retains
its preset or slot identity. Saving a free-form tint clears the previous
preset override so the new color survives restart. If updating that
override fails, Silex attempts to restore the previous tint.

At the launcher, press Ctrl (Cmd on macOS) with either bracket to
preview Mist, Dusk, Obsidian, Carbon, Solid and then saved slots in
numeric order. The sequence wraps and skips empty slots. Ctrl or Cmd
with Left or Right also cycles when the query is empty. With text in
the query those arrows still move the caret. In Glass Settings the
same primary modifier with 1–3 selects Dusk, Obsidian or Carbon and
4–9 previews custom slots 1–6. These shortcuts do not write files.

Use `--glass custom1` through `--glass custom6` on a live launch.
The CLI also accepts numeric preset IDs 1 through 11 and legacy aliases
such as `soft`, `matte`, `airy` and `opaque`. Missing slots fall back
to Dusk. Demo runs never load a real slot. The saved
`config/glass-custom-N.tsv` format preserves unsupported fields during
a tint edit. The desktop consumes fill RGB and opacity with a minimum
opacity of 128/255. Native blur, glow and compositor effects still vary
by platform.

## Hyperkey mapping plans

Saving the four Hyperkey preferences does not start a system keyboard hook.
The editor reports an inactive remap. The demo can illustrate an active
keyboard without changing a device.

The Rust mapping planner accepts decimal property lists and hexadecimal
HID usage pairs. Verified snapshots preserve all entries in the restore
document, including an existing mapping to F18. Legacy recovery drops only
old F18 assignments for the three supported physical keys. Apply replaces
the selected source while preserving unrelated rows and their order.
Incomplete pairs and documents exceeding the 4,096-byte output limit
return an error before either document is returned. Tests exercise all
three physical keys against 256 source usages. These checks cover document
generation only. Native remapping and restoration remain unverified.

## Shortcuts while the launcher has focus

Use Ctrl on Windows or Linux and Cmd on macOS. These commands are local
to the launcher. They do not register shortcuts with the operating system.

| Key with Ctrl or Cmd | Action |
| --- | --- |
| Comma | Toggle Settings |
| F | Switch between root and file search, keeping the text |
| Shift+V | Toggle Clipboard |
| Shift+E | Toggle Emoji |
| Shift+W | Toggle Weather |
| Shift+S | Toggle Schedule |
| Shift+M | Toggle Camera, except in Clipboard where it formats Markdown |
| Shift+A | Toggle Audio |
| Shift+B | Toggle Bluetooth |
| Shift+P | Toggle Processes, or pin and unpin a developer panel |

Backspace in an empty file search removes the file scope. Device shortcuts
open the same views as the corresponding launcher commands. A second press
uses the active view's Escape behavior. Native operations and confirmations
cannot be replaced by a different shortcut. Keyboard recording, template
forms, emoji drafts and storage reviews keep their own input. Developer
sessions, shader previews and explicitly pinned panels use Shift+P for the
developer pin.

On the Settings overview, Tab and Shift+Tab step forward and backward
through the available sections. Ctrl+[ and Ctrl+] do the same (Cmd on
macOS). The list wraps and skips Permissions on Linux. Selecting a
section clears the filter, returns the list to the top and restores
typing focus. Escape clears a nonempty filter before leaving Settings.

### Clipboard exclusions

In **Clipboard → Ignored apps** or **Ignored patterns**, type an entry
and press Enter or choose Add. App names and bundle IDs are lowercased.
Patterns preserve case, remove tabs and line breaks, and must have a
body after optional `i:` or `(?i)` and anchors. Each list accepts 64
distinct entries of up to 128 UTF-8 bytes. Empty drafts, duplicates
and invalid values leave the list unchanged.

Backspace on an empty draft removes the last entry. Holding Backspace
does not repeatedly remove exclusions. The reference writes each
successful edit immediately. Silex stages edits until **Save** so an
accidental deletion cannot silently remove a recording exclusion.
Escape discards uncommitted edits. Demo edits stay in memory.
