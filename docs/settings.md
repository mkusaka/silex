# Local settings

## Desktop

Open **Preferences** from the launcher. Use Tab and Shift+Tab to cycle through the sections. Type to filter across sections, then use the arrow keys and Enter to open a row. Back or Escape returns to the overview. Platform-specific options appear only on the corresponding systems. Select a value, choose **Save** to apply the validated option, or use **Restore default** to remove an override. In a list, add items individually and use the arrows to reorder them.

Use Ctrl+[ and Ctrl+] (Cmd on macOS) to change sections. Home and End
or Ctrl+Up and Ctrl+Down jump to the first and last rows. On macOS use Cmd
with those arrows. Page Up, Page Down and Alt+Up or Alt+Down move by the
number of fully visible rows. On Windows, plain Home and End move the
caret when filtering. A screen reader can focus a row to hear its label
and displayed value. Typing returns focus to the filter.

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
proposal. Confirming a changed limit also removes expired and excess unpinned
entries from disk. Resetting a changed limit applies the restored cap. A
cleanup warning means the preference was saved but the history file may
still contain older entries. Demo presets affect memory only.

In **Search → Applications** or **Search → Commands**, type a name or alias, then use the arrow keys or click a row. Save an alias with Enter or **Save alias**. The item editor also lets you clear the alias, pin the item first, unpin it, change its visibility, or reset its learned usage. Hidden items remain visible here so you can restore them. If the Preferences command itself is hidden, run `silex settings unhide command:settings` while the launcher is closed.

