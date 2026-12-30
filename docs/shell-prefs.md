# Desktop shell preferences

Search for **App Icon** to preview and choose Vamp or Velvet. Both use an original faceted Silex mark. Press **B** to add or remove the gold Thread accent. The window receives a 128-pixel RGBA icon at creation and on changes. The macOS Dock uses a separate AppKit image view because a window icon alone does not set the Dock tile. Some desktop environments display a packaged launcher icon instead of a window icon.

Click a finish, press **1** or **2**, or cycle using the left and right arrow keys. The center preview and both thumbnails reflect the current Thread setting. **Ctrl+K** or **⌘K** opens Actions. Press Enter to toggle Thread or Escape to dismiss the menu. The desktop applies changes immediately. Demo mode keeps previews in memory.

The upstream name *Studio 3D* refers to the App Icon panel. Start it with `silex --mode studio3d` or use `silex --demo --blood --mode studio3d` for a sample with Thread enabled. Glass Settings remains a separate command.

**Toggle Dock Icon** switches between regular and accessory activation on macOS. Hiding the Dock entry also removes Silex from the app switcher. Check that your global shortcut or menu bar button works first.

**Toggle Menu Bar Icon** enables a button that brings the panel forward even while hidden. macOS uses an AppKit status item on the main thread. Windows starts a PowerShell Windows Forms tray helper with a private event pipe and waits for its ready signal. Closing the pipe tells the helper to dispose its tray icon. A session with PowerShell or Windows Forms disabled may reject the request. Linux desktop environments do not share either integration.

### Menu bar and tray behavior

A primary click brings the panel forward. Right-click for Open Silex,
Settings, Hide Icon and Quit. On macOS, Option-click and Control-click
also request this menu. Hide Icon saves the setting and leaves the
launcher open. While an icon is active, dismissing the launcher can
hide its window even when there is no global shortcut. Quit requests
an actual application close.

The earliest running timer appears beside the menu bar symbol on macOS
and in the tray tooltip on Windows. Each icon calculates time left from
the deadline even while the window is hidden. The Windows helper accepts
a deadline and optional meeting text through standard input. It reads
these as data, returns fixed command names on standard output and
disposes its icon and context menu on EOF or parent exit. A bounded
queue retries changed status without waiting on a busy helper.

With both the icon and **Meeting notifications** enabled, the app
checks the local Schedule exports at most once per minute in a worker.
It uses the next linked meeting's title and local start time. The title
is limited to 44 UTF-8 bytes plus an optional ellipsis. On Windows the
combined tooltip is limited to 63 UTF-16 units. No invite URL, attendee
list or notes are sent to the helper. On macOS the meeting menu item
opens Join Meeting to review the available calls. It never launches
a meeting URL by itself. Turning either setting off clears cached text
and discards pending results. This feature does not request Calendar
or Outlook access.

### Spotlight

**Restore Spotlight ⌘Space** requires a separate click on macOS. It replaces symbolic hotkey 64 in the current user's AppleSymbolicHotKeys dictionary and leaves other shortcuts intact. If Silex uses Super+Space, the settings command saves Alt+Space. Restart Silex to release the original registration. If macOS cannot refresh the change immediately, sign out and back in. To change Spotlight again, use Keyboard Shortcuts in System Settings. Opening the panel and starting Silex never trigger the repair.

## Storage and checks

Desktop changes update the typed settings `app_icon`, `app_icon_thread`, `dock_icon` and `menu_bar_icon`. The defaults are Vamp with no accent and hidden Dock and menu icons. The early `config/shell.tsv` format is read when there is no typed settings file. The next edit migrates these preferences. Demo mode skips profile loading and desktop changes.

Unit tests cover the tile pixels, finish wrapping, Thread, menu selection, malformed profiles, demo isolation and shortcut conflict handling with a temporary profile. Synthetic tray tests cover command parsing, popup cancellation, UTF-8 title bounds, opt-out during a pending read and backpressure, retry and EOF on the status channel. They never modify system preferences. Manual platform checks should verify live Dock changes, menu click while hidden, tray removal on exit, restart persistence and restoration of Spotlight with a deliberately conflicting test profile.
