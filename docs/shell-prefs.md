# Desktop shell preferences

Search for **App Icon** to preview and choose Vamp or Velvet. Both use an original faceted Silex mark. The window receives a 128-pixel RGBA icon at creation and on changes. The macOS Dock uses a separate AppKit image view because a window icon alone does not set the Dock tile. Some desktop environments display a packaged launcher icon instead of a window icon.

**Toggle Dock Icon** switches between regular and accessory activation on macOS. Hiding the Dock entry also removes Silex from the app switcher. Check that your global shortcut or menu bar button works first.

**Toggle Menu Bar Icon** enables a button that brings the panel forward even while hidden. macOS uses an AppKit status item on the main thread. Windows starts a PowerShell Windows Forms tray helper with a private event pipe and waits for its ready signal. Closing the pipe tells the helper to dispose its tray icon. A session with PowerShell or Windows Forms disabled may reject the request. Linux desktop environments do not share either integration.

**Restore Spotlight ⌘Space** requires a separate click on macOS. It replaces symbolic hotkey 64 in the current user's AppleSymbolicHotKeys dictionary and leaves other shortcuts intact. If Silex uses Super+Space, the settings command saves Alt+Space. Restart Silex to release the original registration. If macOS cannot refresh the change immediately, sign out and back in. To change Spotlight again, use Keyboard Shortcuts in System Settings. Opening the panel and starting Silex never trigger the repair.

## Storage and checks

The profile's `config/shell.tsv` contains the style, Dock visibility and menu visibility. Defaults are Vamp, visible Dock and hidden menu button. Invalid values revert to defaults. Demo mode skips profile loading and prevents changes.

Unit tests cover the tile pixels, malformed profiles, demo isolation and shortcut conflict handling with a temporary profile. They never modify system preferences. Manual platform checks should verify live Dock changes, menu click while hidden, tray removal on exit, restart persistence and restoration of Spotlight with a deliberately conflicting test profile.