Use **Hotkeys → Shortcut** for the launcher and **Hotkeys → Item shortcuts**
for individual targets. The [global shortcut](#global-shortcut) and
[item shortcuts](#per-item-global-shortcuts) sections describe live
registration and what happens when a key is unavailable. Demo edits
stay in memory. The summon editor is disabled in demo mode. Ranking
clears learned preferences only after confirmation.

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

Open **Preferences → General → Login** on Windows or macOS. Searching
for “startup” or “launch at login” also finds this row.

- **Windows** shows the current user's startup registration. Select
  **Start Silex at sign-in** and confirm to start the current executable
  in the background at sign-in. **Remove startup entry** requires a
  separate confirmation and only removes a matching registration.
  If Windows disabled that entry, use **Open Startup Apps** to allow it.
  **Refresh startup status** checks for changes and cancels pending review.
  Keep a portable copy in a stable local folder. Remove its entry before
  moving the executable. See [setup ownership](windows-setup.md#registry-ownership).
- **macOS** uses the installed app’s bundled Service Management helper.
  Select **Start Silex at sign-in** or **Remove startup entry**, then
  confirm. If approval is required, use **Open Login Items** to allow
  Silex. Refresh the status before retrying. A different registration
  state at confirmation time cancels the request. When using an older
  bundle without the helper, use **Reveal Silex.app in Finder** and drag
  the application into Open at Login in System Settings. Remove it from
  that list to disable launch at login.

Demo toggles stay in memory. The profile value `launch_at_login` records
intent. Importing or editing it does not register an app. Both systems store
the choice after a verified change and report a separate profile write
failure if the operating system already accepted the change.

## Desktop icons

**Menu Bar Icon** (the system tray on Windows), **Dock Icon** on macOS,
**App Icon** and **App Icon Thread** apply to the running launcher when
saved. The corresponding commands and the tray's hide action update the
same Settings values. A demo updates the icon preview in memory.

The editor validates the four values and writes the group under the profile
lock. If a native change fails, a concurrent edit changed the saved group
or the profile write fails, Silex attempts to undo the completed native
steps in reverse order. If restoring a step fails, restart to reapply the
saved settings. External profile edits are read at startup.

## Screen sharing

On macOS and Windows, open **General → Hide from Screen Share** or the same
entry in **Permissions**. Silex asks the operating system to exclude its
launcher window when the saved setting is enabled. Saving and restoring the
default update the live window. The preference is off by default and does
not change demo or headless rendering.

The request applies to the launcher window alone. The windowing API does
not report whether a particular screen recorder or conferencing app honors
it. Verify the result with a harmless sample before displaying private
content. Silex cannot guarantee exclusion from recordings or screenshots.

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

At startup an explicit `--hotkey` chord takes precedence for that run.
`--hotkey auto` uses the saved preference. A concrete typed
`summon_hotkey` takes precedence over `config/hotkey.txt`. The editor and
`settings hotkey` update that typed value when present, otherwise the text
file. **Restore default** and `silex settings hotkey default` clear both
sources so future launches can follow system availability. Merely resetting
the typed setting can expose an older text binding.

The editor and `settings hotkey` report the requested chord. Startup can
fall back to another key. The following defaults apply when neither
source contains a shortcut.

| Platform | Automatic choice | If unavailable |
| --- | --- | --- |
| Windows | Alt+Space | Try Ctrl+Space |
| macOS | Command+Space if Spotlight does not own it, otherwise Option+Space | Try Option+Space if it was not the first choice |
| Linux | Ctrl+Alt+Space via X11 | Configure the compositor to run `silex --show` manually |

macOS reads only symbolic hotkey 64 for Spotlight. If the preference is
missing or unreadable, Silex assumes Spotlight owns Command+Space.
Startup never changes system preferences. Windows and macOS try custom
chords before automatic alternatives. An explicit Alt+Space or Option+Space
choice has no fallback. With Spotlight active, a saved Command+Space
preference yields Option+Space. A one-off `--hotkey Cmd+Space` still
requests registration. **Restore Spotlight ⌘Space** is a separate action.

On macOS and Windows, Welcome saves a choice for the next launch. It
highlights the typed preference when present, otherwise the matching
active preset. A custom active key may match neither row. **Save shortcut**
in Settings instead attempts an immediate change when a listener is active.
Saving from a separate CLI process does not reconfigure a running listener.

The **Switch Summon Hotkey** command changes the current binding
immediately on macOS (Command+Space and Option+Space) and Windows
(Ctrl+Space and Alt+Space). It needs an active shortcut listener.
Silex reserves the next key before saving the preference, then redirects
the listener and releases the previous key. Each change discards queued
presses from the old registration. Switching back works even if the system
never reported a release for the old shortcut. An occupied shortcut, an
item binding conflict or a failed save keeps the existing key active.
If releasing the previous key fails, Silex reports it and stops routing
that key. The command leaves Spotlight preferences intact. Linux uses the
custom shortcut editor instead. Without a listener, the editor saves for
the next launch. A demo never registers shortcuts.

On macOS and Windows, select **Hotkeys → Shortcut** and press Cmd+K or
Ctrl+K, respectively, or right-click the row. Both “summon hotkey” and
`summon_hotkey` find this row. Arrow keys and Enter choose an action.
**Record Hotkey** starts a draft. A Space preset uses the same save and
registration path as **Save shortcut**. **Reset to Default** appears for
explicit overrides. **Edit portable preference** opens the typed registry
editor for the next launch. Escape returns to the filtered list.
Linux keeps the custom editor on Enter without the preset menu.

### Recording and key names

Use **Hotkeys → Shortcut → Record** for the launcher or **Hotkeys → Item
shortcuts → Record** for an item. Press Escape to cancel or Enter to stop.
An unmodified Backspace removes a saved item assignment immediately.
In the summon recorder it stages a reset until **Save shortcut**.
A new chord is a draft until **Save shortcut** or **Assign shortcut**.
Enter confirms a pending transfer when **Replace** is displayed.

Both recorders temporarily release item bindings. The summon shortcut
stays registered. Silex waits for the recorded key to be released before
restoring assignments. Leaving Settings, hiding the panel or losing focus
ends recording. The recorder tracks translated Copy, Cut and Paste events
by key alone. It consumes repeats and releases so a recorded paste chord
does not also open Clipboard. The window backend can still receive paste
data from the OS.

The Hotkeys tab lists saved item shortcuts. Click an available item or
press Enter to start recording. The recorder shows held modifiers as
you type. Space activates the selected settings row when the filter
is empty and separates search terms once you start typing.

Click the × on a saved binding or select its row and press Ctrl+Backspace
(Cmd+Backspace on macOS) to remove it. The filter stays in place.
A concurrent change to saved bindings cancels removal. On **Shortcut**,
the same key combination resets an explicit summon
override to Auto. The editor checks both the typed preference and legacy
binding again before applying the reset. With Auto already selected,
the key remains available for editing filter text.

A conflict label names the active summon shortcut or another owner even
when the filter hides that owner. The shortcut list displays an otherwise
valid item file containing duplicate chords in read-only mode. Registration
and writes reject that file. Resolve duplicates in `config/item-hotkeys.json`
while the launcher is closed, then relaunch.

The main settings search and the item shortcut filter match all entered terms across the displayed title,
shortcut, item type and saved alias. Unavailable applications show their
filename without parent directories. Other missing targets hide the internal
identifier.

The recorder accepts a primary modifier with a letter, digit, US
punctuation, Space, Return, Backspace, Delete, an arrow, Home, End,
Page Up or Page Down. F1 through F20 work alone or with Shift.
The recorder rejects reserved single-Command combinations. The text
field, `settings hotkey` and compatibility fallback in the typed registry
also accept older syntax such as modified Tab, Escape and F21 through F24.

The typed registry stores portable modifiers in `ctrl+opt+cmd+shift`
order. Hyper expands to Control, Option and Command independently of
Shift. Windows translates these names at the boundary.

| Physical Windows key | Windows `--hotkey` input | Settings text field or `settings hotkey` | Typed `summon_hotkey` |
| --- | --- | --- | --- |
| Ctrl+Space | `Ctrl+Space` or `Cmd+Space` | `Ctrl+Space` | `cmd+space` |
| Win+Space | `Win+Space` or `Super+Space` | `Super+Space` | `ctrl+space` |
| Alt+Space | `Alt+Space` | `Alt+Space` | `opt+space` |

Use explicit `Ctrl` and `Super` in the native text field. Its legacy
`Cmd` alias means Super. The Windows Welcome row labeled **Ctrl+Space**
stores `cmd+space`. A saved native key already went through translation,
so startup tries the resulting key directly. The OS can reserve any of
these examples. See [profile migration](profile-migration.md) for hardware
key conversion without registration.

## Per-item global shortcuts

Choose **Hotkeys → Item shortcuts**. Select a visible application, snippet with a
unique trigger, or command that opens a launcher view. Type a chord such as `Ctrl+Shift+V`
or click **Record** and press the chord with the editor focused.
Choose **Assign shortcut**. If another item owns the chord, review
the owner, then choose **Replace** to transfer it. Use **Remove shortcut**
to clear an assignment, including one for a missing application.

Snippet hotkeys use the saved trigger. Each press reads the current bounded
snippet collection and checks the trigger and title. Missing, renamed,
ambiguous or hidden targets cannot run. Silex copies the expanded text,
without injecting a paste into another application. Named fields open a
form and require submission. A second snippet hotkey cannot replace that
draft. Quicklinks only take aliases, matching the reference action list.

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

An active listener requests available assignments at launch and on
successful item edits. Transferring an active chord changes its target
without grabbing the key again. Events queued before the transfer cannot
activate the new owner. Silex rechecks the saved chord and current catalog
entry at dispatch. A removed or hidden target cannot run.

Registration can fail if the system owns a key, the summon listener is
unavailable or `SILEX_NO_HOTKEY` is set. A failed live registration leaves
the assignment saved but inactive. A failed release stops routing the old
key. Later reconciliation retries cleanup before reusing that key. External
changes are not watched. Restart to request any newly added external
bindings.

### Isolated native shortcut checks

The automated tests simulate registration, conflicts, edits, held keys
and stale events. Use a disposable graphical VM or test account for OS
verification. A separate profile alone cannot isolate desktop-wide keys.

1. Disable host clipboard sharing and personal account sync. Use a fresh
   `SILEX_HOME` in the guest and one default desktop build. Leave
   `SILEX_NO_HOTKEY` unset. Demo and headless sessions cannot test native
   registration. Use a blank scratch editor to check focus.
2. Choose two unused chords that the guest receives. Avoid changing system
   shortcuts or granting additional permissions. Save a summon chord,
   summon from the editor and dismiss. Check that a held press toggles
   once and a second press works after release.
3. Assign the other chord to Calculator. Record that chord for Emoji and
   cancel. Verify Calculator still opens. Repeat with **Replace** and check
   that only Emoji opens. Remove the assignment and verify the chord no
   longer opens a panel.
4. Repeat cancellation via Escape, focus loss and leaving Settings. In
   a guest with synthetic clipboard text, record the primary modifier
   plus Shift+V. Releasing V must leave the editor open without inserting
   the text or opening Clipboard. Cancel the draft.
5. Check an occupied shortcut only with a harmless test application in
   the guest. A rejected summon change must leave the prior key working.
   Restart the guest launcher and compare the requested and active keys.
   Exit and check that the temporary keys are available again.

Record OS version, display server, build revision, test case and observed
outcome. Mark keys intercepted by the hypervisor as unverified. Keep
profiles, paths, device names and clipboard contents out of reports.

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
weather or settings resume for 15 seconds. Camera, Audio and Bluetooth use
that same 15-second window regardless of which view opened them. Idle device
lists dismiss on focus loss. Active device operations and confirmations keep
the panel open. App Icon resumes for 60 seconds and the tour for one day.
The bundled Speedtest stays available until Back, even when it finishes
while hidden. A fresh root summon clears pending confirmations. An already confirmed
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
or ordering change. A focus request selects the row without opening it.
Typing returns to the search field. The focused app also gets a polite
status announcement when its catalog entry changes to running or stops
running. An open action menu, inspector, focused widget or a hidden
or unfocused window suspends these announcements.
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
The editor reports an inactive system remap. During shortcut recording on
macOS, holding F18 adds Control, Option and Command if Hyperkey is enabled.
This works with a keyboard that already emits F18. The Shift option adds
Shift, and physical Shift remains effective with the option off. The
recorder ignores F18 during IME composition or after focus loss. The demo can illustrate an active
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
