# Browser tabs, windows and menus

Choose **Browser Tabs**, **Switch Window**, **Save Current Page as Quicklink** or
**Search Menu Items**. Press **Load** for a live snapshot. Nothing is read while
typing in the launcher. Demo mode uses synthetic rows and disables desktop
actions and writes. **Refresh** discards the existing snapshot before starting
a new read.

Use the arrow keys to move through matches. Enter or double-click switches
to the selected tab or window. The window panel also supports minimizing.
Closing a tab or window and invoking a menu item require separate
confirmation. The adapter re-enumerates items before acting. If the item
changed, reload and select it again. Titles, addresses and tab indices are
not permanent identifiers. Identical items can be ambiguous, and another
application can change state during a request.

Filtering requires all words to match. A title hit contributes 40, a host
hit 12, and a URL hit 4, in that priority order per word. App hits add 6,
matching all words in the title adds 30, and an active tab gets 10.
Equal scores keep enumeration order. Empty filters preserve original order.

## Desktop adapters

| System | Windows | Tabs and active page | Menus |
| --- | --- | --- | --- |
| macOS | System Events | Apple events to running Safari or Chromium-family applications | Enabled menu leaves through System Events |
| Windows | UI Automation windows | Browser tab controls and recognized address fields | Invokable entries exposed by UI Automation |
| Linux | X11 via wmctrl, plus xdotool to minimize | Unavailable | Unavailable |

macOS can request Automation and Accessibility permissions. System Events
selects a visible target using window order when available. Missing
permissions and hidden or custom controls can yield partial or empty
lists. Windows only provides URLs for selected tabs with recognized
address fields showing a full HTTP or HTTPS URL. Browser localization,
multiple profiles, hidden tabs and custom menu rendering may limit results.
The switcher does not install a global app-switching interception hook.
Native requests time out after 12 seconds and cap output at 1 MiB and 512
items. No browser extension, history file, debugging port or network
connection is used.

## Saving a page

Use **Save Quicklink** on a tab row to review that specific address. The
separate active-page command reads the current page instead. Review the
address including its query parameters and fragment before saving. The
editor suggests a short keyword from the hostname or a recognized project
URL, with a numeric suffix for collisions. The title omits common browser
suffixes. URLs containing embedded credentials and non-HTTP schemes are
rejected. Saving persists the complete URL as plain text in the profile.

MCP clients can explicitly request the active tab or save it directly.
The active-tab response contains found, browser, title and url. A save
request accepts optional keyword and name strings. The save tool writes
immediately without displaying the review form. Only connect trusted
clients. Tab data can include private or sensitive content.

## Verification

Synthetic tests cover ranking, keyword collisions, malformed addresses,
X11 parsing, unavailable URLs, demo isolation, confirmation and switching
from demo to an idle live panel. Native permission prompts, foreground
application selection, window handling and menu invocation require
interactive platform testing.
